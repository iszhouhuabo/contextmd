use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{Arc, Barrier},
    thread,
};

struct Peer {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    seq: u64,
}
impl Peer {
    fn start(config: &std::path::Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_contextmd-mcp"))
            .args(["--config"])
            .arg(config)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut peer = Self {
            child,
            input,
            output,
            seq: 0,
        };
        let init = peer.request("initialize", json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"integration-test","version":"1"}}));
        assert_eq!(init["result"]["protocolVersion"], "2025-11-25");
        peer.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        peer
    }
    fn send(&mut self, value: Value) {
        writeln!(self.input, "{value}").unwrap();
        self.input.flush().unwrap();
    }
    fn request(&mut self, method: &str, params: Value) -> Value {
        self.seq += 1;
        self.send(json!({"jsonrpc":"2.0","id":self.seq,"method":method,"params":params}));
        let mut line = String::new();
        assert!(self.output.read_line(&mut line).unwrap() > 0);
        let val: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(val["id"], self.seq);
        val
    }
    fn call(&mut self, name: &str, args: Value) -> Value {
        self.request("tools/call", json!({"name":name,"arguments":args}))["result"].clone()
    }
}
impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn real_stdio_two_processes_same_revision_one_wins_and_workspace_isolation() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("知识空间");
    let outsider = tmp.path().join("未授权");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&outsider).unwrap();
    fs::write(outsider.join("private.md"), "outside").unwrap();
    let config = tmp.path().join("config.json");
    fs::write(
        &config,
        json!({"state_dir":tmp.path().join("app-state"),"workspaces":[{"id":"demo","root":root}]})
            .to_string(),
    )
    .unwrap();
    let mut a = Peer::start(&config);
    let mut b = Peer::start(&config);
    let list = a.request("tools/list", json!({}));
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 7);
    assert_eq!(
        a.call("list_workspaces", json!({}))["structuredContent"]["workspaces"],
        json!(["demo"])
    );
    assert_eq!(
        a.call("read", json!({"workspace":"unknown","path":"private.md"}))["isError"],
        true
    );
    assert_eq!(
        a.call(
            "read",
            json!({"workspace":"demo","path":"../未授权/private.md"})
        )["isError"],
        true
    );
    let created = a.call(
        "write",
        json!({"workspace":"demo","path":"决策.md","content":"# 需求\n保留配置"}),
    );
    assert_eq!(created["isError"], false);
    let read = b.call("read", json!({"workspace":"demo","path":"决策.md"}));
    let hash = read["structuredContent"]["revision"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(read["structuredContent"]["content"], "# 需求\n保留配置");
    let found = a.call(
        "search",
        json!({"workspace":"demo","query":"保留配置","phrase":true}),
    );
    assert_eq!(found["isError"], false);
    assert_eq!(found["structuredContent"]["hits"][0]["path"], "决策.md");
    let found2 = b.call("search", json!({"workspace":"demo","query":"保留配置"}));
    assert_eq!(
        found2["structuredContent"]["hits"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let barrier = Arc::new(Barrier::new(2));
    let joins = [a,b].into_iter().enumerate().map(|(i,mut peer)| {
        let b = barrier.clone();
        let hash = hash.clone();
        thread::spawn(move || {
            b.wait();
            peer.call("append",json!({"workspace":"demo","path":"决策.md","expected_revision":hash,"content":format!("\nAgent {i}")}))
        })
    }).collect::<Vec<_>>();
    let results = joins
        .into_iter()
        .map(|h| h.join().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(results.iter().filter(|r| r["isError"] == false).count(), 1);
    assert_eq!(results.iter().filter(|r| r["isError"]==true && r["content"][0]["text"]=="{\"code\":\"conflict\"}").count(),1);
    assert_eq!(
        fs::read_to_string(outsider.join("private.md")).unwrap(),
        "outside"
    );
    let mut again = Peer::start(&config);
    let found = again.call("search", json!({"workspace":"demo","query":"Agent"}));
    assert_eq!(found["isError"], false);
    assert_eq!(
        found["structuredContent"]["hits"].as_array().unwrap().len(),
        1
    );

    assert_eq!(
        again.call("list_documents", json!({"workspace":"demo"}))["structuredContent"]["paths"],
        json!(["决策.md"])
    );
}

#[test]
fn real_mcp_write_auto_commits_and_other_process_takes_over() {
    use std::time::{Duration, Instant};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("知识库");
    fs::create_dir(&root).unwrap();
    let config = tmp.path().join("config.json");
    let git = std::env::var_os("CONTEXTMD_TEST_GIT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/usr/local/bin/git"));
    fs::write(&config,json!({"state_dir":tmp.path().join("state"),"workspaces":[{
        "id":"demo","root":root,"git":{"mode":"auto","executable":git,"initialize":true,"quiet_seconds":1}
    }]}).to_string()).unwrap();
    let mut a = Peer::start(&config);
    let result = a.call(
        "write",
        json!({"workspace":"demo","path":"决策.md","content":"first"}),
    );
    assert_eq!(result["isError"], false);
    fn wait_log(git: &std::path::Path, root: &std::path::Path, n: usize) {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let out = Command::new(git)
                .current_dir(root)
                .args(["log", "--format=%H"])
                .output()
                .unwrap();
            if out.status.success() && String::from_utf8_lossy(&out.stdout).lines().count() == n {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "Git history did not reach {n}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            thread::sleep(Duration::from_millis(100));
        }
    }
    wait_log(&git, &root, 1);
    let subject = Command::new(&git)
        .current_dir(&root)
        .args(["log", "-1", "--format=%s"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&subject.stdout).trim(),
        "ContextMD: automatic archive"
    );
    let mut b = Peer::start(&config);
    drop(a);
    let read = b.call("read", json!({"workspace":"demo","path":"决策.md"}));
    let hash = read["structuredContent"]["revision"].as_str().unwrap();
    let result = b.call(
        "append",
        json!({"workspace":"demo","path":"决策.md","expected_revision":hash,"content":" second"}),
    );
    assert_eq!(result["isError"], false);
    wait_log(&git, &root, 2);
    assert_eq!(
        fs::read_to_string(root.join("决策.md")).unwrap(),
        "first second"
    );
}

#[test]
fn desktop_shared_registry_and_core_mcp_round_trip_with_live_revocation() {
    use contextmd_core::{
        managed::ManagedSpaces, registry::Registry, search::SearchRequest, Error,
    };
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("研发知识");
    let nested = root.join("项目");
    fs::create_dir_all(&nested).unwrap();
    let registry = Registry::new(
        tmp.path().join("app/config.json"),
        tmp.path().join("app/state"),
    )
    .unwrap();
    assert!(registry.config().unwrap().workspaces.is_empty());
    let grant = registry.authorize(&root).unwrap();
    assert_eq!(registry.authorize(&root).unwrap(), grant);
    assert!(registry.authorize(&nested).is_err());
    let mut desktop_core = ManagedSpaces::default();
    desktop_core.sync(registry.config().unwrap()).unwrap();
    let space = desktop_core.get(&grant.id).unwrap();
    let path = "项目/需求.md";
    let long = format!("# 需求\n{}\n离线检索", "QA".repeat(10_000));
    space.files.write(path, None, &long).unwrap();
    assert_eq!(space.files.read_full(path).unwrap().content, long);
    let mut mcp = Peer::start(registry.path());
    let read = mcp.call(
        "read",
        json!({"workspace":grant.id,"path":path,"max_chars":100}),
    );
    assert_eq!(read["isError"], false);
    assert_eq!(read["structuredContent"]["truncated"], true);
    let hash = read["structuredContent"]["revision"]
        .as_str()
        .unwrap()
        .to_owned();
    let result = mcp.call(
        "append",
        json!({"workspace":grant.id,"path":path,"expected_revision":hash,"content":"\nAgent 更新"}),
    );
    assert_eq!(result["isError"], false);
    assert!(matches!(
        space.files.write(path, Some(&hash), "stale desktop"),
        Err(Error::Conflict)
    ));
    let doc = space.files.read_full(path).unwrap();
    assert!(doc.content.ends_with("Agent 更新"));
    space
        .files
        .write(path, Some(&doc.revision), "# 决策\n桌面修改")
        .unwrap();
    space.index.refresh_written(path).unwrap();
    let hits = mcp.call(
        "search",
        json!({"workspace":grant.id,"query":"桌面修改","phrase":true}),
    );
    assert_eq!(hits["isError"], false);
    assert_eq!(hits["structuredContent"]["hits"][0]["path"], path);
    let hits = space
        .index
        .search(&SearchRequest {
            query: "桌面修改".into(),
            directory: None,
            tag: None,
            phrase: true,
            limit: 20,
        })
        .unwrap();
    assert_eq!(hits.hits[0].path, path);
    registry.revoke(&grant.id).unwrap();
    assert_eq!(
        mcp.call("read", json!({"workspace":grant.id,"path":path}))["isError"],
        true
    );
    assert_eq!(
        mcp.call("list_workspaces", json!({}))["structuredContent"]["workspaces"],
        json!([])
    );
    desktop_core.sync(registry.config().unwrap()).unwrap();
    assert!(desktop_core.get(&grant.id).is_err());
    assert_eq!(
        fs::read_to_string(root.join(path)).unwrap(),
        "# 决策\n桌面修改"
    );
}

#[test]
fn desktop_mutation_guard_serializes_real_mcp_write_and_protects_granted_root() {
    use contextmd_core::{managed::ManagedSpaces, registry::Registry};
    use std::{sync::mpsc, time::Duration};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("docs");
    fs::create_dir(&root).unwrap();
    let registry = Registry::new(tmp.path().join("config.json"), tmp.path().join("state")).unwrap();
    let grant = registry.authorize(&root).unwrap();
    let mut desktop = ManagedSpaces::default();
    desktop.sync(registry.config().unwrap()).unwrap();
    assert!(desktop.mutation_guards(&[(&root, true)]).is_err());
    let mut peer = Peer::start(registry.path());
    let guards = desktop.mutation_guards(&[(&root, false)]).unwrap();
    assert_eq!(guards.len(), 1);
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        let result = peer.call(
            "write",
            json!({"workspace":grant.id,"path":"new.md","content":"serialized"}),
        );
        tx.send(result).unwrap();
    });
    assert!(rx.recv_timeout(Duration::from_millis(150)).is_err());
    assert!(!root.join("new.md").exists());
    drop(guards);
    let result = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(result["isError"], false);
    worker.join().unwrap();
    assert_eq!(
        fs::read_to_string(root.join("new.md")).unwrap(),
        "serialized"
    );
}

#[test]
fn desktop_only_versions_never_grant_mcp_and_revocation_preserves_versions() {
    use contextmd_core::{
        git::Mode,
        managed::ManagedSpaces,
        registry::{GitGrant, Registry},
    };
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("独立普通空间");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("需求.md"), "initial").unwrap();
    let registry = Registry::new(tmp.path().join("config.json"), tmp.path().join("state")).unwrap();
    let git = std::env::var_os("CONTEXTMD_TEST_GIT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "/usr/local/bin/git".into());
    registry
        .set_workspace_git(
            &root,
            Some(GitGrant {
                mode: Mode::Auto,
                executable: git,
                initialize: true,
                quiet_seconds: Some(30),
            }),
        )
        .unwrap();
    let config = registry.config().unwrap();
    assert_eq!(config.workspaces.len(), 1);
    let grant = config.workspaces[0].clone();
    assert!(!grant.ai_access);
    let mut desktop = ManagedSpaces::default();
    desktop.sync(config).unwrap();
    let space = desktop.get(&grant.id).unwrap();
    let first = space
        .revisions
        .as_ref()
        .unwrap()
        .snapshot()
        .unwrap()
        .unwrap();
    let mut mcp = Peer::start(registry.path());
    assert_eq!(
        mcp.call("list_workspaces", json!({}))["structuredContent"]["workspaces"],
        json!([])
    );
    for name in [
        "read",
        "list_documents",
        "search",
        "write",
        "patch",
        "append",
    ] {
        let arguments = match name {
            "read" => json!({"workspace":grant.id,"path":"需求.md"}),
            "list_documents" => json!({"workspace":grant.id}),
            "search" => json!({"workspace":grant.id,"query":"initial"}),
            "write" => json!({"workspace":grant.id,"path":"new.md","content":"unauthorized"}),
            "patch" => {
                json!({"workspace":grant.id,"path":"需求.md","expected_revision":"x","old":"initial","new":"unauthorized"})
            }
            _ => {
                json!({"workspace":grant.id,"path":"需求.md","expected_revision":"x","content":"unauthorized"})
            }
        };
        assert_eq!(mcp.call(name, arguments)["isError"], true, "{name}");
    }
    assert!(!root.join("new.md").exists());
    let authorized = registry.authorize(&root).unwrap();
    assert_eq!(authorized.id, grant.id);
    assert!(authorized.ai_access);
    assert!(authorized.git.is_some());
    let read = mcp.call("read", json!({"workspace":grant.id,"path":"需求.md"}));
    let hash = read["structuredContent"]["revision"].as_str().unwrap();
    assert_eq!(mcp.call("append",json!({"workspace":grant.id,"path":"需求.md","expected_revision":hash,"content":" version two"}))["isError"], false);
    registry.revoke(&grant.id).unwrap();
    assert_eq!(
        mcp.call("read", json!({"workspace":grant.id,"path":"需求.md"}))["isError"],
        true
    );
    assert_eq!(
        mcp.call("list_workspaces", json!({}))["structuredContent"]["workspaces"],
        json!([])
    );
    desktop.sync(registry.config().unwrap()).unwrap();
    let space = desktop.get(&grant.id).unwrap();
    assert!(!space.grant.ai_access);
    let revisions = space.revisions.as_ref().unwrap();
    let second = revisions.snapshot().unwrap().unwrap();
    assert_eq!(revisions.historical(&first, "需求.md").unwrap(), "initial");
    assert_eq!(
        revisions.historical(&second, "需求.md").unwrap(),
        "initial version two"
    );
    let current = space.files.read_full("需求.md").unwrap();
    revisions
        .restore(&first, "需求.md", Some(&current.revision))
        .unwrap();
    assert_eq!(fs::read_to_string(root.join("需求.md")).unwrap(), "initial");
    assert_eq!(
        revisions.historical(&second, "需求.md").unwrap(),
        "initial version two"
    );
    registry.set_workspace_git(&root, None).unwrap();
    assert!(registry.config().unwrap().workspaces.is_empty());
    assert!(root.join(".git").exists());
}

#[test]
fn removed_version_only_root_does_not_block_authorized_mcp_space() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("docs");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("allowed.md"), "authorized").unwrap();
    let cfg = tmp.path().join("registry.json");
    fs::write(&cfg, json!({
        "state_dir": tmp.path().join("state"),
        "workspaces": [
            {"id":"ordinary","root":tmp.path().join("missing"),"ai_access":false,
             "git":{"mode":"manual","executable":"/usr/bin/git","initialize":false,"quiet_seconds":null}},
            {"id":"ai","root":root}
        ]
    }).to_string()).unwrap();
    let mut mcp = Peer::start(&cfg);
    assert_eq!(
        mcp.call("list_workspaces", json!({}))["structuredContent"]["workspaces"],
        json!(["ai"])
    );
    assert_eq!(
        mcp.call("read", json!({"workspace":"ai","path":"allowed.md"}))["structuredContent"]
            ["content"],
        "authorized"
    );
    assert_eq!(
        mcp.call("read", json!({"workspace":"ordinary","path":"allowed.md"}))["isError"],
        true
    );
}

#[test]
fn all_live_clients_lose_every_document_tool_after_revocation() {
    use contextmd_core::registry::Registry;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("需求.md"), "# 订单\n原始内容").unwrap();
    let registry = Registry::new(tmp.path().join("config.json"), tmp.path().join("state")).unwrap();
    let grant = registry.authorize(&root).unwrap();
    let mut first = Peer::start(registry.path());
    let mut second = Peer::start(registry.path());
    let doc = first.call("read", json!({"workspace":grant.id,"path":"需求.md"}));
    assert_eq!(doc["isError"], false);
    let hash = doc["structuredContent"]["revision"].as_str().unwrap();
    let found = second.call("search", json!({"workspace":grant.id,"query":"原始内容"}));
    assert_eq!(found["isError"], false);
    registry.revoke(&grant.id).unwrap();
    for peer in [&mut first, &mut second] {
        assert_eq!(
            peer.call("list_workspaces", json!({}))["structuredContent"]["workspaces"],
            json!([])
        );
        for (name, args) in [
            ("list_documents", json!({"workspace":grant.id})),
            ("search", json!({"workspace":grant.id,"query":"原始内容"})),
            ("read", json!({"workspace":grant.id,"path":"需求.md"})),
            (
                "write",
                json!({"workspace":grant.id,"path":"new.md","content":"泄露"}),
            ),
            (
                "write",
                json!({"workspace":grant.id,"path":"需求.md","expected_revision":hash,"content":"覆盖"}),
            ),
            (
                "append",
                json!({"workspace":grant.id,"path":"需求.md","expected_revision":hash,"content":"追加"}),
            ),
            (
                "patch",
                json!({"workspace":grant.id,"path":"需求.md","expected_revision":hash,"old":"原始内容","new":"覆盖"}),
            ),
        ] {
            let result = peer.call(name, args);
            assert_eq!(result["isError"], true, "{name}: {result}");
            assert_eq!(
                result["content"][0]["text"], "{\"code\":\"unauthorized\"}",
                "{name}"
            );
        }
    }
    assert_eq!(
        fs::read_to_string(root.join("需求.md")).unwrap(),
        "# 订单\n原始内容"
    );
    assert!(!root.join("new.md").exists());
}

#[test]
fn parent_project_scope_same_names_and_overlap_rejection() {
    use contextmd_core::registry::Registry;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let spaces = root.join("spaces");
    for (project, body) in [
        ("project-alpha", "ALPHA 示例需求"),
        ("project-beta", "BETA 示例需求"),
        ("project-gamma", "GAMMA 示例需求"),
    ] {
        fs::create_dir_all(spaces.join(project)).unwrap();
        fs::write(
            spaces.join(project).join("需求.md"),
            format!("# 需求\n{body}"),
        )
        .unwrap();
    }
    let outside = tmp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("需求.md"), "外部敏感内容").unwrap();
    let registry = Registry::new(tmp.path().join("config.json"), tmp.path().join("state")).unwrap();
    let grant = registry.authorize(&root).unwrap();
    assert!(registry.authorize(&spaces.join("project-beta")).is_err());
    assert_eq!(registry.config().unwrap().workspaces.len(), 1);
    let mut client = Peer::start(registry.path());
    let results = client.call("search", json!({"workspace":grant.id,"query":"需求"}));
    assert_eq!(results["isError"], false);
    assert_eq!(
        results["structuredContent"]["hits"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    for (project, expected) in [
        ("project-alpha", "ALPHA"),
        ("project-beta", "BETA"),
        ("project-gamma", "GAMMA"),
    ] {
        let directory = format!("spaces/{project}");
        let path = format!("{directory}/需求.md");
        let scoped = client.call(
            "search",
            json!({"workspace":grant.id,"query":"需求","directory":directory}),
        );
        assert_eq!(scoped["isError"], false);
        let hits = scoped["structuredContent"]["hits"].as_array().unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0]["path"], path);
        let doc = client.call("read", json!({"workspace":grant.id,"path":path}));
        assert!(doc["structuredContent"]["content"]
            .as_str()
            .unwrap()
            .contains(expected));
    }
    let escaped = client.call(
        "read",
        json!({"workspace":grant.id,"path":"../outside/需求.md"}),
    );
    assert_eq!(escaped["isError"], true);
    let files = client.call("list_documents", json!({"workspace":grant.id}));
    assert_eq!(
        files["structuredContent"]["paths"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    registry.revoke(&grant.id).unwrap();
    let child = registry.authorize(&spaces.join("project-beta")).unwrap();
    assert!(registry.authorize(&root).is_err());
    let found = client.call("search", json!({"workspace":child.id,"query":"需求"}));
    assert_eq!(
        found["structuredContent"]["hits"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        client.call(
            "read",
            json!({"workspace":child.id,"path":"../project-alpha/需求.md"})
        )["isError"],
        true
    );
}

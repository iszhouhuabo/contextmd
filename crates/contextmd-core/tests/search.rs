use contextmd_core::{
    search::{SearchRequest, WorkspaceIndex},
    Workspace,
};
use std::{
    fs, thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;

fn fixture() -> (TempDir, TempDir, Workspace, WorkspaceIndex) {
    let root = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let ws = Workspace::open(root.path(), state.path()).unwrap();
    let i = WorkspaceIndex::new(ws.clone());
    (root, state, ws, i)
}
fn q(s: &str) -> SearchRequest {
    SearchRequest {
        query: s.into(),
        directory: None,
        tag: None,
        phrase: false,
        limit: 10,
    }
}
fn await_paths(i: &WorkspaceIndex, req: &SearchRequest, expected: &[&str]) {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(r) = i.search(req) {
            let mut paths = r.hits.iter().map(|h| h.path.as_str()).collect::<Vec<_>>();
            paths.sort_unstable();
            if paths == expected {
                return;
            }
        }
        assert!(
            Instant::now() < until,
            "watcher did not converge for {:?}: {:?}",
            req.query,
            i.search(req)
        );
        thread::sleep(Duration::from_millis(80));
    }
}

#[test]
fn chinese_single_character_phrase_mixed_and_title_tags_directory() {
    let (root, _state, ws, i) = fixture();
    fs::create_dir_all(root.path().join("项目/前端")).unwrap();
    fs::create_dir_all(root.path().join("项目/后端")).unwrap();
    ws.write(
        "项目/前端/技术决策.md",
        None,
        "---\ntags: [service, 研发]\n---\n# 升级要求\nAPI 后保留JSON配置。\n",
    )
    .unwrap();
    ws.write(
        "项目/后端/接口.md",
        None,
        "# 决策\nAPI 需保留旧配置。 #api\n",
    )
    .unwrap();
    let one = i.search(&q("留")).unwrap();
    assert_eq!(one.hits.len(), 2);
    let mixed = i.search(&q("JSON配置")).unwrap();
    assert_eq!(mixed.hits.len(), 1);
    assert_eq!(mixed.hits[0].line, Some(5));
    assert_eq!(mixed.hits[0].section.as_deref(), Some("升级要求"));
    let mut phrase = q("保留JSON配置");
    phrase.phrase = true;
    assert_eq!(i.search(&phrase).unwrap().hits.len(), 1);
    let mut filtered = q("API");
    filtered.directory = Some("项目/前端".into());
    filtered.tag = Some("研发".into());
    assert_eq!(
        i.search(&filtered).unwrap().hits[0].path,
        "项目/前端/技术决策.md"
    );
    filtered.tag = Some("api".into());
    assert!(i.search(&filtered).unwrap().hits.is_empty());
    assert!(i
        .search(&q("技术决策"))
        .unwrap()
        .hits
        .iter()
        .any(|h| h.path.ends_with("技术决策.md")));
}

#[test]
fn persistent_reconcile_deduplicates_and_incremental_scope_does_not_scan_other_files() {
    let (root, state, ws, i) = fixture();
    for p in 0..20 {
        ws.write(&format!("文档-{p}.md"), None, "old keyword")
            .unwrap();
    }
    let initial = i.reconcile().unwrap();
    assert_eq!(initial.indexed, 20);
    let again = i.reconcile().unwrap();
    assert_eq!(again.unchanged, 20);
    fs::write(root.path().join("文档-3.md"), "new phrase").unwrap();
    let inc = i.refresh_path("文档-3.md").unwrap();
    assert_eq!((inc.examined, inc.indexed, inc.deleted), (1, 1, 0));
    fs::remove_file(root.path().join("文档-4.md")).unwrap();
    let del = i.refresh_path("文档-4.md").unwrap();
    assert_eq!((del.examined, del.indexed, del.deleted), (0, 0, 1));
    drop(i);
    let i = WorkspaceIndex::new(Workspace::open(root.path(), state.path()).unwrap());
    let r = i.search(&q("new phrase")).unwrap();
    assert_eq!(r.indexed_documents, 19);
    assert_eq!(r.hits.len(), 1);
    assert_eq!(r.hits[0].path, "文档-3.md");
    assert_eq!(i.search(&q("old keyword")).unwrap().candidates, 18);
    let n = i.rebuild().unwrap();
    assert_eq!(n.indexed, 19);
}

#[test]
fn watcher_external_add_modify_rename_directory_delete_and_takeover() {
    let (root, state, ws, i) = fixture();
    fs::create_dir(root.path().join("子目录")).unwrap();
    ws.write("子目录/原稿.md", None, "oldtag").unwrap();
    assert_eq!(i.search(&q("oldtag")).unwrap().hits.len(), 1);
    let second = WorkspaceIndex::new(Workspace::open(root.path(), state.path()).unwrap());
    assert_eq!(second.search(&q("oldtag")).unwrap().hits.len(), 1);
    fs::write(root.path().join("子目录/原稿.md"), "newtag").unwrap();
    await_paths(&second, &q("newtag"), &["子目录/原稿.md"]);
    await_paths(&second, &q("oldtag"), &[]);
    fs::write(root.path().join("子目录/新稿.md"), "newtag").unwrap();
    await_paths(&second, &q("newtag"), &["子目录/原稿.md", "子目录/新稿.md"]);
    fs::rename(root.path().join("子目录"), root.path().join("新目录")).unwrap();
    await_paths(&second, &q("newtag"), &["新目录/原稿.md", "新目录/新稿.md"]);
    fs::remove_file(root.path().join("新目录/新稿.md")).unwrap();
    await_paths(&second, &q("newtag"), &["新目录/原稿.md"]);
    drop(i); // original watcher lease released, second takes over at next query
    fs::write(root.path().join("接管.md"), "takeover").unwrap();
    await_paths(&second, &q("takeover"), &["接管.md"]);
    fs::write(root.path().join("再变更.md"), "afterleader").unwrap();
    await_paths(&second, &q("afterleader"), &["再变更.md"]);
}

#[test]
fn workspace_isolation_and_no_symlink_hit() {
    let (root, state, ws, i) = fixture();
    let other = tempfile::tempdir().unwrap();
    let other_ws = Workspace::open(other.path(), state.path()).unwrap();
    other_ws.write("secret.md", None, "otherunique").unwrap();
    let j = WorkspaceIndex::new(other_ws);
    ws.write("local.md", None, "publicunique").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        other.path().join("secret.md"),
        root.path().join("escape.md"),
    )
    .unwrap();
    assert!(i.search(&q("otherunique")).unwrap().hits.is_empty());
    assert_eq!(j.search(&q("otherunique")).unwrap().hits.len(), 1);
    assert!(j.search(&q("publicunique")).unwrap().hits.is_empty());
}

#[test]
fn write_refresh_is_immediately_searchable() {
    let (_root, _state, ws, i) = fixture();
    assert!(i.search(&q("立即")).unwrap().hits.is_empty());
    ws.write("new.md", None, "立即生效").unwrap();
    i.refresh_written("new.md").unwrap();
    assert_eq!(i.search(&q("立即")).unwrap().hits.len(), 1);
}

#[test]
fn corrupted_index_rebuild_preserves_source() {
    let (root, state, ws, i) = fixture();
    ws.write("source.md", None, "# 构建\n修复索引").unwrap();
    assert_eq!(i.search(&q("索引")).unwrap().hits.len(), 1);
    let dir = fs::read_dir(state.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .find(|e| {
            e.path().is_dir()
                && e.file_name()
                    .to_string_lossy()
                    .ends_with("contextmd-search-v2")
        })
        .unwrap()
        .path();
    // Synthetic state cache only, never a real user's file.
    fs::write(dir.join("meta.json"), "{not-json").unwrap();
    assert!(i.search(&q("索引")).is_err());
    assert_eq!(i.rebuild().unwrap().indexed, 1);
    assert_eq!(i.search(&q("索引")).unwrap().hits.len(), 1);
    assert_eq!(
        fs::read_to_string(root.path().join("source.md")).unwrap(),
        "# 构建\n修复索引"
    );
}

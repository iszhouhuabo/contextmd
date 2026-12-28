use contextmd_core::{
    git::{Debounce, GitError, Mode, Revisions},
    Workspace,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use tempfile::TempDir;
struct Fixture {
    _tmp: TempDir,
    root: PathBuf,
    ws: Workspace,
    git: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("知识库");
        fs::create_dir_all(&root).unwrap();
        let ws = Workspace::open(&root, &tmp.path().join("state")).unwrap();
        let git = std::env::var_os("CONTEXTMD_TEST_GIT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/usr/local/bin/git"));
        assert!(git.is_file());
        Self {
            _tmp: tmp,
            root,
            ws,
            git,
        }
    }
    fn rev(&self, mode: Mode) -> Revisions {
        Revisions::new(self.ws.clone(), mode, self.git.clone()).unwrap()
    }
    fn command(&self, a: &[&str]) -> String {
        run(&self.git, &self.root, a)
    }
    fn put(&self, p: &str, c: &str) {
        fs::write(self.root.join(p), c).unwrap();
    }
}
fn run(git: &Path, root: &Path, a: &[&str]) -> String {
    let out = Command::new(git)
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(a)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{a:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
#[test]
fn real_git_create_history_diff_restore_delete() {
    let f = Fixture::new();
    let r = f.rev(Mode::Auto);
    r.initialize().unwrap();
    f.put("需求.md", "旧内容\n");
    f.put("secrets.md", "private");
    f.put(".gitignore", "ignored.md\n");
    f.put("ignored.md", "private");
    f.put("config.json", "private");
    f.put("debug.log", "private");
    let a = r.snapshot().unwrap().unwrap();
    assert_eq!(f.command(&["ls-files", "-z"]), "需求.md\0");
    assert_eq!(
        f.command(&["status", "--porcelain", "--untracked-files=no"]),
        ""
    );
    assert!(r.snapshot().unwrap().is_none());
    f.put("需求.md", "新内容\n");
    let b = r.snapshot().unwrap().unwrap();
    assert_eq!(r.historical(&a, "需求.md").unwrap(), "旧内容\n");
    assert!(r.diff(&a, &b, "需求.md").unwrap().contains("+新内容"));
    let rev = f.ws.read("需求.md", 100).unwrap().revision;
    f.put("需求.md", "未归档的当前内容\n");
    assert!(r.restore(&a, "需求.md", Some(&rev)).is_err());
    let rev = f.ws.read("需求.md", 100).unwrap().revision;
    let c = r.restore(&a, "需求.md", Some(&rev)).unwrap().unwrap();
    assert_ne!(c, a);
    assert_eq!(
        fs::read_to_string(f.root.join("需求.md")).unwrap(),
        "旧内容\n"
    );
    let history = r.history(Some("需求.md"), 10).unwrap();
    assert_eq!(history.lines().count(), 4);
    assert!(history.contains(&a));
    assert!(history.contains(&b));
    let subjects = f.command(&["log", "--format=%s"]);
    assert_eq!(
        subjects.lines().collect::<Vec<_>>(),
        vec![
            "ContextMD: restore version",
            "ContextMD: archive before restore",
            "ContextMD: manual snapshot",
            "ContextMD: manual snapshot",
        ]
    );
    fs::remove_file(f.root.join("需求.md")).unwrap();
    let deletion = r.snapshot().unwrap().unwrap();
    assert!(f.command(&["ls-files", "-z"]).is_empty());
    assert!(r
        .diff(&c, &deletion, "需求.md")
        .unwrap()
        .contains("-旧内容"));
    assert!(r.restore(&a, "需求.md", None).unwrap().is_some());
    assert_eq!(
        fs::read_to_string(f.root.join("需求.md")).unwrap(),
        "旧内容\n"
    );
}
#[test]
fn staged_user_changes_are_untouched_and_unstaged_non_docs_never_committed() {
    let f = Fixture::new();
    let r = f.rev(Mode::Auto);
    r.initialize().unwrap();
    f.put("a.md", "a");
    r.snapshot().unwrap();
    f.put("other.txt", "user");
    f.command(&["add", "other.txt"]);
    f.put("a.md", "new");
    let index = fs::read(f.root.join(".git/index")).unwrap();
    let h = f.command(&["rev-parse", "HEAD"]);
    assert!(matches!(r.snapshot(), Err(GitError::Staged)));
    assert_eq!(fs::read(f.root.join(".git/index")).unwrap(), index);
    assert_eq!(f.command(&["rev-parse", "HEAD"]), h);
    f.command(&["restore", "--staged", "other.txt"]);
    f.put("other.txt", "unsaved");
    r.snapshot().unwrap();
    assert_eq!(f.command(&["ls-files", "-z"]), "a.md\0");
    assert_eq!(
        fs::read_to_string(f.root.join("other.txt")).unwrap(),
        "unsaved"
    );
}
#[test]
fn unmanaged_parent_nested_and_modes() {
    let f = Fixture::new();
    assert!(matches!(
        f.rev(Mode::Disabled).initialize(),
        Err(GitError::Disabled)
    ));
    f.command(&["init", "--initial-branch=main"]);
    assert!(matches!(
        f.rev(Mode::Auto).initialize(),
        Err(GitError::Unmanaged)
    ));
    assert!(matches!(
        f.rev(Mode::Auto).snapshot(),
        Err(GitError::Unmanaged)
    ));
    assert_eq!(f.rev(Mode::Manual).history(None, 10).unwrap(), "");
    let sub = f.root.join("sub");
    fs::create_dir(&sub).unwrap();
    let ws = Workspace::open(&sub, &f._tmp.path().join("substate")).unwrap();
    let r = Revisions::new(ws, Mode::Auto, f.git.clone()).unwrap();
    assert!(matches!(r.initialize(), Err(GitError::UnsafeRepository)));
    let f = Fixture::new();
    let r = f.rev(Mode::Auto);
    r.initialize().unwrap();
    fs::create_dir(f.root.join("sub")).unwrap();
    run(&f.git, &f.root.join("sub"), &["init"]);
    assert!(matches!(r.snapshot(), Err(GitError::UnsafeRepository)));
}
#[test]
fn merge_detached_and_lock_pause() {
    let f = Fixture::new();
    let r = f.rev(Mode::Auto);
    r.initialize().unwrap();
    f.put("a.md", "a");
    let h = r.snapshot().unwrap().unwrap();
    f.put(".git/MERGE_HEAD", &h);
    assert!(matches!(r.snapshot(), Err(GitError::Busy)));
    fs::remove_file(f.root.join(".git/MERGE_HEAD")).unwrap();
    f.put(".git/index.lock", "other");
    assert!(matches!(r.snapshot(), Err(GitError::Busy)));
    assert_eq!(
        fs::read_to_string(f.root.join(".git/index.lock")).unwrap(),
        "other"
    );
    fs::remove_file(f.root.join(".git/index.lock")).unwrap();
    f.command(&["checkout", "--detach", &h]);
    assert!(r.snapshot().is_err());
    assert!(r.historical(&h, "../a.md").is_err());
}
#[test]
fn debounce_bounds() {
    let mut d = Debounce::new(Duration::from_secs(30), Duration::from_secs(120));
    let t = Instant::now();
    d.change(t);
    assert!(!d.due(t + Duration::from_secs(29)));
    assert!(d.due(t + Duration::from_secs(30)));
    for n in [20, 40, 60, 80, 100, 119] {
        d.change(t + Duration::from_secs(n));
    }
    assert!(d.due(t + Duration::from_secs(120)));
    d.clear();
    assert!(!d.due(t + Duration::from_secs(200)));
}
#[test]
fn actual_external_watcher_auto_snapshots() {
    let f = Fixture::new();
    let r = f.rev(Mode::Auto);
    r.initialize().unwrap();
    let _worker = r
        .start_auto(Duration::from_millis(150), Duration::from_millis(400))
        .unwrap();
    f.put("外部.md", "first");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if r.history(Some("外部.md"), 10).unwrap().lines().count() == 1 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "watcher failed: {}",
            _worker.status()
        );
        std::thread::sleep(Duration::from_millis(80));
    }
    f.put("外部.md", "second");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if r.history(Some("外部.md"), 10).unwrap().lines().count() == 2 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "watcher failed: {}",
            _worker.status()
        );
        std::thread::sleep(Duration::from_millis(80));
    }
    assert_eq!(
        f.command(&["status", "--porcelain", "--untracked-files=no"]),
        ""
    );
}
#[test]
fn config_change_and_nonstandard_index_flags_block_without_modification() {
    let f = Fixture::new();
    let r = f.rev(Mode::Auto);
    r.initialize().unwrap();
    f.put("a.md", "a");
    r.snapshot().unwrap();
    f.command(&["update-index", "--assume-unchanged", "a.md"]);
    f.put("a.md", "changed");
    let index = fs::read(f.root.join(".git/index")).unwrap();
    assert!(matches!(r.snapshot(), Err(GitError::Staged)));
    assert_eq!(index, fs::read(f.root.join(".git/index")).unwrap());
    f.command(&["update-index", "--no-assume-unchanged", "a.md"]);
    f.put("intent.md", "not staged yet");
    f.command(&["add", "-N", "intent.md"]);
    let index = fs::read(f.root.join(".git/index")).unwrap();
    assert!(matches!(r.snapshot(), Err(GitError::Staged)));
    assert_eq!(index, fs::read(f.root.join(".git/index")).unwrap());
    f.command(&["reset", "--", "intent.md"]);
    f.command(&["remote", "add", "origin", "https://example.invalid/repo"]);
    let cfg = fs::read(f.root.join(".git/config")).unwrap();
    assert!(matches!(r.snapshot(), Err(GitError::Unmanaged)));
    assert_eq!(cfg, fs::read(f.root.join(".git/config")).unwrap());
    assert!(r.history(None, 10).is_ok());
}

#[test]
fn batch_blob_archive_preserves_exact_bytes_and_never_interprets_document_commands() {
    let f = Fixture::new();
    let r = f.rev(Mode::Auto);
    r.initialize().unwrap();
    let literal = "blob\nmark :1\ncommit refs/heads/other\ndata 2\nxx\ndone\n中文\r\n\0end";
    for n in 0..520 {
        f.put(&format!("doc-{n}.md"), &format!("{n} {literal}"));
    }
    let first = r.snapshot().unwrap().unwrap();
    assert_eq!(
        f.command(&["ls-files", "-z"])
            .split_terminator('\0')
            .count(),
        520
    );
    assert_eq!(
        r.historical(&first, "doc-519.md").unwrap(),
        format!("519 {literal}")
    );
    assert_eq!(f.command(&["branch", "--list"]).trim(), "* main");
    assert!(r.snapshot().unwrap().is_none());
    f.put("doc-276.md", "changed");
    fs::remove_file(f.root.join("doc-517.md")).unwrap();
    f.put("新.md", "new");
    let second = r.snapshot().unwrap().unwrap();
    assert_eq!(r.historical(&second, "doc-276.md").unwrap(), "changed");
    assert!(r.historical(&second, "doc-517.md").is_err());
    assert_eq!(r.historical(&second, "新.md").unwrap(), "new");
    assert_eq!(
        r.historical(&second, "doc-519.md").unwrap(),
        format!("519 {literal}")
    );
    assert!(r.snapshot().unwrap().is_none());
    assert_eq!(
        f.command(&["status", "--porcelain", "--untracked-files=no"]),
        ""
    );
    f.command(&["fsck", "--no-dangling"]);
}

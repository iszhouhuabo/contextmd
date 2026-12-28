use contextmd_core::{Error, Workspace};
use std::{
    fs,
    sync::{Arc, Barrier},
    thread,
};
use tempfile::TempDir;

fn fixture() -> (TempDir, TempDir, Workspace) {
    let root = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let ws = Workspace::open(root.path(), state.path()).unwrap();
    (root, state, ws)
}

#[test]
fn chinese_path_read_create_only_and_revision_checked_write() {
    let (root, _state, ws) = fixture();
    fs::create_dir(root.path().join("项目")).unwrap();
    let p = "项目/技术决策.md";
    let a = ws.write(p, None, "# 技术决策\n保留配置").unwrap();
    let r = ws.read(p, 4).unwrap();
    assert!(r.truncated);
    assert_eq!(r.content, "# 技术");
    assert_eq!(r.revision, a.revision);
    assert!(matches!(
        ws.write(p, None, "overwrite"),
        Err(Error::Conflict)
    ));
    let b = ws
        .patch(p, &a.revision, "保留配置", "保留 JSON 配置")
        .unwrap();
    assert!(matches!(
        ws.append(p, &a.revision, " stale"),
        Err(Error::Conflict)
    ));
    ws.append(p, &b.revision, "\n确认完成").unwrap();
    assert_eq!(
        ws.read(p, 100).unwrap().content,
        "# 技术决策\n保留 JSON 配置\n确认完成"
    );
}

#[test]
fn direct_external_edit_invalidates_version() {
    let (root, _state, ws) = fixture();
    let a = ws.write("note.md", None, "before").unwrap();
    fs::write(root.path().join("note.md"), "external").unwrap();
    assert!(matches!(
        ws.write("note.md", Some(&a.revision), "stale"),
        Err(Error::Conflict)
    ));
    assert_eq!(
        fs::read_to_string(root.path().join("note.md")).unwrap(),
        "external"
    );
}

#[test]
fn overlapping_or_repeated_patch_never_writes() {
    let (_root, _state, ws) = fixture();
    let a = ws.write("note.md", None, "aaa").unwrap();
    assert!(matches!(
        ws.patch("note.md", &a.revision, "aa", "B"),
        Err(Error::AmbiguousPatch)
    ));
    assert_eq!(ws.read("note.md", 100).unwrap().content, "aaa");
}

#[test]
fn traversal_and_windows_aliases_rejected() {
    let (_root, _state, ws) = fixture();
    for path in [
        "../outside.md",
        "/absolute.md",
        "C:note.md",
        "C:/note.md",
        "a\\..\\x.md",
        ".git/config.md",
        "dir//a.md",
        "a.md:secret",
        "NUL.md",
        "COM¹.md",
        "a. /note.md",
        "a.txt",
        "dir/../note.md",
    ] {
        assert!(ws.write(path, None, "data").is_err(), "{path}");
    }
}

#[cfg(unix)]
#[test]
fn symlinks_and_hardlinks_denied() {
    use std::os::unix::fs::symlink;
    let (root, _state, ws) = fixture();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("private.md"), "outside").unwrap();
    symlink(outside.path(), root.path().join("escape")).unwrap();
    symlink(
        outside.path().join("private.md"),
        root.path().join("link.md"),
    )
    .unwrap();
    fs::hard_link(
        outside.path().join("private.md"),
        root.path().join("hard.md"),
    )
    .unwrap();
    assert!(ws.read("escape/private.md", 10).is_err());
    assert!(ws.read("link.md", 10).is_err());
    assert!(ws.read("hard.md", 10).is_err());
    assert!(ws.list(10).unwrap().0.is_empty());
    assert!(ws.write("link.md", None, "changed").is_err());
    assert_eq!(
        fs::read_to_string(outside.path().join("private.md")).unwrap(),
        "outside"
    );
}

#[test]
fn list_is_relative_bounded_and_reflects_delete() {
    let (root, _state, ws) = fixture();
    for path in ["b.md", "a.md"] {
        ws.write(path, None, path).unwrap();
    }
    fs::create_dir(root.path().join(".git")).unwrap();
    fs::write(root.path().join(".git/hidden.md"), "hidden").unwrap();
    fs::write(root.path().join("file.txt"), "not markdown").unwrap();
    assert_eq!(ws.list(1).unwrap(), (vec!["a.md".into()], true));
    fs::remove_file(root.path().join("a.md")).unwrap();
    assert_eq!(ws.list(10).unwrap(), (vec!["b.md".into()], false));
}

#[test]
fn independent_handles_compete_for_same_expected_version() {
    let (root, state, ws) = fixture();
    let a = ws.write("doc.md", None, "original").unwrap();
    let barrier = Arc::new(Barrier::new(2));
    let handles = (0..2)
        .map(|i| {
            let ws = Workspace::open(root.path(), state.path()).unwrap();
            let b = barrier.clone();
            let hash = a.revision.clone();
            thread::spawn(move || {
                b.wait();
                ws.write("doc.md", Some(&hash), &format!("writer {i}"))
            })
        })
        .collect::<Vec<_>>();
    let results = handles
        .into_iter()
        .map(|h| h.join().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, Err(Error::Conflict)))
            .count(),
        1
    );
}

#[test]
fn exact_section_read_and_patch_ignore_fenced_heading_and_reject_ambiguous() {
    let (_root, _state, ws) = fixture();
    let doc = "---\ntags: [x]\n---\n# A\nold\n```md\n# Fake\nold\n```\n## Child\nchild\n# B\nold\n";
    let rev = ws.write("section.md", None, doc).unwrap();
    let a = ws.read_section("section.md", "A", 1000).unwrap();
    assert_eq!(a.start_line, Some(4));
    assert_eq!(a.revision, rev.revision);
    assert!(a.content.contains("## Child"));
    assert!(!a.content.contains("# B"));
    assert!(ws.read_section("section.md", "Fake", 100).is_err());
    let rev = ws
        .patch_section("section.md", &rev.revision, "B", "old", "new")
        .unwrap();
    assert!(ws
        .read_section("section.md", "A", 100)
        .unwrap()
        .content
        .contains("old"));
    assert_eq!(
        ws.read_section("section.md", "B", 100).unwrap().content,
        "# B\nnew\n"
    );
    ws.append("section.md", &rev.revision, "# B\nduplicate\n")
        .unwrap();
    assert!(matches!(
        ws.read_section("section.md", "B", 100),
        Err(Error::AmbiguousSection)
    ));
}

#[cfg(unix)]
#[test]
fn desktop_absolute_path_guard_does_not_fall_back_for_link_inside_space() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("root");
    fs::create_dir(&root).unwrap();
    let other = temp.path().join("outside.md");
    fs::write(&other, "private").unwrap();
    let ws = Workspace::open(&root, &temp.path().join("state")).unwrap();
    let path = root.join("link.md");
    symlink(&other, &path).unwrap();
    assert!(ws.relative_document(&path).is_err());
    assert!(ws.relative_document(&other).unwrap().is_none());
    assert_eq!(
        ws.relative_document(&root.join("new.md"))
            .unwrap()
            .as_deref(),
        Some("new.md")
    );
}

#[test]
fn overlapping_state_dir_is_rejected_before_creation() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("space");
    fs::create_dir(&root).unwrap();
    let state = root.join("cache/subdir");
    assert!(Workspace::open(&root, &state).is_err());
    assert!(!root.join("cache").exists());
}

#[test]
fn hardlinked_file_is_denied_without_reading_or_overwriting() {
    let (root, _state, ws) = fixture();
    let outside = tempfile::tempdir().unwrap();
    let private = outside.path().join("private.md");
    fs::write(&private, "do not change").unwrap();
    fs::hard_link(&private, root.path().join("hard.md")).unwrap();
    assert!(ws.read("hard.md", 100).is_err());
    assert!(ws.list(10).unwrap().0.is_empty());
    assert!(ws.write("hard.md", None, "modified").is_err());
    assert!(ws.write_confirmed("hard.md", "modified").is_err());
    assert_eq!(fs::read_to_string(private).unwrap(), "do not change");
}

#[cfg(unix)]
#[test]
fn registry_does_not_grant_a_symlink_root() {
    use contextmd_core::registry::Registry;
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let path = root.path().join("link");
    symlink(other.path(), &path).unwrap();
    let registry = Registry::new(
        config.path().join("registry.json"),
        config.path().join("state"),
    )
    .unwrap();
    assert!(registry.authorize(&path).is_err());
    assert!(registry.config().unwrap().workspaces.is_empty());
}

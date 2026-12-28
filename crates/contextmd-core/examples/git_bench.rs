//! Synthetic, local-only Git archival benchmark. No production documents.
//! SPDX-License-Identifier: GPL-3.0-only
use contextmd_core::{
    git::{Mode, Revisions},
    Workspace,
};
use std::{fs, path::PathBuf, time::Instant};
fn main() {
    let git = std::env::var_os("CONTEXTMD_TEST_GIT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/usr/local/bin/git"));
    let args: Vec<_> = std::env::args().skip(1).collect();
    let sizes: Vec<usize> = if args.is_empty() {
        vec![1000, 10000]
    } else {
        args.iter().map(|s| s.parse().unwrap()).collect()
    };
    for n in sizes {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("knowledge");
        fs::create_dir(&root).unwrap();
        let ws = Workspace::open(&root, &temp.path().join("state")).unwrap();
        let rev = Revisions::new(ws, Mode::Auto, git.clone()).unwrap();
        rev.initialize().unwrap();
        for i in 0..n {
            fs::write(
                root.join(format!("doc-{i:05}.md")),
                format!("# Synthetic {i}\n{}\n", "中文 document sample ".repeat(70)),
            )
            .unwrap();
        }
        let t = Instant::now();
        let first = rev.snapshot().unwrap().unwrap();
        let initial_ms = t.elapsed().as_secs_f64() * 1000.0;
        fs::write(root.join("doc-00000.md"), "changed document").unwrap();
        let t = Instant::now();
        let changed = rev.snapshot().unwrap().unwrap();
        let changed_ms = t.elapsed().as_secs_f64() * 1000.0;
        assert_ne!(first, changed);
        assert_eq!(
            rev.historical(&changed, "doc-00000.md").unwrap(),
            "changed document"
        );
        let t = Instant::now();
        assert!(rev.snapshot().unwrap().is_none());
        let unchanged_ms = t.elapsed().as_secs_f64() * 1000.0;
        let git_bytes: u64 = walkdir::WalkDir::new(root.join(".git"))
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .map(|e| e.metadata().unwrap().len())
            .sum();
        println!("docs={n} first_ms={initial_ms:.2} one_update_ms={changed_ms:.2} no_change_ms={unchanged_ms:.2} git_file_bytes={git_bytes}");
    }
}

//! Reproducible local synthetic benchmark. No user files or external model.
use contextmd_core::{
    search::{SearchRequest, WorkspaceIndex},
    Workspace,
};
use serde_json::json;
use std::{fs, path::Path, time::Instant};
use walkdir::WalkDir;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}
fn disk_bytes(root: &Path) -> u64 {
    WalkDir::new(root)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.metadata().map(|m| m.len()).unwrap_or(0))
        .sum()
}
// Xiangzi MD search.rs uses lowercase substring + WalkDir; reproduce the
// search shape on exactly this synthetic corpus, NOT its complete Tauri path.
fn scan(root: &Path, query: &str, cap: usize) -> (usize, usize) {
    let mut hits = 0;
    let mut seen = 0;
    let q = query.to_lowercase();
    for e in WalkDir::new(root)
        .sort_by_file_name()
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
    {
        if seen >= cap {
            break;
        }
        seen += 1;
        if fs::read_to_string(e.path())
            .unwrap()
            .to_lowercase()
            .contains(&q)
        {
            hits += 1;
        }
    }
    (hits, seen)
}
fn summary(mut v: Vec<f64>) -> (f64, f64) {
    v.sort_by(f64::total_cmp);
    let p50 = v[v.len() / 2];
    let p95 = v[((v.len() * 95).div_ceil(100)).saturating_sub(1)];
    (p50, p95)
}
fn mem_kib(key: &str) -> Option<u64> {
    fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find(|s| s.starts_with(key))?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}
fn main() {
    for n in [1000, 10000] {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        for x in 0..n {
            let dir = root.path().join(format!("项目-{:03}", x / 100));
            if x % 100 == 0 {
                fs::create_dir(&dir).unwrap();
            }
            let content = if x % 1000 == 0 {
                "API 保留配置，确保 JSON 状态保持。"
            } else {
                "常规需求记录：服务接口、测试结果、版本信息。"
            };
            let text=format!("---\ntags: [test, api]\n---\n# 项目变更 {x}\n{content}\n## 示例\n代码版本 API service {x}\n记录测试结果及历史决策。\n");
            fs::write(dir.join(format!("文档-{x:05}.md")), text).unwrap();
        }
        let ws = Workspace::open(root.path(), state.path()).unwrap();
        let index = WorkspaceIndex::new(ws);
        let before = mem_kib("VmRSS:");
        let start = Instant::now();
        let initial = index.reconcile().unwrap();
        let initial_ms = ms(start);
        assert_eq!(initial.indexed, n);
        let target = "项目-000/文档-00001.md";
        fs::write(
            root.path().join(target),
            "# 独立增量\n关键字 incremental_unique\n",
        )
        .unwrap();
        let start = Instant::now();
        let incremental = index.refresh_path(target).unwrap();
        let incremental_ms = ms(start);
        assert_eq!(incremental.indexed, 1);
        assert_eq!(incremental.examined, 1);
        let query = SearchRequest {
            query: "API 保留配置".into(),
            phrase: true,
            directory: None,
            tag: None,
            limit: 50,
        };
        let start = Instant::now();
        let first = index.search(&query).unwrap();
        let cold_ms = ms(start);
        assert_eq!(first.hits.len(), n / 1000);
        assert_eq!(first.indexed_documents, n as u64);
        let mut warm = Vec::new();
        let mut scans = Vec::new();
        for _ in 0..20 {
            let start = Instant::now();
            let r = index.search(&query).unwrap();
            warm.push(ms(start));
            assert_eq!(r.hits.len(), n / 1000);
            let start = Instant::now();
            let (actual, seen) = scan(root.path(), &query.query, usize::MAX);
            scans.push(ms(start));
            assert_eq!((actual, seen), (n / 1000, n));
        }
        let (p50, p95) = summary(warm);
        let (scan50, scan95) = summary(scans);
        let start = Instant::now();
        let (capped, seen) = scan(root.path(), &query.query, 3000);
        let capped_ms = ms(start);
        println!(
            "{}",
            json!({"documents":n,"profile":if cfg!(debug_assertions){"debug"}else{"release"},
            "initial_index_ms":initial_ms,"incremental_one_file_ms":incremental_ms,"incremental_examined":incremental.examined,
            "cold_query_with_watcher_reconcile_ms":cold_ms,"warm_query_p50_ms":p50,"warm_query_p95_ms":p95,
            "scan_same_scope_p50_ms":scan50,"scan_same_scope_p95_ms":scan95,"scan_3000_cap_ms":capped_ms,
            "scan_3000_examined":seen,"scan_3000_hits":capped,"expected_hits":n/1000,"indexed_hits":first.hits.len(),
            "index_disk_bytes":disk_bytes(state.path()),"process_rss_before_kib":before,"process_rss_after_kib":mem_kib("VmRSS:"),"process_peak_rss_kib":mem_kib("VmHWM:")})
        );
    }
}

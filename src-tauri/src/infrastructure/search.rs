use crate::{
    domain::{
        error::{AppError, AppResult},
        models::{SearchMatch, SearchResponse, SearchResult},
    },
    infrastructure::{file_capabilities::is_known_text, workspace::ensure_allowed},
};
use std::{
    fs,
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};
use tauri::AppHandle;
use walkdir::WalkDir;

const MAX_FILES: usize = 20_000;
const MAX_SCAN_BYTES: u64 = 256 * 1024 * 1024;
const MAX_RESULTS: usize = 400;
const MAX_MATCHES_PER_FILE: usize = 20;
const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;
const IGNORED_DIRECTORIES: &[&str] = &[".git", "node_modules", ".obsidian", ".vscode"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum SearchMode {
    All,
    Content,
    Filename,
}

impl SearchMode {
    fn parse(value: &str) -> Self {
        match value {
            "content" => Self::Content,
            "filename" => Self::Filename,
            _ => Self::All,
        }
    }

    fn includes_content(self) -> bool {
        matches!(self, Self::All | Self::Content)
    }

    fn includes_filename(self) -> bool {
        matches!(self, Self::All | Self::Filename)
    }
}

#[derive(Clone, Default)]
pub struct SearchCancellation {
    generation: Arc<AtomicU64>,
}

pub struct SearchToken {
    generation: u64,
    current: Arc<AtomicU64>,
}

impl SearchCancellation {
    pub fn begin(&self) -> SearchToken {
        let generation = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        SearchToken {
            generation,
            current: Arc::clone(&self.generation),
        }
    }

    pub fn cancel(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
    }
}

impl SearchToken {
    fn is_cancelled(&self) -> bool {
        self.current.load(Ordering::Acquire) != self.generation
    }
}

pub fn search_in_folder(
    app: &AppHandle,
    root: &Path,
    query: &str,
    mode: &str,
    directory: Option<&str>,
    cancellation: &SearchToken,
) -> AppResult<SearchResponse> {
    ensure_allowed(app, root)?;
    let scoped = scoped_search_root(root, directory)?;
    ensure_allowed(app, &scoped)?;
    search_folder(&scoped, query, mode, cancellation)
}

fn scoped_search_root(root: &Path, directory: Option<&str>) -> AppResult<std::path::PathBuf> {
    let Some(directory) = directory.filter(|d| !d.is_empty()) else {
        return Ok(root.to_path_buf());
    };
    let mut candidate = root.to_path_buf();
    for part in directory.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains(['\\', ':']) {
            return Err(AppError::forbidden(root));
        }
        candidate.push(part);
        let metadata =
            fs::symlink_metadata(&candidate).map_err(|e| AppError::io("搜索目录无法读取", e))?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(AppError::forbidden(&candidate));
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return Err(AppError::forbidden(&candidate));
            }
        }
    }
    let actual = candidate
        .canonicalize()
        .map_err(|e| AppError::io("搜索目录无法解析", e))?;
    let base = root
        .canonicalize()
        .map_err(|e| AppError::io("工作区无法解析", e))?;
    if !actual.starts_with(base) {
        return Err(AppError::forbidden(&candidate));
    }
    Ok(candidate)
}

fn search_folder(
    root: &Path,
    query: &str,
    mode: &str,
    cancellation: &SearchToken,
) -> AppResult<SearchResponse> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(SearchResponse {
            items: Vec::new(),
            scanned_files: 0,
            total_matches: 0,
            truncated: false,
            reason: None,
            cancelled: false,
        });
    }
    let needle = trimmed.to_lowercase();
    let mode = SearchMode::parse(mode);
    let mut results = Vec::new();
    let mut file_count = 0usize;
    let mut bytes_scanned = 0u64;
    let mut match_count = 0usize;
    let mut truncated = false;
    let mut reason = None;

    for entry in WalkDir::new(root)
        .follow_links(false)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|entry| {
            entry
                .file_name()
                .to_str()
                .is_none_or(|name| !IGNORED_DIRECTORIES.contains(&name))
        })
        .filter_map(Result::ok)
    {
        if cancellation.is_cancelled() {
            return Ok(SearchResponse {
                items: Vec::new(),
                scanned_files: file_count,
                total_matches: match_count,
                truncated: false,
                reason: None,
                cancelled: true,
            });
        }
        if match_count >= MAX_RESULTS {
            truncated = true;
            reason = Some("match_limit".to_owned());
            break;
        }
        if !entry.file_type().is_file() || !is_known_text(entry.path()) {
            continue;
        }
        if file_count >= MAX_FILES {
            truncated = true;
            reason = Some("file_limit".to_owned());
            break;
        }
        file_count += 1;
        let name = entry.file_name().to_string_lossy().into_owned();
        let name_matches = if mode.includes_filename() {
            name.to_lowercase().match_indices(&needle).count()
        } else {
            0
        };

        if !mode.includes_content() {
            if name_matches == 0 {
                continue;
            }
            match_count += name_matches;
            results.push(SearchResult {
                path: entry.path().to_string_lossy().into_owned(),
                name,
                name_matches,
                matches: Vec::new(),
            });
            continue;
        }

        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.len() > MAX_FILE_BYTES {
            truncated = true;
            reason.get_or_insert_with(|| "oversized_file".to_owned());
            continue;
        }
        if bytes_scanned.saturating_add(meta.len()) > MAX_SCAN_BYTES {
            truncated = true;
            reason = Some("byte_limit".to_owned());
            break;
        }
        // Bound actual bytes if an external editor grows the file mid-read.
        use std::io::Read;
        let Ok(file) = fs::File::open(entry.path()) else {
            continue;
        };
        let mut content = String::new();
        if file
            .take(MAX_FILE_BYTES + 1)
            .read_to_string(&mut content)
            .is_err()
        {
            continue;
        }
        bytes_scanned = bytes_scanned.saturating_add(content.len() as u64);
        if content.len() as u64 > MAX_FILE_BYTES {
            truncated = true;
            reason.get_or_insert_with(|| "oversized_file".to_owned());
            continue;
        }
        if bytes_scanned > MAX_SCAN_BYTES {
            truncated = true;
            reason = Some("byte_limit".to_owned());
            break;
        }
        // Single allocation: lowercase the whole file once, then zip with original lines.
        let content_lower = content.to_lowercase();
        if name_matches == 0 && !content_lower.contains(&needle) {
            continue;
        }

        let mut matches = Vec::new();
        let mut occurrence_index = 0usize;
        match_count += name_matches;
        for (index, (line, lower_line)) in content.lines().zip(content_lower.lines()).enumerate() {
            if cancellation.is_cancelled() {
                return Ok(SearchResponse {
                    items: Vec::new(),
                    scanned_files: file_count,
                    total_matches: match_count,
                    truncated: false,
                    reason: None,
                    cancelled: true,
                });
            }
            let line_occurrences = lower_line.match_indices(&needle).count();
            if line_occurrences > 0 {
                matches.push(SearchMatch {
                    line_number: index + 1,
                    match_index: occurrence_index,
                    text: line.trim().chars().take(200).collect(),
                });
                match_count += 1;
                if matches.len() >= MAX_MATCHES_PER_FILE || match_count >= MAX_RESULTS {
                    if matches.len() >= MAX_MATCHES_PER_FILE {
                        truncated = true;
                        reason.get_or_insert_with(|| "per_file_limit".to_owned());
                    }
                    break;
                }
            }
            occurrence_index += line_occurrences;
        }
        if name_matches > 0 || !matches.is_empty() {
            results.push(SearchResult {
                path: entry.path().to_string_lossy().into_owned(),
                name,
                name_matches,
                matches,
            });
        }
    }
    Ok(SearchResponse {
        items: results,
        scanned_files: file_count,
        total_matches: match_count,
        truncated,
        reason,
        cancelled: false,
    })
}

#[cfg(test)]
mod tests {
    use super::SearchCancellation;
    use crate::infrastructure::file_capabilities::is_known_text;
    use std::path::Path;

    #[test]
    fn search_filter_includes_every_editable_text_format() {
        assert!(is_known_text(Path::new("README.MD")));
        assert!(is_known_text(Path::new("page.markdown")));
        assert!(is_known_text(Path::new("page.html")));
        assert!(is_known_text(Path::new("app.ts")));
        assert!(!is_known_text(Path::new("photo.png")));
    }

    #[test]
    fn scans_past_previous_3000_file_limit_with_stable_results() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..10_000 {
            let body = if i == 9999 || i == 0 {
                "中文订单 EnglishTarget"
            } else {
                "fixture"
            };
            std::fs::write(dir.path().join(format!("{i:05}.md")), body).unwrap();
        }
        for query in ["中文订单", "englishtarget"] {
            let token = SearchCancellation::default().begin();
            let result = super::search_folder(dir.path(), query, "all", &token).unwrap();
            assert_eq!(result.scanned_files, 10_000);
            assert_eq!(result.items.len(), 2);
            assert!(!result.truncated);
            assert_eq!(result.items[0].name, "00000.md");
            assert_eq!(result.items[1].name, "09999.md");
        }
    }

    #[test]
    fn scoped_search_is_applied_before_match_limit_and_rejects_path_escape() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("nested");
        std::fs::create_dir(&sub).unwrap();
        std::fs::write(sub.join("target.md"), "keyword").unwrap();
        for i in 0..450 {
            std::fs::write(dir.path().join(format!("a{i:03}.md")), "keyword").unwrap();
        }
        let scoped = super::scoped_search_root(dir.path(), Some("nested")).unwrap();
        let r = super::search_folder(
            &scoped,
            "keyword",
            "all",
            &SearchCancellation::default().begin(),
        )
        .unwrap();
        assert_eq!(r.items.len(), 1);
        assert_eq!(r.items[0].name, "target.md");
        assert!(super::scoped_search_root(dir.path(), Some("../outside")).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/tmp", dir.path().join("link")).unwrap();
            assert!(super::scoped_search_root(dir.path(), Some("link")).is_err());
        }
    }

    #[test]
    fn reports_file_limit_and_allows_narrowing_scope() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..super::MAX_FILES {
            std::fs::write(dir.path().join(format!("{i:05}.md")), "fixture").unwrap();
        }
        let nested = dir.path().join("z_project");
        std::fs::create_dir(&nested).unwrap();
        // A directory after exactly the cap is not itself another eligible file.
        let search = || {
            super::search_folder(
                dir.path(),
                "needle",
                "all",
                &SearchCancellation::default().begin(),
            )
            .unwrap()
        };
        assert!(!search().truncated);
        std::fs::write(nested.join("same.md"), "needle").unwrap();
        let limited = search();
        assert_eq!(limited.scanned_files, super::MAX_FILES);
        assert!(limited.truncated);
        assert_eq!(limited.reason.as_deref(), Some("file_limit"));
        let scoped = super::scoped_search_root(dir.path(), Some("z_project")).unwrap();
        let found = super::search_folder(
            &scoped,
            "needle",
            "all",
            &SearchCancellation::default().begin(),
        )
        .unwrap();
        assert_eq!(found.items.len(), 1);
        assert!(!found.truncated);
    }

    #[test]
    fn reports_byte_limit_and_oversized_documents() {
        let dir = tempfile::tempdir().unwrap();
        let oversized = dir.path().join("large.md");
        std::fs::File::create(&oversized)
            .unwrap()
            .set_len(super::MAX_FILE_BYTES + 1)
            .unwrap();
        let search = || {
            super::search_folder(
                dir.path(),
                "needle",
                "content",
                &SearchCancellation::default().begin(),
            )
            .unwrap()
        };
        let r = search();
        assert!(r.truncated);
        assert_eq!(r.reason.as_deref(), Some("oversized_file"));
        std::fs::remove_file(oversized).unwrap();
        // Sparse ASCII-NUL files exercise real byte accounting without consuming
        // 256 MiB of disk space. Their text has no matching keyword.
        for i in 0..=(super::MAX_SCAN_BYTES / super::MAX_FILE_BYTES) {
            std::fs::File::create(dir.path().join(format!("{i:03}.md")))
                .unwrap()
                .set_len(super::MAX_FILE_BYTES)
                .unwrap();
        }
        let r = search();
        assert!(r.truncated);
        assert_eq!(r.reason.as_deref(), Some("byte_limit"));
    }

    #[test]
    fn starting_or_cancelling_a_search_invalidates_the_previous_token() {
        let cancellation = SearchCancellation::default();
        let first = cancellation.begin();
        assert!(!first.is_cancelled());

        let second = cancellation.begin();
        assert!(first.is_cancelled());
        assert!(!second.is_cancelled());

        cancellation.cancel();
        assert!(second.is_cancelled());
    }
}

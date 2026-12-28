//! Shared on-disk full-text index for a granted workspace.
//! SPDX-License-Identifier: GPL-3.0-only
use super::{
    cjk::is_cjk_letter, disallowed_link, markdown_path, valid_component, Error, Result, Workspace,
};
use notify::{Event, EventKind, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use tantivy::{
    collector::{Count, DocSetCollector, TopDocs},
    query::{AllQuery, BooleanQuery, BoostQuery, Occur, PhraseQuery, Query, TermQuery},
    schema::{
        Field, IndexRecordOption, Schema, TantivyDocument, TextFieldIndexing, TextOptions, Value,
        STORED, STRING,
    },
    tokenizer::{Token, TokenStream, Tokenizer},
    Index, IndexWriter, ReloadPolicy, Term,
};
use walkdir::WalkDir;

const SCHEMA: &str = "contextmd-search-v2";
const TOKENIZER: &str = "contextmd-cjk-v1";
const WRITER_BUDGET: usize = 32_000_000;
const MAX_QUERY_CHARS: usize = 256;
const MAX_HITS: usize = 50;
const MAX_CANDIDATES: usize = 512;
const WATCH_DEBOUNCE: Duration = Duration::from_millis(120);
const WATCH_IDLE: Duration = Duration::from_millis(100);

fn bad_index<T>(_: T) -> Error {
    Error::IndexUnavailable
}

/// Token positions are single CJK letters (so one-character queries work),
/// grouped non-CJK letter/digit runs; lowercase. No AI or locale service.
#[derive(Clone, Default)]
struct MixedTokenizer;
struct MixedStream<'a> {
    text: &'a str,
    offset: usize,
    token: Token,
}
impl Tokenizer for MixedTokenizer {
    type TokenStream<'a> = MixedStream<'a>;
    fn token_stream<'a>(&'a mut self, text: &'a str) -> Self::TokenStream<'a> {
        MixedStream {
            text,
            offset: 0,
            token: Token::default(),
        }
    }
}
impl TokenStream for MixedStream<'_> {
    fn advance(&mut self) -> bool {
        loop {
            let Some((start, ch)) = self.text[self.offset..]
                .char_indices()
                .find(|(_, c)| c.is_alphanumeric())
                .map(|(i, c)| (self.offset + i, c))
            else {
                return false;
            };
            let after = start + ch.len_utf8();
            let end = if is_cjk_letter(ch) {
                after
            } else {
                self.text[after..]
                    .char_indices()
                    .find(|(_, c)| !c.is_alphanumeric() || is_cjk_letter(*c))
                    .map_or(self.text.len(), |(i, _)| after + i)
            };
            self.offset = end;
            self.token.offset_from = start;
            self.token.offset_to = end;
            self.token.position = self.token.position.wrapping_add(1);
            self.token.position_length = 1;
            self.token.text = self.text[start..end].to_lowercase();
            // Tantivy limits term size. Split absurd inputs by omitting them,
            // but consume the position so phrases cannot bridge the omission.
            if self.token.text.len() > 512 {
                continue;
            }
            return true;
        }
    }
    fn token(&self) -> &Token {
        &self.token
    }
    fn token_mut(&mut self) -> &mut Token {
        &mut self.token
    }
}
fn tokens(text: &str) -> Vec<String> {
    let mut t = MixedTokenizer;
    let mut stream = t.token_stream(text);
    let mut result = Vec::new();
    while stream.advance() {
        result.push(stream.token().text.clone());
    }
    result
}

#[derive(Clone, Copy)]
struct Fields {
    path: Field,
    dirs: Field,
    tags: Field,
    path_text: Field,
    title: Field,
    body: Field,
    revision: Field,
}
fn schema() -> (Schema, Fields) {
    let mut b = Schema::builder();
    let text = TextOptions::default().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer(TOKENIZER)
            .set_index_option(IndexRecordOption::WithFreqsAndPositions),
    );
    let fields = Fields {
        path: b.add_text_field("path", STRING | STORED),
        dirs: b.add_text_field("directory", STRING),
        tags: b.add_text_field("tag", STRING),
        path_text: b.add_text_field("path_text", text.clone()),
        title: b.add_text_field("title", text.clone()),
        body: b.add_text_field("body", text),
        revision: b.add_text_field("revision", STORED),
    };
    (b.build(), fields)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchRequest {
    pub query: String,
    #[serde(default)]
    pub directory: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub phrase: bool,
    #[serde(default = "default_limit")]
    pub limit: usize,
}
fn default_limit() -> usize {
    10
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub path: String,
    pub revision: String,
    pub score: f32,
    pub line: Option<usize>,
    pub section: Option<String>,
    pub snippet: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResponse {
    pub hits: Vec<SearchHit>,
    /// Candidate count before exact-phrase/live-revision verification.
    pub candidates: usize,
    pub truncated: bool,
    pub stale_skipped: usize,
    pub indexed_documents: u64,
    /// External file events are eventually consistent; confirmed stale hits
    /// are never returned. A completed search is not an atomic filesystem view.
    pub freshness: String,
}
#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RefreshStats {
    pub examined: usize,
    pub indexed: usize,
    pub deleted: usize,
    pub unchanged: usize,
}

struct CachedSearcher {
    generation: String,
    searcher: tantivy::Searcher,
    fields: Fields,
}
#[derive(Clone)]
struct Store {
    workspace: Workspace,
    directory: PathBuf,
    dirty: PathBuf,
    ready: PathBuf,
}
impl Store {
    fn new(workspace: Workspace) -> Self {
        let directory = workspace.lock.with_extension(SCHEMA);
        let dirty = workspace.lock.with_extension("search-dirty");
        let ready = workspace.lock.with_extension("search-ready-v2");
        Self {
            workspace,
            directory,
            dirty,
            ready,
        }
    }
    fn index(&self) -> Result<(Index, Fields)> {
        let (schema, f) = schema();
        match fs::symlink_metadata(&self.directory) {
            Ok(m) if !m.is_dir() || disallowed_link(&m) => return Err(Error::Unauthorized),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                #[cfg(unix)]
                let mut builder = fs::DirBuilder::new();
                #[cfg(not(unix))]
                let builder = fs::DirBuilder::new();
                #[cfg(unix)]
                {
                    use std::os::unix::fs::DirBuilderExt;
                    builder.mode(0o700);
                }
                builder.create(&self.directory)?;
            }
            Err(e) => return Err(e.into()),
        }
        let index = if self.directory.join("meta.json").is_file() {
            Index::open_in_dir(&self.directory).map_err(bad_index)?
        } else {
            if fs::read_dir(&self.directory)?.next().is_some() {
                return Err(Error::IndexUnavailable);
            }
            Index::create_in_dir(&self.directory, schema.clone()).map_err(bad_index)?
        };
        if index.schema() != schema {
            return Err(Error::IndexUnavailable);
        }
        index.tokenizers().register(TOKENIZER, MixedTokenizer);
        Ok((index, f))
    }
    fn mark_dirty(&self) -> Result<()> {
        // This is a marker in an app-owned state directory, never the workspace.
        let _ = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&self.dirty)?;
        Ok(())
    }
    fn clear_dirty(&self) -> Result<()> {
        match fs::remove_file(&self.dirty) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
    fn reader(index: &Index) -> Result<tantivy::Searcher> {
        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()
            .map_err(bad_index)?;
        let reader: tantivy::IndexReader = reader;
        Ok(reader.searcher())
    }
    fn select_existing(
        searcher: &tantivy::Searcher,
        fields: Fields,
        scope: &str,
    ) -> Result<BTreeMap<String, String>> {
        let query: Box<dyn Query> = if scope.is_empty() {
            Box::new(AllQuery)
        } else {
            Box::new(BooleanQuery::new(vec![
                (
                    Occur::Should,
                    Box::new(TermQuery::new(
                        Term::from_field_text(fields.path, scope),
                        IndexRecordOption::Basic,
                    )),
                ),
                (
                    Occur::Should,
                    Box::new(TermQuery::new(
                        Term::from_field_text(fields.dirs, scope),
                        IndexRecordOption::Basic,
                    )),
                ),
            ]))
        };
        let addresses = searcher
            .search(&query, &DocSetCollector)
            .map_err(bad_index)?;
        let mut out = BTreeMap::new();
        for address in addresses {
            let d: TantivyDocument = searcher.doc(address).map_err(bad_index)?;
            let p = d
                .get_first(fields.path)
                .and_then(|v| v.as_str())
                .ok_or(Error::IndexUnavailable)?;
            let r = d
                .get_first(fields.revision)
                .and_then(|v| v.as_str())
                .ok_or(Error::IndexUnavailable)?;
            out.insert(p.to_owned(), r.to_owned());
        }
        Ok(out)
    }
    fn relative(&self, path: &Path) -> Option<String> {
        let rel = path.strip_prefix(&self.workspace.root).ok()?;
        let parts = rel
            .components()
            .map(|c| c.as_os_str().to_str())
            .collect::<Option<Vec<_>>>()?;
        if parts.iter().all(|p| valid_component(p)) {
            Some(parts.join("/"))
        } else {
            None
        }
    }
    fn files_under(&self, scope: &str) -> Result<BTreeSet<String>> {
        let base = if scope.is_empty() {
            self.workspace.root.clone()
        } else {
            self.workspace.root.join(scope)
        };
        let mut result = BTreeSet::new();
        let meta = match fs::symlink_metadata(&base) {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(result),
            Err(e) => return Err(e.into()),
        };
        if disallowed_link(&meta) {
            return Ok(result);
        }
        // Check every ancestor; an event can reference a child of a directory
        // that was replaced by a symlink while the watcher was active.
        let canonical = base.canonicalize()?;
        if !canonical.starts_with(&self.workspace.root) {
            return Ok(result);
        }
        if meta.is_file() {
            if markdown_path(&base) && self.workspace.resolve(scope).is_ok() {
                result.insert(scope.into());
            }
        } else if meta.is_dir() {
            for entry in WalkDir::new(&base)
                .follow_links(false)
                .into_iter()
                .filter_entry(|entry| {
                    entry.depth() == 0
                        || (entry.file_name().to_str().is_some_and(valid_component)
                            && fs::symlink_metadata(entry.path())
                                .is_ok_and(|m| !disallowed_link(&m)))
                })
            {
                let entry = entry.map_err(|e| Error::Io(io::Error::other(e)))?;
                if entry.file_type().is_file() && markdown_path(entry.path()) {
                    if let Some(p) = self.relative(entry.path()) {
                        if self.workspace.resolve(&p).is_ok() {
                            result.insert(p);
                        }
                    }
                }
            }
        }
        Ok(result)
    }
    /// Serialize every commit with the same cross-process workspace lock as
    /// file writes. Scope is either a specific changed path/subtree or empty
    /// for startup, explicit rebuild or overflow recovery only.
    fn refresh(&self, scopes: &[String], full: bool) -> Result<RefreshStats> {
        let _lock = self.workspace.exclusive()?;
        // Any process crash during an index update leaves a recovery marker.
        let already_dirty = self.dirty.exists();
        let full = full || already_dirty;
        self.mark_dirty()?;
        let (index, fields) = self.index()?;
        let searcher = Self::reader(&index)?;
        let mut existing = BTreeMap::new();
        let mut current = BTreeSet::new();
        if full {
            existing = Self::select_existing(&searcher, fields, "")?;
            current = self.files_under("")?;
        } else {
            for scope in scopes {
                existing.extend(Self::select_existing(&searcher, fields, scope)?);
                current.extend(self.files_under(scope)?);
            }
        }
        drop(searcher);
        let mut writer: Option<IndexWriter> = None;
        let mut stats = RefreshStats::default();
        for path in current {
            stats.examined += 1;
            match self.workspace.load(&path) {
                Ok((_, text, rev)) => {
                    let old = existing.remove(&path);
                    if old.as_ref() == Some(&rev) {
                        stats.unchanged += 1;
                        continue;
                    }
                    if writer.is_none() {
                        writer = Some(
                            index
                                .writer_with_num_threads(1, WRITER_BUDGET)
                                .map_err(bad_index)?,
                        );
                    }
                    let w = writer.as_mut().unwrap();
                    w.delete_term(Term::from_field_text(fields.path, &path));
                    w.add_document(make_doc(fields, &path, &text, &rev))
                        .map_err(bad_index)?;
                    stats.indexed += 1;
                }
                Err(
                    Error::NotFound | Error::Unauthorized | Error::InvalidPath | Error::TooLarge,
                ) => {}
                Err(e) => return Err(e),
            }
        }
        for path in existing.keys() {
            if writer.is_none() {
                writer = Some(
                    index
                        .writer_with_num_threads(1, WRITER_BUDGET)
                        .map_err(bad_index)?,
                );
            }
            writer
                .as_mut()
                .unwrap()
                .delete_term(Term::from_field_text(fields.path, path));
            stats.deleted += 1;
        }
        if let Some(mut w) = writer {
            w.commit().map_err(bad_index)?;
            w.wait_merging_threads().map_err(bad_index)?;
        }
        if full {
            let _ = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .open(&self.ready)?;
        }
        self.clear_dirty()?;
        Ok(stats)
    }
    fn search(
        &self,
        req: &SearchRequest,
        cache: &Mutex<Option<CachedSearcher>>,
    ) -> Result<SearchResponse> {
        let _lock = self.workspace.exclusive()?;
        if self.dirty.exists() || !self.ready.exists() {
            return Err(Error::IndexBehind);
        }
        // meta.json is the atomic Tantivy commit point. Under the same
        // filesystem lock, refresh the in-process searcher only when the
        // committed generation changes, including other-process writes.
        let generation =
            super::revision(&fs::read(self.directory.join("meta.json")).map_err(bad_index)?);
        let (searcher, fields) = {
            let mut guard = cache.lock().map_err(|_| Error::IndexUnavailable)?;
            if guard.as_ref().is_none_or(|c| c.generation != generation) {
                let (index, fields) = self.index()?;
                let searcher = Self::reader(&index)?;
                *guard = Some(CachedSearcher {
                    generation,
                    searcher,
                    fields,
                });
            }
            let c = guard.as_ref().unwrap();
            (c.searcher.clone(), c.fields)
        };
        let query_tokens = validate(req)?;
        let query = make_query(fields, req, &query_tokens);
        let count = searcher.search(&query, &Count).map_err(bad_index)?;
        let n = (req.limit * 8).max(req.limit).min(MAX_CANDIDATES);
        let top = searcher
            .search(&query, &TopDocs::with_limit(n).order_by_score())
            .map_err(bad_index)?;
        let mut hits = Vec::new();
        let mut stale = 0;
        let mut visited = BTreeSet::new();
        for (score, adr) in top {
            let doc: TantivyDocument = searcher.doc(adr).map_err(bad_index)?;
            let path = doc
                .get_first(fields.path)
                .and_then(|v| v.as_str())
                .ok_or(Error::IndexUnavailable)?;
            let stored = doc
                .get_first(fields.revision)
                .and_then(|v| v.as_str())
                .ok_or(Error::IndexUnavailable)?;
            if !visited.insert(path.to_owned()) {
                continue;
            }
            let Ok((_, text, rev)) = self.workspace.load(path) else {
                stale += 1;
                continue;
            };
            if rev != stored {
                stale += 1;
                continue;
            }
            if req.phrase
                && !text
                    .to_lowercase()
                    .contains(&req.query.trim().to_lowercase())
                && !path
                    .to_lowercase()
                    .contains(&req.query.trim().to_lowercase())
            {
                continue;
            }
            let (line, section, snippet) = location(&text, path, req, &query_tokens);
            hits.push(SearchHit {
                path: path.into(),
                revision: rev,
                score,
                line,
                section,
                snippet,
            });
            if hits.len() >= req.limit {
                break;
            }
        }
        let truncated = count > n || hits.len() >= req.limit && count > hits.len();
        // If an externally changed/deleted document was seen before its OS
        // event arrived, refuse its old content and trigger one reconciliation.
        if stale > 0 {
            self.mark_dirty()?;
        }
        Ok(SearchResponse {
            hits,
            candidates: count,
            truncated,
            stale_skipped: stale,
            indexed_documents: searcher.num_docs(),
            freshness: if stale > 0 {
                "behind"
            } else {
                "eventually_consistent"
            }
            .into(),
        })
    }
}

fn headings(text: &str) -> String {
    super::markdown::headings(text)
        .into_iter()
        .map(|h| h.title)
        .collect::<Vec<_>>()
        .join("\n")
}
fn clean_tag(s: &str) -> Option<String> {
    let s = s.trim().trim_matches(['\'', '"']).trim_start_matches('#');
    (!s.is_empty()
        && s.chars().count() <= 80
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/')))
    .then(|| s.to_lowercase())
}
/// Minimal YAML tags list/inline form and inline hashtag. This is not a
/// general YAML parser; malformed or nested metadata is ignored.
fn tags(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut lines = text.lines();
    if lines.next() == Some("---") {
        let mut reading = false;
        for line in lines.by_ref().take(200) {
            if line.trim() == "---" {
                break;
            }
            if let Some(value) = line.strip_prefix("tags:") {
                reading = value.trim().is_empty();
                for item in value.trim().trim_matches(['[', ']']).split(',') {
                    if let Some(t) = clean_tag(item) {
                        out.insert(t);
                    }
                }
            } else if reading {
                let s = line.trim_start();
                if let Some(value) = s.strip_prefix("- ") {
                    if let Some(t) = clean_tag(value) {
                        out.insert(t);
                    }
                } else if !s.is_empty() {
                    reading = false;
                }
            }
        }
    }
    for word in text.split_whitespace() {
        if let Some(s) = word.strip_prefix('#') {
            if let Some(t) = clean_tag(s) {
                out.insert(t);
            }
        }
    }
    out
}
fn make_doc(f: Fields, path: &str, text: &str, revision: &str) -> TantivyDocument {
    let mut d = TantivyDocument::new();
    d.add_text(f.path, path);
    d.add_text(f.path_text, path);
    d.add_text(f.revision, revision);
    d.add_text(f.title, headings(text));
    d.add_text(f.body, text);
    for (i, _) in path.match_indices('/') {
        d.add_text(f.dirs, &path[..i]);
    }
    for tag in tags(text) {
        d.add_text(f.tags, tag);
    }
    d
}
fn validate(req: &SearchRequest) -> Result<Vec<String>> {
    if req.query.trim().is_empty()
        || req.query.chars().count() > MAX_QUERY_CHARS
        || !(1..=MAX_HITS).contains(&req.limit)
    {
        return Err(Error::InvalidQuery);
    }
    if let Some(d) = &req.directory {
        if !d.is_empty() && d.split('/').any(|p| !valid_component(p)) {
            return Err(Error::InvalidPath);
        }
    }
    if req.tag.as_ref().is_some_and(|t| clean_tag(t).is_none()) {
        return Err(Error::InvalidQuery);
    }
    let t = tokens(&req.query);
    if t.is_empty() || t.len() > MAX_QUERY_CHARS {
        Err(Error::InvalidQuery)
    } else {
        Ok(t)
    }
}
fn make_query(f: Fields, req: &SearchRequest, tokens: &[String]) -> BooleanQuery {
    let fields = [(f.title, 3.0), (f.path_text, 2.0), (f.body, 1.0)];
    let mut clauses: Vec<(Occur, Box<dyn Query>)> = Vec::new();
    if req.phrase && tokens.len() > 1 {
        let alternatives = fields
            .iter()
            .map(|(field, boost)| {
                let terms = tokens
                    .iter()
                    .map(|t| Term::from_field_text(*field, t))
                    .collect();
                (
                    Occur::Should,
                    Box::new(BoostQuery::new(Box::new(PhraseQuery::new(terms)), *boost))
                        as Box<dyn Query>,
                )
            })
            .collect();
        clauses.push((Occur::Must, Box::new(BooleanQuery::new(alternatives))));
    } else {
        for t in tokens.iter().collect::<BTreeSet<_>>() {
            let alternatives = fields
                .iter()
                .map(|(field, boost)| {
                    (
                        Occur::Should,
                        Box::new(BoostQuery::new(
                            Box::new(TermQuery::new(
                                Term::from_field_text(*field, t),
                                IndexRecordOption::WithFreqsAndPositions,
                            )),
                            *boost,
                        )) as Box<dyn Query>,
                    )
                })
                .collect();
            clauses.push((Occur::Must, Box::new(BooleanQuery::new(alternatives))));
        }
    }
    if let Some(d) = req.directory.as_ref().filter(|s| !s.is_empty()) {
        clauses.push((
            Occur::Must,
            Box::new(TermQuery::new(
                Term::from_field_text(f.dirs, d),
                IndexRecordOption::Basic,
            )),
        ));
    }
    if let Some(t) = req.tag.as_ref().and_then(|s| clean_tag(s)) {
        clauses.push((
            Occur::Must,
            Box::new(TermQuery::new(
                Term::from_field_text(f.tags, &t),
                IndexRecordOption::Basic,
            )),
        ));
    }
    BooleanQuery::new(clauses)
}
fn location(
    text: &str,
    path: &str,
    req: &SearchRequest,
    query: &[String],
) -> (Option<usize>, Option<String>, String) {
    let mut section = None;
    let mut best = None;
    let mut best_score = 0;
    let q = req.query.trim().to_lowercase();
    let headings = super::markdown::headings(text);
    let mut heads = headings.iter().peekable();
    for (i, line) in text.lines().enumerate() {
        if heads.peek().is_some_and(|h| h.line == i + 1) {
            section = Some(
                heads
                    .next()
                    .unwrap()
                    .title
                    .chars()
                    .take(120)
                    .collect::<String>(),
            );
        }
        let score = if req.phrase {
            usize::from(line.to_lowercase().contains(&q))
        } else {
            let l = tokens(line);
            query.iter().filter(|t| l.contains(t)).count()
        };
        if score > best_score {
            best_score = score;
            best = Some((
                Some(i + 1),
                section.clone(),
                line.trim().chars().take(240).collect(),
            ));
        }
        if score == query.len().max(1) || req.phrase && score > 0 {
            break;
        }
    }
    best.unwrap_or_else(|| (None, None, path.chars().take(240).collect()))
}

struct WatchHandle {
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}
impl Drop for WatchHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

/// A lazily activated shared persistent index. Exactly one process holds a
/// watcher lease per workspace/state dir. Every process may refresh known
/// files through the common workspace lock; failover reconciles on takeover.
pub struct WorkspaceIndex {
    store: Store,
    watcher: Mutex<Option<WatchHandle>>,
    cache: Mutex<Option<CachedSearcher>>,
}
impl WorkspaceIndex {
    pub fn new(workspace: Workspace) -> Self {
        Self {
            store: Store::new(workspace),
            watcher: Mutex::new(None),
            cache: Mutex::new(None),
        }
    }
    fn ensure_watcher(&self) -> Result<()> {
        let mut slot = self.watcher.lock().map_err(|_| Error::IndexUnavailable)?;
        if slot
            .as_ref()
            .is_some_and(|w| w.worker.as_ref().is_some_and(|h| !h.is_finished()))
        {
            return Ok(());
        }
        *slot = None;
        let leader = self.store.workspace.lock.with_extension("index-watch");
        let lease = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(leader)?;
        match lease.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => return Ok(()),
            Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
        }
        let (tx, rx) = mpsc::sync_channel::<notify::Result<Event>>(2048);
        let overflow = Arc::new(AtomicBool::new(false));
        let over = Arc::clone(&overflow);
        let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
            // Ignore reads BEFORE bounded enqueue. Full-text queries and
            // startup reconciliations must not flood the queue with accesses
            // and trigger their own repeated full scans.
            if matches!(&event,Ok(e) if matches!(e.kind,EventKind::Access(_)) && !e.need_rescan()) {
                return;
            }
            if tx.try_send(event).is_err() {
                over.store(true, Ordering::Release);
            }
        })
        .map_err(bad_index)?;
        // Start watching before startup reconcile: changes during scan queue.
        watcher
            .watch(&self.store.workspace.root, RecursiveMode::Recursive)
            .map_err(bad_index)?;
        self.store.refresh(&[], true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let store = self.store.clone();
        let worker = thread::spawn(move || {
            let (_lease, _watcher) = (lease, watcher);
            while !stopped.load(Ordering::Acquire) {
                let first = rx.recv_timeout(WATCH_IDLE);
                if matches!(first, Err(mpsc::RecvTimeoutError::Disconnected)) {
                    break;
                }
                let mut full = overflow.swap(false, Ordering::AcqRel);
                let mut scopes = BTreeSet::new();
                if let Ok(e) = first {
                    event_scopes(&store, e, &mut full, &mut scopes);
                    let until = Instant::now() + WATCH_DEBOUNCE;
                    while Instant::now() < until {
                        match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                            Ok(e) => event_scopes(&store, e, &mut full, &mut scopes),
                            Err(_) => break,
                        }
                    }
                }
                if (full || !scopes.is_empty())
                    && store
                        .refresh(&scopes.into_iter().collect::<Vec<_>>(), full)
                        .is_err()
                {
                    // Do not spin on a failure; dirty marker causes explicit
                    // retry on the next search. Lease is released on exit.
                    let _ = store.mark_dirty();
                    break;
                }
            }
        });
        *slot = Some(WatchHandle {
            stop,
            worker: Some(worker),
        });
        Ok(())
    }
    pub fn search(&self, req: &SearchRequest) -> Result<SearchResponse> {
        validate(req)?;
        self.ensure_watcher()?;
        if self.store.dirty.exists() {
            self.store.refresh(&[], false)?;
        }
        // A non-leader arriving before the first full commit must not
        // silently receive an empty index. Wait briefly; caller may retry.
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            match self.store.search(req, &self.cache) {
                Err(Error::IndexBehind) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(50));
                }
                result => return result,
            }
        }
    }
    /// Call after a successful cooperative write. An index failure must not
    /// turn a committed file write into a failed write receipt.
    pub fn refresh_written(&self, path: &str) -> Result<RefreshStats> {
        // No need to build an index before the first search.
        if !self.store.directory.exists() {
            return Ok(RefreshStats::default());
        }
        self.store.refresh(&[path.to_owned()], false)
    }
    /// Explicit initial/repair reconciliation for a caller or test. Does not
    /// delete the index directory on corruption (rebuild method below).
    pub fn reconcile(&self) -> Result<RefreshStats> {
        self.store.refresh(&[], true)
    }
    pub fn refresh_path(&self, path: &str) -> Result<RefreshStats> {
        if path.is_empty() || path.split('/').any(|p| !valid_component(p)) {
            return Err(Error::InvalidPath);
        }
        self.store.refresh(&[path.to_owned()], false)
    }
    /// Caller must explicitly request rebuild. Move old cache directory aside
    /// under the app-owned state directory before recreating. No workspace
    /// files are removed. All cooperating operations use the same lock.
    pub fn rebuild(&self) -> Result<RefreshStats> {
        {
            let _lock = self.store.workspace.exclusive()?;
            *self.cache.lock().map_err(|_| Error::IndexUnavailable)? = None;
            if let Ok(m) = fs::symlink_metadata(&self.store.directory) {
                if !m.is_dir() || disallowed_link(&m) {
                    return Err(Error::Unauthorized);
                }
                let quarantine = tempfile::Builder::new()
                    .prefix("index-rebuild-")
                    .tempdir_in(self.store.directory.parent().ok_or(Error::InvalidPath)?)?;
                fs::rename(&self.store.directory, quarantine.path().join("old-index"))?;
                // TempDir removal touches only the old app-owned index.
            }
            self.store.mark_dirty()?;
            match fs::remove_file(&self.store.ready) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
        self.store.refresh(&[], true)
    }
}

fn event_scopes(
    store: &Store,
    event: notify::Result<Event>,
    full: &mut bool,
    scopes: &mut BTreeSet<String>,
) {
    let Ok(event) = event else {
        *full = true;
        return;
    };
    if event.need_rescan() {
        *full = true;
        return;
    }
    if matches!(event.kind, EventKind::Access(_)) {
        return;
    }
    if event.paths.is_empty() {
        *full = true;
        return;
    }
    for path in event.paths {
        if let Some(rel) = store.relative(&path) {
            if rel.is_empty() {
                *full = true;
            } else {
                scopes.insert(rel);
            }
        }
    }
}

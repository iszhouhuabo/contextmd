//! Local revision core. No remote commands; auto-mode only manages repositories
//! explicitly created by this application. SPDX-License-Identifier: GPL-3.0-only
use super::{
    disallowed_link, markdown_path, valid_component, Error, Workspace, MAX_DOCUMENT_BYTES,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Disabled,
    Manual,
    Auto,
}

#[derive(Debug)]
pub enum GitError {
    Disabled,
    Unmanaged,
    UnsafeRepository,
    Staged,
    Busy,
    InvalidRevision,
    InvalidPath,
    Command,
    Timeout,
    OutputLimit,
    Io(io::Error),
    Workspace(Error),
}
impl From<io::Error> for GitError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<Error> for GitError {
    fn from(e: Error) -> Self {
        Self::Workspace(e)
    }
}
type Result<T> = std::result::Result<T, GitError>;

#[derive(Clone)]
pub struct Revisions {
    ws: Workspace,
    mode: Mode,
    git: PathBuf,
    // Only memory-local hints; every candidate still goes through Workspace
    // byte validation. A hint is usable only when it matches the current
    // tracked blob, so changes to HEAD/index invalidate stale hints.
    blob_cache: Arc<Mutex<BTreeMap<String, (String, String)>>>,
}

fn safe_relative(path: &str) -> bool {
    markdown_path(Path::new(path))
        && path.split('/').all(|p| {
            valid_component(p)
                && !matches!(
                    p.to_ascii_lowercase().split('.').next().unwrap_or(""),
                    "config"
                        | "configs"
                        | "logs"
                        | "log"
                        | "cache"
                        | "secrets"
                        | "credentials"
                        | "node_modules"
                        | "target"
                        | "index"
                )
        })
}
fn oid(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn text(out: Output) -> Result<String> {
    if !out.status.success() {
        return Err(GitError::Command);
    }
    String::from_utf8(out.stdout).map_err(|_| GitError::Command)
}
fn tree_oid(out: Output) -> Result<String> {
    let s = text(out)?.trim().to_string();
    if oid(&s) {
        Ok(s)
    } else {
        Err(GitError::Command)
    }
}
fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

// Bound every native Git invocation, including one that stops consuming stdin
// or produces excessive output. Temporary anonymous streams avoid pipe
// deadlocks and avoid starting a detached thread that could keep a lock alive.
const GIT_COMMAND_TIMEOUT: Duration = Duration::from_secs(60);
const GIT_OUTPUT_LIMIT: u64 = 64 * 1024 * 1024;

fn bounded_output(mut command: Command, input: Option<&[u8]>, timeout: Duration) -> Result<Output> {
    let mut stdout = tempfile::tempfile()?;
    let mut stderr = tempfile::tempfile()?;
    let stdin = if let Some(data) = input {
        let mut file = tempfile::tempfile()?;
        file.write_all(data)?;
        file.seek(SeekFrom::Start(0))?;
        Stdio::from(file)
    } else {
        Stdio::null()
    };
    command
        .stdin(stdin)
        .stdout(Stdio::from(stdout.try_clone()?))
        .stderr(Stdio::from(stderr.try_clone()?));
    let mut child = command.spawn()?;
    let started = Instant::now();
    let status = loop {
        let polled = (|| -> Result<Option<std::process::ExitStatus>> {
            if stdout.metadata()?.len() > GIT_OUTPUT_LIMIT
                || stderr.metadata()?.len() > GIT_OUTPUT_LIMIT
            {
                return Err(GitError::OutputLimit);
            }
            if let Some(status) = child.try_wait()? {
                return Ok(Some(status));
            }
            if started.elapsed() >= timeout {
                return Err(GitError::Timeout);
            }
            Ok(None)
        })();
        match polled {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        }
    };
    fn read_output(file: &mut File) -> Result<Vec<u8>> {
        file.seek(SeekFrom::Start(0))?;
        let mut bytes = Vec::new();
        file.take(GIT_OUTPUT_LIMIT + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > GIT_OUTPUT_LIMIT {
            return Err(GitError::OutputLimit);
        }
        Ok(bytes)
    }
    Ok(Output {
        status,
        stdout: read_output(&mut stdout)?,
        stderr: read_output(&mut stderr)?,
    })
}

/// Owns a normal Git index.lock reservation. A competing Git writer cannot
/// stage, commit, or replace the index while this reservation is held.
/// On crash we deliberately leave the lock for explicit user inspection.
struct IndexGuard {
    path: PathBuf,
    file: Option<File>,
    installed: bool,
}
impl IndexGuard {
    fn new(dir: &Path) -> Result<Self> {
        let path = dir.join("index.lock");
        let file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
            .map_err(|e| {
                if e.kind() == io::ErrorKind::AlreadyExists {
                    GitError::Busy
                } else {
                    e.into()
                }
            })?;
        Ok(Self {
            path,
            file: Some(file),
            installed: false,
        })
    }
    fn stage_index(&mut self, source: &Path) -> Result<()> {
        let mut source = File::open(source)?;
        let file = self.file.as_mut().ok_or(GitError::Busy)?;
        io::copy(&mut source, file)?;
        file.sync_all()?;
        Ok(())
    }
    fn publish(mut self, dest: &Path) -> Result<()> {
        self.file.take();
        // A failed index publication after ref update must leave an explicit
        // recovery lock instead of pretending the transaction succeeded.
        self.installed = true;
        fs::rename(&self.path, dest)?;
        Ok(())
    }
}
impl Drop for IndexGuard {
    fn drop(&mut self) {
        self.file.take();
        if !self.installed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

impl Revisions {
    /// The executable is an explicit trusted absolute path, never supplied by
    /// AI tools. Only the UI/configuration layer can select mode.
    pub fn new(ws: Workspace, mode: Mode, git: PathBuf) -> Result<Self> {
        if !git.is_absolute() {
            return Err(GitError::UnsafeRepository);
        }
        Ok(Self {
            ws,
            mode,
            git,
            blob_cache: Arc::new(Mutex::new(BTreeMap::new())),
        })
    }
    fn dir(&self) -> PathBuf {
        self.ws.root.join(".git")
    }
    fn marker(&self) -> PathBuf {
        self.ws.lock.with_extension("git-managed")
    }
    fn command(&self, index: Option<&Path>) -> Command {
        let mut c = Command::new(&self.git);
        c.current_dir(&self.ws.root);
        for (key, _) in std::env::vars_os() {
            if key
                .to_string_lossy()
                .to_ascii_uppercase()
                .starts_with("GIT_")
            {
                c.env_remove(key);
            }
        }
        c.env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            )
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_ATTR_NOSYSTEM", "1")
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .env("GIT_LITERAL_PATHSPECS", "1")
            .env("GIT_AUTHOR_NAME", "ContextMD")
            .env("GIT_AUTHOR_EMAIL", "contextmd@localhost")
            .env("GIT_COMMITTER_NAME", "ContextMD")
            .env("GIT_COMMITTER_EMAIL", "contextmd@localhost");
        if let Some(i) = index {
            c.env("GIT_INDEX_FILE", i);
        }
        c.arg("--git-dir")
            .arg(self.dir())
            .arg("--work-tree")
            .arg(&self.ws.root)
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgSign=false",
                "-c",
                "core.fsmonitor=false",
                "-c",
                "core.untrackedCache=false",
                "-c",
                "gc.auto=0",
                "-c",
                "maintenance.auto=false",
                "-c",
                "core.quotePath=false",
                "-c",
                "protocol.allow=never",
                "-c",
                "log.showSignature=false",
            ]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x08000000);
        }
        c
    }
    fn run(&self, args: &[&str], index: Option<&Path>, input: Option<&[u8]>) -> Result<Output> {
        let mut c = self.command(index);
        c.args(args);
        bounded_output(c, input, GIT_COMMAND_TIMEOUT)
    }

    fn check_root(&self) -> Result<()> {
        if self.mode == Mode::Disabled {
            return Err(GitError::Disabled);
        }
        // A workspace nested in an existing worktree is never initialized.
        if self.ws.root.ancestors().skip(1).any(|p| {
            let marker = p.join(".git");
            fs::symlink_metadata(&marker).is_ok_and(|m| {
                !m.is_dir() || exists(&marker.join("HEAD")) || exists(&marker.join("config"))
            })
        }) {
            return Err(GitError::UnsafeRepository);
        }
        Ok(())
    }
    fn check_nested(&self) -> Result<()> {
        let dir = self.dir();
        for e in walkdir::WalkDir::new(&self.ws.root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| e.depth() == 0 || e.path() != dir)
        {
            let e = e.map_err(|_| GitError::UnsafeRepository)?;
            if e.depth() > 1 && e.file_name().to_string_lossy().eq_ignore_ascii_case(".git") {
                return Err(GitError::UnsafeRepository);
            }
        }
        Ok(())
    }
    /// Explicit user action. Never initializes or takes over a pre-existing repository.
    pub fn initialize(&self) -> Result<()> {
        let _lock = self.ws.exclusive()?;
        self.check_root()?;
        if self.mode != Mode::Auto || exists(&self.dir()) || exists(&self.marker()) {
            return Err(GitError::Unmanaged);
        }
        self.check_nested()?;
        // No user/system templates or inherited hooks.
        text(self.run(
            &[
                "init",
                "--object-format=sha1",
                "--initial-branch=main",
                "--template=",
            ],
            None,
            None,
        )?)?;
        let config = fs::read(self.dir().join("config"))?;
        let identity =
            NamedTempFile::new_in(self.marker().parent().ok_or(GitError::UnsafeRepository)?)?;
        let identity = format!(
            "{}:{}",
            blake3::hash(&config).to_hex(),
            identity
                .path()
                .file_name()
                .ok_or(GitError::UnsafeRepository)?
                .to_string_lossy()
        );
        for path in [self.dir().join("contextmd-managed"), self.marker()] {
            let mut marker = OpenOptions::new().create_new(true).write(true).open(path)?;
            marker.write_all(identity.as_bytes())?;
            marker.sync_all()?;
        }
        Ok(())
    }
    fn repository(&self, write: bool) -> Result<()> {
        self.check_root()?;
        let dir = self.dir();
        let m = fs::symlink_metadata(&dir).map_err(|_| GitError::Unmanaged)?;
        if !m.is_dir() || disallowed_link(&m) {
            return Err(GitError::UnsafeRepository);
        }
        // Refuse linked worktrees and external object stores, and metadata symlinks.
        for p in [
            "commondir",
            "objects/info/alternates",
            "objects/info/http-alternates",
            "shallow",
            "config.worktree",
        ] {
            if exists(&dir.join(p)) {
                return Err(GitError::UnsafeRepository);
            }
        }
        for name in ["config", "HEAD", "index", "objects", "refs", "packed-refs"] {
            if let Ok(m) = fs::symlink_metadata(dir.join(name)) {
                if disallowed_link(&m) {
                    return Err(GitError::UnsafeRepository);
                }
            }
        }
        let config = fs::read_to_string(dir.join("config"))?;
        let config_path = dir.join("config");
        let config_path = config_path.to_str().ok_or(GitError::UnsafeRepository)?;
        let keys = text(self.run(
            &[
                "config",
                "--file",
                config_path,
                "--no-includes",
                "--null",
                "--name-only",
                "--list",
            ],
            None,
            None,
        )?)?;
        if keys.split('\0').any(|k| {
            let k = k.to_ascii_lowercase();
            k.starts_with("include.")
                || k.starts_with("includeif.")
                || k.starts_with("extensions.")
                || k.ends_with(".promisor")
                || k.ends_with(".partialclonefilter")
                || k == "core.worktree"
        }) {
            return Err(GitError::UnsafeRepository);
        }

        // Reject non-standard config constructs in manual mode as well, so
        // history inspection cannot follow config includes or promisor remotes.
        let lower = config.to_ascii_lowercase();
        if [
            "[include",
            "[extensions",
            "promisor",
            "partialclone",
            "worktree =",
            "gitdir:",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
        {
            return Err(GitError::UnsafeRepository);
        }
        for e in walkdir::WalkDir::new(&dir).follow_links(false) {
            let e = e.map_err(|_| GitError::UnsafeRepository)?;
            if disallowed_link(&fs::symlink_metadata(e.path())?) {
                return Err(GitError::UnsafeRepository);
            }
        }
        if write {
            if self.mode != Mode::Auto {
                return Err(GitError::Disabled);
            }
            let config = fs::read(dir.join("config"))?;
            let marker = fs::read_to_string(self.marker()).map_err(|_| GitError::Unmanaged)?;
            let repo_marker = fs::read_to_string(dir.join("contextmd-managed"))
                .map_err(|_| GitError::Unmanaged)?;
            if marker != repo_marker
                || !marker.starts_with(&format!("{}:", blake3::hash(&config).to_hex()))
            {
                return Err(GitError::Unmanaged);
            }
            for p in [
                "MERGE_HEAD",
                "CHERRY_PICK_HEAD",
                "REVERT_HEAD",
                "REBASE_HEAD",
                "rebase-merge",
                "rebase-apply",
                "sequencer",
                "BISECT_START",
            ] {
                if exists(&dir.join(p)) {
                    return Err(GitError::Busy);
                }
            }
            self.check_nested()?;
        }
        Ok(())
    }
    fn head(&self) -> Result<Option<String>> {
        let out = self.run(&["rev-parse", "--verify", "HEAD"], None, None)?;
        if out.status.success() {
            Ok(Some(tree_oid(out)?))
        } else {
            let sym = text(self.run(&["symbolic-ref", "HEAD"], None, None)?)?;
            if sym.trim().starts_with("refs/heads/") {
                Ok(None)
            } else {
                Err(GitError::Command)
            }
        }
    }
    fn paths(&self, args: &[&str]) -> Result<BTreeSet<String>> {
        Ok(text(self.run(args, None, None)?)?
            .split('\0')
            .filter(|p| !p.is_empty())
            .map(str::to_owned)
            .collect())
    }
    /// Snapshot only current permitted Markdown paths. If the user has ANY
    /// staged content, pause without changing their index (even unrelated files).
    pub fn snapshot(&self) -> Result<Option<String>> {
        let _lock = self.ws.exclusive()?;
        self.snapshot_locked("ContextMD: manual snapshot")
    }
    fn snapshot_automatic(&self) -> Result<Option<String>> {
        let _lock = self.ws.exclusive()?;
        self.snapshot_locked("ContextMD: automatic archive")
    }
    fn snapshot_locked(&self, message: &str) -> Result<Option<String>> {
        self.repository(true)?;
        let dir = self.dir();
        let mut guard = IndexGuard::new(&dir)?;
        let branch = text(self.run(&["symbolic-ref", "HEAD"], None, None)?)?;
        let branch = branch.trim();
        if !branch.starts_with("refs/heads/") {
            return Err(GitError::Busy);
        }
        let head = self.head()?;
        let index = self.run(
            &[
                "diff",
                "--cached",
                "--ita-visible-in-index",
                "--quiet",
                "--no-ext-diff",
                "--no-textconv",
            ],
            None,
            None,
        )?;
        if !index.status.success() {
            return Err(GitError::Staged);
        }
        let tracked = self.paths(&["ls-files", "--cached", "-z"])?;
        let flags = text(self.run(&["ls-files", "-v", "-z"], None, None)?)?;
        if flags
            .split('\0')
            .filter(|s| !s.is_empty())
            .any(|s| !s.starts_with("H "))
        {
            return Err(GitError::Staged);
        }

        let stages = text(self.run(&["ls-files", "--stage", "-z"], None, None)?)?;
        let mut tracked_blobs = BTreeMap::new();
        for line in stages.split('\0').filter(|s| !s.is_empty()) {
            let (meta, path) = line.split_once('\t').ok_or(GitError::UnsafeRepository)?;
            let parts: Vec<_> = meta.split(' ').collect();
            if parts.len() != 3 || parts[0] != "100644" || !oid(parts[1]) || parts[2] != "0" {
                return Err(GitError::UnsafeRepository);
            }
            tracked_blobs.insert(path.to_string(), parts[1].to_string());
        }
        let new = self.paths(&["ls-files", "--others", "--exclude-standard", "-z"])?;
        let scratch =
            NamedTempFile::new_in(self.marker().parent().ok_or(GitError::UnsafeRepository)?)?;
        let scratch = scratch.into_temp_path();
        // read-tree expects either a valid index or a nonexistent path.
        fs::remove_file(&scratch)?;
        let index_path: &Path = scratch.as_ref();
        let base = head.as_deref().unwrap_or("--empty");
        text(self.run(&["read-tree", base], Some(index_path), None)?)?;
        // Git blobs are produced from exact validated bytes. Batch only blob
        // records (no commit/reset/ref instructions) through native fast-import.
        // This avoids spawning one process per document or letting Git reopen
        // untrusted workspace paths after our checks.
        let mut records = Vec::new();
        let cache = self.blob_cache.lock().map_err(|_| GitError::Busy)?.clone();
        let mut next_cache = BTreeMap::new();
        let mut batch = Vec::new();
        let mut batch_bytes = 0;
        for p in tracked.union(&new) {
            if !safe_relative(p) {
                continue;
            }
            match self.ws.load(p) {
                Ok((_, content, revision)) => {
                    if let Some((old_revision, old_oid)) = cache.get(p) {
                        if old_revision == &revision && tracked_blobs.get(p) == Some(old_oid) {
                            next_cache.insert(p.clone(), (revision, old_oid.clone()));
                            continue;
                        }
                    }
                    batch_bytes += content.len();
                    batch.push((p.clone(), revision, content));
                    if batch_bytes >= 16 * 1024 * 1024 || batch.len() >= 512 {
                        self.import_blobs(&batch, &tracked_blobs, &mut records, &mut next_cache)?;
                        batch.clear();
                        batch_bytes = 0;
                    }
                }
                Err(Error::NotFound) if tracked.contains(p) => {
                    write!(&mut records, "0 {}\t{p}\0", "0".repeat(40))?;
                }
                Err(Error::Unauthorized | Error::InvalidPath | Error::TooLarge) => {
                    return Err(GitError::InvalidPath)
                }
                Err(e) => return Err(e.into()),
            }
        }
        if !batch.is_empty() {
            self.import_blobs(&batch, &tracked_blobs, &mut records, &mut next_cache)?;
        }
        if !records.is_empty() {
            text(self.run(
                &["update-index", "-z", "--index-info"],
                Some(index_path),
                Some(&records),
            )?)?;
        }
        let tree = tree_oid(self.run(&["write-tree"], Some(index_path), None)?)?;
        if let Some(h) = &head {
            let old = tree_oid(self.run(&["rev-parse", &format!("{h}^{{tree}}")], None, None)?)?;
            if old == tree {
                *self.blob_cache.lock().map_err(|_| GitError::Busy)? = next_cache;
                return Ok(None);
            }
        } else if records.is_empty() {
            return Ok(None);
        }
        let mut args = vec!["commit-tree", &tree, "-m", message];
        if let Some(h) = &head {
            args.extend(["-p", h]);
        }
        let commit = tree_oid(self.run(&args, None, None)?)?;
        guard.stage_index(index_path)?;
        // Only update the branch if HEAD still points to the same branch and
        // the old ref is unchanged. Never reset/force-push existing history.
        if text(self.run(&["symbolic-ref", "HEAD"], None, None)?)?.trim() != branch {
            return Err(GitError::Busy);
        }
        let zero = "0".repeat(40);
        // Once update-ref starts, an interrupted process may already have
        // committed the ref. Preserve the fully staged recovery index on any
        // ambiguous failure; never silently drop the lock in that interval.
        guard.installed = true;
        let update = self.run(
            &[
                "update-ref",
                branch,
                &commit,
                head.as_deref().unwrap_or(&zero),
            ],
            None,
            None,
        )?;
        if !update.status.success() {
            // Even an explicit nonzero status is treated conservatively.
            return Err(GitError::Command);
        }
        guard.publish(&dir.join("index"))?;
        *self.blob_cache.lock().map_err(|_| GitError::Busy)? = next_cache;
        Ok(Some(commit))
    }
    fn import_blobs(
        &self,
        batch: &[(String, String, String)],
        tracked: &BTreeMap<String, String>,
        records: &mut Vec<u8>,
        cache: &mut BTreeMap<String, (String, String)>,
    ) -> Result<()> {
        let state = self.marker();
        let dir = tempfile::tempdir_in(state.parent().ok_or(GitError::UnsafeRepository)?)?;
        let marks = dir.path().join("marks");
        let destination = format!(
            "--export-marks={}",
            marks.to_str().ok_or(GitError::InvalidPath)?
        );
        let mut stream = Vec::new();
        for (n, (_, _, content)) in batch.iter().enumerate() {
            write!(
                &mut stream,
                "blob\nmark :{}\ndata {}\n",
                n + 1,
                content.len()
            )?;
            stream.extend_from_slice(content.as_bytes());
            stream.push(b'\n');
        }
        stream.extend_from_slice(b"done\n");
        text(self.run(
            &["fast-import", "--quiet", "--done", &destination],
            None,
            Some(&stream),
        )?)?;
        let marks = fs::read_to_string(marks)?;
        let mut ids = BTreeMap::new();
        for line in marks.lines() {
            let (mark, object) = line.split_once(' ').ok_or(GitError::Command)?;
            let mark = mark
                .strip_prefix(':')
                .and_then(|s| s.parse::<usize>().ok())
                .ok_or(GitError::Command)?;
            if mark == 0 || mark > batch.len() || !oid(object) || ids.insert(mark, object).is_some()
            {
                return Err(GitError::Command);
            }
        }
        if ids.len() != batch.len() {
            return Err(GitError::Command);
        }
        for (n, (path, revision, _)) in batch.iter().enumerate() {
            let object = *ids.get(&(n + 1)).ok_or(GitError::Command)?;
            if tracked.get(path).map(String::as_str) != Some(object) {
                write!(records, "100644 {object}\t{path}\0")?;
            }
            cache.insert(path.clone(), (revision.clone(), object.to_string()));
        }
        Ok(())
    }
    fn validate_path(&self, p: &str) -> Result<()> {
        if !safe_relative(p) {
            return Err(GitError::InvalidPath);
        }
        match self.ws.resolve(p) {
            Ok(_) | Err(Error::NotFound) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
    pub fn history(&self, path: Option<&str>, limit: usize) -> Result<String> {
        let _lock = self.ws.exclusive()?;
        self.repository(false)?;
        if let Some(p) = path {
            self.validate_path(p)?;
        }
        if self.head()?.is_none() {
            return Ok(String::new());
        }
        let count = format!("-{}", limit.clamp(1, 1000));
        let mut args = vec!["log", &count, "--format=%H%x09%aI%x09%s", "HEAD", "--"];
        if let Some(p) = path {
            args.push(p);
        }
        text(self.run(&args, None, None)?)
    }
    fn historical_entry(&self, commit: &str, path: &str) -> Result<Option<String>> {
        self.validate_path(path)?;
        if !oid(commit) {
            return Err(GitError::InvalidRevision);
        }
        if text(self.run(&["cat-file", "-t", commit], None, None)?)?.trim() != "commit" {
            return Err(GitError::InvalidRevision);
        }
        // No revision expression, path expansion, symlink or submodule read.
        let tree = text(self.run(&["ls-tree", "-z", commit, "--", path], None, None)?)?;
        if tree.is_empty() {
            return Ok(None);
        }
        let (meta, name) = tree
            .trim_end_matches('\0')
            .split_once('\t')
            .ok_or(GitError::InvalidRevision)?;
        let parts: Vec<_> = meta.split(' ').collect();
        if name != path
            || parts.len() != 3
            || !matches!(parts[0], "100644" | "100755")
            || parts[1] != "blob"
            || !oid(parts[2])
        {
            return Err(GitError::InvalidRevision);
        }
        let size = text(self.run(&["cat-file", "-s", parts[2]], None, None)?)?
            .trim()
            .parse::<usize>()
            .map_err(|_| GitError::Command)?;
        if size > MAX_DOCUMENT_BYTES {
            return Err(GitError::InvalidRevision);
        }
        Ok(Some(text(self.run(
            &["cat-file", "blob", parts[2]],
            None,
            None,
        )?)?))
    }
    fn historical_locked(&self, commit: &str, path: &str) -> Result<String> {
        self.historical_entry(commit, path)?
            .ok_or(GitError::InvalidRevision)
    }
    pub fn historical(&self, commit: &str, path: &str) -> Result<String> {
        let _lock = self.ws.exclusive()?;
        self.repository(false)?;
        self.historical_locked(commit, path)
    }
    pub fn diff(&self, old: &str, new: &str, path: &str) -> Result<String> {
        let _lock = self.ws.exclusive()?;
        self.repository(false)?;
        let old_entry = self.historical_entry(old, path)?;
        let new_entry = self.historical_entry(new, path)?;
        if old_entry.is_none() && new_entry.is_none() {
            return Err(GitError::InvalidRevision);
        }
        text(self.run(
            &[
                "diff",
                "--no-ext-diff",
                "--no-textconv",
                "--no-renames",
                old,
                new,
                "--",
                path,
            ],
            None,
            None,
        )?)
    }
    /// Preserve current bytes in a commit before restoring, then commit the
    /// restored content as a new version. Never resets or rewrites history.
    pub fn restore(
        &self,
        commit: &str,
        path: &str,
        expected: Option<&str>,
    ) -> Result<Option<String>> {
        let _lock = self.ws.exclusive()?;
        self.repository(true)?;
        let historical = self.historical_locked(commit, path)?;
        self.ws.verify_version(path, expected)?;
        if expected.is_none()
            && self
                .run(&["check-ignore", "--", path], None, None)?
                .status
                .success()
        {
            return Err(GitError::InvalidPath);
        }
        self.snapshot_locked("ContextMD: archive before restore")?;
        self.ws.write_locked(path, expected, &historical)?;
        self.snapshot_locked("ContextMD: restore version")
    }
}

/// Pure debounce policy, used by watcher integration. Continuous changes
/// cannot postpone a snapshot beyond max_wait.
pub struct Debounce {
    quiet: Duration,
    max_wait: Duration,
    first: Option<Instant>,
    last: Option<Instant>,
}
impl Debounce {
    pub fn new(quiet: Duration, max_wait: Duration) -> Self {
        Self {
            quiet,
            max_wait: max_wait.max(quiet),
            first: None,
            last: None,
        }
    }
    pub fn change(&mut self, now: Instant) {
        self.first.get_or_insert(now);
        self.last = Some(now);
    }
    pub fn due(&self, now: Instant) -> bool {
        self.first
            .is_some_and(|t| now.saturating_duration_since(t) >= self.max_wait)
            || self
                .last
                .is_some_and(|t| now.saturating_duration_since(t) >= self.quiet)
    }
    pub fn clear(&mut self) {
        self.first = None;
        self.last = None;
    }
}

/// A local auto-worker can run even without a desktop window. Followers retry
/// the lease without scanning; the new leader reconciles once on takeover.
/// The watcher is separate from the search worker until desktop integration.
pub struct AutoWorker {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
    status: std::sync::Arc<std::sync::Mutex<&'static str>>,
}
impl AutoWorker {
    pub fn status(&self) -> &'static str {
        self.status.lock().map(|s| *s).unwrap_or("unavailable")
    }
}
impl Drop for AutoWorker {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Release);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}
impl Revisions {
    pub fn start_auto(&self, quiet: Duration, max_wait: Duration) -> Result<AutoWorker> {
        use notify::{EventKind, RecursiveMode, Watcher};
        use std::sync::{
            atomic::{AtomicBool, Ordering},
            mpsc, Arc, Mutex,
        };
        self.repository(true)?;
        if quiet.is_zero() {
            return Err(GitError::InvalidPath);
        }
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let status = Arc::new(Mutex::new("pending"));
        let shared = status.clone();
        let repo = self.clone();
        let worker = std::thread::spawn(move || {
            let set = |value| {
                if let Ok(mut s) = shared.lock() {
                    *s = value;
                }
            };
            while !stopped.load(Ordering::Acquire) {
                let lease = OpenOptions::new()
                    .create(true)
                    .truncate(false)
                    .read(true)
                    .write(true)
                    .open(repo.ws.lock.with_extension("git-watch"));
                let Ok(lease) = lease else {
                    set("unavailable");
                    break;
                };
                match lease.try_lock() {
                    Ok(()) => {}
                    Err(std::fs::TryLockError::WouldBlock) => {
                        set("follower");
                        std::thread::sleep(Duration::from_millis(200));
                        continue;
                    }
                    Err(_) => {
                        set("unavailable");
                        break;
                    }
                }
                let (tx, rx) = mpsc::sync_channel::<()>(1);
                let root = repo.ws.root.clone();
                let watcher =
                    notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                        let changed = match event {
                            Err(_) => true,
                            Ok(e) if e.need_rescan() => true,
                            Ok(e) if matches!(e.kind, EventKind::Access(_)) => false,
                            Ok(e) => e.paths.iter().any(|p| {
                                p.strip_prefix(&root).ok().is_some_and(|rel| {
                                    rel.components().all(|part| {
                                        part.as_os_str().to_str().is_some_and(valid_component)
                                    })
                                }) || p == &root.join(".gitignore")
                                    || [
                                        ".git/index",
                                        ".git/HEAD",
                                        ".git/MERGE_HEAD",
                                        ".git/rebase-merge",
                                        ".git/rebase-apply",
                                    ]
                                    .iter()
                                    .any(|name| p == &root.join(name))
                            }),
                        };
                        if changed {
                            let _ = tx.try_send(());
                        }
                    });
                let Ok(mut watcher) = watcher else {
                    set("unavailable");
                    break;
                };
                if watcher
                    .watch(&repo.ws.root, RecursiveMode::Recursive)
                    .is_err()
                {
                    set("unavailable");
                    break;
                }
                let mut debounce = Debounce::new(quiet, max_wait);
                debounce.change(Instant::now());
                set("pending");
                while !stopped.load(Ordering::Acquire) {
                    match rx.recv_timeout(Duration::from_millis(100)) {
                        Ok(()) => {
                            debounce.change(Instant::now());
                            set("pending");
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => {
                            set("unavailable");
                            break;
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }
                    if debounce.due(Instant::now()) {
                        debounce.clear();
                        match repo.snapshot_automatic() {
                            Ok(_) => set("idle"),
                            Err(GitError::Staged | GitError::Busy) => set("blocked"),
                            Err(GitError::Timeout) => set("timeout"),
                            Err(_) => set("error"),
                        }
                    }
                }
                drop(watcher);
                drop(lease);
            }
        });
        Ok(AutoWorker {
            stop,
            worker: Some(worker),
            status,
        })
    }
}

#[cfg(all(test, unix))]
mod process_tests {
    use super::*;

    #[test]
    fn native_timeout_reaps_a_nonresponsive_child() {
        let mut command = Command::new("sleep");
        command.arg("5");
        let start = Instant::now();
        assert!(matches!(
            bounded_output(command, None, Duration::from_millis(70)),
            Err(GitError::Timeout)
        ));
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn native_output_with_input_larger_than_pipe_capacity() {
        let command = Command::new("cat");
        let data = vec![b'x'; 2 * 1024 * 1024];
        let output = bounded_output(command, Some(&data), Duration::from_secs(2)).unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, data);
    }
}

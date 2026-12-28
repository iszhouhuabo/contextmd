//! Shared local Markdown knowledge core for the desktop application and MCP.
//! Workspace access requires explicit authorization.
//! SPDX-License-Identifier: GPL-3.0-only

mod cjk;
pub mod git;
pub mod managed;
mod markdown;
pub mod registry;
pub mod search;

use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use walkdir::WalkDir;

pub const MAX_DOCUMENT_BYTES: usize = 20 * 1024 * 1024;
pub const MAX_READ_CHARS: usize = 16_000;

#[derive(Debug)]
pub enum Error {
    InvalidPath,
    Unauthorized,
    Conflict,
    NotFound,
    TooLarge,
    AmbiguousPatch,
    AmbiguousSection,
    InvalidQuery,
    IndexUnavailable,
    IndexBehind,
    Io(io::Error),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidPath => "invalid_path",
            Self::Unauthorized => "unauthorized",
            Self::Conflict => "conflict",
            Self::NotFound => "not_found",
            Self::TooLarge => "too_large",
            Self::AmbiguousPatch => "ambiguous_patch",
            Self::AmbiguousSection => "ambiguous_section",
            Self::InvalidQuery => "invalid_query",
            Self::IndexUnavailable => "index_unavailable",
            Self::IndexBehind => "index_behind",
            Self::Io(_) => "io_error",
        }
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Document {
    pub path: String,
    /// BLAKE3 of the complete on-disk bytes, even for a truncated read.
    pub revision: String,
    pub content: String,
    pub truncated: bool,
    pub total_bytes: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_line: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WriteReceipt {
    pub path: String,
    pub revision: String,
}

/// All cooperating callers must use the same app-owned state directory.
/// Calling this constructor is reserved for the explicit user-authorized
/// configuration layer, never exposed as an AI tool.
#[derive(Debug, Clone)]
pub struct Workspace {
    root: PathBuf,
    lock: PathBuf,
}

fn revision(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

fn valid_component(part: &str) -> bool {
    // Reject Windows alternate streams, drive-relative paths, device file
    // names, trailing dot/space aliases, and all hidden paths on every OS.
    let base = part.split('.').next().unwrap_or("").to_ascii_uppercase();
    let device = matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|p| {
        base.strip_prefix(p).is_some_and(|n| {
            matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    !part.is_empty()
        && !part.starts_with('.')
        && !part.ends_with(['.', ' '])
        && !device
        && !part
            .chars()
            .any(|c| c.is_control() || matches!(c, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*'))
}

fn markdown_path(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "md" | "markdown" | "mdown" | "mkd"
        )
    })
}

fn disallowed_link(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_REPARSE_POINT (junctions and other reparse types).
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    // Hard links can expose file contents outside a granted tree.
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.is_file() && metadata.nlink() > 1 {
            return true;
        }
    }
    false
}

/// Validate the opened handle before consuming its bytes. Windows exposes
/// hard-link count through GetFileInformationByHandle on stable Rust.
fn checked_file(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => Error::NotFound,
        _ => e.into(),
    })?;
    let meta = file.metadata()?;
    if !meta.is_file() || disallowed_link(&meta) {
        return Err(Error::Unauthorized);
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        };
        let mut info = std::mem::MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
        // SAFETY: the owned file retains its valid handle for the call; the
        // output struct is initialized only if the Win32 API succeeds.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) } == 0 {
            return Err(Error::Io(io::Error::last_os_error()));
        }
        let info = unsafe { info.assume_init() };
        if info.nNumberOfLinks != 1 || info.dwFileAttributes & 0x400 != 0 {
            return Err(Error::Unauthorized);
        }
    }
    Ok(file)
}

impl Workspace {
    pub fn open(authorized_root: &Path, app_state_dir: &Path) -> Result<Self> {
        if disallowed_link(&fs::symlink_metadata(authorized_root)?) {
            return Err(Error::Unauthorized);
        }
        let root = authorized_root.canonicalize()?;
        if !root.is_dir() {
            return Err(Error::InvalidPath);
        }
        if !app_state_dir.is_absolute()
            || app_state_dir
                .components()
                .any(|p| matches!(p, std::path::Component::ParentDir))
        {
            return Err(Error::InvalidPath);
        }
        // Resolve the nearest existing ancestor before creating bookkeeping.
        // Reject overlaps even if the requested state directory does not exist.
        let mut candidate = app_state_dir;
        let mut suffix = Vec::new();
        let mut projected = loop {
            match fs::symlink_metadata(candidate) {
                Ok(m) => {
                    if !m.is_dir() || disallowed_link(&m) {
                        return Err(Error::Unauthorized);
                    }
                    break candidate.canonicalize()?;
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    suffix.push(
                        candidate
                            .file_name()
                            .ok_or(Error::InvalidPath)?
                            .to_os_string(),
                    );
                    candidate = candidate.parent().ok_or(Error::InvalidPath)?;
                }
                Err(e) => return Err(e.into()),
            }
        };
        for part in suffix.into_iter().rev() {
            projected.push(part);
        }
        if projected.starts_with(&root) || root.starts_with(&projected) {
            return Err(Error::InvalidPath);
        }
        fs::create_dir_all(&projected)?;
        let state = projected.canonicalize()?;
        if state.starts_with(&root) || root.starts_with(&state) {
            return Err(Error::InvalidPath);
        }
        let root_text = root.to_str().ok_or(Error::InvalidPath)?;
        let lock = state.join(format!("{}.lock", revision(root_text.as_bytes())));
        Ok(Self { root, lock })
    }

    fn exclusive(&self) -> Result<File> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&self.lock)?;
        file.lock()?;
        Ok(file) // OS releases the lock when the handle closes.
    }

    /// Resolve without following links inside the authorized root. Creation is
    /// limited to a new file inside an existing, validated directory.
    /// This is a conservative path guard, not a filesystem sandbox against a
    /// hostile local process swapping ancestors concurrently.
    fn resolve(&self, relative: &str) -> Result<PathBuf> {
        let parts: Vec<_> = relative.split('/').collect();
        if parts.is_empty()
            || parts.iter().any(|p| !valid_component(p))
            || !markdown_path(Path::new(relative))
        {
            return Err(Error::InvalidPath);
        }
        let mut path = self.root.clone();
        for (i, part) in parts.iter().enumerate() {
            path.push(part);
            let last = i == parts.len() - 1;
            match fs::symlink_metadata(&path) {
                Ok(meta) => {
                    if disallowed_link(&meta)
                        || (!last && !meta.is_dir())
                        || (last && !meta.is_file())
                    {
                        return Err(Error::Unauthorized);
                    }
                    if !path.canonicalize()?.starts_with(&self.root) {
                        return Err(Error::Unauthorized);
                    }
                    #[cfg(windows)]
                    if last {
                        // Also keep hard-linked documents out of list/search
                        // and desktop shared-path resolution.
                        checked_file(&path)?;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound && last => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Error::NotFound),
                Err(e) => return Err(e.into()),
            }
        }
        Ok(path)
    }

    fn load(&self, relative: &str) -> Result<(PathBuf, String, String)> {
        let path = self.resolve(relative)?;
        let mut bytes = Vec::new();
        let file = checked_file(&path)?;
        file.take((MAX_DOCUMENT_BYTES + 1) as u64)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_DOCUMENT_BYTES {
            return Err(Error::TooLarge);
        }
        let hash = revision(&bytes);
        let text = String::from_utf8(bytes).map_err(|_| Error::InvalidPath)?;
        Ok((path, text, hash))
    }

    /// Desktop-only full read, subject to the same 20 MiB limit and lock.
    /// MCP continues to use the bounded read method.
    pub fn read_full(&self, relative: &str) -> Result<Document> {
        let _lock = self.exclusive()?;
        let (_, content, revision) = self.load(relative)?;
        Ok(Document {
            path: relative.into(),
            revision,
            total_bytes: content.len(),
            content,
            truncated: false,
            section: None,
            start_line: None,
        })
    }
    /// Resolve an absolute path against this granted workspace. Lexical paths
    /// within root go through the component guard even if they are symlinks.
    /// Existing paths on Windows may use a different root prefix spelling.
    pub fn relative_document(&self, absolute: &Path) -> Result<Option<String>> {
        if !absolute.is_absolute() || !markdown_path(absolute) {
            return Ok(None);
        }
        // Locate the root boundary before resolving the target. This handles
        // Windows verbatim prefixes and prevents a symlink inside a granted
        // directory from falling through to the legacy desktop writer.
        let boundary = absolute
            .ancestors()
            .skip(1)
            .find(|p| *p == self.root || p.canonicalize().is_ok_and(|actual| actual == self.root));
        let Some(boundary) = boundary else {
            return Ok(None);
        };
        let relative = absolute
            .strip_prefix(boundary)
            .map_err(|_| Error::InvalidPath)?;
        let relative = relative
            .components()
            .map(|p| p.as_os_str().to_str())
            .collect::<Option<Vec<_>>>()
            .ok_or(Error::InvalidPath)?
            .join("/");
        self.resolve(&relative)?;
        Ok(Some(relative))
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    /// A desktop confirmation can explicitly overwrite current content, but
    /// never bypasses path validation or the shared cross-process lock.
    pub fn write_confirmed(&self, relative: &str, content: &str) -> Result<WriteReceipt> {
        let _lock = self.exclusive()?;
        let version = match self.load(relative) {
            Ok((_, _, v)) => Some(v),
            Err(Error::NotFound) => None,
            Err(e) => return Err(e),
        };
        self.write_locked(relative, version.as_deref(), content)
    }

    pub fn read(&self, relative: &str, max_chars: usize) -> Result<Document> {
        let _lock = self.exclusive()?;
        let (_, text, hash) = self.load(relative)?;
        let total_bytes = text.len();
        let limit = max_chars.min(MAX_READ_CHARS);
        let mut chars = text.chars();
        let content: String = chars.by_ref().take(limit).collect();
        let truncated = chars.next().is_some();
        Ok(Document {
            path: relative.into(),
            revision: hash,
            content,
            truncated,
            total_bytes,
            section: None,
            start_line: None,
        })
    }

    /// Read an exact, unambiguous ATX heading and its nested subsections.
    /// Revision covers the complete document; total_bytes covers the excerpt.
    pub fn read_section(
        &self,
        relative: &str,
        section: &str,
        max_chars: usize,
    ) -> Result<Document> {
        let _lock = self.exclusive()?;
        let (_, text, hash) = self.load(relative)?;
        let (start, end, line) = markdown::span(&text, section)?;
        let part = &text[start..end];
        let mut chars = part.chars();
        let content = chars.by_ref().take(max_chars.min(MAX_READ_CHARS)).collect();
        Ok(Document {
            path: relative.into(),
            revision: hash,
            content,
            truncated: chars.next().is_some(),
            total_bytes: part.len(),
            section: Some(section.into()),
            start_line: Some(line),
        })
    }

    /// Bounded listing; return only relative UTF-8 Markdown paths. Listing
    /// errors, rather than inaccurate "empty" results, propagate to caller.
    pub fn list(&self, limit: usize) -> Result<(Vec<String>, bool)> {
        let _lock = self.exclusive()?;
        let mut paths = Vec::new();
        let limit = limit.min(10_000);
        for entry in WalkDir::new(&self.root)
            .follow_links(false)
            .sort_by_file_name()
            .into_iter()
            .filter_entry(|e| {
                e.depth() == 0
                    || (e.file_name().to_str().is_some_and(valid_component)
                        && fs::symlink_metadata(e.path()).is_ok_and(|m| !disallowed_link(&m)))
            })
        {
            let entry = entry.map_err(|e| Error::Io(io::Error::other(e)))?;
            if !entry.file_type().is_file() || !markdown_path(entry.path()) {
                continue;
            }
            let rel = entry
                .path()
                .strip_prefix(&self.root)
                .map_err(|_| Error::Unauthorized)?;
            let Some(parts) = rel
                .components()
                .map(|p| p.as_os_str().to_str())
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let relative = parts.join("/");
            if self.resolve(&relative).is_err() {
                continue;
            }
            if paths.len() >= limit {
                return Ok((paths, true));
            }
            paths.push(relative);
        }
        Ok((paths, false))
    }

    /// None = create only; Some = replace strictly the version read.
    pub fn write(
        &self,
        relative: &str,
        expected: Option<&str>,
        content: &str,
    ) -> Result<WriteReceipt> {
        let _lock = self.exclusive()?;
        self.write_locked(relative, expected, content)
    }

    /// Exact, unique fragment replacement. Multiple matches are rejected.
    pub fn patch(
        &self,
        relative: &str,
        expected: &str,
        old: &str,
        new: &str,
    ) -> Result<WriteReceipt> {
        let _lock = self.exclusive()?;
        let (_, text, hash) = self.load(relative)?;
        if hash != expected {
            return Err(Error::Conflict);
        }
        if old.is_empty()
            || text
                .char_indices()
                .filter(|(i, _)| text[*i..].starts_with(old))
                .take(2)
                .count()
                != 1
        {
            return Err(Error::AmbiguousPatch);
        }
        if text
            .len()
            .saturating_sub(old.len())
            .saturating_add(new.len())
            > MAX_DOCUMENT_BYTES
        {
            return Err(Error::TooLarge);
        }
        self.write_locked(relative, Some(expected), &text.replacen(old, new, 1))
    }

    /// Replace a unique exact fragment inside one unambiguous ATX section.
    pub fn patch_section(
        &self,
        relative: &str,
        expected: &str,
        section: &str,
        old: &str,
        new: &str,
    ) -> Result<WriteReceipt> {
        let _lock = self.exclusive()?;
        let (_, text, hash) = self.load(relative)?;
        if hash != expected {
            return Err(Error::Conflict);
        }
        let (start, end, _) = markdown::span(&text, section)?;
        let part = &text[start..end];
        if old.is_empty()
            || part
                .char_indices()
                .filter(|(i, _)| part[*i..].starts_with(old))
                .take(2)
                .count()
                != 1
        {
            return Err(Error::AmbiguousPatch);
        }
        if text
            .len()
            .saturating_sub(old.len())
            .saturating_add(new.len())
            > MAX_DOCUMENT_BYTES
        {
            return Err(Error::TooLarge);
        }
        let replacement = format!(
            "{}{}{}",
            &text[..start],
            part.replacen(old, new, 1),
            &text[end..]
        );
        self.write_locked(relative, Some(expected), &replacement)
    }

    pub fn append(&self, relative: &str, expected: &str, addition: &str) -> Result<WriteReceipt> {
        let _lock = self.exclusive()?;
        let (_, mut text, hash) = self.load(relative)?;
        if hash != expected {
            return Err(Error::Conflict);
        }
        if text.len().saturating_add(addition.len()) > MAX_DOCUMENT_BYTES {
            return Err(Error::TooLarge);
        }
        text.push_str(addition);
        self.write_locked(relative, Some(expected), &text)
    }

    fn verify_version(&self, relative: &str, expected: Option<&str>) -> Result<()> {
        match self.load(relative) {
            Ok((_, _, hash)) if expected == Some(hash.as_str()) => Ok(()),
            Ok(_) => Err(Error::Conflict),
            Err(Error::NotFound) if expected.is_none() => Ok(()),
            Err(Error::NotFound) => Err(Error::Conflict),
            Err(e) => Err(e),
        }
    }

    fn write_locked(
        &self,
        relative: &str,
        expected: Option<&str>,
        content: &str,
    ) -> Result<WriteReceipt> {
        if content.len() > MAX_DOCUMENT_BYTES {
            return Err(Error::TooLarge);
        }
        let path = self.resolve(relative)?;
        self.verify_version(relative, expected)?;
        let parent = path.parent().ok_or(Error::InvalidPath)?;
        let mut temp = NamedTempFile::new_in(parent)?;
        temp.write_all(content.as_bytes())?;
        if expected.is_some() {
            temp.as_file()
                .set_permissions(fs::metadata(&path)?.permissions())?;
            #[cfg(unix)]
            for name in xattr::list(&path)? {
                if let Some(value) = xattr::get(&path, &name)? {
                    xattr::set(temp.path(), &name, &value)?;
                }
            }
        }
        temp.as_file().sync_all()?;
        // Re-evaluate authorization and bytes as close to replacement as
        // possible. External editors that bypass our lock still have a race.
        if self.resolve(relative)? != path {
            return Err(Error::Conflict);
        }
        self.verify_version(relative, expected)?;
        if expected.is_none() {
            temp.persist_noclobber(&path).map_err(|e| {
                if e.error.kind() == io::ErrorKind::AlreadyExists {
                    Error::Conflict
                } else {
                    e.error.into()
                }
            })?;
        } else {
            temp.persist(&path).map_err(|e| e.error)?;
        }
        #[cfg(unix)]
        File::open(parent)?.sync_all()?;
        Ok(WriteReceipt {
            path: relative.into(),
            revision: revision(content.as_bytes()),
        })
    }
}

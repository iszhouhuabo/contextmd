//! Explicit knowledge spaces; preserve upstream editor behavior for non-granted
//! files. SPDX-License-Identifier: GPL-3.0-only
use crate::{
    domain::{
        error::{AppError, AppResult},
        models::{FileVersion, OpenedFile, WriteResult},
    },
    infrastructure::workspace,
};
use contextmd_core::{
    git::Mode,
    managed::{ManagedSpaces, Space},
    registry::{GitGrant, Grant, Registry},
    search::{RefreshStats, SearchRequest, SearchResponse},
    Error,
};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{AppHandle, Manager};

#[derive(Default)]
pub struct KnowledgeStore(Mutex<ManagedSpaces>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeSpaceInfo {
    pub id: String,
    pub root: String,
    pub git_status: String,
    pub git_mode: String,
    pub git_executable: Option<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeInfo {
    pub spaces: Vec<KnowledgeSpaceInfo>,
    pub version_spaces: Vec<KnowledgeSpaceInfo>,
    pub config_path: String,
    pub mcp_executable: String,
    pub mcp_available: bool,
    pub git_executable_hint: Option<String>,
}
#[derive(Serialize)]
pub struct IndexedResult {
    pub result: SearchResponse,
    pub paths: Vec<String>,
}

fn space_info(s: &Space) -> KnowledgeSpaceInfo {
    KnowledgeSpaceInfo {
        id: s.grant.id.clone(),
        root: s.grant.root.to_string_lossy().into_owned(),
        git_status: s.git_status().into(),
        git_executable: s
            .grant
            .git
            .as_ref()
            .map(|g| g.executable.to_string_lossy().into_owned()),
        git_mode: match s.grant.git.as_ref().map(|g| g.mode) {
            Some(Mode::Auto) => "auto",
            Some(Mode::Manual) => "manual",
            _ => "disabled",
        }
        .into(),
    }
}
fn git_grant(mode: Mode, executable: Option<PathBuf>) -> AppResult<Option<GitGrant>> {
    if mode == Mode::Disabled {
        return Ok(None);
    }
    let executable = executable
        .filter(|p| p.is_absolute() && p.is_file())
        .ok_or_else(|| AppError::new("git_executable", "请选择本机 Git 执行文件的绝对路径"))?;
    Ok(Some(GitGrant {
        mode,
        executable,
        initialize: mode == Mode::Auto,
        quiet_seconds: None,
    }))
}

pub fn error(e: Error, path: &Path) -> AppError {
    match e {
        Error::Conflict => AppError::conflict(path),
        Error::Unauthorized | Error::InvalidPath => AppError::forbidden(path),
        Error::TooLarge => AppError::new("file_too_large", "超过知识空间文档或配置大小限制"),
        other => AppError::new(
            other.code(),
            "知识空间操作失败，请检查权限、配置、目录或索引状态",
        ),
    }
}
fn registry(app: &AppHandle) -> AppResult<Registry> {
    let config = app
        .path()
        .app_config_dir()
        .map_err(|e| AppError::new("contextmd_config", e.to_string()))?
        .join("contextmd-mcp.json");
    let state = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::new("contextmd_state", e.to_string()))?
        .join("contextmd-state");
    Registry::new(config.clone(), state).map_err(|e| error(e, &config))
}
/// Treat install/config/data directories as app-owned, not document storage.
fn overlaps_app_directory(root: &Path, location: &Path) -> bool {
    let mut suffix = Vec::new();
    let mut existing = location;
    let mut canonical = loop {
        if let Ok(path) = existing.canonicalize() {
            break path;
        }
        let (Some(name), Some(parent)) = (existing.file_name(), existing.parent()) else {
            // Fail closed if the application directory cannot be resolved.
            return true;
        };
        suffix.push(name);
        existing = parent;
    };
    for component in suffix.into_iter().rev() {
        canonical.push(component);
    }
    canonical.starts_with(root) || root.starts_with(&canonical)
}
fn ensure_independent_root(app: &AppHandle, root: &Path) -> AppResult<()> {
    let root = root
        .canonicalize()
        .map_err(|e| AppError::io("无法解析知识空间目录", e))?;
    let config = app
        .path()
        .app_config_dir()
        .map_err(|e| AppError::new("contextmd_config", e.to_string()))?;
    let data = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::new("contextmd_state", e.to_string()))?;
    let exe = std::env::current_exe().map_err(|e| AppError::io("无法解析应用目录", e))?;
    let install = exe.parent().ok_or_else(|| AppError::forbidden(&root))?;
    if [config.as_path(), data.as_path(), install]
        .iter()
        .any(|p| overlaps_app_directory(&root, p))
    {
        return Err(AppError::new(
            "workspace_app_directory",
            "知识空间必须与应用安装、配置、缓存目录分离，以免升级或卸载影响文档",
        ));
    }
    Ok(())
}
impl KnowledgeStore {
    pub fn with_spaces<T>(
        &self,
        app: &AppHandle,
        f: impl FnOnce(&ManagedSpaces, &Registry) -> AppResult<T>,
    ) -> AppResult<T> {
        let r = registry(app)?;
        let mut spaces = self
            .0
            .lock()
            .map_err(|_| AppError::new("contextmd_lock", "知识空间锁不可用"))?;
        let config = match r.config() {
            Ok(c) => c,
            Err(e) => {
                spaces.clear();
                return Err(error(e, r.path()));
            }
        };
        for grant in &config.workspaces {
            if let Err(e) = ensure_independent_root(app, &grant.root) {
                spaces.clear();
                return Err(e);
            }
        }
        spaces.sync(config).map_err(|e| error(e, r.path()))?;
        f(&spaces, &r)
    }
    pub fn info(&self, app: &AppHandle) -> AppResult<KnowledgeInfo> {
        self.with_spaces(app, |spaces, r| {
            let executable = std::env::current_exe()
                .ok()
                .and_then(|p| {
                    p.parent().map(|p| {
                        p.join(if cfg!(windows) {
                            "contextmd-mcp.exe"
                        } else {
                            "contextmd-mcp"
                        })
                    })
                })
                .unwrap_or_else(|| PathBuf::from("contextmd-mcp"));
            Ok(KnowledgeInfo {
                spaces: spaces
                    .all()
                    .values()
                    .filter(|s| s.grant.ai_access)
                    .map(space_info)
                    .collect(),
                version_spaces: spaces.all().values().map(space_info).collect(),
                config_path: r.path().to_string_lossy().into_owned(),
                mcp_available: executable.is_file(),
                mcp_executable: executable.to_string_lossy().into_owned(),
                git_executable_hint: app
                    .path()
                    .resource_dir()
                    .ok()
                    .map(|p| p.join("git/cmd/git.exe"))
                    .filter(|p| cfg!(windows) && p.is_file())
                    .or_else(|| {
                        std::env::var_os("PATH").and_then(|paths| {
                            std::env::split_paths(&paths)
                                .map(|p| p.join(if cfg!(windows) { "git.exe" } else { "git" }))
                                .find(|p| p.is_absolute() && p.is_file())
                        })
                    })
                    .map(|p| p.to_string_lossy().into_owned()),
            })
        })
    }
    pub fn authorize(&self, app: &AppHandle, root: &Path) -> AppResult<Grant> {
        // Opening a folder is not sufficient consent for AI access. This
        // command is reached only from the explicit local authorization UI;
        // the directory must also have existing native filesystem permission.
        workspace::ensure_allowed(app, root)?;
        ensure_independent_root(app, root)?;
        let r = registry(app)?;
        let grant = r.authorize(root).map_err(|e| error(e, root))?;
        self.info(app)?;
        Ok(grant)
    }
    pub fn revoke(&self, app: &AppHandle, id: &str) -> AppResult<()> {
        let r = registry(app)?;
        r.revoke(id).map_err(|e| error(e, r.path()))?;
        self.info(app)?;
        Ok(())
    }
    pub fn set_git(
        &self,
        app: &AppHandle,
        id: &str,
        mode: Mode,
        executable: Option<PathBuf>,
    ) -> AppResult<KnowledgeInfo> {
        let r = registry(app)?;
        let grant = git_grant(mode, executable)?;
        r.set_git(id, grant).map_err(|e| error(e, r.path()))?;
        self.info(app)
    }
    pub fn set_workspace_git(
        &self,
        app: &AppHandle,
        root: &Path,
        mode: Mode,
        executable: Option<PathBuf>,
    ) -> AppResult<KnowledgeInfo> {
        workspace::ensure_allowed(app, root)?;
        ensure_independent_root(app, root)?;
        let r = registry(app)?;
        r.set_workspace_git(root, git_grant(mode, executable)?)
            .map_err(|e| error(e, root))?;
        self.info(app)
    }
    pub fn version_scoped<T>(
        &self,
        app: &AppHandle,
        id: &str,
        f: impl FnOnce(&Space) -> AppResult<T>,
    ) -> AppResult<T> {
        self.with_spaces(app, |spaces, _| {
            let space = spaces.get(id).map_err(|e| error(e, Path::new(id)))?;
            workspace::ensure_allowed(app, space.files.root())?;
            f(space)
        })
    }
    pub fn scoped<T>(
        &self,
        app: &AppHandle,
        id: &str,
        f: impl FnOnce(&Space) -> AppResult<T>,
    ) -> AppResult<T> {
        self.with_spaces(app, |spaces, _| {
            let space = spaces.get(id).map_err(|e| error(e, Path::new(id)))?;
            workspace::ensure_allowed(app, space.files.root())?;
            if !space.grant.ai_access {
                return Err(AppError::forbidden(space.files.root()));
            }
            f(space)
        })
    }
    pub fn search(
        &self,
        app: &AppHandle,
        id: &str,
        req: SearchRequest,
    ) -> AppResult<IndexedResult> {
        self.scoped(app, id, |space| {
            let result = space
                .index
                .search(&req)
                .map_err(|e| error(e, space.files.root()))?;
            let paths = result
                .hits
                .iter()
                .map(|hit| {
                    let mut target = space.files.root().to_path_buf();
                    target.extend(hit.path.split('/'));
                    target.to_string_lossy().into_owned()
                })
                .collect();
            Ok(IndexedResult { result, paths })
        })
    }
    pub fn rebuild(&self, app: &AppHandle, id: &str) -> AppResult<RefreshStats> {
        self.scoped(app, id, |space| {
            space
                .index
                .rebuild()
                .map_err(|e| error(e, space.files.root()))
        })
    }
    pub fn mutate<T>(
        &self,
        app: &AppHandle,
        paths: &[(&Path, bool)],
        f: impl FnOnce() -> AppResult<T>,
    ) -> AppResult<T> {
        self.with_spaces(app, |spaces, _| {
            let _guards = spaces
                .mutation_guards(paths)
                .map_err(|e| error(e, paths[0].0))?;
            f()
        })
    }
    pub fn read(&self, app: &AppHandle, path: &Path) -> AppResult<Option<OpenedFile>> {
        self.with_spaces(app, |spaces, _| {
            let Some((space, rel)) = spaces
                .containing_document(path)
                .map_err(|e| error(e, path))?
            else {
                return Ok(None);
            };
            workspace::ensure_allowed(app, path)?;
            workspace::authorize_document_context(app, path);
            let document = space.files.read_full(&rel).map_err(|e| error(e, path))?;
            let version = workspace::file_version(path, document.content.as_bytes())?;
            Ok(Some(OpenedFile {
                path: workspace::path_string(path),
                name: workspace::file_name(path),
                content: document.content,
                version,
            }))
        })
    }
    pub fn write(
        &self,
        app: &AppHandle,
        path: &Path,
        content: &str,
        expected: Option<&FileVersion>,
        force: bool,
    ) -> AppResult<Option<WriteResult>> {
        self.with_spaces(app, |spaces, _| {
            let Some((space, rel)) = spaces
                .containing_document(path)
                .map_err(|e| error(e, path))?
            else {
                return Ok(None);
            };
            workspace::ensure_write_allowed(app, path)?;
            if force {
                space.files.write_confirmed(&rel, content)
            } else {
                space
                    .files
                    .write(&rel, expected.map(|v| v.content_hash.as_str()), content)
            }
            .map_err(|e| error(e, path))?;
            // A failed index update cannot convert an already successful file
            // write to a conflict. Search worker reconciles dirty state.
            if space.grant.ai_access {
                let _ = space.index.refresh_written(&rel);
            }
            Ok(Some(WriteResult {
                path: workspace::path_string(path),
                version: workspace::file_version(path, content.as_bytes())?,
            }))
        })
    }
}
pub fn git_error() -> AppError {
    AppError::new(
        "git_unavailable",
        "Git 未启用、仓库不受管理、存在暂存/合并冲突或操作超时；请检查仓库及 index.lock 后重试",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_root_rejects_parent_and_descendants_of_app_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let app = base.join("app");
        let docs = base.join("docs");
        std::fs::create_dir(&app).unwrap();
        std::fs::create_dir(&docs).unwrap();
        assert!(overlaps_app_directory(&base, &app));
        assert!(overlaps_app_directory(&app, &app.join("missing/state")));
        assert!(overlaps_app_directory(&app.join("nested"), &app));
        assert!(!overlaps_app_directory(&docs, &app.join("missing/state")));
    }
}

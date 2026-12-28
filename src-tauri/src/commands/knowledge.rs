use super::blocking;
use crate::{
    domain::error::AppResult,
    infrastructure::knowledge::{git_error, IndexedResult, KnowledgeInfo, KnowledgeStore},
};
use contextmd_core::{
    git::Mode,
    registry::Grant,
    search::{RefreshStats, SearchRequest},
};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

#[tauri::command]
pub async fn knowledge_info(app: AppHandle) -> AppResult<KnowledgeInfo> {
    blocking(move || app.state::<KnowledgeStore>().info(&app)).await
}
#[tauri::command]
pub async fn knowledge_authorize(app: AppHandle, root: String) -> AppResult<Grant> {
    blocking(move || {
        app.state::<KnowledgeStore>()
            .authorize(&app, &PathBuf::from(root))
    })
    .await
}
#[tauri::command]
pub async fn knowledge_revoke(app: AppHandle, id: String) -> AppResult<()> {
    blocking(move || app.state::<KnowledgeStore>().revoke(&app, &id)).await
}
#[tauri::command]
pub async fn knowledge_search(
    app: AppHandle,
    id: String,
    request: SearchRequest,
) -> AppResult<IndexedResult> {
    blocking(move || app.state::<KnowledgeStore>().search(&app, &id, request)).await
}
#[tauri::command]
pub async fn knowledge_rebuild(app: AppHandle, id: String) -> AppResult<RefreshStats> {
    blocking(move || app.state::<KnowledgeStore>().rebuild(&app, &id)).await
}
#[tauri::command]
pub async fn knowledge_set_git(
    app: AppHandle,
    id: String,
    mode: Mode,
    executable: Option<String>,
) -> AppResult<KnowledgeInfo> {
    blocking(move || {
        app.state::<KnowledgeStore>()
            .set_git(&app, &id, mode, executable.map(PathBuf::from))
    })
    .await
}
#[tauri::command]
pub async fn knowledge_set_workspace_git(
    app: AppHandle,
    root: String,
    mode: Mode,
    executable: Option<String>,
) -> AppResult<KnowledgeInfo> {
    blocking(move || {
        app.state::<KnowledgeStore>().set_workspace_git(
            &app,
            &PathBuf::from(root),
            mode,
            executable.map(PathBuf::from),
        )
    })
    .await
}
#[tauri::command]
pub async fn knowledge_snapshot(app: AppHandle, id: String) -> AppResult<Option<String>> {
    blocking(move || {
        app.state::<KnowledgeStore>()
            .version_scoped(&app, &id, |s| {
                s.revisions
                    .as_ref()
                    .ok_or_else(git_error)?
                    .snapshot()
                    .map_err(|_| git_error())
            })
    })
    .await
}
#[tauri::command]
pub async fn knowledge_history(
    app: AppHandle,
    id: String,
    path: Option<String>,
) -> AppResult<String> {
    blocking(move || {
        app.state::<KnowledgeStore>()
            .version_scoped(&app, &id, |s| {
                s.revisions
                    .as_ref()
                    .ok_or_else(git_error)?
                    .history(path.as_deref(), 50)
                    .map_err(|_| git_error())
            })
    })
    .await
}
#[tauri::command]
pub async fn knowledge_version(
    app: AppHandle,
    id: String,
    path: String,
    commit: String,
) -> AppResult<String> {
    blocking(move || {
        app.state::<KnowledgeStore>()
            .version_scoped(&app, &id, |s| {
                s.revisions
                    .as_ref()
                    .ok_or_else(git_error)?
                    .historical(&commit, &path)
                    .map_err(|_| git_error())
            })
    })
    .await
}
#[tauri::command]
pub async fn knowledge_diff(
    app: AppHandle,
    id: String,
    path: String,
    old: String,
    new: String,
) -> AppResult<String> {
    blocking(move || {
        app.state::<KnowledgeStore>()
            .version_scoped(&app, &id, |s| {
                s.revisions
                    .as_ref()
                    .ok_or_else(git_error)?
                    .diff(&old, &new, &path)
                    .map_err(|_| git_error())
            })
    })
    .await
}

/// Capture the exact current disk revision before user confirmation. None is
/// create-only recovery of a deleted document, not a force overwrite.
#[tauri::command]
pub async fn knowledge_restore_revision(
    app: AppHandle,
    id: String,
    path: String,
) -> AppResult<Option<String>> {
    blocking(move || {
        app.state::<KnowledgeStore>()
            .version_scoped(&app, &id, |s| match s.files.read(&path, 1) {
                Ok(doc) => Ok(Some(doc.revision)),
                Err(contextmd_core::Error::NotFound) => Ok(None),
                Err(e) => Err(crate::infrastructure::knowledge::error(e, s.files.root())),
            })
    })
    .await
}
#[tauri::command]
pub async fn knowledge_restore(
    app: AppHandle,
    id: String,
    path: String,
    commit: String,
    expected: Option<String>,
) -> AppResult<Option<String>> {
    blocking(move || {
        app.state::<KnowledgeStore>()
            .version_scoped(&app, &id, |s| {
                let r = s.revisions.as_ref().ok_or_else(git_error)?;
                let commit =
                    r.restore(&commit, &path, expected.as_deref())
                        .map_err(|e| match e {
                            contextmd_core::git::GitError::Workspace(
                                contextmd_core::Error::Conflict,
                            ) => crate::domain::error::AppError::conflict(
                                &s.files.root().join(&path),
                            ),
                            _ => crate::domain::error::AppError::new(
                                "git_restore_failed",
                                "恢复未完成；请先检查磁盘文件和 Git 历史，避免重复覆盖",
                            ),
                        })?;
                if s.grant.ai_access {
                    let _ = s.index.refresh_written(&path);
                }
                Ok(commit)
            })
    })
    .await
}

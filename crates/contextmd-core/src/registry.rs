//! Shared explicit local workspace registry for desktop and MCP.
//! SPDX-License-Identifier: GPL-3.0-only
use crate::{git::Mode, Error, Result, Workspace};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub const MAX_CONFIG: u64 = 64 * 1024;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub state_dir: PathBuf,
    pub workspaces: Vec<Grant>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    /// Version tracking is distinct from explicit AI access. Existing grants retain access.
    #[serde(default = "default_ai_access")]
    pub ai_access: bool,
    pub id: String,
    pub root: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<GitGrant>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GitGrant {
    pub mode: Mode,
    pub executable: PathBuf,
    #[serde(default)]
    pub initialize: bool,
    pub quiet_seconds: Option<u64>,
}
fn default_ai_access() -> bool {
    true
}
impl Config {
    /// MCP and owner CLI document operations see only explicit AI grants.
    pub fn ai_only(mut self) -> Self {
        self.workspaces.retain(|grant| grant.ai_access);
        self
    }
    pub fn load(path: &Path) -> Result<Self> {
        let c = Self::read_config(path)?;
        c.validate()?;
        Ok(c)
    }
    /// MCP does not inspect or open a version-only workspace root.
    pub fn load_ai(path: &Path) -> Result<Self> {
        let c = Self::read_config(path)?.ai_only();
        c.validate()?;
        Ok(c)
    }
    fn read_config(path: &Path) -> Result<Self> {
        let metadata = fs::symlink_metadata(path)?;
        if !metadata.is_file() || crate::disallowed_link(&metadata) {
            return Err(Error::Unauthorized);
        }
        let mut bytes = Vec::new();
        crate::checked_file(path)?
            .take(MAX_CONFIG + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_CONFIG {
            return Err(Error::TooLarge);
        }
        let config: Self = serde_json::from_slice(&bytes).map_err(|_| Error::InvalidPath)?;
        Ok(config)
    }
    pub fn validate(&self) -> Result<()> {
        if !self.state_dir.is_absolute() || self.workspaces.len() > 100 {
            return Err(Error::InvalidPath);
        }
        let mut ids = BTreeSet::new();
        let mut roots: Vec<PathBuf> = Vec::new();
        for g in &self.workspaces {
            if g.id.is_empty()
                || g.id.chars().count() > 64
                || g.id.chars().any(char::is_control)
                || !g.root.is_absolute()
                || !ids.insert(&g.id)
            {
                return Err(Error::InvalidPath);
            }
            let ws = Workspace::open(&g.root, &self.state_dir)?;
            if roots
                .iter()
                .any(|p| p.starts_with(&ws.root) || ws.root.starts_with(p))
            {
                return Err(Error::InvalidPath);
            }
            roots.push(ws.root);
            if let Some(git) = &g.git {
                if !git.executable.is_absolute()
                    || git.quiet_seconds.is_some_and(|s| !(1..=300).contains(&s))
                {
                    return Err(Error::InvalidPath);
                }
            }
        }
        Ok(())
    }
}
/// User-authorized desktop registry. The MCP has read-only access to this file.
#[derive(Clone, Debug)]
pub struct Registry {
    path: PathBuf,
    state: PathBuf,
}
impl Registry {
    pub fn new(path: PathBuf, state: PathBuf) -> Result<Self> {
        if !path.is_absolute() || !state.is_absolute() {
            return Err(Error::InvalidPath);
        }
        Ok(Self { path, state })
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn config(&self) -> Result<Config> {
        match fs::symlink_metadata(&self.path) {
            Ok(m) if m.is_file() && !crate::disallowed_link(&m) => {
                let c = Config::load(&self.path)?;
                if c.state_dir == self.state {
                    Ok(c)
                } else {
                    Err(Error::Unauthorized)
                }
            }
            Ok(_) => Err(Error::Unauthorized),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config {
                state_dir: self.state.clone(),
                workspaces: vec![],
            }),
            Err(e) => Err(e.into()),
        }
    }

    fn update<T>(&self, f: impl FnOnce(&mut Config) -> Result<T>) -> Result<T> {
        let parent = self.path.parent().ok_or(Error::InvalidPath)?;
        fs::create_dir_all(parent)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.path.with_extension("lock"))?;
        lock.lock()?;
        let mut c = self.config()?;
        let result = f(&mut c)?;
        c.validate()?;
        // Registry can contain private paths. Never put it inside a knowledge space.
        let parent = parent.canonicalize()?;
        for grant in &c.workspaces {
            if parent.starts_with(grant.root.canonicalize()?) {
                return Err(Error::InvalidPath);
            }
        }
        let mut file = NamedTempFile::new_in(parent)?;
        let bytes = serde_json::to_vec_pretty(&c).map_err(|_| Error::InvalidPath)?;
        if bytes.len() as u64 > MAX_CONFIG {
            return Err(Error::TooLarge);
        }
        file.write_all(&bytes)?;
        file.as_file().sync_all()?;
        file.persist(&self.path).map_err(|e| Error::Io(e.error))?;
        #[cfg(unix)]
        fs::File::open(self.path.parent().ok_or(Error::InvalidPath)?)?.sync_all()?;
        Ok(result)
    }
    /// Create a private registry file without adding any workspace.
    pub fn initialize(&self) -> Result<()> {
        self.update(|_| Ok(()))
    }
    /// Call only after explicit user consent (not after merely opening a folder).
    pub fn authorize(&self, root: &Path) -> Result<Grant> {
        if crate::disallowed_link(&fs::symlink_metadata(root)?) {
            return Err(Error::Unauthorized);
        }
        let root = root.canonicalize()?;
        if !root.is_dir() {
            return Err(Error::InvalidPath);
        }
        self.update(|c| {
            if let Some(g) = c.workspaces.iter_mut().find(|g| g.root == root) {
                g.ai_access = true;
                return Ok(g.clone());
            }
            let text = root.to_str().ok_or(Error::InvalidPath)?;
            let id = format!("space-{}", &blake3::hash(text.as_bytes()).to_hex()[..16]);
            let grant = Grant {
                ai_access: true,
                id,
                root,
                git: None,
            };
            c.workspaces.push(grant.clone());
            Ok(grant)
        })
    }
    pub fn revoke(&self, id: &str) -> Result<()> {
        self.update(|c| {
            let g = c
                .workspaces
                .iter_mut()
                .find(|g| g.id == id && g.ai_access)
                .ok_or(Error::NotFound)?;
            g.ai_access = false;
            // Do not revoke independent local version management or delete history.
            c.workspaces.retain(|g| g.ai_access || g.git.is_some());
            Ok(())
        })
    }
    /// Desktop-only version configuration does not authorize MCP.
    /// Caller must have native permission for the selected root and explicit consent.
    pub fn set_workspace_git(&self, root: &Path, git: Option<GitGrant>) -> Result<()> {
        if crate::disallowed_link(&fs::symlink_metadata(root)?) {
            return Err(Error::Unauthorized);
        }
        let root = root.canonicalize()?;
        if !root.is_dir() {
            return Err(Error::InvalidPath);
        }
        self.update(|c| {
            if let Some(g) = c.workspaces.iter_mut().find(|g| g.root == root) {
                g.git = git;
            } else if let Some(git) = git {
                let text = root.to_str().ok_or(Error::InvalidPath)?;
                let id = format!("space-{}", &blake3::hash(text.as_bytes()).to_hex()[..16]);
                c.workspaces.push(Grant {
                    ai_access: false,
                    id,
                    root,
                    git: Some(git),
                });
            }
            c.workspaces.retain(|g| g.ai_access || g.git.is_some());
            Ok(())
        })
    }
    pub fn set_git(&self, id: &str, git: Option<GitGrant>) -> Result<()> {
        self.update(|c| {
            let g = c
                .workspaces
                .iter_mut()
                .find(|g| g.id == id)
                .ok_or(Error::NotFound)?;
            g.git = git;
            c.workspaces.retain(|g| g.ai_access || g.git.is_some());
            Ok(())
        })
    }
}

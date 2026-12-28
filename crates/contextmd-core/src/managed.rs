//! Shared workspace entry used by both clients. SPDX-License-Identifier: GPL-3.0-only
use crate::{
    git::{AutoWorker, Mode, Revisions},
    registry::{Config, Grant},
    search::WorkspaceIndex,
    Error, Result, Workspace,
};
use std::{collections::BTreeMap, path::Path, time::Duration};

pub struct Space {
    pub files: Workspace,
    pub index: WorkspaceIndex,
    pub grant: Grant,
    pub revisions: Option<Revisions>,
    auto_git: Option<AutoWorker>,
    git_error: bool,
}
impl Space {
    pub fn open(grant: Grant, state: &Path) -> Result<Self> {
        let files = Workspace::open(&grant.root, state)?;
        let mut revisions = None;
        let mut auto_git = None;
        let mut git_error = false;
        if let Some(g) = &grant.git {
            match Revisions::new(files.clone(), g.mode, g.executable.clone()) {
                Ok(r) => {
                    if g.mode == Mode::Auto {
                        // Explicit initialize flag is recorded by user configuration.
                        // A concurrent initializer may win; start_auto still validates ownership.
                        if g.initialize && !grant.root.join(".git").exists() {
                            let _ = r.initialize();
                        }
                        match r.start_auto(
                            Duration::from_secs(g.quiet_seconds.unwrap_or(30)),
                            Duration::from_secs(300),
                        ) {
                            Ok(w) => auto_git = Some(w),
                            Err(_) => git_error = true,
                        }
                    }
                    revisions = Some(r);
                }
                Err(_) => git_error = true,
            }
        }
        Ok(Self {
            index: WorkspaceIndex::new(files.clone()),
            files,
            grant,
            revisions,
            auto_git,
            git_error,
        })
    }
    pub fn git_status(&self) -> &'static str {
        if self.git_error {
            "blocked"
        } else if let Some(r) = &self.auto_git {
            r.status()
        } else if self
            .grant
            .git
            .as_ref()
            .is_some_and(|g| g.mode == Mode::Manual)
        {
            "manual"
        } else {
            "disabled"
        }
    }
    pub fn auto_enabled(&self) -> bool {
        self.grant
            .git
            .as_ref()
            .is_some_and(|g| g.mode == Mode::Auto)
    }
}

#[derive(Default)]
pub struct ManagedSpaces {
    config: Option<Config>,
    spaces: BTreeMap<String, Space>,
}
impl ManagedSpaces {
    pub fn sync(&mut self, c: Config) -> Result<()> {
        if self.config.as_ref() == Some(&c) {
            return Ok(());
        }
        // Fail closed on changes, release removed workers and indexes before replacement.
        self.clear();
        c.validate()?;
        let mut spaces = BTreeMap::new();
        for grant in &c.workspaces {
            let space = Space::open(grant.clone(), &c.state_dir)?;
            if spaces.insert(grant.id.clone(), space).is_some() {
                return Err(Error::InvalidPath);
            }
        }
        self.config = Some(c);
        self.spaces = spaces;
        Ok(())
    }
    pub fn clear(&mut self) {
        self.spaces.clear();
        self.config = None;
    }
    pub fn all(&self) -> &BTreeMap<String, Space> {
        &self.spaces
    }
    pub fn get(&self, id: &str) -> Result<&Space> {
        self.spaces.get(id).ok_or(Error::Unauthorized)
    }
    pub fn containing_document(&self, path: &Path) -> Result<Option<(&Space, String)>> {
        for s in self.spaces.values() {
            if let Some(rel) = s.files.relative_document(path)? {
                return Ok(Some((s, rel)));
            }
        }
        Ok(None)
    }
    /// Cooperating desktop file moves/renames/deletes/creates hold the same
    /// workspace OS lock as MCP edits. Protect the workspace root (or any
    /// ancestor containing it) from mutation until user revokes the grant.
    pub fn mutation_guards(&self, paths: &[(&Path, bool)]) -> Result<Vec<std::fs::File>> {
        let mut guards = Vec::new();
        for space in self.spaces.values() {
            let root = space.files.root();
            let mut related = false;
            for (path, destructive) in paths {
                let actual = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
                if *destructive && (root.starts_with(&actual) || root.starts_with(path)) {
                    return Err(Error::Unauthorized);
                }
                if actual.starts_with(root)
                    || path.starts_with(root)
                    || path
                        .ancestors()
                        .any(|p| p.canonicalize().is_ok_and(|a| a == root))
                {
                    related = true;
                }
            }
            if related {
                guards.push(space.files.exclusive()?);
            }
        }
        Ok(guards)
    }
}

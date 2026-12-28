//! Local owner-facing command-line interface. No remote services.
//! SPDX-License-Identifier: GPL-3.0-only
use contextmd_core::{
    git::Mode,
    managed::ManagedSpaces,
    registry::{Config, GitGrant, Registry},
    search::SearchRequest,
};
use serde::Serialize;
use serde_json::json;
use std::{
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
};

const HELP: &str = concat!(
    "ContextMD ",
    env!("CARGO_PKG_VERSION"),
    "
Usage: contextmd --config <absolute config.json> COMMAND

  init <absolute-state-dir>       Create an empty registry
  list                            List authorized spaces
  authorize <absolute-folder>     Authorize after interactive confirmation
  revoke <workspace-id>           Revoke after interactive confirmation
  search <workspace-id> <query>   Search bounded local Markdown
  read <workspace-id> <path>      Read bounded Markdown and revision
  rebuild <workspace-id>          Rebuild local index
  git <id> disabled               Disable Git management
  git <id> manual <absolute-git>  Inspect existing local Git history
  git <id> auto <absolute-git>    Enable managed local Git after confirmation
  snapshot <workspace-id>         Create a managed Git snapshot
  history <workspace-id> [path]   Print up to 50 history records
  mcp-config                      Print OpenCode V2 STDIO config
  --help                          Print this help

MCP requires an explicitly authorized registry. No automatic network access.
"
);
type CliResult<T> = Result<T, String>;
fn print<T: Serialize>(v: &T) -> CliResult<()> {
    let json = serde_json::to_string_pretty(v).map_err(|_| "serialization failed")?;
    println!("{json}");
    Ok(())
}
fn core<T>(r: contextmd_core::Result<T>) -> CliResult<T> {
    r.map_err(|e| e.code().into())
}
fn consent(prompt: &str) -> CliResult<()> {
    // The CLI authorization boundary is user-facing; piped/model input does
    // not grant workspace access. Administrative JSON edits are explicit.
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Err("interactive terminal confirmation required".into());
    }
    eprint!("{prompt}\nType yes to continue: ");
    io::stderr()
        .flush()
        .map_err(|_| "cannot display confirmation")?;
    let mut line = String::new();
    io::stdin()
        .read_line(&mut line)
        .map_err(|_| "cannot read confirmation")?;
    if line.trim() == "yes" {
        Ok(())
    } else {
        Err("cancelled".into())
    }
}
fn sibling_mcp() -> CliResult<PathBuf> {
    let mut name = "contextmd-mcp".to_string();
    if cfg!(windows) {
        name.push_str(".exe");
    }
    let exe = std::env::current_exe().map_err(|_| "cannot locate executable")?;
    let sidecar = exe.parent().ok_or("invalid executable path")?.join(name);
    if !sidecar.is_file() {
        return Err("contextmd-mcp executable not found next to contextmd".into());
    }
    Ok(sidecar)
}
fn run(a: &[String]) -> CliResult<()> {
    if a.is_empty() || a == ["--help"] || a == ["-h"] {
        print!("{HELP}");
        return Ok(());
    }
    if a == ["--version"] {
        println!("contextmd {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if a.len() < 3 || a[0] != "--config" {
        return Err("expected --config <absolute path> COMMAND; see --help".into());
    }
    let cfg = PathBuf::from(&a[1]);
    if !cfg.is_absolute() {
        return Err("config path must be absolute".into());
    }
    let args = &a[2..];
    if let [cmd, state] = args {
        if cmd == "init" {
            if cfg.exists() {
                return Err("registry already exists; not overwritten".into());
            }
            let r = core(Registry::new(cfg.clone(), PathBuf::from(state)))?;
            core(r.initialize())?;
            return print(&json!({"config":cfg,"state_dir":state,"workspaces":[]}));
        }
    }
    let config = core(Config::load(&cfg))?;
    let registry = core(Registry::new(cfg.clone(), config.state_dir.clone()))?;
    match args {
        [cmd] if cmd == "list" => print(&config.clone().ai_only().workspaces),
        [cmd, root] if cmd == "authorize" => {
            let path = Path::new(root);
            if !path.is_absolute() {
                return Err("workspace path must be absolute".into());
            }
            let actual = path
                .canonicalize()
                .map_err(|_| "workspace path not found")?;
            consent(&format!(
                "Authorize local AI read/write access to Markdown under {}?",
                actual.display()
            ))?;
            print(&core(registry.authorize(&actual))?)
        }
        [cmd, id] if cmd == "revoke" => {
            consent(&format!("Revoke workspace {id}? Files are not deleted."))?;
            core(registry.revoke(id))?;
            print(&json!({"revoked":id}))
        }
        [cmd, id, mode] if cmd == "git" && mode == "disabled" => {
            core(registry.set_git(id, None))?;
            print(&json!({"id":id,"git":"disabled"}))
        }
        [cmd, id, mode, exe] if cmd == "git" && matches!(mode.as_str(), "auto" | "manual") => {
            let executable = PathBuf::from(exe);
            if !executable.is_absolute() || !executable.is_file() {
                return Err("Git must be an existing absolute executable path".into());
            }
            let mode = if mode == "auto" {
                Mode::Auto
            } else {
                Mode::Manual
            };
            if mode == Mode::Auto {
                consent(&format!("Allow local-only automatic Git archives for {id}, initializing a new managed repository only if none exists?"))?;
            }
            core(registry.set_git(
                id,
                Some(GitGrant {
                    mode,
                    executable,
                    initialize: mode == Mode::Auto,
                    quiet_seconds: None,
                }),
            ))?;
            print(&json!({"id":id,"git":mode}))
        }
        [cmd] if cmd == "mcp-config" => {
            let executable = sibling_mcp()?;
            print(
                &json!({"mcp":{"servers":{"contextmd":{"type":"local","protocol":"legacy","command":[executable,"--config",cfg]}}}}),
            )
        }
        _ => {
            let mut spaces = ManagedSpaces::default();
            core(spaces.sync(config.ai_only()))?;
            match args {
                [cmd, id, query] if cmd == "search" => {
                    let s = core(spaces.get(id))?;
                    print(&core(s.index.search(&SearchRequest {
                        query: query.clone(),
                        directory: None,
                        tag: None,
                        phrase: false,
                        limit: 20,
                    }))?)
                }
                [cmd, id, path] if cmd == "read" => {
                    let s = core(spaces.get(id))?;
                    print(&core(s.files.read(path, contextmd_core::MAX_READ_CHARS))?)
                }
                [cmd, id] if cmd == "rebuild" => {
                    let s = core(spaces.get(id))?;
                    print(&core(s.index.rebuild())?)
                }
                [cmd, id] if cmd == "snapshot" => {
                    let s = core(spaces.get(id))?;
                    let git = s.revisions.as_ref().ok_or("Git not enabled")?;
                    let commit = git
                        .snapshot()
                        .map_err(|e| format!("Git snapshot failed: {e:?}"))?;
                    print(&json!({"commit":commit}))
                }
                [cmd, id, rest @ ..] if cmd == "history" && rest.len() <= 1 => {
                    let s = core(spaces.get(id))?;
                    let git = s.revisions.as_ref().ok_or("Git not enabled")?;
                    let history = git
                        .history(rest.first().map(String::as_str), 50)
                        .map_err(|e| format!("Git history failed: {e:?}"))?;
                    print!("{history}");
                    Ok(())
                }
                _ => Err("invalid command; see --help".into()),
            }
        }
    }
}
fn main() {
    if let Err(e) = run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("contextmd: {e}");
        std::process::exit(1);
    }
}

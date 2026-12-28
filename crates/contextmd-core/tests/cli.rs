use contextmd_core::registry::{Config, Registry};
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};
#[test]
fn actual_cli_uses_registry_and_requires_interactive_permission() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("知识");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("需求.md"), "# 决策\n离线文档").unwrap();
    let config = temp.path().join("config.json");
    let state = temp.path().join("state");
    fn cli(config: &Path, args: &[&str]) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_contextmd"))
            .arg("--config")
            .arg(config)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }
    assert!(cli(&config, &["init", state.to_str().unwrap()])
        .status
        .success());
    assert!(!cli(&config, &["init", state.to_str().unwrap()])
        .status
        .success());
    assert_eq!(Config::load(&config).unwrap().workspaces.len(), 0);
    assert!(!cli(&config, &["authorize", root.to_str().unwrap()])
        .status
        .success());
    assert_eq!(Config::load(&config).unwrap().workspaces.len(), 0);
    let registry = Registry::new(config.clone(), state).unwrap();
    let grant = registry.authorize(&root).unwrap();
    let list = cli(&config, &["list"]);
    assert!(list.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&list.stdout).unwrap()[0]["id"],
        grant.id
    );
    let result = cli(&config, &["read", &grant.id, "需求.md"]);
    assert!(result.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&result.stdout).unwrap()["content"],
        "# 决策\n离线文档"
    );
    let result = cli(&config, &["search", &grant.id, "离线"]);
    assert!(result.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&result.stdout).unwrap()["hits"][0]["path"],
        "需求.md"
    );
    let result = cli(&config, &["mcp-config"]);
    assert!(result.status.success());
    let v: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert!(v["mcp"]["servers"]["contextmd"]["command"][0]
        .as_str()
        .unwrap()
        .contains("contextmd-mcp"));
    assert!(!cli(&config, &["revoke", &grant.id]).status.success());
    assert_eq!(registry.config().unwrap().workspaces.len(), 1);
}

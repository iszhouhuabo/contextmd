#!/usr/bin/env python3
"""Fail on mismatched ContextMD package metadata. No network or signing actions."""
import json
import pathlib
import tomllib

root = pathlib.Path(__file__).resolve().parents[1]
def load_json(path):
    return json.loads((root/path).read_text(encoding="utf-8"))
def load_toml(path):
    return tomllib.loads((root/path).read_text(encoding="utf-8"))

package = load_json("package.json")
lock = load_json("package-lock.json")
tauri = load_json("src-tauri/tauri.conf.json")
desktop = load_toml("src-tauri/Cargo.toml")["package"]
core = load_toml("crates/contextmd-core/Cargo.toml")["package"]
versions = {
    "npm": package["version"],
    "npm lock": lock["version"],
    "npm root lock": lock["packages"][""]["version"],
    "Tauri": tauri["version"],
    "desktop Cargo": desktop["version"],
    "core Cargo": core["version"],
}
for lock_path in ("src-tauri/Cargo.lock", "crates/contextmd-core/Cargo.lock"):
    for entry in load_toml(lock_path)["package"]:
        if entry["name"] in ("contextmd-desktop", "contextmd-core"):
            versions[f"{lock_path}:{entry['name']}"] = entry["version"]
for source, version in versions.items():
    print(source, version)
if len(set(versions.values())) != 1 or len(versions) != 9:
    raise SystemExit("inconsistent or incomplete version metadata")
if tauri["identifier"] != "io.contextmd.app":
    raise SystemExit("application identifier changed")
if "updater" in tauri.get("plugins", {}):
    raise SystemExit("unexpected automatic updater configuration")
print("Metadata consistent; application identity retained; updater absent.")

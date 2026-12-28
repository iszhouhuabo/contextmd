//! Compatibility for Cargo 1.100's nested build output layout.
//! Tauri 2.6.3's tauri-build resolves its target directory with three
//! OUT_DIR parents, valid for the pre-1.100 layout. Adapt the build invocation
//! without modifying or replacing Tauri (and keep Cargo's real output intact).
//! SPDX-License-Identifier: GPL-3.0-only
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

fn copy_outputs(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_outputs(&entry.path(), &dest)?;
        } else if entry.file_type()?.is_file() {
            fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}
fn old_layout_alias(out: &Path) -> Option<PathBuf> {
    let hash = out.parent()?;
    let package = hash.parent()?;
    let build = package.parent()?;
    if out.file_name()? != "out" || build.file_name()? != "build" {
        return None;
    }
    let package = package.file_name()?.to_str()?;
    let hash = hash.file_name()?.to_str()?;
    // Only the known nested Cargo package/hash layout. Do not redirect a
    // custom user directory or an older conventional layout.
    if package != env!("CARGO_PKG_NAME")
        || hash.len() < 8
        || !hash.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    Some(build.join(format!("{package}-{hash}")).join("out"))
}
fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    if let Some(alias) = old_layout_alias(&out) {
        fs::create_dir_all(&alias).expect("create compatible Tauri build output");
        // All generated files stay in the build directory. Alias is an
        // ordinary private directory, not a symlink requiring Windows admin.
        env::set_var("OUT_DIR", &alias);
        let result = tauri_build::try_build(tauri_build::Attributes::default());
        env::set_var("OUT_DIR", &out);
        result.expect("Tauri build configuration");
        copy_outputs(&alias, &out).expect("copy Tauri generated files to Cargo OUT_DIR");
        if env::var("TARGET").is_ok_and(|t| t == "x86_64-pc-windows-gnu") {
            if let Some(profile) = out.ancestors().nth(4) {
                // Tauri 2.6.3 also looks for the old WebView2 dependency
                // layout. Only copy its actual build output, if present.
                let nested = profile.join("build/webview2-com-sys");
                if let Ok(entries) = fs::read_dir(nested) {
                    for entry in entries.flatten() {
                        let dll = entry.path().join("out/x64/WebView2Loader.dll");
                        if dll.is_file() {
                            fs::copy(dll, profile.join("WebView2Loader.dll"))
                                .expect("copy WebView2 loader");
                            break;
                        }
                    }
                }
            }
        }
    } else {
        tauri_build::build();
    }
}

//! Finds the CLIs the user already installed.
//!
//! On Windows an npm install puts a `.cmd` launcher on PATH. We look past it to
//! the real `.exe`, so stdin and process killing work. Approach learned from
//! T3 Code's ClaudeExecutable.ts (MIT, T3 Tools Inc.).
use anyhow::{bail, Result};
use std::env;
use std::path::{Path, PathBuf};

pub fn claude() -> Result<PathBuf> {
    find(
        "claude",
        "PLANFORGE_CLAUDE",
        &["node_modules/@anthropic-ai/claude-code/bin/claude.exe"],
    )
}

pub fn opencode() -> Result<PathBuf> {
    find(
        "opencode",
        "PLANFORGE_OPENCODE",
        &[
            "node_modules/opencode-ai/bin/opencode.exe",
            "node_modules/opencode-ai/node_modules/opencode-windows-x64/bin/opencode.exe",
            "node_modules/opencode-windows-x64/bin/opencode.exe",
        ],
    )
}

pub fn codex() -> Result<PathBuf> {
    find(
        "codex",
        "PLANFORGE_CODEX",
        &[
            "node_modules/@openai/codex/node_modules/@openai/codex-win32-x64/vendor/x86_64-pc-windows-msvc/bin/codex.exe",
            "node_modules/@openai/codex-win32-x64/vendor/x86_64-pc-windows-msvc/bin/codex.exe",
        ],
    )
}

fn find(name: &str, override_var: &str, npm_entries: &[&str]) -> Result<PathBuf> {
    if let Some(path) = env::var_os(override_var) {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Ok(path);
        }
        bail!(
            "{override_var} points to {}, which does not exist",
            path.display()
        );
    }
    let mut dirs: Vec<PathBuf> = env::var_os("PATH")
        .map(|p| env::split_paths(&p).collect())
        .unwrap_or_default();
    // Native installers use this folder, which a running desktop app may not have on PATH yet.
    if let Some(home) = env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
        dirs.push(Path::new(&home).join(".local").join("bin"));
    }
    match search(&dirs, name, npm_entries, cfg!(windows)) {
        Some(path) => Ok(path),
        None => bail!("{name} is not installed or not on PATH"),
    }
}

fn search(dirs: &[PathBuf], name: &str, npm_entries: &[&str], windows: bool) -> Option<PathBuf> {
    for dir in dirs {
        if !windows {
            let path = dir.join(name);
            if path.is_file() {
                return Some(path);
            }
            continue;
        }
        let exe = dir.join(format!("{name}.exe"));
        if exe.is_file() {
            return Some(exe);
        }
        let shim = dir.join(format!("{name}.cmd"));
        if shim.is_file() {
            let real = npm_entries
                .iter()
                .map(|entry| dir.join(entry))
                .find(|p| p.is_file());
            return Some(real.unwrap_or(shim));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn windows_npm_launcher_resolves_to_the_real_exe() {
        let dir = tempfile::tempdir().unwrap();
        let entry = "node_modules/@anthropic-ai/claude-code/bin/claude.exe";
        fs::write(dir.path().join("claude.cmd"), "").unwrap();
        let dirs = [dir.path().to_path_buf()];
        assert_eq!(
            search(&dirs, "claude", &[entry], true),
            Some(dir.path().join("claude.cmd"))
        );

        fs::create_dir_all(dir.path().join(entry).parent().unwrap()).unwrap();
        fs::write(dir.path().join(entry), "").unwrap();
        assert_eq!(
            search(&dirs, "claude", &[entry], true),
            Some(dir.path().join(entry))
        );
    }
}

//! Each run works on its own branch in its own worktree, away from the user's files.
use crate::process;
use anyhow::{bail, Result};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir).args(args);
    let out = process::run(cmd, "", Duration::from_secs(120))?;
    if !out.success {
        bail!("git {} failed: {}", args.join(" "), out.stderr.trim());
    }
    Ok(out.stdout)
}

pub fn root(dir: &Path) -> Result<PathBuf> {
    Ok(PathBuf::from(
        git(dir, &["rev-parse", "--show-toplevel"])?.trim(),
    ))
}

pub fn has_uncommitted_changes(repo: &Path) -> Result<bool> {
    Ok(!git(repo, &["status", "--porcelain"])?.trim().is_empty())
}

pub fn add_worktree(repo: &Path, path: &Path, branch: &str) -> Result<()> {
    git(
        repo,
        &[
            "worktree",
            "add",
            "-b",
            branch,
            &path.to_string_lossy(),
            "HEAD",
        ],
    )
    .map(drop)
}

/// Everything changed since the last commit, new files included.
pub fn staged_diff(worktree: &Path) -> Result<String> {
    git(worktree, &["add", "-A"])?;
    git(
        worktree,
        &["diff", "--cached", "--no-ext-diff", "--no-color"],
    )
}

pub fn commit(worktree: &Path, message: &str) -> Result<()> {
    git(worktree, &["commit", "-m", message]).map(drop)
}

//! Each run works on its own branch in its own worktree, away from the user's files.
use crate::process;
use anyhow::{bail, Result};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let mut cmd = Command::new("git");
    // A password prompt would wait unseen until the time limit.
    cmd.current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(args);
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

/// One line per changed or new file, ignored files left out.
pub fn changes(repo: &Path) -> Result<String> {
    git(repo, &["status", "--porcelain"])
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

/// The commit a run starts from.
pub fn head(repo: &Path) -> Result<String> {
    Ok(git(repo, &["rev-parse", "HEAD"])?.trim().to_owned())
}

/// The checked-out branch, or `None` when HEAD is detached.
pub fn current_branch(repo: &Path) -> Result<Option<String>> {
    let name = git(repo, &["branch", "--show-current"])?.trim().to_owned();
    Ok((!name.is_empty()).then_some(name))
}

/// Committed changes since `base`.
pub fn diff_since(worktree: &Path, base: &str) -> Result<String> {
    git(
        worktree,
        &["diff", "--no-ext-diff", "--no-color", base, "HEAD"],
    )
}

pub fn has_origin(repo: &Path) -> Result<bool> {
    Ok(git(repo, &["remote"])?.lines().any(|name| name == "origin"))
}

/// Pushes one branch under the same name. Never forced.
pub fn push(repo: &Path, branch: &str) -> Result<()> {
    let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
    git(repo, &["push", "origin", &refspec]).map(drop)
}

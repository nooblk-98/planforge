//! Each run works on its own branch in its own worktree, away from the user's files.
use crate::{locate, process};
use anyhow::{bail, Result};
use std::fs;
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
        let verb = args
            .iter()
            .find(|a| !a.starts_with('-') && !a.contains('='));
        bail!(
            "git {} failed: {}",
            verb.copied().unwrap_or(""),
            reason(&out.stderr)
        );
    }
    Ok(out.stdout)
}

/// The lines of git's complaint that say what went wrong, without its warnings.
fn reason(stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .filter(|l| !l.starts_with("warning:") && !l.trim().is_empty())
        .collect();
    let serious: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|l| l.starts_with("fatal:") || l.starts_with("error:"))
        .collect();
    let shown = if serious.is_empty() { &lines } else { &serious };
    process::tail(&shown[..shown.len().min(3)].join("\n"), 400)
}

pub fn root(dir: &Path) -> Result<PathBuf> {
    Ok(PathBuf::from(
        git(dir, &["rev-parse", "--show-toplevel"])?.trim(),
    ))
}

/// The files of the repository that git does not ignore, for naming one in a message.
pub fn files(dir: &Path) -> Result<Vec<String>> {
    let list = git(
        dir,
        &["ls-files", "--cached", "--others", "--exclude-standard"],
    )?;
    Ok(list.lines().take(5000).map(str::to_owned).collect())
}

/// Left out of the first commit when the folder has no `.gitignore` of its own.
const IGNORE: &str =
    "# Added by PlanForge\n.env\n.env.*\n*.pem\n*.key\nnode_modules/\ntarget/\ndist/\nbuild/\n\
.venv/\nvenv/\n__pycache__/\n";

/// The repository to use for the folder the user chose, or `None` when the folder first
/// needs one of its own. Errors for a folder that must never be a project.
pub fn usable(dir: &Path) -> Result<Option<PathBuf>> {
    if locate::off_limits(dir) {
        bail!(
            "PlanForge does not work in your home folder, Documents, Desktop, Downloads, a drive or a \
             system folder. Make a folder for the project and choose that."
        );
    }
    let Ok(found) = root(dir) else {
        return Ok(None);
    };
    let chosen = found.canonicalize()? == dir.canonicalize()?;
    // A repository higher up counts only when it is a real project: never Documents or
    // the home folder, and not one that has no commit yet.
    let real = git(&found, &["rev-parse", "--verify", "-q", "HEAD"]).is_ok()
        && (chosen || !locate::off_limits(&found));
    Ok(real.then_some(found))
}

const MAX_FILES: usize = 5_000;
const MAX_BYTES: u64 = 500_000_000;

/// Makes a folder ready: `git init` and a first commit of its own files, so each run can
/// work on its own copy. Returns the repository's root. Call only after the user agrees.
/// Nothing outside the chosen folder is touched, and a failure leaves no trace.
pub fn prepare(dir: &Path) -> Result<PathBuf> {
    if let Some(found) = usable(dir)? {
        return Ok(found);
    }
    let new_repo = !dir.join(".git").exists();
    let ignore = dir.join(".gitignore");
    let new_ignore = !ignore.exists();
    let result = first_commit(dir);
    if result.is_err() {
        if new_repo {
            let _ = fs::remove_dir_all(dir.join(".git"));
        }
        if new_ignore {
            let _ = fs::remove_file(ignore);
        }
    }
    result
}

fn first_commit(dir: &Path) -> Result<PathBuf> {
    git(dir, &["init", "-q"])?;
    let ignore = dir.join(".gitignore");
    if !ignore.exists() {
        fs::write(ignore, IGNORE)?;
    }
    // What `add` would take, checked before it copies anything into the repository.
    let list = git(dir, &["ls-files", "-z", "--others", "--exclude-standard"])?;
    let files: Vec<&str> = list.split_terminator('\0').collect();
    let bytes: u64 = files
        .iter()
        .filter_map(|f| fs::symlink_metadata(dir.join(f)).ok())
        .map(|m| m.len())
        .sum();
    if files.len() > MAX_FILES || bytes > MAX_BYTES {
        bail!(
            "this folder is too large to set up: {} files, {} MB. Choose the project's own folder, \
             or add a .gitignore for what is not source code.",
            files.len(),
            bytes / 1_000_000
        );
    }
    // Commits need a name. Set one for this repository only, when the user has none.
    for (key, value) in [
        ("user.name", "PlanForge"),
        ("user.email", "planforge@localhost"),
    ] {
        if git(dir, &["config", key]).is_err() {
            git(dir, &["config", key, value])?;
        }
    }
    git(dir, &["-c", "core.safecrlf=false", "add", "-A"])?;
    git(
        dir,
        &["commit", "-q", "--allow-empty", "-m", "Start of project"],
    )?;
    root(dir)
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

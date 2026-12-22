//! Sends a finished run to `origin`. Call only after the user says yes. Nothing here merges.
use crate::{git, process};
use anyhow::Result;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// What the publish agent wrote for the pull request.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Draft {
    pub title: String,
    pub body: String,
}

pub enum Published {
    PullRequest(String),
    /// The branch is on `origin`, but no pull request could be opened.
    PushedOnly(String),
}

/// Pushes the run's branch and nothing else.
pub fn push(repo: &Path, branch: &str) -> Result<()> {
    git::push(repo, branch)
}

/// Pushes the run's branch, then opens a pull request with the user's `gh`.
pub fn publish(repo: &Path, branch: &str, base: Option<&str>, draft: &Draft) -> Result<Published> {
    git::push(repo, branch)?;
    let mut cmd = Command::new("gh");
    let title = draft.title.split_whitespace().collect::<Vec<_>>().join(" ");
    cmd.current_dir(repo)
        .env("GH_PROMPT_DISABLED", "1")
        .args(["pr", "create", "--head", branch, "--title", &title])
        .args(["--body-file", "-"]);
    if let Some(base) = base {
        cmd.args(["--base", base]);
    }
    Ok(
        match process::run(cmd, &draft.body, Duration::from_secs(120)) {
            Ok(out) if out.success => Published::PullRequest(out.stdout.trim().to_owned()),
            Ok(out) => Published::PushedOnly(process::tail(out.stderr.trim(), 2000)),
            Err(error) => Published::PushedOnly(format!("{error:#}")),
        },
    )
}

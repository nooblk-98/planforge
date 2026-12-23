//! Sends the user's work to `origin`. Call only after they say yes. Nothing here merges.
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
    /// The branch already had an open pull request, which now has the new commits.
    Updated(String),
    /// The branch is on `origin`, but no pull request could be opened.
    PushedOnly(String),
}

/// Pushes the branch the user is on and nothing else.
pub fn push(repo: &Path, branch: &str) -> Result<()> {
    git::push(repo, branch)
}

/// Opens a pull request with the user's `gh` for what is on `branch`, and says which
/// branch was pushed. From the main branch, a feature branch is made for it first.
pub fn publish(repo: &Path, branch: &str, draft: &Draft) -> Result<(String, Published)> {
    let base = git::default_branch(repo)?;
    let head = match &base {
        Some(base) if base == branch => git::branch_here(repo, &feature_name(&draft.title))?,
        _ => branch.to_owned(),
    };
    git::push(repo, &head)?;
    // An empty `origin` has no main branch to open a pull request against.
    let Some(base) = base else {
        let why = "origin has no main branch yet".to_owned();
        return Ok((head, Published::PushedOnly(why)));
    };
    let mut cmd = Command::new("gh");
    let title = draft.title.split_whitespace().collect::<Vec<_>>().join(" ");
    cmd.current_dir(repo)
        .env("GH_PROMPT_DISABLED", "1")
        .args(["pr", "create", "--head", &head, "--base", &base])
        .args(["--title", &title, "--body-file", "-"]);
    let published = match process::run(cmd, &draft.body, Duration::from_secs(120)) {
        Ok(out) if out.success => Published::PullRequest(out.stdout.trim().to_owned()),
        Ok(out) => match open_already(&out.stderr) {
            Some(url) => Published::Updated(url),
            None => Published::PushedOnly(process::tail(out.stderr.trim(), 2000)),
        },
        Err(error) => Published::PushedOnly(format!("{error:#}")),
    };
    Ok((head, published))
}

/// The address `gh` names when the branch has an open pull request.
fn open_already(said: &str) -> Option<String> {
    let (_, after) = said.split_once("already exists")?;
    after
        .split_whitespace()
        .find(|word| word.starts_with("https://"))
        .map(str::to_owned)
}

/// `feature/add-hello`, from the pull request's title. The title is a model's, so only
/// letters and digits of it are used.
fn feature_name(title: &str) -> String {
    let words: Vec<String> = title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(6)
        .map(str::to_ascii_lowercase)
        .collect();
    if words.is_empty() {
        "feature/change".into()
    } else {
        format!("feature/{}", words.join("-"))
    }
}

#[cfg(test)]
mod tests {
    use super::{feature_name, open_already};

    #[test]
    fn finds_the_pull_request_that_is_open() {
        let said = "a pull request for branch \"x\" into branch \"main\" already exists:\nhttps://github.com/a/b/pull/7\n";
        assert_eq!(
            open_already(said).as_deref(),
            Some("https://github.com/a/b/pull/7")
        );
        assert_eq!(open_already("no access to https://github.com/a/b"), None);
    }

    #[test]
    fn names_a_branch_after_the_title() {
        assert_eq!(
            feature_name("Add /health: check!"),
            "feature/add-health-check"
        );
        assert_eq!(feature_name("--"), "feature/change");
    }
}

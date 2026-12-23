//! Each run works in its own worktree, away from the user's files, and lands on the branch
//! the user has checked out.
use crate::{locate, memory, process};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// Where the history of a folder without git is kept: in XForge's own data, so
/// nothing is added to the folder itself.
fn shadow_path(dir: &Path) -> PathBuf {
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    memory::data_dir()
        .join("folders")
        .join(format!("{}.git", memory::project_key(&dir)))
}

fn shadow_of(dir: &Path) -> Option<PathBuf> {
    if dir.join(".git").exists() {
        return None;
    }
    let shadow = shadow_path(dir);
    shadow.join("HEAD").is_file().then_some(shadow)
}

/// A folder the user never set up git in. XForge tracks it from outside.
pub fn is_plain(dir: &Path) -> bool {
    shadow_of(dir).is_some()
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    git_with(dir, None, args)
}

/// Another program that has the repository open, such as an editor, holds git's index for a
/// moment. Git then does nothing at all, so the same command is tried again.
fn git_with(dir: &Path, index: Option<&Path>, args: &[&str]) -> Result<String> {
    let mut tries = 0;
    loop {
        match git_once(dir, index, args) {
            Err(error) if tries < 15 && format!("{error}").contains("index.lock") => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(200));
            }
            result => return result,
        }
    }
}

fn git_once(dir: &Path, index: Option<&Path>, args: &[&str]) -> Result<String> {
    let mut cmd = Command::new("git");
    // A password prompt would wait unseen until the time limit.
    cmd.current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        // Only looking, such as `status`, must not lock out a merge that runs beside it.
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .args(args);
    if let Some(index) = index {
        cmd.env("GIT_INDEX_FILE", index);
    }
    if let Some(shadow) = shadow_of(dir) {
        cmd.env("GIT_DIR", shadow);
        // A new worktree has its own folder, so this one must not be passed on to it.
        if args.first() != Some(&"worktree") {
            cmd.env("GIT_WORK_TREE", dir);
        }
    }
    let out = process::run(cmd, "", Duration::from_secs(120))?;
    if !out.success {
        let verb = args
            .iter()
            .find(|a| !a.starts_with('-') && !a.contains('='));
        // A merge says what clashed on standard output.
        let why = match reason(&out.stderr) {
            why if why.is_empty() => reason(&out.stdout),
            why => why,
        };
        bail!("git {} failed: {why}", verb.copied().unwrap_or(""));
    }
    Ok(out.stdout)
}

/// The lines of git's complaint that say what went wrong, without its warnings.
fn reason(stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .filter(|l| !l.starts_with("warning:") && !l.trim().is_empty())
        .collect();
    // Git names the files a complaint is about on indented lines below it.
    let serious: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|l| {
            ["fatal:", "error:", "CONFLICT", " ! [", "\t"]
                .iter()
                .any(|p| l.starts_with(p))
        })
        .collect();
    let shown = if serious.is_empty() { &lines } else { &serious };
    process::tail(&shown[..shown.len().min(8)].join("\n"), 600)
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
    "# Added by XForge\n.env\n.env.*\n*.pem\n*.key\nnode_modules/\ntarget/\ndist/\nbuild/\n\
.venv/\nvenv/\n__pycache__/\n";

/// The repository to use for the folder the user chose, or `None` when it has to be
/// set up first with `prepare`. Errors for a folder that must never be a project.
pub fn usable(dir: &Path) -> Result<Option<PathBuf>> {
    if locate::off_limits(dir) {
        bail!(
            "XForge does not work in your home folder, Documents, Desktop, Downloads, a drive or a \
             system folder. Make a folder for the project and choose that."
        );
    }
    let has_commit = |d: &Path| git(d, &["rev-parse", "--verify", "-q", "HEAD"]).is_ok();
    if dir.join(".git").exists() || shadow_of(dir).is_some() {
        return has_commit(dir).then(|| root(dir)).transpose();
    }
    // A repository higher up counts only when it is a real project: never Documents or
    // the home folder, and not one that has no commit yet.
    Ok(root(dir)
        .ok()
        .filter(|found| !locate::off_limits(found) && has_commit(found)))
}

/// Whether the user's own repository has no commit yet, so setting it up makes one.
pub fn is_unborn(dir: &Path) -> bool {
    dir.join(".git").exists() && git(dir, &["rev-parse", "--verify", "-q", "HEAD"]).is_err()
}

const MAX_FILES: usize = 5_000;
const MAX_BYTES: u64 = 500_000_000;

/// Makes a folder ready, so each run can work on its own copy, and returns the root to
/// use. A folder without git stays that way: its history is kept in XForge's data.
/// Nothing outside the chosen folder is read, and a failure leaves no trace.
pub fn prepare(dir: &Path) -> Result<PathBuf> {
    if let Some(found) = usable(dir)? {
        return Ok(found);
    }
    let own = dir.join(".git").exists();
    let shadow = shadow_path(dir);
    let result = first_commit(dir, (!own).then_some(shadow.as_path()));
    if result.is_err() && !own {
        let _ = fs::remove_dir_all(&shadow);
    }
    result
}

fn first_commit(dir: &Path, shadow: Option<&Path>) -> Result<PathBuf> {
    if let Some(shadow) = shadow {
        // Left over from an attempt that did not finish.
        let _ = fs::remove_dir_all(shadow);
        fs::create_dir_all(shadow)?;
        git(shadow, &["init", "-q", "--bare"])?;
        git(shadow, &["config", "core.bare", "false"])?;
        // Files go in and come back byte for byte.
        git(shadow, &["config", "core.autocrlf", "false"])?;
        fs::create_dir_all(shadow.join("info"))?;
        fs::write(shadow.join("info").join("exclude"), IGNORE)?;
    }
    check_size(dir)?;
    set_identity(dir)?;
    git(dir, &["-c", "core.safecrlf=false", "add", "-A"])?;
    git(
        dir,
        &["commit", "-q", "--allow-empty", "-m", "Start of project"],
    )?;
    root(dir)
}

/// Checks what `add` would take, before it copies anything into the repository.
fn check_size(dir: &Path) -> Result<()> {
    let list = git(dir, &["ls-files", "-z", "--others", "--exclude-standard"])?;
    let files: Vec<&str> = list.split_terminator('\0').collect();
    let bytes: u64 = files
        .iter()
        .filter_map(|f| fs::symlink_metadata(dir.join(f)).ok())
        .map(|m| m.len())
        .sum();
    if files.len() > MAX_FILES || bytes > MAX_BYTES {
        bail!(
            "this folder is too large to work in: {} new files, {} MB. Choose the project's own \
             folder, or add a .gitignore for what is not source code.",
            files.len(),
            bytes / 1_000_000
        );
    }
    Ok(())
}

/// Commits need a name. Set one for this repository only, when the user has none.
fn set_identity(dir: &Path) -> Result<()> {
    for (key, value) in [
        ("user.name", "XForge"),
        ("user.email", "planforge@localhost"),
    ] {
        if git(dir, &["config", key]).is_err() {
            git(dir, &["config", key, value])?;
        }
    }
    Ok(())
}

/// For a folder without git, records it as it is now, so a run starts from it and a
/// merge has something to merge into. A repository of the user's own is left alone.
pub fn snapshot(repo: &Path) -> Result<()> {
    if !is_plain(repo) || changes(repo)?.is_empty() {
        return Ok(());
    }
    check_size(repo)?;
    commit_all(repo, "Your changes")
}

/// Commits everything changed in the folder. Only on the user's click.
pub fn commit_all(repo: &Path, message: &str) -> Result<()> {
    if changes(repo)?.is_empty() {
        bail!("there is nothing to commit");
    }
    set_identity(repo)?;
    git(repo, &["-c", "core.safecrlf=false", "add", "-A"])?;
    commit(repo, message)
}

/// Whose version wins where the folder and a run changed the same thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    Mine,
    Runs,
}

/// What it takes to take an applied run back out.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Undo {
    before: String,
    after: String,
    /// The run's last commit and the branch name it had, so it can be applied again.
    tip: String,
    branch: String,
    /// The user's untracked files the run wrote over, and where their copies are.
    replaced: Vec<(String, PathBuf)>,
}

/// What applying a run came to.
#[derive(Debug, PartialEq, Eq)]
pub enum Applied {
    Done(Undo),
    /// The folder is unchanged. These files differ in it, so the user has to choose.
    Clash(Vec<String>),
}

/// Merges a run into the branch the folder has checked out, and drops the run's own
/// branch. With no `keep`, a clash changes nothing and names the files.
pub fn apply(repo: &Path, branch: &str, keep: Option<Keep>) -> Result<Applied> {
    if !branch.starts_with("planforge/") {
        bail!("only an XForge run can be applied");
    }
    snapshot(repo)?;
    set_identity(repo)?;
    let before = head(repo)?;
    let tip = git(repo, &["rev-parse", "--verify", branch])?
        .trim()
        .to_owned();

    // Files git does not track, which the merge would have to write over.
    let new = git(repo, &["diff", "--name-only", "-z", "HEAD", branch])?;
    let tracked = git(repo, &["ls-files", "-z"])?;
    let tracked: std::collections::HashSet<&str> = tracked.split_terminator('\0').collect();
    let in_the_way: Vec<String> = new
        .split_terminator('\0')
        .filter(|f| !tracked.contains(f) && repo.join(f).is_file())
        .map(str::to_owned)
        .collect();
    if keep.is_none() && !in_the_way.is_empty() {
        return Ok(Applied::Clash(in_the_way));
    }

    // Set aside, so nothing of the user's is ever lost.
    let aside = memory::data_dir().join("backup").join(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis()
            .to_string(),
    );
    let mut replaced = Vec::new();
    for file in &in_the_way {
        let to = aside.join(file);
        fs::create_dir_all(to.parent().context("a file without a folder")?)?;
        fs::copy(repo.join(file), &to)?;
        fs::remove_file(repo.join(file))?;
        replaced.push((file.clone(), to));
    }
    let result = merge(repo, branch, keep);
    // Mine are put back after the merge, and also when it did not happen.
    if keep == Some(Keep::Mine) || !matches!(result, Ok(None)) {
        for (file, copy) in &replaced {
            fs::copy(copy, repo.join(file))?;
        }
    }
    if let Some(clashed) = result? {
        return Ok(Applied::Clash(clashed));
    }
    if keep == Some(Keep::Mine) {
        replaced.clear();
    }
    let after = head(repo)?;
    // The work is on the user's branch now. A leftover name is only clutter.
    let _ = drop_branch(repo, branch);
    Ok(Applied::Done(Undo {
        before,
        after,
        tip,
        branch: branch.to_owned(),
        replaced,
    }))
}

/// Deletes a run's branch, leaving its worktree on the same commit.
fn drop_branch(repo: &Path, branch: &str) -> Result<()> {
    let list = git(repo, &["worktree", "list", "--porcelain"])?;
    let held = format!("branch refs/heads/{branch}");
    for block in list.split("\n\n") {
        if block.lines().any(|line| line.trim_end() == held) {
            if let Some(path) = block.lines().find_map(|l| l.strip_prefix("worktree ")) {
                git(Path::new(path.trim_end()), &["checkout", "-q", "--detach"])?;
            }
        }
    }
    git(repo, &["branch", "-q", "-D", branch]).map(drop)
}

/// Whether nothing was committed since the run was added, on the branch it was added to.
pub fn can_undo(repo: &Path, undo: &Undo) -> bool {
    head(repo).is_ok_and(|head| head == undo.after)
}

/// Takes the last applied run back out, on the user's click. Their uncommitted edits stay.
pub fn undo(repo: &Path, undo: &Undo) -> Result<()> {
    if !can_undo(repo, undo) {
        bail!("there are newer commits, or another branch is checked out, so it cannot be undone");
    }
    git(repo, &["reset", "-q", "--keep", &undo.before])?;
    for (file, copy) in &undo.replaced {
        fs::copy(copy, repo.join(file))?;
    }
    git(repo, &["branch", &undo.branch, &undo.tip]).map(drop)
}

/// Gives a run whose branch is back its own copy again, so the chat can build on it.
pub fn restore_worktree(repo: &Path, path: &Path, branch: &str, base: &str) -> Result<()> {
    if path.exists() {
        // Adding the run took its copy off the branch.
        return git(path, &["checkout", "-q", branch]).map(drop);
    }
    // Forgets a copy that was deleted by hand.
    git(repo, &["worktree", "prune"])?;
    git(repo, &["worktree", "add", &path.to_string_lossy(), branch])?;
    git(path, &["update-ref", BASE, base]).map(drop)
}

/// `Some` names the files that clash, and then the folder is as it was.
fn merge(repo: &Path, branch: &str, keep: Option<Keep>) -> Result<Option<Vec<String>>> {
    let merging = || git(repo, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]).is_ok();
    if merging() {
        bail!("Your folder is in the middle of a merge. Finish it or take it back first.");
    }
    let Err(error) = git(repo, &["merge", "--no-edit", branch]) else {
        return Ok(None);
    };
    let clashed = git(repo, &["diff", "--name-only", "-z", "--diff-filter=U"])?;
    let clashed: Vec<String> = clashed.split_terminator('\0').map(str::to_owned).collect();
    let resolved = match keep {
        Some(keep) if !clashed.is_empty() => resolve(repo, &clashed, keep),
        _ => Err(error),
    };
    match resolved {
        Ok(()) => Ok(None),
        Err(error) => {
            // Leaves the folder as it was. A merge that never began has nothing to take back.
            if merging() {
                git(repo, &["merge", "--abort"]).context(
                    "The changes clash with your folder, and the merge could not be taken back. Run \
                     `git merge --abort` there",
                )?;
            }
            if keep.is_none() && !clashed.is_empty() {
                return Ok(Some(clashed));
            }
            bail!(
                "Could not apply the changes, and your folder is unchanged. If you edited the same \
                 files, commit or undo your edits first. ({error})"
            );
        }
    }
}

/// Finishes a merge by taking one side of every file that clashed.
fn resolve(repo: &Path, clashed: &[String], keep: Keep) -> Result<()> {
    let side = match keep {
        Keep::Mine => "--ours",
        Keep::Runs => "--theirs",
    };
    for file in clashed {
        // A side that deleted the file has nothing to check out.
        if git(repo, &["checkout", side, "--", file]).is_ok() {
            git(repo, &["add", "--", file])?;
        } else {
            git(repo, &["rm", "-q", "-f", "--", file])?;
        }
    }
    git(repo, &["commit", "--no-edit", "-q"]).map(drop)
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
    )?;
    git(path, &["update-ref", BASE, "HEAD"]).map(drop)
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

/// Puts a run's own worktree back to `commit`, throwing away what was changed or added.
/// Never call this on the user's folder.
pub fn discard(worktree: &Path, commit: &str) -> Result<()> {
    git(worktree, &["reset", "-q", "--hard", commit])?;
    git(worktree, &["clean", "-fdq"]).map(drop)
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

/// Removes a worktree of XForge's, and its branch when one is named.
pub fn remove_worktree(repo: &Path, path: &Path, branch: Option<&str>) -> Result<()> {
    git(
        repo,
        &["worktree", "remove", "--force", &path.to_string_lossy()],
    )?;
    if let Some(branch) = branch {
        git(repo, &["branch", "-q", "-D", branch])?;
    }
    Ok(())
}

/// The branches the user can switch to. A folder without git has none.
pub fn branches(repo: &Path) -> Result<Vec<String>> {
    if is_plain(repo) {
        return Ok(Vec::new());
    }
    let list = git(
        repo,
        &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
    )?;
    Ok(list
        .lines()
        .filter(|name| !name.starts_with("planforge/"))
        .map(str::to_owned)
        .collect())
}

/// Checks out another of the user's branches. Git refuses if that would lose an edit.
pub fn switch(repo: &Path, branch: &str) -> Result<()> {
    if !branches(repo)?.iter().any(|name| name == branch) {
        bail!("there is no branch called {branch}");
    }
    let Err(error) = git(repo, &["switch", "-q", branch]) else {
        return Ok(());
    };
    let message = error.to_string();
    let files: Vec<&str> = message
        .lines()
        .filter_map(|line| line.strip_prefix('\t'))
        .collect();
    if files.is_empty() {
        return Err(error);
    }
    bail!(
        "Still on this branch: switching to {branch} would overwrite your changes in {}. \
         Commit or undo them first.",
        files.join(", ")
    )
}

/// The branch `origin` treats as its main one, when it says.
pub fn default_branch(repo: &Path) -> Result<Option<String>> {
    let out = git(repo, &["ls-remote", "--symref", "origin", "HEAD"])?;
    Ok(out.lines().find_map(|line| {
        let name = line.strip_prefix("ref: refs/heads/")?;
        name.split_whitespace().next().map(str::to_owned)
    }))
}

/// A new branch named `wanted` at the current commit, without switching to it. A name
/// already used for another commit gets a number.
pub fn branch_here(repo: &Path, wanted: &str) -> Result<String> {
    let here = head(repo)?;
    for n in 1..100 {
        let name = match n {
            1 => wanted.to_owned(),
            _ => format!("{wanted}-{n}"),
        };
        match git(
            repo,
            &["rev-parse", "-q", "--verify", &format!("refs/heads/{name}")],
        ) {
            // Left by an earlier try for the same work.
            Ok(there) if there.trim() == here => return Ok(name),
            Ok(_) => continue,
            Err(_) => {
                git(repo, &["branch", &name])?;
                return Ok(name);
            }
        }
    }
    bail!("too many branches called {wanted}")
}

/// Where a run started, kept as a ref that belongs to its worktree alone.
const BASE: &str = "refs/worktree/planforge-base";

/// Everything a run has changed so far, committed or not. It uses an index of its own,
/// so an agent working in the worktree at the same time is not disturbed.
pub fn live_diff(worktree: &Path) -> Result<String> {
    let index = worktree.with_extension("index");
    let run = |args: &[&str]| git_with(worktree, Some(&index), args);
    let result = run(&["read-tree", "HEAD"])
        .and_then(|_| run(&["-c", "core.safecrlf=false", "add", "-A"]))
        .and_then(|_| run(&["diff", "--cached", "--no-ext-diff", "--no-color", BASE]));
    let _ = fs::remove_file(&index);
    result
}

/// Committed changes since `base`.
pub fn diff_since(worktree: &Path, base: &str) -> Result<String> {
    git(
        worktree,
        &["diff", "--no-ext-diff", "--no-color", base, "HEAD"],
    )
}

/// How many commits the worktree has on top of `base`.
pub fn commits_since(worktree: &Path, base: &str) -> Result<usize> {
    let count = git(worktree, &["rev-list", "--count", &format!("{base}..HEAD")])?;
    Ok(count.trim().parse()?)
}

/// Whether the checked-out branch has `commit`.
pub fn has(repo: &Path, commit: &str) -> bool {
    git(repo, &["merge-base", "--is-ancestor", commit, "HEAD"]).is_ok()
}

pub fn has_branch(repo: &Path, branch: &str) -> bool {
    let name = format!("refs/heads/{branch}");
    git(repo, &["rev-parse", "-q", "--verify", &name]).is_ok()
}

/// The newest commit of `head` that origin's main branch had when it was last asked.
pub fn unpublished_from(repo: &Path, head: &str) -> Option<String> {
    let main = default_branch(repo).ok()??;
    let base = git(
        repo,
        &["merge-base", &format!("refs/remotes/origin/{main}"), head],
    );
    base.ok().map(|id| id.trim().to_owned())
}

pub fn diff_between(repo: &Path, base: &str, head: &str) -> Result<String> {
    git(
        repo,
        &["diff", "--no-ext-diff", "--no-color", base, head, "--"],
    )
}

/// The first line of each commit from `base` to `head`, the newest 100, oldest first.
pub fn subjects(repo: &Path, base: &str, head: &str) -> Result<String> {
    git(
        repo,
        &[
            "log",
            "--no-merges",
            "--reverse",
            "-100",
            "--format=- %s",
            &format!("{base}..{head}"),
        ],
    )
}

/// An earlier run, read back from its commits.
pub struct Earlier {
    pub diff: String,
    /// The branch checked out now has all of it.
    pub added: bool,
    /// Its own branch is still there. Adding a run removes it.
    pub kept: bool,
}

/// `base` and `tip` are where the run started and ended, when its record says so.
pub fn earlier(repo: &Path, branch: &str, base: Option<&str>, tip: Option<&str>) -> Earlier {
    let commit = |name: &str| {
        let name = format!("{name}^{{commit}}");
        git(repo, &["rev-parse", "-q", "--verify", &name])
            .ok()
            .map(|id| id.trim().to_owned())
    };
    let own = commit(&format!("refs/heads/{branch}"));
    let kept = own.is_some();
    // A commit nothing refers to any more can be cleaned up by git, so either may be gone.
    let (base, tip) = (base.and_then(commit), own.or_else(|| tip.and_then(commit)));
    let added = tip.as_ref().is_some_and(|tip| has(repo, tip));
    let diff = match (&base, &tip) {
        (Some(base), Some(tip)) => diff_between(repo, base, tip).unwrap_or_default(),
        _ => String::new(),
    };
    Earlier { diff, added, kept }
}

pub fn has_origin(repo: &Path) -> Result<bool> {
    Ok(git(repo, &["remote"])?.lines().any(|name| name == "origin"))
}

/// Sets where the user publishes to. Only web and SSH addresses: git can run a command
/// for other kinds.
pub fn add_origin(repo: &Path, url: &str) -> Result<()> {
    let known = ["https://", "ssh://", "git@"];
    if !known.iter().any(|start| url.starts_with(start)) || url.contains(char::is_whitespace) {
        bail!("use an address such as https://github.com/you/project.git");
    }
    if is_plain(repo) {
        bail!("this folder has no git repository of its own to publish");
    }
    git(repo, &["remote", "add", "origin", url]).map(drop)
}

/// Pushes one branch under the same name. Never forced.
pub fn push(repo: &Path, branch: &str) -> Result<()> {
    let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
    let Err(error) = git(repo, &["push", "origin", &refspec]) else {
        return Ok(());
    };
    let message = error.to_string();
    if message.contains("(fetch first)") || message.contains("(non-fast-forward)") {
        bail!(
            "Not pushed: {branch} on origin has commits this folder does not have. Bring them in with \
             `git pull`, then push again."
        );
    }
    Err(error)
}

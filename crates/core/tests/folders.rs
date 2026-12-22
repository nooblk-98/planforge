//! The git side of a run against real folders. No agents, so it runs on Windows too.
use planforge_core::git;
use std::fs;
use std::path::Path;
use std::process::Command;

fn run_git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(dir)
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

/// What a run does to a folder: a worktree on its own branch, with one committed change.
fn a_run(repo: &Path, worktree: &Path, branch: &str, file: &str, text: &str) {
    git::snapshot(repo).unwrap();
    assert_eq!(git::changes(repo).unwrap(), "");
    git::add_worktree(repo, worktree, branch).unwrap();
    fs::write(worktree.join(file), text).unwrap();
    git::staged_diff(worktree).unwrap();
    git::commit(worktree, "task").unwrap();
}

/// One test, because the data folder is set through the environment.
#[test]
fn folders_with_and_without_git() {
    let temp = tempfile::tempdir().unwrap();
    std::env::set_var("PLANFORGE_HOME", temp.path().join("data"));

    // A folder without git stays without it.
    let plain = temp.path().join("snake game");
    fs::create_dir_all(&plain).unwrap();
    fs::write(plain.join("notes.txt"), "mine\r\n").unwrap();
    fs::write(plain.join(".env"), "SECRET=1").unwrap();
    let repo = git::prepare(&plain).unwrap();
    assert!(!plain.join(".git").exists() && !plain.join(".gitignore").exists());
    assert!(git::is_plain(&repo));
    assert!(git::usable(&plain).unwrap().is_some());
    // Secrets are never taken in.
    assert_eq!(git::files(&repo).unwrap(), ["notes.txt"]);

    let first = temp.path().join("run1");
    a_run(&repo, &first, "planforge/1", "index.html", "<canvas>\n");
    // The live view has committed and uncommitted changes, and disturbs nothing.
    fs::write(first.join("style.css"), "body{}\n").unwrap();
    fs::remove_file(first.join("notes.txt")).unwrap();
    let diff = git::live_diff(&first).unwrap();
    for part in ["b/index.html", "b/style.css", "deleted file"] {
        assert!(diff.contains(part), "{part}");
    }
    assert!(git::changes(&first).unwrap().contains("?? style.css"));
    git::discard(&first, "HEAD").unwrap();
    assert!(!plain.join("index.html").exists());

    // A follow-up starts from the run that is not applied yet.
    let second = temp.path().join("run2");
    git::add_worktree(&first, &second, "planforge/2").unwrap();
    assert!(second.join("index.html").exists());
    fs::write(second.join("game.js"), "go()\n").unwrap();
    git::staged_diff(&second).unwrap();
    git::commit(&second, "more").unwrap();

    // The user edits their folder before applying.
    fs::write(plain.join("notes.txt"), "mine, edited\r\n").unwrap();
    assert!(done(git::apply(&repo, "planforge/2", None).unwrap()));
    assert_eq!(
        fs::read_to_string(plain.join("index.html")).unwrap(),
        "<canvas>\n"
    );
    assert_eq!(fs::read_to_string(plain.join("game.js")).unwrap(), "go()\n");
    assert_eq!(
        fs::read_to_string(plain.join("notes.txt")).unwrap(),
        "mine, edited\r\n"
    );
    assert!(!plain.join(".git").exists());

    // A clash leaves the folder as the user had it.
    let third = temp.path().join("run3");
    a_run(&repo, &third, "planforge/3", "game.js", "theirs()\n");
    fs::write(plain.join("game.js"), "my own()\n").unwrap();
    assert_eq!(
        git::apply(&repo, "planforge/3", None).unwrap(),
        git::Applied::Clash(vec!["game.js".into()])
    );
    assert_eq!(
        fs::read_to_string(plain.join("game.js")).unwrap(),
        "my own()\n"
    );
    git::apply(&repo, "planforge/3", Some(git::Keep::Runs)).unwrap();
    assert_eq!(
        fs::read_to_string(plain.join("game.js")).unwrap(),
        "theirs()\n"
    );

    // Keeping one's own version still takes the rest of the run.
    let other = temp.path().join("run3b");
    a_run(&repo, &other, "planforge/3b", "game.js", "again()\n");
    fs::write(other.join("extra.js"), "extra\n").unwrap();
    git::staged_diff(&other).unwrap();
    git::commit(&other, "extra").unwrap();
    fs::write(plain.join("game.js"), "mine again\n").unwrap();
    git::apply(&repo, "planforge/3b", Some(git::Keep::Mine)).unwrap();
    assert_eq!(
        fs::read_to_string(plain.join("game.js")).unwrap(),
        "mine again\n"
    );
    assert!(plain.join("extra.js").exists());

    // The user's own repository: apply merges, and Commit commits their changes.
    let own = temp.path().join("own");
    fs::create_dir_all(&own).unwrap();
    run_git(&own, &["init", "-q"]);
    run_git(&own, &["config", "user.name", "me"]);
    run_git(&own, &["config", "user.email", "me@example.com"]);
    fs::write(own.join("a.txt"), "a\n").unwrap();
    assert!(git::is_unborn(&own));
    let repo = git::prepare(&own).unwrap();
    assert!(!git::is_plain(&repo));
    let run = temp.path().join("run4");
    a_run(&repo, &run, "planforge/4", "b.txt", "b\n");
    // An untracked file of theirs is in the way: nothing happens until they choose.
    fs::write(own.join("b.txt"), "my b\n").unwrap();
    assert_eq!(
        git::apply(&repo, "planforge/4", None).unwrap(),
        git::Applied::Clash(vec!["b.txt".into()])
    );
    assert_eq!(fs::read_to_string(own.join("b.txt")).unwrap(), "my b\n");
    git::apply(&repo, "planforge/4", Some(git::Keep::Runs)).unwrap();
    assert_eq!(fs::read_to_string(own.join("b.txt")).unwrap().trim(), "b");
    assert!(git::apply(&repo, "main", None).is_err());
    assert!(!git::branches(&repo)
        .unwrap()
        .iter()
        .any(|b| b == "planforge/4"));

    // Undo takes a run back out, the user's replaced file included, and it can go in again.
    let last = temp.path().join("run5");
    a_run(&repo, &last, "planforge/5", "c.txt", "c\n");
    fs::write(own.join("c.txt"), "my c\n").unwrap();
    fs::write(own.join("a.txt"), "still editing\n").unwrap();
    let git::Applied::Done(applied) =
        git::apply(&repo, "planforge/5", Some(git::Keep::Runs)).unwrap()
    else {
        panic!("not applied")
    };
    git::undo(&repo, &applied).unwrap();
    assert_eq!(fs::read_to_string(own.join("c.txt")).unwrap(), "my c\n");
    assert_eq!(
        fs::read_to_string(own.join("a.txt")).unwrap(),
        "still editing\n"
    );
    fs::remove_file(own.join("c.txt")).unwrap();
    assert!(done(git::apply(&repo, "planforge/5", None).unwrap()));
    fs::write(own.join("a.txt"), "a\n").unwrap();
    assert!(git::commit_all(&repo, "nothing").is_err());
    fs::write(own.join("a.txt"), "changed\n").unwrap();
    git::commit_all(&repo, "Update").unwrap();
    assert_eq!(git::changes(&repo).unwrap(), "");

    // A repository with no commit higher up, as a failed setup of Documents left behind,
    // is not taken for the project.
    let outer = temp.path().join("outer");
    let empty = outer.join("empty");
    fs::create_dir_all(&empty).unwrap();
    run_git(&outer, &["init", "-q"]);
    fs::write(outer.join("private.txt"), "secret").unwrap();
    assert!(git::usable(&empty).unwrap().is_none());
    let root = git::prepare(&empty).unwrap();
    assert_eq!(root.canonicalize().unwrap(), empty.canonicalize().unwrap());
    assert!(git::files(&root).unwrap().is_empty());
    assert!(!empty.join(".git").exists());

    // A huge folder is refused and leaves nothing behind.
    let big = temp.path().join("big");
    fs::create_dir(&big).unwrap();
    for i in 0..5001 {
        fs::write(big.join(format!("{i}.txt")), "").unwrap();
    }
    assert!(git::prepare(&big)
        .unwrap_err()
        .to_string()
        .contains("too large"));
    assert!(!git::is_plain(&big) && !big.join(".git").exists());
}

fn done(applied: git::Applied) -> bool {
    matches!(applied, git::Applied::Done(_))
}

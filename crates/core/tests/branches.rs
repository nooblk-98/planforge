//! Switching branches and reading back an earlier run, against a real repository.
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

/// One test, because the data folder is set through the environment.
#[test]
fn a_refused_switch_names_the_files_and_a_run_keeps_its_changes() {
    let temp = tempfile::tempdir().unwrap();
    std::env::set_var("PLANFORGE_HOME", temp.path().join("data"));
    let repo = temp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    run_git(&repo, &["init", "-q", "-b", "main"]);
    run_git(&repo, &["config", "user.name", "Test"]);
    run_git(&repo, &["config", "user.email", "test@example.com"]);
    let commit = |text: &str| {
        fs::write(repo.join("notes.txt"), text).unwrap();
        run_git(&repo, &["add", "."]);
        run_git(&repo, &["commit", "-qm", "notes"]);
    };
    commit("one\n");
    run_git(&repo, &["switch", "-qc", "other"]);
    commit("two\n");
    run_git(&repo, &["switch", "-q", "main"]);

    fs::write(repo.join("notes.txt"), "mine\n").unwrap();
    let refused = git::switch(&repo, "other").unwrap_err().to_string();
    assert!(refused.contains("your changes in notes.txt"), "{refused}");
    run_git(&repo, &["checkout", "-q", "--", "notes.txt"]);

    let base = git::head(&repo).unwrap();
    run_git(&repo, &["branch", "planforge/1", "other"]);
    let run = git::earlier(&repo, "planforge/1", Some(&base), None);
    assert!(run.diff.contains("+two") && !run.added && run.kept);

    // Added to the folder, its own branch is gone and its commit is still known.
    run_git(&repo, &["merge", "-q", "planforge/1"]);
    let tip = git::head(&repo).unwrap();
    run_git(&repo, &["branch", "-D", "planforge/1"]);
    let run = git::earlier(&repo, "planforge/1", Some(&base), Some(&tip));
    assert!(run.diff.contains("+two") && run.added && !run.kept);

    // An older record says neither.
    let run = git::earlier(&repo, "planforge/1", None, None);
    assert!(run.diff.is_empty() && !run.added && !run.kept);
}

//! Adding runs to a folder that other programs, and other runs, use at the same time.
use planforge_core::git::{self, Applied};
use planforge_core::memory::Memory;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

fn run_git(dir: &Path, args: &[&str]) -> bool {
    let done = Command::new("git").current_dir(dir).args(args).output();
    done.unwrap().status.success()
}

/// One test, because the data folder is set through the environment.
#[test]
fn a_clash_leaves_the_folder_ready_for_the_next_run() {
    let temp = tempfile::tempdir().unwrap();
    std::env::set_var("PLANFORGE_HOME", temp.path().join("data"));
    let repo = temp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    run_git(&repo, &["init", "-q", "-b", "main"]);
    run_git(&repo, &["config", "user.name", "Test"]);
    run_git(&repo, &["config", "user.email", "test@example.com"]);
    let commit = |file: &str, text: &str| {
        fs::write(repo.join(file), text).unwrap();
        assert!(run_git(&repo, &["add", "."]));
        assert!(run_git(&repo, &["commit", "-qm", file]));
    };
    commit("notes.txt", "one\n");
    for (branch, file) in [("planforge/1", "notes.txt"), ("planforge/2", "other.txt")] {
        assert!(run_git(&repo, &["switch", "-qc", branch, "main"]));
        commit(file, "from the run\n");
        assert!(run_git(&repo, &["switch", "-q", "main"]));
    }
    commit("notes.txt", "from the folder\n");

    // An editor holds the index when XForge comes, and lets go a little later.
    let lock = repo.join(".git").join("index.lock");
    fs::write(&lock, "").unwrap();
    let editor = thread::spawn(move || {
        thread::sleep(Duration::from_millis(700));
        fs::remove_file(lock).unwrap();
    });
    let clash = git::apply(&repo, "planforge/1", None).unwrap();
    editor.join().unwrap();
    assert_eq!(clash, Applied::Clash(vec!["notes.txt".into()]));
    assert!(git::changes(&repo).unwrap().is_empty());
    let next = git::apply(&repo, "planforge/2", None).unwrap();
    assert!(matches!(next, Applied::Done(_)), "{next:?}");

    // A merge the user is in the middle of is theirs to finish.
    assert!(!run_git(&repo, &["merge", "planforge/1"]));
    let error = git::apply(&repo, "planforge/1", None).unwrap_err();
    assert!(error.to_string().contains("middle of a merge"), "{error}");
    assert!(repo.join(".git").join("MERGE_HEAD").is_file());
}

#[test]
fn runs_of_one_project_take_turns() {
    static INSIDE: AtomicUsize = AtomicUsize::new(0);
    let data = tempfile::tempdir().unwrap();
    let runs: Vec<_> = (0..4)
        .map(|_| {
            let memory = Memory::open(data.path(), Path::new("/work/app")).unwrap();
            thread::spawn(move || {
                let _turn = memory.turn().unwrap();
                assert_eq!(INSIDE.fetch_add(1, Ordering::SeqCst), 0);
                thread::sleep(Duration::from_millis(50));
                INSIDE.fetch_sub(1, Ordering::SeqCst);
            })
        })
        .collect();
    // Another project does not wait for them.
    let other = Memory::open(data.path(), Path::new("/work/other")).unwrap();
    let _turn = other.turn().unwrap();
    for run in runs {
        run.join().unwrap();
    }
}

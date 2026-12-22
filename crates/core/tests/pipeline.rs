//! Runs the whole loop against fake CLIs, so no subscription is used.
#![cfg(unix)]
use planforge_core::{claude::Claude, memory::Memory, opencode::OpenCode, pipeline::*};
use std::cell::RefCell;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

const CLAUDE: &str = r#"
prompt=$(cat)
say() { printf '{"type":"result","is_error":false,"structured_output":%s}' "$1"; }
case "$prompt" in
  "Plan this"*) say '{"summary":"s","tasks":[{"title":"Add hello","instructions":"write hello.txt","acceptance":["says hello"]}]}' ;;
  "Review this"*) say '{"approved":true,"feedback":""}' ;;
  "From this run"*) say '{"lessons":["Always end with a newline."]}' ;;
esac
"#;

/// Wrong on the first attempt, right once it is shown the test failure.
const OPENCODE: &str = r#"
case "$(cat)" in
  *"attempt was rejected"*) echo hello > hello.txt ;;
  *) echo wrong > hello.txt ;;
esac
echo '{"type":"text","part":{"text":"done"}}'
"#;

struct Setup {
    dir: tempfile::TempDir,
    repo: PathBuf,
}

fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    git(&repo, &["config", "user.email", "t@example.com"]);
    git(&repo, &["config", "user.name", "t"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "first"]);
    Setup { dir, repo }
}

fn run(
    setup: &Setup,
    opencode: &str,
    timeout: Duration,
) -> (anyhow::Result<Finished>, Vec<String>) {
    let bin = setup.dir.path();
    let data = bin.join("data");
    let memory = Memory::open(&data, &setup.repo).unwrap();
    let events = RefCell::new(Vec::new());
    let on_event = |e: Event| {
        let name = format!("{e:?}");
        events
            .borrow_mut()
            .push(name.split([' ', '{']).next().unwrap().to_owned());
    };
    let pipeline = Pipeline {
        claude: Claude {
            binary: script(bin, "claude", CLAUDE),
            model: None,
            timeout,
        },
        opencode: OpenCode {
            binary: script(bin, "opencode", opencode),
            model: None,
            timeout,
        },
        repo: setup.repo.clone(),
        data,
        memory: &memory,
        test_command: Some("grep -q hello hello.txt".into()),
        on_event: &on_event,
    };
    let plan = pipeline.plan("say hello").unwrap();
    let result = pipeline.execute("say hello", &plan);
    drop(pipeline);
    let seen = events.borrow().clone();
    (result, seen)
}

#[test]
fn failed_test_is_retried_then_reviewed_and_committed() {
    let s = setup();
    let (result, events) = run(&s, OPENCODE, Duration::from_secs(20));
    let done = result.unwrap();
    assert_eq!(
        events,
        [
            "Planning",
            "Coding",
            "Testing",
            "Rejected",
            "Coding",
            "Testing",
            "Reviewing",
            "Committed",
            "Learning"
        ]
    );
    assert_eq!(
        git(&s.repo, &["show", &format!("{}:hello.txt", done.branch)]),
        "hello\n"
    );
    assert!(
        !s.repo.join("hello.txt").exists(),
        "the user's checkout must stay untouched"
    );
    assert_eq!(done.lessons, ["Always end with a newline."]);
}

#[test]
fn stops_after_two_retries_without_committing() {
    let s = setup();
    let (result, events) = run(
        &s,
        "cat >/dev/null; echo wrong > hello.txt",
        Duration::from_secs(20),
    );
    assert!(result
        .err()
        .unwrap()
        .to_string()
        .contains("still fails after 2 retries"));
    assert_eq!(events.iter().filter(|e| *e == "Coding").count(), 3);
    assert!(!events.contains(&"Committed".to_owned()));
}

#[test]
fn a_stuck_agent_is_stopped_with_its_children() {
    let s = setup();
    let (result, _) = run(&s, "sleep 60 & sleep 60", Duration::from_secs(1));
    assert!(result
        .err()
        .unwrap()
        .to_string()
        .contains("did not finish within 1 seconds"));
}

//! Alone in its file: Stop is one flag for the whole process.
use planforge_core::process::{self, Action};
use std::process::Command;
use std::time::Duration;

fn sleeper() -> Command {
    #[cfg(windows)]
    let (program, args) = ("ping", ["-n", "20", "127.0.0.1"]);
    #[cfg(unix)]
    let (program, args) = ("sh", ["-c", "sleep 20", ""]);
    let mut cmd = Command::new(program);
    cmd.args(args);
    cmd
}

#[test]
fn stop_ends_the_action_and_not_what_comes_after_it() {
    let run = || process::run(sleeper(), "", Duration::from_secs(1)).map(|_| ());

    let action = Action::start();
    process::stop();
    let error = run().unwrap_err().to_string();
    assert_eq!(error, "Stopped by you");

    drop(action);
    assert!(!process::stopped());
    // It now runs until its own time limit.
    let error = run().unwrap_err().to_string();
    assert!(error.contains("did not finish"), "{error}");
}

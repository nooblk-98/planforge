//! Stop ends the action it belongs to, and nothing else.
use planforge_core::process::{self, Action, Stop};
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

    let stop = Stop::default();
    let action = Action::start(stop.clone());
    stop.press();
    let error = run().unwrap_err().to_string();
    assert_eq!(error, "Stopped by you");

    drop(action);
    assert!(!process::stopped());
    // It now runs until its own time limit.
    let error = run().unwrap_err().to_string();
    assert!(error.contains("did not finish"), "{error}");
}

#[test]
fn stop_leaves_the_run_beside_it_alone() {
    let work = |stop: Stop| {
        std::thread::spawn(move || {
            let _action = Action::start(stop);
            process::run(sleeper(), "", Duration::from_secs(3)).map(|_| ())
        })
    };
    let (one, other) = (Stop::default(), Stop::default());
    let (first, second) = (work(one.clone()), work(other));
    std::thread::sleep(Duration::from_millis(500));
    one.press();
    let error = first.join().unwrap().unwrap_err().to_string();
    assert_eq!(error, "Stopped by you");
    let error = second.join().unwrap().unwrap_err().to_string();
    assert!(error.contains("did not finish"), "{error}");
}

//! What an agent gets from XForge, and what it leaves running.
use planforge_core::process;
use std::process::Command;
use std::time::{Duration, Instant};

#[test]
fn a_server_the_agent_left_running_is_ended() {
    let dir = tempfile::tempdir().unwrap();
    let mark = dir.path().join("alive");
    // Starts something in the background that would write a file later, and ends.
    #[cfg(windows)]
    let cmd = {
        let script = dir.path().join("later.cmd");
        std::fs::write(
            &script,
            format!(
                "@ping -n 4 127.0.0.1 >nul\r\n@echo x> \"{}\"\r\n",
                mark.display()
            ),
        )
        .unwrap();
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-Command"]).arg(format!(
            "Start-Process -WindowStyle Hidden -FilePath '{}'",
            script.display()
        ));
        cmd
    };
    #[cfg(unix)]
    let cmd = {
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg(format!(
            "(sleep 3; echo x > '{}') >/dev/null 2>&1 &",
            mark.display()
        ));
        cmd
    };
    let started = Instant::now();
    assert!(
        process::run(cmd, "", Duration::from_secs(60))
            .unwrap()
            .success
    );
    assert!(started.elapsed() < Duration::from_secs(30));
    std::thread::sleep(Duration::from_secs(6));
    assert!(!mark.exists(), "it went on after the agent ended");
}

#[test]
fn an_agent_is_not_told_of_the_folder_xforge_was_started_in() {
    #[cfg(windows)]
    let (program, args) = ("cmd", ["/c", "set"]);
    #[cfg(unix)]
    let (program, args) = ("env", ["-u", "NOTHING"]);
    let mut cmd = Command::new(program);
    cmd.args(args).env("PWD", "/somewhere/else");
    let out = process::run(cmd, "", Duration::from_secs(30)).unwrap();
    assert!(out.success);
    assert!(!out.stdout.contains("/somewhere/else"), "{}", out.stdout);
}

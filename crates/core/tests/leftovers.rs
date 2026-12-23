//! What an agent leaves running must end with it.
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

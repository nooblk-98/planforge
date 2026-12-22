//! Runs a child process with a prompt on stdin, captured output and a time limit.
use anyhow::{bail, Context, Result};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

pub struct Output {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

static STOPPED: AtomicBool = AtomicBool::new(false);

/// Stops the running process, and any started after it, until `resume`.
/// For the desktop app's Stop button, which runs one action at a time.
pub fn stop() {
    STOPPED.store(true, Ordering::SeqCst);
}

/// Whether Stop was pressed, for a wait that is not on a child process.
pub fn stopped() -> bool {
    STOPPED.load(Ordering::SeqCst)
}

pub fn resume() {
    STOPPED.store(false, Ordering::SeqCst);
}

/// Prompts go through stdin, never argv: Windows limits a command line to 32k
/// characters and Rust refuses to pass newlines to `.cmd` files.
pub fn run(cmd: Command, stdin: &str, timeout: Duration) -> Result<Output> {
    watch(cmd, stdin, timeout, &mut |_| {})
}

/// Like `run`, handing over each line of standard output as soon as it is written.
pub fn watch(
    mut cmd: Command,
    stdin: &str,
    timeout: Duration,
    on_line: &mut dyn FnMut(&str),
) -> Result<Output> {
    let name = cmd.get_program().to_string_lossy().into_owned();
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    own_group(&mut cmd);
    let mut child = cmd
        .spawn()
        .with_context(|| format!("could not start {name}"))?;

    let mut input = child.stdin.take().expect("piped stdin");
    let text = stdin.to_owned();
    // The child may exit without reading everything, so a write error is not a failure.
    thread::spawn(move || drop(input.write_all(text.as_bytes())));
    let (lines, incoming) = mpsc::channel();
    let out = line_reader(child.stdout.take().expect("piped stdout"), lines);
    let err = reader(child.stderr.take().expect("piped stderr"));

    let started = Instant::now();
    let status = loop {
        incoming.try_iter().for_each(|line| on_line(&line));
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if STOPPED.load(Ordering::SeqCst) {
            kill_tree(&mut child);
            bail!("Stopped by you");
        }
        if started.elapsed() > timeout {
            kill_tree(&mut child);
            bail!(
                "{name} did not finish within {} seconds and was stopped",
                timeout.as_secs()
            );
        }
        thread::sleep(Duration::from_millis(50));
    };
    let stdout = out.join().unwrap_or_default();
    incoming.try_iter().for_each(|line| on_line(&line));
    Ok(Output {
        success: status.success(),
        stdout,
        stderr: err.join().unwrap_or_default(),
    })
}

fn reader(mut from: impl Read + Send + 'static) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = from.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

fn line_reader(
    from: impl Read + Send + 'static,
    lines: mpsc::Sender<String>,
) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut from = BufReader::new(from);
        let mut all = String::new();
        let mut bytes = Vec::new();
        while from
            .read_until(b'\n', &mut bytes)
            .is_ok_and(|read| read > 0)
        {
            let line = String::from_utf8_lossy(&bytes);
            all += &line;
            let _ = lines.send(line.trim_end().to_owned());
            bytes.clear();
        }
        all
    })
}

#[cfg(windows)]
fn own_group(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(unix)]
fn own_group(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);
}

/// Agents start shells and dev servers, so killing only the parent would leak them.
fn kill_tree(child: &mut Child) {
    let pid = child.id();
    #[cfg(windows)]
    {
        let mut taskkill = Command::new("taskkill");
        taskkill.args(["/PID", &pid.to_string(), "/T", "/F"]);
        // Without this a console flashes over the desktop app.
        own_group(&mut taskkill);
        let _ = taskkill.output();
    }
    #[cfg(unix)]
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .output();
    let _ = child.kill();
    let _ = child.wait();
}

/// Shows a folder in the system's file manager.
pub fn reveal(folder: &std::path::Path) -> Result<()> {
    if !folder.is_dir() {
        bail!("{} is not a folder", folder.display());
    }
    #[cfg(windows)]
    let opener = "explorer";
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let opener = "xdg-open";
    Command::new(opener)
        .arg(folder)
        .spawn()
        .with_context(|| format!("could not start {opener}"))?;
    Ok(())
}

/// Runs the user's own test command through the platform shell.
pub fn shell(command: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new("cmd");
        cmd.args(["/D", "/S", "/C"])
            .raw_arg(format!("\"{command}\""));
        cmd
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", command]);
        cmd
    }
}

/// Keeps the end of long output, where test failures normally are.
pub fn tail(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_owned();
    }
    let kept: String = text.chars().skip(count - max_chars).collect();
    format!("[earlier output cut]\n{kept}")
}

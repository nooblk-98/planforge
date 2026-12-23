//! Runs a child process with a prompt on stdin, captured output and a time limit.
use anyhow::{bail, Context, Result};
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

pub struct Output {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// One run's Stop button. Pressing it ends the process that run is waiting for, and any it
/// would start next. Other runs go on.
#[derive(Clone, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn press(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

thread_local! {
    /// The Stop of the action this thread works on. An action stays on one thread.
    static STOP: RefCell<Option<Stop>> = const { RefCell::new(None) };
}

/// Whether Stop was pressed for this action, for a wait that is not on a child process.
pub fn stopped() -> bool {
    STOP.with_borrow(|stop| {
        stop.as_ref()
            .is_some_and(|stop| stop.0.load(Ordering::SeqCst))
    })
}

/// One action that Stop can end, on the thread that starts it. Stop is forgotten when it
/// is dropped, so the git and CLI calls after it work.
pub struct Action(());

impl Action {
    pub fn start(stop: Stop) -> Self {
        STOP.set(Some(stop));
        Self(())
    }
}

impl Drop for Action {
    fn drop(&mut self) {
        STOP.set(None);
    }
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
    let mut child = spawn(&mut cmd).with_context(|| format!("could not start {name}"))?;
    let group = Group::of(&child);

    let mut input = child.stdin.take().expect("piped stdin");
    let text = stdin.to_owned();
    // The child may exit without reading everything, so a write error is not a failure.
    thread::spawn(move || drop(input.write_all(text.as_bytes())));
    let incoming = reader(child.stdout.take().expect("piped stdout"));
    let errors = reader(child.stderr.take().expect("piped stderr"));
    let (mut stdout, mut stderr) = (String::new(), String::new());
    let mut take = |line: String| {
        stdout += &line;
        on_line(line.trim_end());
    };

    let started = Instant::now();
    let status = loop {
        incoming.try_iter().for_each(&mut take);
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if stopped() {
            group.end(&mut child);
            bail!("Stopped by you");
        }
        if started.elapsed() > timeout {
            group.end(&mut child);
            bail!(
                "{name} did not finish within {} seconds and was stopped",
                timeout.as_secs()
            );
        }
        thread::sleep(Duration::from_millis(50));
    };
    // A server the program left running holds these pipes open, so the wait for the
    // rest of the output is limited.
    let until = Instant::now() + Duration::from_secs(3);
    let left = || until.saturating_duration_since(Instant::now());
    while let Ok(line) = incoming.recv_timeout(left()) {
        take(line);
    }
    while let Ok(line) = errors.recv_timeout(left()) {
        stderr += &line;
    }
    // Whatever the program left running ends with it.
    drop(group);
    Ok(Output {
        success: status.success(),
        stdout,
        stderr,
    })
}

/// Talks to a program that answers only while its input is open: writes `input`, then
/// returns the first line of output that `wanted` accepts and ends the program.
pub fn ask_line<T>(
    mut cmd: Command,
    input: &str,
    timeout: Duration,
    mut wanted: impl FnMut(&str) -> Option<T>,
) -> Result<T> {
    let name = cmd.get_program().to_string_lossy().into_owned();
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    own_group(&mut cmd);
    let mut child = spawn(&mut cmd).with_context(|| format!("could not start {name}"))?;
    let group = Group::of(&child);
    let mut open = child.stdin.take().expect("piped stdin");
    // A short request fits the pipe, so writing cannot block.
    let _ = open.write_all(input.as_bytes());
    let incoming = reader(child.stdout.take().expect("piped stdout"));
    let until = Instant::now() + timeout;
    let answer = loop {
        match incoming.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(line) => {
                if let Some(answer) = wanted(line.trim_end()) {
                    break Some(answer);
                }
            }
            Err(_) => break None,
        }
    };
    drop(open);
    group.end(&mut child);
    answer.with_context(|| format!("{name} did not answer"))
}

/// A program that was only just written, such as a CLI in the middle of updating itself,
/// is busy for a moment, so starting it is tried a few times.
fn spawn(cmd: &mut Command) -> std::io::Result<Child> {
    for _ in 0..20 {
        match cmd.spawn() {
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
    cmd.spawn()
}

/// Hands over the output line by line until the pipe closes.
fn reader(from: impl Read + Send + 'static) -> mpsc::Receiver<String> {
    let (lines, incoming) = mpsc::channel();
    thread::spawn(move || {
        let mut from = BufReader::new(from);
        let mut bytes = Vec::new();
        while from
            .read_until(b'\n', &mut bytes)
            .is_ok_and(|read| read > 0)
        {
            if lines
                .send(String::from_utf8_lossy(&bytes).into_owned())
                .is_err()
            {
                break;
            }
            bytes.clear();
        }
    });
    incoming
}

/// A program with everything it starts. Dropping it ends all of that: an agent's dev
/// server must not stay when the agent is done. On Windows it is a job, which Windows
/// itself also ends if XForge crashes.
pub(crate) struct Group {
    #[cfg(windows)]
    job: Option<std::os::windows::io::OwnedHandle>,
    #[cfg(unix)]
    id: u32,
}

impl Group {
    #[cfg(windows)]
    pub(crate) fn of(child: &Child) -> Self {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        // SAFETY: the job handle is owned here from the moment it exists, the limits are a
        // plain struct of the size that is passed, and `child` keeps its handle open.
        let job = unsafe {
            let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            (!raw.is_null()).then(|| {
                let job = OwnedHandle::from_raw_handle(raw);
                let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(
                    raw,
                    JobObjectExtendedLimitInformation,
                    std::ptr::from_ref(&limits).cast(),
                    std::mem::size_of_val(&limits) as u32,
                );
                AssignProcessToJobObject(raw, child.as_raw_handle());
                job
            })
        };
        Self { job }
    }

    #[cfg(unix)]
    pub(crate) fn of(child: &Child) -> Self {
        Self { id: child.id() }
    }

    /// Ends the program itself as well, and waits for it.
    pub(crate) fn end(self, child: &mut Child) {
        kill_tree(child);
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        // Closing the last handle of the job ends what is in it.
        #[cfg(windows)]
        drop(self.job.take());
        #[cfg(unix)]
        let _ = Command::new("kill")
            .args(["-KILL", "--", &format!("-{}", self.id)])
            .output();
    }
}

/// A shell leaves its own folder in this variable, and OpenCode trusts it over the folder it
/// is started in. Passed on, an agent would work in the user's folder, not in its copy.
const PWD: &str = "PWD";

#[cfg(windows)]
pub(crate) fn own_group(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW).env_remove(PWD);
}

#[cfg(unix)]
pub(crate) fn own_group(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0).env_remove(PWD);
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
    // Explorer opens Documents instead when a path has forward slashes, which git's do.
    #[cfg(windows)]
    let folder = &std::path::PathBuf::from(
        folder
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .replace('/', "\\"),
    );
    Command::new(opener)
        .arg(folder)
        .spawn()
        .with_context(|| format!("could not start {opener}"))?;
    Ok(())
}

/// Shows a message in the corner of the screen. `clicked` runs when the user presses it.
/// Only Windows has one so far; elsewhere nothing is shown.
pub fn notify(title: &str, body: &str, clicked: impl Fn() + Send + 'static) -> Result<()> {
    #[cfg(windows)]
    {
        use tauri_winrt_notification::Toast;
        // Windows shows messages only from an app in the Start menu, which a build that
        // is still being worked on is not.
        let app = if cfg!(debug_assertions) {
            Toast::POWERSHELL_APP_ID
        } else {
            "dev.planforge.desktop"
        };
        Toast::new(app)
            .title(title)
            .text1(body)
            .on_activated(move |_| {
                clicked();
                Ok(())
            })
            .show()
            .context("Windows did not show the notification")?;
    }
    #[cfg(not(windows))]
    let _ = (title, body, clicked);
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

//! Starts the user's project so it can be seen. No model is involved: the command comes
//! from the user or from the project's own `package.json`, and a plain web page is
//! served by XForge itself.
use crate::process;
use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// How a folder can be started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launch {
    /// A web page with no build step: serve this folder.
    Pages(PathBuf),
    /// A command to run in the folder.
    Command(String),
}

/// The user's own run command wins; then `package.json`; then a plain `index.html`.
pub fn detect(dir: &Path, own: &str) -> Result<Launch> {
    if !own.trim().is_empty() {
        return Ok(Launch::Command(own.trim().to_owned()));
    }
    if let Some(command) = package_script(dir) {
        return Ok(Launch::Command(command));
    }
    for folder in ["", "public", "dist", "build"] {
        let folder = dir.join(folder);
        if folder.join("index.html").is_file() {
            return Ok(Launch::Pages(folder));
        }
    }
    bail!(
        "XForge could not tell how to start this project: there is no index.html or package.json \
         script. Type a run command, such as `python app.py`, and run again."
    )
}

fn package_script(dir: &Path) -> Option<String> {
    let text = fs::read_to_string(dir.join("package.json")).ok()?;
    let package: Value = serde_json::from_str(&text).ok()?;
    let script = ["dev", "start", "serve"]
        .into_iter()
        .find(|name| package["scripts"][name].is_string())?;
    let install = if dir.join("node_modules").is_dir() {
        ""
    } else {
        "npm install && "
    };
    Some(format!("{install}npm run {script}"))
}

/// A started project. Dropping it stops it.
pub struct Running {
    /// The address it serves, once it is known.
    pub url: Option<String>,
    child: Option<(Child, process::Group)>,
    stop: Arc<AtomicBool>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some((mut child, group)) = self.child.take() {
            group.end(&mut child);
        }
    }
}

/// What a running project has to say.
pub enum Said {
    Line(String),
    /// The address it can be opened at.
    Url(String),
}

/// Starts it and returns at once. `say` is called from other threads as output arrives.
pub fn start(
    dir: &Path,
    launch: &Launch,
    say: impl Fn(Said) + Send + Sync + 'static,
) -> Result<Running> {
    match launch {
        Launch::Pages(folder) => serve(folder, say),
        Launch::Command(command) => spawn(dir, command, say),
    }
}

fn spawn(dir: &Path, command: &str, say: impl Fn(Said) + Send + Sync + 'static) -> Result<Running> {
    let mut cmd = process::shell(command);
    cmd.current_dir(dir)
        // Dev servers would otherwise open a browser of their own and color their output.
        .env("BROWSER", "none")
        .env("NO_COLOR", "1")
        // Python holds its output back when it goes to a pipe.
        .env("PYTHONUNBUFFERED", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    process::own_group(&mut cmd);
    let mut child = cmd
        .spawn()
        .with_context(|| format!("could not start `{command}`"))?;
    let group = process::Group::of(&child);
    let say = Arc::new(say);
    let found = Arc::new(AtomicBool::new(false));
    let pipes: [Option<Box<dyn Read + Send>>; 2] = [
        child.stdout.take().map(|p| Box::new(p) as _),
        child.stderr.take().map(|p| Box::new(p) as _),
    ];
    for pipe in pipes.into_iter().flatten() {
        let (say, found) = (say.clone(), found.clone());
        thread::spawn(move || {
            let mut pipe = BufReader::new(pipe);
            let mut bytes = Vec::new();
            while pipe
                .read_until(b'\n', &mut bytes)
                .is_ok_and(|read| read > 0)
            {
                let line = plain(&String::from_utf8_lossy(&bytes));
                bytes.clear();
                let url = local_url(&line);
                say(Said::Line(line));
                if let Some(url) = url {
                    if !found.swap(true, Ordering::SeqCst) {
                        say(Said::Url(url));
                    }
                }
            }
        });
    }
    Ok(Running {
        url: None,
        child: Some((child, group)),
        stop: Arc::default(),
    })
}

/// Output without terminal color codes.
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.trim_end().chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The first address on this computer that a line of output names.
fn local_url(line: &str) -> Option<String> {
    let start = line.find("http://").or_else(|| line.find("https://"))?;
    let url: String = line[start..]
        .chars()
        .take_while(|c| !c.is_whitespace() && !"\"'<>)".contains(*c))
        .collect();
    let (scheme, rest) = url.split_once("://")?;
    for host in ["localhost", "127.0.0.1", "0.0.0.0", "[::1]", "[::]"] {
        if let Some(rest) = rest.strip_prefix(host) {
            if rest.is_empty() || rest.starts_with([':', '/']) {
                // "Every address" is not one that can be opened.
                let host = match host {
                    "0.0.0.0" | "[::]" => "localhost",
                    host => host,
                };
                return Some(format!(
                    "{scheme}://{host}{}",
                    rest.trim_end_matches(['.', ','])
                ));
            }
        }
    }
    None
}

/// Opens a project's address in the user's browser. Only addresses on this computer.
pub fn open_in_browser(url: &str) -> Result<()> {
    if local_url(url).as_deref() != Some(url) || url.contains(['&', '|', '^', '%']) {
        bail!("{url} is not an address on this computer");
    }
    #[cfg(windows)]
    let opener = "explorer";
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let opener = "xdg-open";
    std::process::Command::new(opener)
        .arg(url)
        .spawn()
        .with_context(|| format!("could not start {opener}"))?;
    Ok(())
}

/// A small web server for a folder, reachable from this computer only.
fn serve(folder: &Path, say: impl Fn(Said) + Send + Sync + 'static) -> Result<Running> {
    let root = folder.canonicalize()?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let url = format!("http://127.0.0.1:{}/", listener.local_addr()?.port());
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    say(Said::Line(format!("Serving {} at {url}", folder.display())));
    let say = Arc::new(say);
    let requests = say.clone();
    thread::spawn(move || {
        while !stopped.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let (root, say) = (root.clone(), requests.clone());
                    thread::spawn(move || {
                        if let Ok(line) = answer(stream, &root) {
                            say(Said::Line(line));
                        }
                    });
                }
                Err(_) => thread::sleep(Duration::from_millis(50)),
            }
        }
    });
    say(Said::Url(url.clone()));
    Ok(Running {
        url: Some(url),
        child: None,
        stop,
    })
}

/// Answers one request and describes it for the log.
fn answer(mut stream: TcpStream, root: &Path) -> Result<String> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut ours = false;
    let mut header = String::new();
    while reader.read_line(&mut header)? > 2 {
        // Another site's page could point its own name at this computer.
        if let Some((name, value)) = header.split_once(':') {
            if name.eq_ignore_ascii_case("host") {
                let value = value.trim();
                ours = value.starts_with("127.0.0.1:") || value.starts_with("localhost:");
            }
        }
        header.clear();
    }
    let path = first.split_whitespace().nth(1).unwrap_or("/");
    let file = if ours { find(root, path) } else { None };
    let (status, kind, body) = match file.and_then(|f| Some((kind(&f), fs::read(f).ok()?))) {
        Some((kind, body)) => ("200 OK", kind, body),
        None => ("404 Not Found", "text/plain", b"Not found".to_vec()),
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         Connection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)?;
    Ok(format!("{status}  {path}"))
}

/// The file a request names, never one outside `root` or a hidden one such as `.env`.
fn find(root: &Path, request: &str) -> Option<PathBuf> {
    let path = request.split(['?', '#']).next()?;
    let mut file = root.to_path_buf();
    for part in decode(path).split(['/', '\\']) {
        if part.is_empty() {
            continue;
        }
        if part.starts_with('.') || part.contains(':') {
            return None;
        }
        file.push(part);
    }
    if file.is_dir() {
        file.push("index.html");
    }
    // A link inside the folder could still lead out of it.
    let file = file.canonicalize().ok()?;
    file.starts_with(root).then_some(file)
}

fn decode(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match bytes[at..] {
            [b'%', high, low, ..] if hex(high).is_some() && hex(low).is_some() => {
                out.push((hex(high).unwrap_or(0) * 16 + hex(low).unwrap_or(0)) as u8);
                at += 3;
            }
            _ => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn kind(file: &Path) -> &'static str {
    match file.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "woff2" => "font/woff2",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_address_a_server_prints() {
        for (line, url) in [
            (
                "  Local:   http://localhost:5173/",
                "http://localhost:5173/",
            ),
            (
                "Serving HTTP on 0.0.0.0 (http://0.0.0.0:8000/) ...",
                "http://localhost:8000/",
            ),
            ("ready on http://127.0.0.1:3000.", "http://127.0.0.1:3000"),
        ] {
            assert_eq!(local_url(line).as_deref(), Some(url), "{line}");
        }
        assert_eq!(local_url("see http://example.com:80/"), None);
        assert_eq!(local_url("see http://localhost.evil.com/"), None);
    }

    fn get(url: &str, path: &str, host: &str) -> String {
        let address = url.trim_start_matches("http://").trim_end_matches('/');
        let mut stream = TcpStream::connect(address).unwrap();
        let host = if host.is_empty() { address } else { host };
        write!(stream, "GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply
    }

    #[test]
    fn serves_the_page_and_nothing_else() {
        let temp = tempfile::tempdir().unwrap();
        let site = temp.path().join("site");
        fs::create_dir(&site).unwrap();
        fs::write(temp.path().join("outside.txt"), "private").unwrap();
        fs::write(site.join("index.html"), "<h1>snake</h1>").unwrap();
        fs::write(site.join(".env"), "SECRET=1").unwrap();
        assert_eq!(detect(&site, "").unwrap(), Launch::Pages(site.clone()));
        assert_eq!(
            detect(&site, " python app.py ").unwrap(),
            Launch::Command("python app.py".into())
        );

        let running = start(&site, &detect(&site, "").unwrap(), |_| {}).unwrap();
        let url = running.url.clone().unwrap();
        assert!(get(&url, "/", "").ends_with("<h1>snake</h1>"));
        for path in ["/.env", "/../outside.txt", "/%2e%2e/outside.txt", "/no.js"] {
            assert!(get(&url, path, "").starts_with("HTTP/1.1 404"), "{path}");
        }
        assert!(get(&url, "/", "evil.example:80").starts_with("HTTP/1.1 404"));

        fs::write(
            site.join("package.json"),
            r#"{"scripts":{"start":"node server.js"}}"#,
        )
        .unwrap();
        assert_eq!(
            detect(&site, "").unwrap(),
            Launch::Command("npm install && npm run start".into())
        );
    }
}

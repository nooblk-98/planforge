//! OpenCode as the coder, using the provider login from `opencode auth login`.
use crate::process;
use anyhow::{bail, Result};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// PlanForge makes the commits and nothing here may publish work.
/// These rules limit mistakes; they are not a sandbox.
const PERMISSIONS: &str = r#"{"permission":{"external_directory":"deny","bash":{"*":"allow","git push*":"deny","git commit*":"deny","git reset*":"deny","git checkout*":"deny","git switch*":"deny"}}}"#;

pub struct OpenCode {
    pub binary: PathBuf,
    /// `provider/model`, for example `opencode-go/glm-5.2`.
    pub model: Option<String>,
    pub timeout: Duration,
}

impl OpenCode {
    pub fn version(&self) -> Result<String> {
        let mut cmd = Command::new(&self.binary);
        cmd.arg("--version");
        Ok(process::run(cmd, "", Duration::from_secs(30))?
            .stdout
            .trim()
            .to_owned())
    }

    /// Lets OpenCode edit files in `dir` and returns its closing message.
    pub fn code(&self, dir: &Path, prompt: &str) -> Result<String> {
        let mut cmd = Command::new(&self.binary);
        cmd.current_dir(dir)
            .env("OPENCODE_CONFIG_CONTENT", PERMISSIONS)
            .args(["run", "--format", "json"]);
        if let Some(model) = &self.model {
            cmd.args(["--model", model]);
        }
        let out = process::run(cmd, prompt, self.timeout)?;
        let (text, error) = parse_events(&out.stdout);
        if let Some(error) = error {
            bail!("OpenCode failed: {error}");
        }
        if !out.success {
            bail!(
                "OpenCode failed: {}",
                process::tail(out.stderr.trim(), 2000)
            );
        }
        Ok(text)
    }
}

/// Reads the JSON lines from `opencode run --format json`.
fn parse_events(stdout: &str) -> (String, Option<String>) {
    let mut text = String::new();
    let mut error = None;
    for event in stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
    {
        match event["type"].as_str() {
            Some("text") => text = event["part"]["text"].as_str().unwrap_or("").to_owned(),
            Some("error") => {
                let e = &event["error"];
                let message = e["data"]["message"].as_str().or_else(|| e["name"].as_str());
                error = Some(message.map_or_else(|| e.to_string(), str::to_owned));
            }
            _ => {}
        }
    }
    (text, error)
}

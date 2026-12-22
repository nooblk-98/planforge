//! OpenCode as the coder, using the provider login from `opencode auth login`.
use crate::{process, usage::Usage};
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
    /// What the call spent is added to `usage`, even when it fails.
    pub fn code(&self, dir: &Path, prompt: &str, usage: &mut Usage) -> Result<String> {
        let mut cmd = Command::new(&self.binary);
        cmd.current_dir(dir)
            .env("OPENCODE_CONFIG_CONTENT", PERMISSIONS)
            .args(["run", "--format", "json"]);
        if let Some(model) = &self.model {
            cmd.args(["--model", model]);
        }
        usage.calls += 1;
        let out = process::run(cmd, prompt, self.timeout)?;
        let (text, error) = parse_events(&out.stdout, usage);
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
fn parse_events(stdout: &str, usage: &mut Usage) -> (String, Option<String>) {
    let mut text = String::new();
    let mut error = None;
    for event in stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
    {
        match event["type"].as_str() {
            Some("text") => text = event["part"]["text"].as_str().unwrap_or("").to_owned(),
            // One per model request, each with only that request's numbers.
            Some("step_finish") => {
                let part = &event["part"];
                let tokens = |v: &Value| v.as_u64().unwrap_or(0);
                usage.input_tokens += tokens(&part["tokens"]["input"]);
                usage.output_tokens +=
                    tokens(&part["tokens"]["output"]) + tokens(&part["tokens"]["reasoning"]);
                usage.cache_read_tokens += tokens(&part["tokens"]["cache"]["read"]);
                usage.cache_write_tokens += tokens(&part["tokens"]["cache"]["write"]);
                usage.cost_usd += part["cost"].as_f64().unwrap_or(0.0);
            }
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

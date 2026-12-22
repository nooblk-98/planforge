//! Claude Code as planner and reviewer, using the CLI's own sign-in.
//!
//! PlanForge never reads, stores or sends Claude credentials. It starts the
//! unmodified `claude` program, which uses the login from `claude auth login`.
use crate::{process, stage::Agent, usage::Usage};
use anyhow::{anyhow, bail, Context, Result};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// An API key in the environment would replace the subscription and bill the API.
/// The session variables would make Claude join a parent Claude Code session.
const REMOVED_ENV: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "CLAUDECODE",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_CHILD_SESSION",
];

pub struct Claude {
    pub binary: PathBuf,
    pub timeout: Duration,
}

impl Claude {
    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.binary);
        for name in REMOVED_ENV {
            cmd.env_remove(name);
        }
        cmd
    }

    pub fn signed_in(&self) -> Result<bool> {
        let mut cmd = self.command();
        cmd.args(["auth", "status", "--json"]);
        let out = process::run(cmd, "", Duration::from_secs(30))?;
        let status: Value = serde_json::from_str(&out.stdout)
            .with_context(|| format!("unexpected `claude auth status` output: {}", out.stderr))?;
        Ok(status["loggedIn"].as_bool().unwrap_or(false))
    }

    /// Asks a question about `dir` and returns an answer that matches `schema`.
    /// Claude can only read here: writing is OpenCode's job.
    /// What the call spent is added to `usage`, even when it fails.
    pub fn ask<T: DeserializeOwned>(
        &self,
        dir: &Path,
        agent: &Agent,
        prompt: &str,
        schema: &Value,
        usage: &mut Usage,
    ) -> Result<T> {
        let mut cmd = self.command();
        cmd.current_dir(dir)
            .args(["-p", "--output-format", "json"])
            // `Skill` only loads instructions: it adds no way to write or run anything.
            .args(["--tools", "Read,Glob,Grep,Skill"])
            .args(["--allowedTools", "Skill"])
            .args(["--settings", r#"{"disableSkillShellExecution":true}"#])
            // A cloned repo's hooks and MCP servers must not run without the user's consent.
            .args(["--setting-sources", "user", "--strict-mcp-config"])
            .args(["--json-schema", &schema.to_string()]);
        if let Some(model) = &agent.model {
            cmd.args(["--model", model]);
        }
        if let Some(skills) = &agent.skills {
            cmd.arg("--plugin-dir").arg(&skills.plugin_dir);
            // So Claude can read the other files a skill refers to.
            cmd.arg("--add-dir").arg(skills.skills_dir());
        }
        usage.calls += 1;
        let out = process::run(cmd, prompt, self.timeout)?;
        add_usage(&out.stdout, usage);
        parse_answer(&out.stdout)
            .with_context(|| format!("Claude failed. {}", process::tail(out.stderr.trim(), 2000)))
    }
}

fn add_usage(stdout: &str, usage: &mut Usage) {
    let Ok(result) = serde_json::from_str::<Value>(stdout.trim()) else {
        return;
    };
    let tokens = |name: &str| result["usage"][name].as_u64().unwrap_or(0);
    usage.input_tokens += tokens("input_tokens");
    usage.output_tokens += tokens("output_tokens");
    usage.cache_read_tokens += tokens("cache_read_input_tokens");
    usage.cache_write_tokens += tokens("cache_creation_input_tokens");
    usage.cost_usd += result["total_cost_usd"].as_f64().unwrap_or(0.0);
}

fn parse_answer<T: DeserializeOwned>(stdout: &str) -> Result<T> {
    let result: Value = serde_json::from_str(stdout.trim()).context("Claude returned no JSON")?;
    if result["is_error"].as_bool().unwrap_or(false) {
        bail!("{}", result["result"].as_str().unwrap_or("unknown error"));
    }
    let answer = result
        .get("structured_output")
        .filter(|v| !v.is_null())
        .ok_or_else(|| anyhow!("Claude did not return a structured answer"))?;
    Ok(serde_json::from_value(answer.clone())?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_claude_errors_such_as_usage_limits() {
        let text = r#"{"type":"result","is_error":true,"result":"usage limit reached"}"#;
        let error = parse_answer::<Value>(text).unwrap_err().to_string();
        assert_eq!(error, "usage limit reached");
    }
}

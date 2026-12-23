//! Claude Code as planner and reviewer, using the CLI's own sign-in.
//!
//! XForge never reads, stores or sends Claude credentials. It starts the
//! unmodified `claude` program, which uses the login from `claude auth login`.
use crate::{
    account::{sorted_efforts, Model},
    activity::Activity,
    limits::{self, Limits},
    process,
    stage::Agent,
    usage::Usage,
};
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

    /// Asks for the plan's limits, as `/usage` does. No prompt is sent.
    pub fn limits(&self) -> Result<Limits> {
        let mut cmd = self.command();
        cmd.args([
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
        ]);
        // Away from any project, so no project's settings or hooks take part.
        cmd.current_dir(std::env::temp_dir());
        let ask = concat!(
            r#"{"type":"control_request","request_id":"start","request":{"subtype":"initialize"}}"#,
            "\n",
            r#"{"type":"control_request","request_id":"usage","request":{"subtype":"get_usage"}}"#,
            "\n"
        );
        let line = process::ask_line(cmd, ask, self.timeout, |line| {
            let value: Value = serde_json::from_str(line).ok()?;
            (value["response"]["request_id"] == "usage").then_some(value)
        })?;
        limits::from_claude(&line)
    }

    pub fn signed_in(&self) -> Result<bool> {
        let mut cmd = self.command();
        cmd.args(["auth", "status", "--json"]);
        let out = process::run(cmd, "", Duration::from_secs(30))?;
        let status: Value = serde_json::from_str(&out.stdout)
            .with_context(|| format!("unexpected `claude auth status` output: {}", out.stderr))?;
        Ok(status["loggedIn"].as_bool().unwrap_or(false))
    }

    pub fn version(&self) -> Result<String> {
        let mut cmd = self.command();
        cmd.arg("--version");
        let out = process::run(cmd, "", Duration::from_secs(30))?;
        Ok(out
            .stdout
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_owned())
    }

    /// The plan it is signed in with, or `None` when signed out.
    pub fn account(&self) -> Result<Option<String>> {
        let mut cmd = self.command();
        cmd.args(["auth", "status", "--json"]);
        let out = process::run(cmd, "", Duration::from_secs(30))?;
        let status: Value = serde_json::from_str(&out.stdout)
            .with_context(|| format!("unexpected `claude auth status` output: {}", out.stderr))?;
        Ok(describe_account(&status))
    }

    /// Asks Claude Code for its model list the way the Agent SDK does. No prompt is
    /// sent, so it spends nothing.
    pub fn models(&self) -> Result<Vec<Model>> {
        let mut cmd = self.command();
        cmd.args(["-p", "--verbose"])
            .args([
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
            ])
            .args(["--setting-sources", "user", "--strict-mcp-config"]);
        let request = r#"{"type":"control_request","request_id":"models","request":{"subtype":"initialize"}}"#;
        let out = process::run(cmd, &format!("{request}\n"), Duration::from_secs(60))?;
        let models = parse_models(&out.stdout);
        if models.is_empty() {
            bail!(
                "Claude Code did not list its models. {}",
                process::tail(out.stderr.trim(), 500)
            );
        }
        Ok(models)
    }

    /// Lets Claude Code edit files in `dir`, when the user picked it for the work stage.
    /// The git rules limit mistakes; like OpenCode's, they are not a sandbox.
    pub fn code(
        &self,
        dir: &Path,
        agent: &Agent,
        prompt: &str,
        usage: &mut Usage,
        say: &dyn Fn(String),
    ) -> Result<String> {
        let mut cmd = self.command();
        cmd.current_dir(dir)
            .args(["-p", "--output-format", "stream-json", "--verbose"])
            .args(["--permission-mode", "acceptEdits"])
            .args(["--tools", "Read,Glob,Grep,Edit,Write,Bash,Skill"])
            .args(["--allowedTools", "Skill", "Bash"])
            .args(["--settings", r#"{"disableSkillShellExecution":true}"#])
            .args(["--setting-sources", "user", "--strict-mcp-config"]);
        // One flag takes every rule.
        cmd.arg("--disallowedTools");
        for verb in ["push", "commit", "reset", "checkout", "switch"] {
            cmd.arg(format!("Bash(git {verb}:*)"));
        }
        if let Some(skills) = &agent.skills {
            // Readable, so a skill can refer to its own files, but not to be edited.
            cmd.arg(edit_rule(&skills.skills_dir()));
            cmd.arg("--plugin-dir").arg(&skills.plugin_dir);
            cmd.arg("--add-dir").arg(skills.skills_dir());
        }
        choose(&mut cmd, agent);
        usage.calls += 1;
        let mut activity = Activity::new(dir);
        let out = process::watch(cmd, prompt, self.timeout, &mut |line| {
            activity.claude(line).into_iter().for_each(say)
        })?;
        add_usage(&out.stdout, usage);
        parse_text(&out.stdout).with_context(|| failed(&out.stderr))
    }

    /// Asks a question about `dir` and returns an answer that matches `schema`.
    /// Claude can only read here.
    /// What the call spent is added to `usage`, even when it fails.
    pub fn ask<T: DeserializeOwned>(
        &self,
        dir: &Path,
        agent: &Agent,
        prompt: &str,
        schema: &Value,
        usage: &mut Usage,
        say: &dyn Fn(String),
    ) -> Result<T> {
        let mut cmd = self.command();
        cmd.current_dir(dir)
            .args(["-p", "--output-format", "stream-json", "--verbose"])
            // `Skill` only loads instructions: it adds no way to write or run anything.
            .args(["--tools", "Read,Glob,Grep,Skill"])
            .args(["--allowedTools", "Skill"])
            .args(["--settings", r#"{"disableSkillShellExecution":true}"#])
            // A cloned repo's hooks and MCP servers must not run without the user's consent.
            .args(["--setting-sources", "user", "--strict-mcp-config"])
            .args(["--json-schema", &schema.to_string()]);
        choose(&mut cmd, agent);
        if let Some(skills) = &agent.skills {
            cmd.arg("--plugin-dir").arg(&skills.plugin_dir);
            // So Claude can read the other files a skill refers to.
            cmd.arg("--add-dir").arg(skills.skills_dir());
        }
        if let Some(folder) = agent.images.first().and_then(|image| image.parent()) {
            // They are copies in a folder of their own.
            cmd.arg("--add-dir").arg(folder);
        }
        usage.calls += 1;
        let mut activity = Activity::new(dir);
        let out = process::watch(cmd, prompt, self.timeout, &mut |line| {
            activity.claude(line).into_iter().for_each(say)
        })?;
        add_usage(&out.stdout, usage);
        parse_answer(&out.stdout).with_context(|| failed(&out.stderr))
    }
}

/// What goes before the reason Claude itself gives.
fn failed(stderr: &str) -> String {
    match process::tail(stderr.trim(), 2000) {
        said if said.is_empty() => "Claude failed".into(),
        said => format!("Claude failed. {said}"),
    }
}

/// The stage's model and effort, when the user picked them.
fn choose(cmd: &mut Command, agent: &Agent) {
    if let Some(model) = &agent.model {
        cmd.args(["--model", model]);
    }
    if let Some(effort) = &agent.effort {
        // This variable would win over the flag.
        cmd.env_remove("CLAUDE_CODE_EFFORT_LEVEL")
            .args(["--effort", effort]);
    }
}

fn describe_account(status: &Value) -> Option<String> {
    if !status["loggedIn"].as_bool().unwrap_or(false) {
        return None;
    }
    Some(match status["subscriptionType"].as_str() {
        Some(plan) if !plan.is_empty() => {
            let mut name = plan.to_owned();
            name[..1].make_ascii_uppercase();
            format!("Claude {name} subscription")
        }
        _ => "Signed in".into(),
    })
}

fn parse_models(stdout: &str) -> Vec<Model> {
    stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|v| v["type"] == "control_response")
        .and_then(|v| v["response"]["response"]["models"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        // "default" is what leaving the model unset already does.
        .filter(|m| m["value"] != "default")
        .filter_map(|m| {
            let id = m["value"].as_str()?.to_owned();
            Some(Model {
                name: m["displayName"].as_str().unwrap_or(&id).to_owned(),
                detail: m["description"].as_str().unwrap_or("").to_owned(),
                efforts: sorted_efforts(
                    m["supportedEffortLevels"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|e| e.as_str().map(str::to_owned))
                        .collect(),
                ),
                id,
            })
        })
        .collect()
}

fn add_usage(stdout: &str, usage: &mut Usage) {
    let Ok(result) = final_event(stdout) else {
        return;
    };
    let tokens = |name: &str| result["usage"][name].as_u64().unwrap_or(0);
    usage.input_tokens += tokens("input_tokens");
    usage.output_tokens += tokens("output_tokens");
    usage.cache_read_tokens += tokens("cache_read_input_tokens");
    usage.cache_write_tokens += tokens("cache_creation_input_tokens");
    usage.cost_usd += result["total_cost_usd"].as_f64().unwrap_or(0.0);
}

/// A deny rule for everything under `dir`. Claude writes absolute paths as `//path`,
/// and a Windows drive as `//c/path`.
fn edit_rule(dir: &Path) -> String {
    let mut path = dir.to_string_lossy().replace('\\', "/");
    if path.as_bytes().get(1) == Some(&b':') {
        let drive = path[..1].to_ascii_lowercase();
        path = format!("{drive}{}", &path[2..]);
    }
    format!("Edit(//{}/**)", path.trim_start_matches('/'))
}

/// The `result` event that ends the stream.
fn final_event(stdout: &str) -> Result<Value> {
    stdout
        .lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|v| v["type"] == "result")
        .context("Claude returned no result")
}

fn parse_result(stdout: &str) -> Result<Value> {
    let result = final_event(stdout)?;
    if result["is_error"].as_bool().unwrap_or(false) {
        bail!("{}", result["result"].as_str().unwrap_or("unknown error"));
    }
    Ok(result)
}

fn parse_text(stdout: &str) -> Result<String> {
    Ok(parse_result(stdout)?["result"]
        .as_str()
        .unwrap_or("")
        .to_owned())
}

fn parse_answer<T: DeserializeOwned>(stdout: &str) -> Result<T> {
    let result = parse_result(stdout)?;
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
    fn reads_the_model_list_and_the_plan() {
        let out = r#"{"type":"system"}
{"type":"control_response","response":{"response":{"models":[{"value":"default"},{"value":"opus","displayName":"Opus","description":"big","supportedEffortLevels":["high","low"]}]}}}"#;
        assert_eq!(
            parse_models(out),
            [Model {
                id: "opus".into(),
                name: "Opus".into(),
                detail: "big".into(),
                efforts: vec!["low".into(), "high".into()],
            }]
        );
        let status = serde_json::json!({"loggedIn": true, "subscriptionType": "max"});
        assert_eq!(
            describe_account(&status).as_deref(),
            Some("Claude Max subscription")
        );
        assert_eq!(describe_account(&serde_json::json!({})), None);
    }

    #[test]
    fn writes_path_rules_the_way_claude_reads_them() {
        assert_eq!(edit_rule(Path::new("/a/b")), "Edit(//a/b/**)");
        assert_eq!(
            edit_rule(Path::new(r"C:\Users\me\skills")),
            "Edit(//c/Users/me/skills/**)"
        );
    }

    #[test]
    fn reports_claude_errors_such_as_usage_limits() {
        let text = r#"{"type":"result","is_error":true,"result":"usage limit reached"}"#;
        let error = parse_answer::<Value>(text).unwrap_err().to_string();
        assert_eq!(error, "usage limit reached");
    }
}

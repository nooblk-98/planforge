//! OpenAI's Codex CLI, using the login from `codex login`. It can run any stage.
use crate::{
    account::{sorted_efforts, Model},
    activity::Activity,
    limits::{self, Limits},
    process,
    stage::Agent,
    usage::Usage,
};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A key in the environment would replace the signed-in plan and bill the API.
const REMOVED_ENV: &[&str] = &[
    "OPENAI_API_KEY",
    "OPENAI_BASE_URL",
    "CODEX_API_KEY",
    "CODEX_ACCESS_TOKEN",
];

pub struct Codex {
    pub binary: PathBuf,
    pub timeout: Duration,
}

impl Codex {
    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.binary);
        for name in REMOVED_ENV {
            cmd.env_remove(name);
        }
        cmd
    }

    fn output(&self, args: &[&str]) -> Result<process::Output> {
        let mut cmd = self.command();
        cmd.args(args);
        process::run(cmd, "", Duration::from_secs(60))
    }

    /// Asks the Codex app server for the plan's limits. No prompt is sent.
    pub fn limits(&self) -> Result<Limits> {
        let mut cmd = self.command();
        cmd.arg("app-server");
        let ask = concat!(
            r#"{"id":1,"method":"initialize","params":{"clientInfo":{"name":"planforge","version":"1"}}}"#,
            "\n",
            r#"{"method":"initialized"}"#,
            "\n",
            r#"{"id":2,"method":"account/rateLimits/read","params":null}"#,
            "\n"
        );
        let line = process::ask_line(cmd, ask, self.timeout, |line| {
            let value: Value = serde_json::from_str(line).ok()?;
            (value["id"] == 2).then_some(value)
        })?;
        limits::from_codex(&line)
    }

    pub fn signed_in(&self) -> Result<bool> {
        Ok(self.output(&["login", "status"])?.success)
    }

    pub fn version(&self) -> Result<String> {
        Ok(self.output(&["--version"])?.stdout.trim().to_owned())
    }

    /// How it is signed in, or `None` when signed out.
    pub fn account(&self) -> Result<Option<String>> {
        let out = self.output(&["login", "status"])?;
        let text = format!("{}{}", out.stdout, out.stderr);
        Ok(out.success.then(|| {
            text.lines()
                .find(|l| l.starts_with("Logged in"))
                .unwrap_or("Signed in")
                .to_owned()
        }))
    }

    /// The models Codex knows.
    pub fn models(&self) -> Result<Vec<Model>> {
        let out = self.output(&["debug", "models"])?;
        let catalog: Value =
            serde_json::from_str(out.stdout.trim()).context("unexpected model list from Codex")?;
        Ok(catalog["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|m| m["visibility"] != "hide")
            .filter_map(|m| {
                let id = m["slug"].as_str()?.to_owned();
                Some(Model {
                    name: m["display_name"].as_str().unwrap_or(&id).to_owned(),
                    detail: m["description"].as_str().unwrap_or("").to_owned(),
                    efforts: sorted_efforts(
                        m["supported_reasoning_levels"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|r| r["effort"].as_str().map(str::to_owned))
                            .collect(),
                    ),
                    id,
                })
            })
            .collect())
    }

    /// Asks a question about `dir` in a read-only sandbox and returns JSON matching `schema`.
    pub fn ask(
        &self,
        dir: &Path,
        agent: &Agent,
        prompt: &str,
        schema: &Value,
        usage: &mut Usage,
        say: &dyn Fn(String),
    ) -> Result<String> {
        let id = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let file = std::env::temp_dir().join(format!("planforge-{}-{id}.json", std::process::id()));
        fs::write(&file, strict(schema.clone()).to_string())?;
        let mut cmd = self.command();
        // The user's own MCP servers run outside the sandbox, so their config is left out.
        cmd.args(["exec", "--sandbox", "read-only", "--ignore-user-config"])
            .arg("--output-schema")
            .arg(&file);
        let answer = self.run(cmd, dir, agent, prompt, usage, say);
        let _ = fs::remove_file(&file);
        answer
    }

    /// Lets Codex edit files in `dir`. Its sandbox blocks the network and writes to `.git`.
    pub fn code(
        &self,
        dir: &Path,
        agent: &Agent,
        prompt: &str,
        usage: &mut Usage,
        say: &dyn Fn(String),
    ) -> Result<String> {
        let mut cmd = self.command();
        cmd.args(["exec", "--sandbox", "workspace-write"]);
        self.run(cmd, dir, agent, prompt, usage, say)
    }

    fn run(
        &self,
        mut cmd: Command,
        dir: &Path,
        agent: &Agent,
        prompt: &str,
        usage: &mut Usage,
        say: &dyn Fn(String),
    ) -> Result<String> {
        cmd.current_dir(dir)
            .args(
                agent
                    .images
                    .iter()
                    .flat_map(|image| ["--image".as_ref(), image.as_os_str()]),
            )
            // After the pictures: that flag takes every value up to the next flag.
            .args(["--json", "--ephemeral", "--color", "never"]);
        if let Some(model) = &agent.model {
            cmd.args(["--model", model]);
        }
        if let Some(effort) = &agent.effort {
            cmd.args(["-c", &format!("model_reasoning_effort=\"{effort}\"")]);
        }
        // `-` reads the prompt from stdin.
        cmd.arg("-");
        usage.calls += 1;
        let mut activity = Activity::new(dir);
        let out = process::watch(cmd, prompt, self.timeout, &mut |line| {
            activity.codex(line).into_iter().for_each(say)
        })?;
        let (text, error) = parse_events(&out.stdout, usage);
        if !out.success || text.is_none() {
            let why = error.unwrap_or_else(|| process::tail(out.stderr.trim(), 2000));
            bail!("Codex failed: {why}");
        }
        Ok(text.unwrap_or_default())
    }
}

/// OpenAI's structured output wants every object closed.
fn strict(mut schema: Value) -> Value {
    if let Some(object) = schema.as_object_mut() {
        if object.get("type") == Some(&json!("object")) {
            object.insert("additionalProperties".into(), json!(false));
        }
        for value in object.values_mut() {
            *value = strict(value.take());
        }
    }
    schema
}

/// Reads the JSON lines from `codex exec --json`: the last message and the last error.
fn parse_events(stdout: &str, usage: &mut Usage) -> (Option<String>, Option<String>) {
    let mut text = None;
    let mut error = None;
    for event in stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
    {
        match event["type"].as_str() {
            Some("item.completed") if event["item"]["type"] == "agent_message" => {
                text = event["item"]["text"].as_str().map(str::to_owned);
            }
            Some("turn.completed") => {
                let tokens = |name: &str| event["usage"][name].as_u64().unwrap_or(0);
                let cached = tokens("cached_input_tokens");
                usage.input_tokens += tokens("input_tokens").saturating_sub(cached);
                usage.cache_read_tokens += cached;
                usage.output_tokens += tokens("output_tokens");
            }
            Some("turn.failed") => {
                text = None;
                error = event["error"]["message"].as_str().map(str::to_owned);
            }
            Some("error") => error = event["message"].as_str().map(str::to_owned),
            _ => {}
        }
    }
    (text, error)
}

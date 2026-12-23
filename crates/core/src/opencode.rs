//! OpenCode as the coder, using the provider login from `opencode auth login`.
use crate::{
    account::{sorted_efforts, Model},
    activity::Activity,
    limits::{self, Limits},
    process,
    skills::SkillSet,
    stage::Agent,
    usage::Usage,
};
use anyhow::{bail, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub struct OpenCode {
    pub binary: PathBuf,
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

    /// The providers it has credentials for, or `None` when there are none.
    pub fn account(&self) -> Result<Option<String>> {
        let mut cmd = Command::new(&self.binary);
        cmd.args(["auth", "list"]);
        let out = process::run(cmd, "", Duration::from_secs(60))?;
        let providers = parse_providers(&format!("{}{}", out.stdout, out.stderr));
        Ok((!providers.is_empty()).then(|| format!("Connected: {}", providers.join(", "))))
    }

    /// The `provider/model` names the user's OpenCode can use.
    pub fn models(&self) -> Result<Vec<Model>> {
        let mut cmd = Command::new(&self.binary);
        cmd.args(["models", "--verbose"]);
        let out = process::run(cmd, "", Duration::from_secs(60))?;
        if !out.success {
            bail!("opencode models failed: {}", out.stderr.trim());
        }
        Ok(parse_models(&out.stdout))
    }

    /// What OpenCode spent on this PC in the last 30 days. It reports no plan limits.
    pub fn spent(&self) -> Result<Limits> {
        let mut cmd = Command::new(&self.binary);
        cmd.args(["stats", "--days", "30"]);
        let out = process::run(cmd, "", Duration::from_secs(60))?;
        if !out.success {
            bail!("opencode stats failed: {}", out.stderr.trim());
        }
        Ok(limits::from_stats(&strip_colors(&out.stdout)))
    }

    /// Asks a question about `dir` with every tool but reading denied, and returns the reply.
    /// The project's own OpenCode config is left out, as it could allow more again.
    pub fn ask(
        &self,
        dir: &Path,
        agent: &Agent,
        prompt: &str,
        usage: &mut Usage,
        say: &dyn Fn(String),
    ) -> Result<String> {
        let mut cmd = Command::new(&self.binary);
        cmd.current_dir(dir)
            .env_remove("OPENCODE_PERMISSION")
            .env("OPENCODE_DISABLE_PROJECT_CONFIG", "1")
            .env(
                "OPENCODE_CONFIG_CONTENT",
                read_config(agent.skills.as_ref()),
            )
            .args(["run", "--format", "json", "--agent", READER]);
        self.run(cmd, dir, agent, prompt, usage, say)
    }

    /// Lets OpenCode edit files in `dir` and returns its closing message.
    /// What the call spent is added to `usage`, even when it fails.
    /// `agent.model` is `provider/model`, for example `opencode-go/glm-5.2`.
    pub fn code(
        &self,
        dir: &Path,
        agent: &Agent,
        prompt: &str,
        usage: &mut Usage,
        say: &dyn Fn(String),
    ) -> Result<String> {
        let mut cmd = Command::new(&self.binary);
        cmd.current_dir(dir)
            .env("OPENCODE_CONFIG_CONTENT", config(agent.skills.as_ref()))
            .args(["run", "--format", "json"]);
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
        if let Some(model) = &agent.model {
            cmd.args(["--model", model]);
        }
        if let Some(effort) = &agent.effort {
            cmd.args(["--variant", effort]);
        }
        for image in &agent.images {
            cmd.arg("--file").arg(image);
        }
        usage.calls += 1;
        let mut activity = Activity::new(dir);
        let out = process::watch(cmd, prompt, self.timeout, &mut |line| {
            activity.opencode(line).into_iter().for_each(say)
        })?;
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

/// The OpenCode Go key, from where OpenCode itself keeps it. Read only when the user asked
/// to see the plan's usage.
pub fn go_key() -> Option<String> {
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let stored = var("OPENCODE_AUTH_CONTENT").or_else(|| {
        let data = var("XDG_DATA_HOME").map(PathBuf::from).or_else(|| {
            let home = var("HOME").or_else(|| var("USERPROFILE"))?;
            Some(Path::new(&home).join(".local/share"))
        })?;
        std::fs::read_to_string(data.join("opencode").join("auth.json")).ok()
    });
    stored
        .and_then(|text| stored_go_key(&text))
        .or_else(|| var("OPENCODE_API_KEY"))
}

fn stored_go_key(auth: &str) -> Option<String> {
    let auth: Value = serde_json::from_str(auth).ok()?;
    let go = &auth["opencode-go"];
    let key = go["key"].as_str()?.trim();
    (go["type"] == "api" && !key.is_empty()).then(|| key.to_owned())
}

/// `opencode models --verbose` prints each `provider/model` followed by its details
/// as indented JSON, whose `variants` are the reasoning efforts.
fn parse_models(text: &str) -> Vec<Model> {
    let mut models: Vec<Model> = Vec::new();
    let mut json = String::new();
    for line in text.lines().map(str::trim_end) {
        if !json.is_empty() || line == "{" {
            json += line;
            json.push('\n');
            if line == "}" {
                let details: Value = serde_json::from_str(&json).unwrap_or_default();
                if let (Some(model), Some(variants)) =
                    (models.last_mut(), details["variants"].as_object())
                {
                    model.efforts = sorted_efforts(variants.keys().cloned().collect());
                }
                json.clear();
            }
        } else if !line.contains(' ') {
            if let Some((provider, name)) = line.split_once('/') {
                models.push(Model {
                    id: line.to_owned(),
                    name: name.to_owned(),
                    detail: provider.to_owned(),
                    efforts: Vec::new(),
                });
            }
        }
    }
    models
}

/// Reads the stored credentials section of `opencode auth list`. Keys from environment
/// variables are listed separately and often belong to other tools, so they do not count.
fn parse_providers(text: &str) -> Vec<String> {
    let plain = strip_colors(text);
    plain
        .lines()
        .skip_while(|line| !line.contains("Credentials"))
        .skip(1)
        .take_while(|line| !line.trim_end().ends_with("credentials"))
        .filter_map(|line| {
            let entry = line.trim().strip_prefix(['\u{2022}', '\u{25cf}'])?.trim();
            // The last word is the kind of sign-in: `api`, `oauth`.
            Some(
                entry
                    .rsplit_once(' ')
                    .map_or(entry, |(name, _)| name)
                    .to_owned(),
            )
        })
        .collect()
}

fn strip_colors(text: &str) -> String {
    let mut plain = String::new();
    let mut escape = false;
    for c in text.chars() {
        match c {
            '\x1b' => escape = true,
            _ if escape => escape = !c.is_ascii_alphabetic(),
            _ => plain.push(c),
        }
    }
    plain
}

/// XForge makes the commits and nothing here may publish work.
/// These rules limit mistakes; they are not a sandbox. The last matching rule wins,
/// and `json!` sorts keys, which puts `*` first.
fn config(skills: Option<&SkillSet>) -> String {
    let mut config = json!({"permission": {
        "external_directory": {"*": "deny"},
        "bash": {"*": "allow", "git push*": "deny", "git commit*": "deny", "git reset*": "deny",
            "git checkout*": "deny", "git switch*": "deny"},
    }});
    if let Some(skills) = skills {
        let dir = skills.skills_dir().to_string_lossy().into_owned();
        // So OpenCode can read the other files a skill refers to.
        let inside = format!("{dir}{}**", std::path::MAIN_SEPARATOR);
        config["permission"]["external_directory"][inside] = json!("allow");
        config["skills"] = json!({ "paths": [dir] });
    }
    config.to_string()
}

const READER: &str = "planforge-read";

fn read_config(skills: Option<&SkillSet>) -> String {
    let mut permission = json!({
        "*": "deny",
        "read": {"*": "allow", "*.env": "deny", "*.env.*": "deny"},
        "glob": "allow",
        "grep": "allow",
        "list": "allow",
        "skill": "allow",
    });
    let mut config = json!({});
    if let Some(skills) = skills {
        let dir = skills.skills_dir().to_string_lossy().into_owned();
        let inside = format!("{dir}{}**", std::path::MAIN_SEPARATOR);
        permission["external_directory"] = json!({ inside: "allow" });
        config["skills"] = json!({ "paths": [dir] });
    }
    config["agent"] = json!({ READER: { "mode": "primary", "permission": permission } });
    config.to_string()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_models_and_their_variants() {
        let text = "opencode/a\n{\n  \"url\": \"x/y\",\n  \"variants\": {\n    \"max\": {},\n    \
                    \"low\": {}\n  }\n}\nopencode-go/b\n";
        let models = parse_models(text);
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].efforts, ["low", "max"]);
        assert_eq!(models[1].id, "opencode-go/b");
        assert!(models[1].efforts.is_empty());
    }

    #[test]
    fn takes_only_the_go_key() {
        let auth =
            r#"{"openai":{"type":"api","key":"no"},"opencode-go":{"type":"api","key":" sk-go "}}"#;
        assert_eq!(stored_go_key(auth).as_deref(), Some("sk-go"));
        assert_eq!(
            stored_go_key(r#"{"openai":{"type":"api","key":"no"}}"#),
            None
        );
    }

    #[test]
    fn counts_stored_sign_ins_only() {
        let text = "\x1b[0m\n┌  Credentials \x1b[90m~/auth.json\n│\n●  OpenCode Go \x1b[90mapi\n│\n\
                    └  1 credentials\n\n┌  Environment\n●  OpenAI OPENAI_API_KEY\n└  1 environment variables\n";
        assert_eq!(parse_providers(text), ["OpenCode Go"]);
        assert!(parse_providers("┌  Credentials\n└  0 credentials\n").is_empty());
    }
}

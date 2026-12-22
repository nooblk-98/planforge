//! Turns each CLI's event stream into short lines saying what the agent is doing.
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;

const MAX_CHARS: usize = 300;

/// Reads one CLI's output line by line.
pub struct Activity {
    /// Cut off file paths, so they read relative to the project.
    root: String,
    /// Claude's shell calls, whose output is worth showing when it arrives.
    commands: HashSet<String>,
}

impl Activity {
    pub fn new(root: &Path) -> Self {
        Activity {
            root: root.to_string_lossy().into_owned(),
            commands: HashSet::new(),
        }
    }

    /// A line of `claude -p --output-format stream-json`.
    pub fn claude(&mut self, line: &str) -> Vec<String> {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        let mut said = Vec::new();
        for part in event["message"]["content"].as_array().into_iter().flatten() {
            match part["type"].as_str() {
                Some("text") => said.extend(self.text(&part["text"])),
                Some("tool_use") => {
                    let name = part["name"].as_str().unwrap_or("");
                    if name == "Bash" {
                        let id = part["id"].as_str().unwrap_or("").to_owned();
                        self.commands.insert(id);
                    }
                    said.extend(self.tool(name, &part["input"]));
                }
                Some("tool_result") => {
                    let id = part["tool_use_id"].as_str().unwrap_or("");
                    if self.commands.remove(id) {
                        said.extend(output(&part["content"]));
                    }
                }
                _ => {}
            }
        }
        said
    }

    /// A line of `codex exec --json`.
    pub fn codex(&mut self, line: &str) -> Vec<String> {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        let item = &event["item"];
        let started = event["type"] == "item.started";
        let done = event["type"] == "item.completed";
        match item["type"].as_str() {
            Some("command_execution") if started => self.tool("bash", item).into_iter().collect(),
            Some("command_execution") if done => {
                output(&item["aggregated_output"]).into_iter().collect()
            }
            Some("file_change") if done => item["changes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|change| self.tool("edit", change))
                .collect(),
            Some("web_search") if done => self.tool("websearch", item).into_iter().collect(),
            Some("mcp_tool_call") if started => item["tool"]
                .as_str()
                .map(str::to_owned)
                .into_iter()
                .collect(),
            Some("agent_message" | "reasoning") if done => {
                self.text(&item["text"]).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    /// A line of `opencode run --format json`.
    pub fn opencode(&mut self, line: &str) -> Vec<String> {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        let part = &event["part"];
        match event["type"].as_str() {
            Some("text") => self.text(&part["text"]).into_iter().collect(),
            Some("tool_use") => {
                let tool = part["tool"].as_str().unwrap_or("");
                let mut said: Vec<String> = self
                    .tool(tool, &part["state"]["input"])
                    .into_iter()
                    .collect();
                if tool == "bash" {
                    said.extend(output(&part["state"]["output"]));
                }
                said
            }
            _ => Vec::new(),
        }
    }

    /// What the agent says to itself, without the structured reply at the end.
    fn text(&self, value: &Value) -> Option<String> {
        let text = value.as_str()?.trim();
        if text.is_empty() || text.starts_with('{') || text.starts_with("```") {
            return None;
        }
        Some(short(
            &text.split_whitespace().collect::<Vec<_>>().join(" "),
        ))
    }

    fn tool(&self, name: &str, input: &Value) -> Option<String> {
        let first = |keys: &[&str]| keys.iter().find_map(|k| input[*k].as_str());
        let file = || first(&["file_path", "filePath", "path"]).map(|p| self.relative(p));
        let line = match name.to_lowercase().as_str() {
            // How Claude hands back its answer, and its to-do list.
            "structuredoutput" | "todowrite" | "todoread" => return None,
            "read" => format!("Read {}", file()?),
            "write" => format!("Write {}", file()?),
            "edit" | "multiedit" | "patch" | "apply_patch" => {
                format!("Edit {}", file().unwrap_or_else(|| "files".into()))
            }
            "glob" | "grep" | "search" => format!("Search {}", first(&["pattern", "query"])?),
            "list" => format!("List {}", file().unwrap_or_else(|| "files".into())),
            "bash" | "powershell" | "shell" => format!("Run {}", first(&["command"])?),
            "websearch" | "webfetch" => format!("Look up {}", first(&["query", "url"])?),
            "skill" => format!("Use skill {}", first(&["skill", "name"]).unwrap_or("")),
            _ => name.to_owned(),
        };
        Some(short(&line))
    }

    fn relative(&self, path: &str) -> String {
        path.strip_prefix(&self.root)
            .map(|rest| rest.trim_start_matches(['/', '\\']))
            .filter(|rest| !rest.is_empty())
            .unwrap_or(path)
            .to_owned()
    }
}

/// The end of a command's output, marked so it can be shown as output.
fn output(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts.iter().filter_map(|p| p["text"].as_str()).collect(),
        _ => return None,
    };
    let lines: Vec<&str> = text.trim().lines().collect();
    let shown = lines[lines.len().saturating_sub(5)..].join("\n");
    (!shown.is_empty()).then(|| format!("> {}", crate::process::tail(&shown, MAX_CHARS)))
}

fn short(text: &str) -> String {
    match text.char_indices().nth(MAX_CHARS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_each_cli_is_doing() {
        let mut activity = Activity::new(Path::new("/work"));
        let call = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Looking."},{"type":"tool_use","id":"1","name":"Bash","input":{"command":"npm test"}},{"type":"tool_use","name":"Read","input":{"file_path":"/work/src/a.js"}},{"type":"tool_use","name":"StructuredOutput","input":{}}]}}"#;
        assert_eq!(
            activity.claude(call),
            ["Looking.", "Run npm test", "Read src/a.js"]
        );
        let result = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"1","content":"ok\n3 passed"}]}}"#;
        assert_eq!(activity.claude(result), ["> ok\n3 passed"]);
        let codex = r#"{"type":"item.started","item":{"type":"command_execution","command":"ls"}}"#;
        assert_eq!(activity.codex(codex), ["Run ls"]);
        let opencode = r#"{"type":"tool_use","part":{"tool":"write","state":{"input":{"filePath":"/work/index.html"}}}}"#;
        assert_eq!(activity.opencode(opencode), ["Write index.html"]);
        assert!(activity
            .opencode(r#"{"type":"text","part":{"text":"{\"a\":1}"}}"#)
            .is_empty());
    }
}

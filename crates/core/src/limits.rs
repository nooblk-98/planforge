//! How much of each subscription is used up, as the installed CLI itself reports it.
//! No credential file is read and no prompt is sent.
use crate::{claude::Claude, codex::Codex, locate, opencode::OpenCode, stage::Cli};
use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Limits {
    /// The plan's name, when the CLI says it.
    pub plan: Option<String>,
    pub windows: Vec<Window>,
    /// What this PC spent, for a CLI that has no plan limits to report.
    pub spent: Vec<(String, String)>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Window {
    pub label: String,
    pub used_percent: f64,
    /// When it starts again: seconds since 1970, or a date and time as text.
    pub resets_at: Value,
}

pub fn read(cli: Cli) -> Result<Limits> {
    let timeout = TIMEOUT;
    match cli {
        Cli::Claude => Claude {
            binary: locate::claude()?,
            timeout,
        }
        .limits(),
        Cli::Codex => Codex {
            binary: locate::codex()?,
            timeout,
        }
        .limits(),
        Cli::OpenCode => OpenCode {
            binary: locate::opencode()?,
            timeout,
        }
        .spent(),
    }
}

fn window(label: impl Into<String>, used: &Value, resets_at: &Value) -> Option<Window> {
    Some(Window {
        label: label.into(),
        used_percent: used.as_f64()?.clamp(0.0, 100.0),
        resets_at: resets_at.clone(),
    })
}

/// The answer to Claude Code's `get_usage` control request.
pub(crate) fn from_claude(line: &Value) -> Result<Limits> {
    let answer = &line["response"]["response"];
    let limits = &answer["rate_limits"];
    let mut windows: Vec<Window> = [("five_hour", "Session"), ("seven_day", "Week")]
        .into_iter()
        .filter_map(|(key, label)| {
            window(
                label,
                &limits[key]["utilization"],
                &limits[key]["resets_at"],
            )
        })
        .collect();
    for model in limits["model_scoped"].as_array().into_iter().flatten() {
        let name = model["display_name"].as_str().unwrap_or("Model");
        windows.extend(window(
            format!("Week, {name}"),
            &model["utilization"],
            &model["resets_at"],
        ));
    }
    answer
        .as_object()
        .context("Claude did not report its usage. Update Claude Code.")?;
    Ok(Limits {
        plan: answer["subscription_type"].as_str().map(str::to_owned),
        windows,
        spent: Vec::new(),
    })
}

/// The result of the Codex app server's `account/rateLimits/read`.
pub(crate) fn from_codex(line: &Value) -> Result<Limits> {
    if let Some(error) = line["error"]["message"].as_str() {
        anyhow::bail!("Codex could not read its usage: {error}");
    }
    let result = &line["result"];
    let limits = match &result["rateLimitsByLimitId"]["codex"] {
        Value::Null => &result["rateLimits"],
        codex => codex,
    };
    let windows = ["primary", "secondary"]
        .into_iter()
        .filter_map(|key| {
            let one = &limits[key];
            let label = match one["windowDurationMins"].as_u64() {
                Some(mins) if mins >= 30 * 24 * 60 => "Month",
                Some(mins) if mins >= 7 * 24 * 60 => "Week",
                Some(_) => "Session",
                None if key == "primary" => "Session",
                None => "Week",
            };
            window(label, &one["usedPercent"], &one["resetsAt"])
        })
        .collect();
    Ok(Limits {
        plan: limits["planType"].as_str().map(str::to_owned),
        windows,
        spent: Vec::new(),
    })
}

/// The figures from the table `opencode stats` prints.
pub(crate) fn from_stats(table: &str) -> Limits {
    let spent = ["Total Cost", "Input", "Output"]
        .into_iter()
        .filter_map(|name| {
            table.lines().find_map(|line| {
                let row = line.trim().strip_prefix('│')?.strip_suffix('│')?;
                let value = row.strip_prefix(name)?;
                // "Input" must not match a longer name.
                value
                    .starts_with(' ')
                    .then(|| (name.to_owned(), value.trim().to_owned()))
            })
        })
        .collect();
    Limits {
        spent,
        ..Limits::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_what_claude_reports() {
        let line = json!({"type":"control_response","response":{"subtype":"success","request_id":"usage",
            "response":{"subscription_type":"max","rate_limits":{
                "five_hour":{"utilization":42,"resets_at":"2026-01-01T10:00:00Z"},
                "seven_day":{"utilization":null},
                "model_scoped":[{"display_name":"Opus","utilization":7,"resets_at":null}]}}}});
        let limits = from_claude(&line).unwrap();
        assert_eq!(limits.plan.as_deref(), Some("max"));
        let windows: Vec<_> = limits
            .windows
            .iter()
            .map(|w| (w.label.as_str(), w.used_percent))
            .collect();
        assert_eq!(windows, [("Session", 42.0), ("Week, Opus", 7.0)]);
    }

    #[test]
    fn reads_what_codex_reports() {
        let line = json!({"id":2,"result":{"rateLimits":{"planType":"plus",
            "primary":{"usedPercent":12,"windowDurationMins":300,"resetsAt":1800000000},
            "secondary":{"usedPercent":30,"windowDurationMins":10080,"resetsAt":null}}}});
        let limits = from_codex(&line).unwrap();
        assert_eq!(limits.windows[0].label, "Session");
        assert_eq!(limits.windows[1].label, "Week");
        assert!(from_codex(&json!({"id":2,"error":{"message":"not signed in"}})).is_err());
    }

    #[test]
    fn reads_the_opencode_table() {
        let table = "│Total Cost            $1.20 │\n│Input    3.4K │\n│Output     120 │\n";
        let spent = from_stats(table).spent;
        assert_eq!(spent[0], ("Total Cost".into(), "$1.20".into()));
        assert_eq!(spent[2], ("Output".into(), "120".into()));
    }
}

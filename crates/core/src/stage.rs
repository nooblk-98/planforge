//! The four stages of a run. Each has its own model and its own skills.
use crate::skills::SkillSet;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Plan,
    Work,
    Review,
    Publish,
}

impl Stage {
    pub const ALL: [Stage; 4] = [Stage::Plan, Stage::Work, Stage::Review, Stage::Publish];

    pub fn name(self) -> &'static str {
        match self {
            Stage::Plan => "plan",
            Stage::Work => "work",
            Stage::Review => "review",
            Stage::Publish => "publish",
        }
    }

    /// Which CLI runs this stage.
    pub fn cli(self) -> &'static str {
        match self {
            Stage::Work => "OpenCode",
            _ => "Claude",
        }
    }
}

/// How one stage's agent is started.
#[derive(Debug, Clone, Default)]
pub struct Agent {
    /// `None` uses the CLI's own default.
    pub model: Option<String>,
    pub skills: Option<SkillSet>,
}

/// One agent for each stage.
#[derive(Debug, Clone, Default)]
pub struct Agents {
    pub plan: Agent,
    pub work: Agent,
    pub review: Agent,
    pub publish: Agent,
}

/// The models the user picked, kept in `settings.json` in the data folder.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub models: BTreeMap<Stage, String>,
}

impl Settings {
    pub fn load(data: &Path) -> Result<Self> {
        let path = data.join("settings.json");
        if !path.exists() {
            return Ok(Self::default());
        }
        serde_json::from_str(&fs::read_to_string(&path)?)
            .with_context(|| format!("{} is not valid", path.display()))
    }

    pub fn save(&self, data: &Path) -> Result<()> {
        fs::create_dir_all(data)?;
        fs::write(
            data.join("settings.json"),
            serde_json::to_string_pretty(self)?,
        )?;
        Ok(())
    }
}

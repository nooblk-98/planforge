//! The four stages of a run. Each has its own model and its own skills.
use crate::skills::{self, SkillSet};
use anyhow::{bail, Context, Result};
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

impl Agents {
    /// Each stage with its saved model and every skill installed for it.
    pub fn load(data: &Path) -> Result<Self> {
        let settings = Settings::load(data)?;
        let agent = |stage| -> Result<Agent> {
            Ok(Agent {
                model: settings.models.get(&stage).cloned(),
                skills: skills::installed(data, stage)?,
            })
        };
        Ok(Self {
            plan: agent(Stage::Plan)?,
            work: agent(Stage::Work)?,
            review: agent(Stage::Review)?,
            publish: agent(Stage::Publish)?,
        })
    }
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

    /// Chooses a stage's model, or goes back to the CLI's default with `None`.
    pub fn set_model(&mut self, stage: Stage, model: Option<String>) -> Result<()> {
        match model.map(|m| m.trim().to_owned()).filter(|m| !m.is_empty()) {
            None => {
                self.models.remove(&stage);
            }
            Some(model) => {
                if stage == Stage::Work && !model.contains('/') {
                    bail!("the work model is provider/model. `opencode models` lists them.");
                }
                self.models.insert(stage, model);
            }
        }
        Ok(())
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

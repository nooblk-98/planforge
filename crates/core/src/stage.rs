//! The five stages of a run. Each has its own model and its own skills.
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
    Test,
    Publish,
}

impl Stage {
    pub const ALL: [Stage; 5] = [
        Stage::Plan,
        Stage::Work,
        Stage::Review,
        Stage::Test,
        Stage::Publish,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Stage::Plan => "plan",
            Stage::Work => "work",
            Stage::Review => "review",
            Stage::Test => "test",
            Stage::Publish => "publish",
        }
    }

    /// The CLIs that can run this stage, the default first.
    pub fn choices(self) -> [Cli; 3] {
        match self {
            Stage::Work => [Cli::OpenCode, Cli::Codex, Cli::Claude],
            _ => [Cli::Claude, Cli::Codex, Cli::OpenCode],
        }
    }
}

/// How often a run stops for the user. Publishing always asks, at every level.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Permission {
    /// Approve the plan, then each task's changes before they are committed.
    Manual,
    /// Approve the plan.
    #[default]
    Auto,
    /// Plan and run without stopping.
    Uninterrupted,
}

/// An agent program the user installed and signed in to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cli {
    Claude,
    OpenCode,
    Codex,
}

impl Cli {
    pub fn name(self) -> &'static str {
        match self {
            Cli::Claude => "Claude",
            Cli::OpenCode => "OpenCode",
            Cli::Codex => "Codex",
        }
    }
}

/// How one stage's agent is started.
#[derive(Debug, Clone)]
pub struct Agent {
    pub cli: Cli,
    /// `None` uses the CLI's own default.
    pub model: Option<String>,
    /// Reasoning effort, such as `high`. `None` leaves it to the CLI.
    pub effort: Option<String>,
    pub skills: Option<SkillSet>,
}

impl Agent {
    /// The stage's default CLI with its default model and no skills.
    pub fn new(stage: Stage) -> Self {
        Agent {
            cli: stage.choices()[0],
            model: None,
            effort: None,
            skills: None,
        }
    }
}

/// One agent for each stage.
#[derive(Debug, Clone)]
pub struct Agents {
    pub plan: Agent,
    pub work: Agent,
    pub review: Agent,
    pub test: Agent,
    pub publish: Agent,
}

impl Default for Agents {
    fn default() -> Self {
        Agents {
            plan: Agent::new(Stage::Plan),
            work: Agent::new(Stage::Work),
            review: Agent::new(Stage::Review),
            test: Agent::new(Stage::Test),
            publish: Agent::new(Stage::Publish),
        }
    }
}

impl Agents {
    pub fn each(&self) -> [&Agent; 5] {
        [
            &self.plan,
            &self.work,
            &self.review,
            &self.test,
            &self.publish,
        ]
    }

    /// Each stage with its saved model and every skill installed for it.
    pub fn load(data: &Path) -> Result<Self> {
        let settings = Settings::load(data)?;
        let agent = |stage| -> Result<Agent> {
            Ok(Agent {
                cli: settings.cli(stage),
                model: settings.models.get(&stage).cloned(),
                effort: settings.efforts.get(&stage).cloned(),
                skills: skills::installed(data, stage)?,
            })
        };
        Ok(Self {
            plan: agent(Stage::Plan)?,
            work: agent(Stage::Work)?,
            review: agent(Stage::Review)?,
            test: agent(Stage::Test)?,
            publish: agent(Stage::Publish)?,
        })
    }
}

/// The CLIs and models the user picked, kept in `settings.json` in the data folder.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub models: BTreeMap<Stage, String>,
    #[serde(default)]
    pub efforts: BTreeMap<Stage, String>,
    #[serde(default)]
    pub permission: Permission,
    #[serde(default)]
    pub clis: BTreeMap<Stage, Cli>,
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

    pub fn cli(&self, stage: Stage) -> Cli {
        self.clis
            .get(&stage)
            .copied()
            .filter(|cli| stage.choices().contains(cli))
            .unwrap_or(stage.choices()[0])
    }

    /// Chooses the CLI that runs a stage. Its model goes back to the default,
    /// as each CLI names models differently.
    pub fn set_cli(&mut self, stage: Stage, cli: Cli) -> Result<()> {
        if !stage.choices().contains(&cli) {
            bail!("{} cannot run the {} stage", cli.name(), stage.name());
        }
        if self.cli(stage) != cli {
            self.models.remove(&stage);
            self.efforts.remove(&stage);
            self.clis.insert(stage, cli);
        }
        Ok(())
    }

    /// Chooses a stage's model, or goes back to the CLI's default with `None`.
    pub fn set_model(&mut self, stage: Stage, model: Option<String>) -> Result<()> {
        let before = self.models.get(&stage).cloned();
        match model.map(|m| m.trim().to_owned()).filter(|m| !m.is_empty()) {
            None => {
                self.models.remove(&stage);
            }
            Some(model) => {
                if self.cli(stage) == Cli::OpenCode && !model.contains('/') {
                    bail!("an OpenCode model is provider/model. `opencode models` lists them.");
                }
                self.models.insert(stage, model);
            }
        }
        // Another model may not have the same levels.
        if self.models.get(&stage) != before.as_ref() {
            self.efforts.remove(&stage);
        }
        Ok(())
    }

    /// Chooses how hard a stage's model thinks, or leaves it to the CLI with `None`.
    /// The CLI says which levels a model has.
    pub fn set_effort(&mut self, stage: Stage, effort: Option<String>) -> Result<()> {
        match effort
            .map(|e| e.trim().to_lowercase())
            .filter(|e| !e.is_empty())
        {
            None => {
                self.efforts.remove(&stage);
            }
            Some(effort) => {
                // It goes onto a command line.
                if !effort
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-')
                {
                    bail!("an effort is one word, such as low, medium or high");
                }
                self.efforts.insert(stage, effort);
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

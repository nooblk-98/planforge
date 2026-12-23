//! The five stages of a run. Each has its own model and its own skills.
use crate::{
    records,
    skills::{self, SkillSet},
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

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

    /// The instructions a stage's agent gets unless the user writes their own. The goal,
    /// task or diff, and the rules that keep a run safe, are added after them.
    pub fn default_prompt(self) -> &'static str {
        match self {
            Stage::Plan => PLAN_PROMPT,
            Stage::Work => "Do this one task in the current directory. Change only what it needs.",
            Stage::Review => REVIEW_PROMPT,
            Stage::Test => TEST_PROMPT,
            Stage::Publish => PUBLISH_PROMPT,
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

const PLAN_PROMPT: &str = "Plan this change to the repository in the current directory, or answer if no change is asked for.\n\
First decide what the message is. A greeting, a question, a request to explain or look something up, or anything \
else that needs no file to change is not a task: put your reply to the user in `answer`, in plain conversational \
text, and leave `tasks` empty. Read only what the reply needs.\n\
If the user asks to run, start, open or preview the app, set `action` to `run`, leave `tasks` empty and say in \
`answer`, in one sentence, that the app is being started: XForge starts it itself, so never tell the user how \
to run it. If they ask to test or check that it works, set `action` to `test` instead: an agent that can run \
commands does that.\n\
If the user asks to merge, apply or bring the last result into their folder, or to commit, set `action` to `apply` \
or `commit`, leave `tasks` empty and say in `answer` what the button under your reply will do. Never plan git \
commands as tasks.\n\
Otherwise leave `answer` empty and read the code. If the change is small and clear, such as a few lines in one or \
two files, set `direct` to true with one task: you will make it yourself. For anything larger set `direct` to false \
and split it into the fewest small tasks that can each be coded, tested and reviewed alone, in order. Another model \
writes the code and sees only one task at a time, so give each task exact file paths, function names and behaviour. \
Acceptance items must be checkable.";

const REVIEW_PROMPT: &str = "Review this diff against its task. Approve only if every acceptance item is met and \
there is no bug, security problem or unrelated change. Ignore style preferences. If you reject it, give exact fixes \
with file paths.";

const TEST_PROMPT: &str =
    "Try the app in the current directory the way its user would. Run it for real: start it, \
open the page or call it, and run the tests the project has.";

const PUBLISH_PROMPT: &str =
    "Write the pull request for this change: a short title, and a Markdown body that says \
what changed and why. Claim nothing the diff does not show.";

/// How many times Review or Test may send work back, unless the user chose.
pub const DEFAULT_ROUNDS: u32 = 3;
pub const MAX_ROUNDS: u32 = 10;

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
    /// Pictures the user attached to this one call.
    pub images: Vec<PathBuf>,
}

impl Agent {
    /// The stage's default CLI with its default model and no skills.
    pub fn new(stage: Stage) -> Self {
        Agent {
            cli: stage.choices()[0],
            model: None,
            effort: None,
            skills: None,
            images: Vec::new(),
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
    /// How many times Review or Test may send work back to be fixed.
    pub rounds: u32,
    /// Instructions the user wrote in place of a stage's defaults.
    pub prompts: BTreeMap<Stage, String>,
}

impl Default for Agents {
    fn default() -> Self {
        Agents {
            plan: Agent::new(Stage::Plan),
            work: Agent::new(Stage::Work),
            review: Agent::new(Stage::Review),
            test: Agent::new(Stage::Test),
            publish: Agent::new(Stage::Publish),
            rounds: DEFAULT_ROUNDS,
            prompts: BTreeMap::new(),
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

    pub fn prompt(&self, stage: Stage) -> &str {
        self.prompts
            .get(&stage)
            .map_or_else(|| stage.default_prompt(), String::as_str)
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
                images: Vec::new(),
            })
        };
        Ok(Self {
            plan: agent(Stage::Plan)?,
            work: agent(Stage::Work)?,
            review: agent(Stage::Review)?,
            test: agent(Stage::Test)?,
            publish: agent(Stage::Publish)?,
            rounds: settings.rounds(),
            prompts: settings.prompts,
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
    #[serde(default)]
    pub rounds: Option<u32>,
    #[serde(default)]
    pub prompts: BTreeMap<Stage, String>,
    /// Whether the user let XForge ask OpenCode for their Go plan's usage.
    #[serde(default)]
    pub go_usage: bool,
    /// Sets of stage choices the user saved by name.
    #[serde(default)]
    pub presets: BTreeMap<String, Preset>,
}

/// Which CLI, model and thinking level each stage uses.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub clis: BTreeMap<Stage, Cli>,
    pub models: BTreeMap<Stage, String>,
    pub efforts: BTreeMap<Stage, String>,
}

/// The presets every user has. They keep the CLI each stage runs on.
pub const BUILT_IN_PRESETS: [&str; 4] = ["Default", "Best quality", "Balanced", "Fast and cheap"];

/// A built-in's Claude model and thinking level for plan, work, review, test and publish.
/// Only Claude's model names are stable enough to write down.
type Tier = [(&'static str, Option<&'static str>); 5];

const BEST: Tier = [
    ("opus", Some("high")),
    ("opus", Some("high")),
    ("opus", Some("high")),
    ("sonnet", Some("high")),
    ("sonnet", None),
];
const BALANCED: Tier = [
    ("opus", None),
    ("sonnet", None),
    ("sonnet", None),
    ("sonnet", None),
    ("haiku", None),
];
const FAST: Tier = [
    ("sonnet", Some("low")),
    ("haiku", None),
    ("sonnet", Some("low")),
    ("haiku", None),
    ("haiku", None),
];

impl Settings {
    /// What the stages use now.
    pub fn current(&self) -> Preset {
        Preset {
            clis: Stage::ALL.map(|s| (s, self.cli(s))).into(),
            models: self.models.clone(),
            efforts: self.efforts.clone(),
        }
    }

    /// The saved names, then the built-in ones.
    pub fn preset_names(&self) -> impl Iterator<Item = &str> {
        self.presets
            .keys()
            .map(String::as_str)
            .chain(BUILT_IN_PRESETS)
    }

    fn preset(&self, name: &str) -> Option<Preset> {
        if let Some(saved) = self.presets.get(name) {
            return Some(saved.clone());
        }
        let tier = match name {
            "Default" => None,
            "Best quality" => Some(BEST),
            "Balanced" => Some(BALANCED),
            "Fast and cheap" => Some(FAST),
            _ => return None,
        };
        let mut preset = self.current();
        let Some(tier) = tier else {
            preset.models.clear();
            preset.efforts.clear();
            return Some(preset);
        };
        for (stage, (model, effort)) in Stage::ALL.into_iter().zip(tier) {
            // Codex keeps its model and only thinks harder or less. OpenCode's levels
            // depend on the model, so its stages stay as they are.
            let (model, effort) = match self.cli(stage) {
                Cli::Claude => (Some(model), effort),
                Cli::Codex if name != "Balanced" => {
                    let effort = if name == "Best quality" {
                        "high"
                    } else {
                        "low"
                    };
                    (None, Some(effort))
                }
                Cli::Codex => {
                    preset.efforts.remove(&stage);
                    continue;
                }
                Cli::OpenCode => continue,
            };
            if let Some(model) = model {
                preset.models.insert(stage, model.into());
            }
            match effort {
                Some(effort) => preset.efforts.insert(stage, effort.into()),
                None => preset.efforts.remove(&stage),
            };
        }
        Some(preset)
    }

    /// The preset the stages match now, if any.
    pub fn active_preset(&self) -> Option<&str> {
        let current = self.current();
        self.preset_names()
            .find(|name| self.preset(name).is_some_and(|p| p == current))
    }

    pub fn apply_preset(&mut self, name: &str) -> Result<()> {
        let Some(preset) = self.preset(name) else {
            bail!("there is no preset called {name}");
        };
        self.clis = preset.clis;
        self.models = preset.models;
        self.efforts = preset.efforts;
        Ok(())
    }

    pub fn save_preset(&mut self, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() || BUILT_IN_PRESETS.contains(&name) {
            bail!("give the preset a name of its own");
        }
        self.presets.insert(name.to_owned(), self.current());
        Ok(())
    }

    pub fn delete_preset(&mut self, name: &str) {
        self.presets.remove(name);
    }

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

    pub fn rounds(&self) -> u32 {
        self.rounds.unwrap_or(DEFAULT_ROUNDS).clamp(1, MAX_ROUNDS)
    }

    /// The user's own instructions for a stage, or the default again with `None`.
    pub fn set_prompt(&mut self, stage: Stage, prompt: Option<String>) {
        match prompt.map(|p| p.trim().to_owned()) {
            Some(prompt) if !prompt.is_empty() && prompt != stage.default_prompt() => {
                self.prompts.insert(stage, prompt);
            }
            _ => {
                self.prompts.remove(&stage);
            }
        }
    }

    pub fn save(&self, data: &Path) -> Result<()> {
        fs::create_dir_all(data)?;
        records::write(
            &data.join("settings.json"),
            &serde_json::to_string_pretty(self)?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_apply_save_and_are_recognised() {
        let mut settings = Settings::default();
        assert_eq!(settings.active_preset(), Some("Default"));
        settings.set_cli(Stage::Work, Cli::OpenCode).unwrap();
        settings.set_model(Stage::Work, Some("a/b".into())).unwrap();
        settings.apply_preset("Best quality").unwrap();
        assert_eq!(settings.active_preset(), Some("Best quality"));
        assert_eq!(settings.models[&Stage::Plan], "opus");
        // The user's CLI and model for OpenCode stay.
        assert_eq!(settings.cli(Stage::Work), Cli::OpenCode);
        assert_eq!(settings.models[&Stage::Work], "a/b");

        settings.save_preset("Mine").unwrap();
        settings.apply_preset("Default").unwrap();
        assert!(settings.models.is_empty());
        settings.apply_preset("Mine").unwrap();
        assert_eq!(settings.active_preset(), Some("Mine"));
        settings
            .set_effort(Stage::Plan, Some("low".into()))
            .unwrap();
        assert_eq!(settings.active_preset(), None);
        settings.delete_preset("Mine");
        assert!(settings.apply_preset("Mine").is_err());
        assert!(settings.save_preset("Balanced").is_err());
    }
}

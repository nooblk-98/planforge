mod board;

use anyhow::{bail, Result};
use board::Board;
use clap::{Parser, Subcommand, ValueEnum};
use planforge_core::{
    claude::Claude,
    git, locate,
    memory::{self, Memory},
    opencode::OpenCode,
    pipeline::{Finished, Pipeline},
    publish::{self, Published},
    skills,
    stage::{Agent, Agents, Settings, Stage},
    usage::Usage,
};
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Parser)]
#[command(version, about = "Claude plans and reviews. OpenCode writes the code.")]
struct Args {
    /// Project folder
    #[arg(long, short = 'C', global = true, default_value = ".")]
    project: PathBuf,
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Check that both CLIs are installed and signed in
    Doctor,
    /// Plan a change, then code, test and review it on a new branch
    Run {
        goal: String,
        /// Command that prepares the new worktree before coding, such as "npm ci"
        #[arg(long)]
        setup: Option<String>,
        /// Command that must pass after every task, such as "cargo test"
        #[arg(long)]
        test: Option<String>,
        /// Claude model for this run's plan, such as opus or sonnet
        #[arg(long)]
        planner: Option<String>,
        /// OpenCode model for this run's work, as provider/model
        #[arg(long)]
        coder: Option<String>,
        /// Claude model for this run's review
        #[arg(long)]
        reviewer: Option<String>,
        /// Claude model that writes this run's pull request
        #[arg(long)]
        publisher: Option<String>,
        /// Time limit in minutes for each agent call
        #[arg(long, default_value_t = 20)]
        timeout: u64,
    },
    /// Show where this project's memory is and what it holds
    Memory,
    /// Show or choose the model for each stage
    Model {
        stage: Option<StageName>,
        /// Claude model such as opus, or provider/model for the work stage
        name: Option<String>,
        /// Go back to the CLI's default
        #[arg(long, requires = "stage", conflicts_with = "name")]
        reset: bool,
    },
    /// Install, list or remove the skills of each stage
    #[command(subcommand)]
    Skill(SkillCmd),
}

#[derive(Subcommand)]
enum SkillCmd {
    /// Install the skills in a local folder or git repository
    Add { stage: Target, source: String },
    /// Show each stage's skills
    List,
    /// Remove one skill by name
    Remove { stage: Target, name: String },
}

#[derive(Clone, Copy, ValueEnum)]
enum StageName {
    Plan,
    Work,
    Review,
    Publish,
}

impl From<StageName> for Stage {
    fn from(name: StageName) -> Self {
        match name {
            StageName::Plan => Stage::Plan,
            StageName::Work => Stage::Work,
            StageName::Review => Stage::Review,
            StageName::Publish => Stage::Publish,
        }
    }
}

/// One stage, or all four.
#[derive(Clone, Copy, ValueEnum)]
enum Target {
    Plan,
    Work,
    Review,
    Publish,
    All,
}

impl Target {
    fn stages(self) -> Vec<Stage> {
        match self {
            Target::Plan => vec![Stage::Plan],
            Target::Work => vec![Stage::Work],
            Target::Review => vec![Stage::Review],
            Target::Publish => vec![Stage::Publish],
            Target::All => Stage::ALL.to_vec(),
        }
    }
}

fn main() -> Result<()> {
    let args = Args::parse();
    match args.command {
        Cmd::Doctor => doctor(),
        Cmd::Memory => {
            let memory = Memory::open(&memory::data_dir(), &git::root(&args.project)?)?;
            println!("{}\n\n{}", memory.dir.display(), memory.as_prompt()?);
            Ok(())
        }
        Cmd::Model { stage, name, reset } => model(stage.map(Stage::from), name, reset),
        Cmd::Skill(command) => skill(command),
        Cmd::Run {
            goal,
            setup,
            test,
            planner,
            coder,
            reviewer,
            publisher,
            timeout,
        } => {
            let timeout = Duration::from_secs(timeout * 60);
            let claude = Claude {
                binary: locate::claude()?,
                timeout,
            };
            let opencode = OpenCode {
                binary: locate::opencode()?,
                timeout,
            };
            if !claude.signed_in()? {
                bail!("Claude Code is not signed in. Run `claude auth login` first.");
            }
            let repo = git::root(&args.project)?;
            let data = memory::data_dir();
            let memory = Memory::open(&data, &repo)?;
            let settings = Settings::load(&data)?;
            let agent = |stage: Stage, chosen: Option<String>| -> Result<Agent> {
                Ok(Agent {
                    model: chosen.or_else(|| settings.models.get(&stage).cloned()),
                    skills: skills::installed(&data, stage)?,
                })
            };
            let agents = Agents {
                plan: agent(Stage::Plan, planner)?,
                work: agent(Stage::Work, coder)?,
                review: agent(Stage::Review, reviewer)?,
                publish: agent(Stage::Publish, publisher)?,
            };
            let board = Board::new(
                [&agents.plan, &agents.work, &agents.review, &agents.publish].map(label),
            );
            let on_event = |event| board.event(event);
            let pipeline = Pipeline {
                claude,
                opencode,
                agents,
                repo,
                data,
                memory: &memory,
                setup_command: setup,
                test_command: test,
                on_event: &on_event,
                usage: Default::default(),
            };

            let plan = pipeline.plan(&goal);
            board.stop(plan.is_ok());
            let plan = plan?;
            println!("\n{}\n", plan.summary);
            for (i, task) in plan.tasks.iter().enumerate() {
                println!("{}. {}\n{}", i + 1, task.title, task.instructions);
                task.acceptance
                    .iter()
                    .for_each(|item| println!("   - {item}"));
                println!();
            }
            if !confirm("Run this plan?")? {
                return Ok(());
            }

            board.set_tasks(plan.tasks.len());
            let result = pipeline.execute(&goal, &plan);
            board.stop(result.is_ok());
            let outcome = result.and_then(|done| {
                for lesson in &done.lessons {
                    if confirm(&format!("Remember for this project: {lesson}"))? {
                        memory.add_lesson(lesson)?;
                    }
                }
                // The work is committed, so a problem here is reported, not fatal.
                if let Err(error) = offer_publish(&pipeline, &board, &goal, &done) {
                    board.stop(false);
                    println!("Not published: {error:#}");
                }
                println!("\nDone. Review the files in {}", done.worktree.display());
                println!("To keep the work: git merge {}", done.branch);
                Ok(())
            });
            let used = pipeline.usage.get();
            println!();
            print_usage("Claude", used.claude);
            print_usage("OpenCode", used.opencode);
            println!("Run records: {}", memory.dir.join("runs").display());
            outcome
        }
    }
}

/// The publish stage. Nothing leaves the machine unless the user says yes.
fn offer_publish(pipeline: &Pipeline, board: &Board, goal: &str, done: &Finished) -> Result<()> {
    if !git::has_origin(&pipeline.repo)? {
        println!("Nothing to publish to: this repository has no `origin` remote.");
        return Ok(());
    }
    if !confirm("Prepare a pull request?")? {
        return Ok(());
    }
    let draft = pipeline.draft(goal, done);
    board.stop(draft.is_ok());
    let draft = draft?;
    println!("{}\n\n{}\n", draft.title, draft.body);
    let question = format!("Push {} to origin and open this pull request?", done.branch);
    if !confirm(&question)? {
        return Ok(());
    }
    let base = done.base_branch.as_deref();
    match publish::publish(&pipeline.repo, &done.branch, base, &draft)? {
        Published::PullRequest(url) => println!("Pull request: {url}"),
        Published::PushedOnly(why) => {
            println!(
                "Pushed {}, but could not open the pull request:\n{why}",
                done.branch
            )
        }
    }
    Ok(())
}

/// What the live view shows beside a stage name.
fn label(agent: &Agent) -> String {
    let model = agent.model.as_deref().unwrap_or("default model");
    match agent.skills.as_ref().map_or(0, |s| s.names.len()) {
        0 => model.to_owned(),
        1 => format!("{model}, 1 skill"),
        n => format!("{model}, {n} skills"),
    }
}

fn model(stage: Option<Stage>, name: Option<String>, reset: bool) -> Result<()> {
    let data = memory::data_dir();
    let mut settings = Settings::load(&data)?;
    if let Some(stage) = stage {
        if reset {
            settings.models.remove(&stage);
            settings.save(&data)?;
        } else if let Some(name) = name {
            if stage == Stage::Work && !name.contains('/') {
                bail!("the work model is provider/model. `opencode models` lists them.");
            }
            settings.models.insert(stage, name);
            settings.save(&data)?;
        }
    }
    for stage in Stage::ALL {
        println!(
            "{:<8} {:<9} {}",
            stage.name(),
            stage.cli(),
            settings
                .models
                .get(&stage)
                .map_or("default", String::as_str)
        );
    }
    Ok(())
}

fn skill(command: SkillCmd) -> Result<()> {
    let data = memory::data_dir();
    match command {
        SkillCmd::Add { stage, source } => {
            let names = skills::add(&data, &stage.stages(), &source)?;
            println!("Installed: {}", names.join(", "));
        }
        SkillCmd::Remove { stage, name } => {
            skills::remove(&data, &stage.stages(), &name)?;
            println!("Removed: {name}");
        }
        SkillCmd::List => {
            for stage in Stage::ALL {
                let names = skills::installed(&data, stage)?
                    .map_or_else(|| "none".to_owned(), |set| set.names.join(", "));
                println!("{:<8} {names}", stage.name());
            }
            println!("\nEach CLI also uses the skills you already installed in it.");
        }
    }
    Ok(())
}

fn doctor() -> Result<()> {
    let mut ok = true;
    let timeout = Duration::from_secs(30);
    match locate::claude() {
        Ok(binary) => {
            println!("claude    {}", binary.display());
            let signed_in = Claude { binary, timeout }.signed_in()?;
            ok &= signed_in;
            println!(
                "          {}",
                if signed_in {
                    "signed in"
                } else {
                    "run: claude auth login"
                }
            );
        }
        Err(error) => {
            ok = false;
            println!("claude    {error}");
        }
    }
    match locate::opencode() {
        Ok(binary) => {
            println!("opencode  {}", binary.display());
            println!(
                "          version {}",
                OpenCode { binary, timeout }.version()?
            );
            println!("          check your login with: opencode auth list");
        }
        Err(error) => {
            ok = false;
            println!("opencode  {error}");
        }
    }
    if !ok {
        bail!("setup is not finished");
    }
    Ok(())
}

fn print_usage(name: &str, used: Usage) {
    println!(
        "{name}: {} calls; tokens: {} in, {} out, {} cache read, {} cache write; estimated ${:.2}",
        used.calls,
        used.input_tokens,
        used.output_tokens,
        used.cache_read_tokens,
        used.cache_write_tokens,
        used.cost_usd
    );
}

fn confirm(question: &str) -> Result<bool> {
    print!("{question} [y/N] ");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(answer.trim().eq_ignore_ascii_case("y"))
}

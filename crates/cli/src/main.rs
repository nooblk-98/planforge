mod board;

use anyhow::{bail, Context, Result};
use board::Board;
use clap::{Parser, Subcommand, ValueEnum};
use planforge_core::{
    claude::Claude,
    clis::Clis,
    codex::Codex,
    git, locate,
    memory::{self, Memory},
    opencode::OpenCode,
    pipeline::{Finished, Pipeline, Reply},
    publish::{self, Published},
    run, skills,
    stage::{Agent, Agents, Cli, Permission, Settings, Stage},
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
        /// Model for this run's plan, such as opus or sonnet
        #[arg(long)]
        planner: Option<String>,
        /// Model for this run's work, as provider/model for OpenCode
        #[arg(long)]
        coder: Option<String>,
        /// Model for this run's review
        #[arg(long)]
        reviewer: Option<String>,
        /// Model that runs what was built
        #[arg(long)]
        tester: Option<String>,
        /// Model that writes this run's pull request
        #[arg(long)]
        publisher: Option<String>,
        /// How often to stop for you. Defaults to what the app has set, or auto
        #[arg(long)]
        mode: Option<Mode>,
        /// Time limit in minutes for each agent call
        #[arg(long, default_value_t = 20)]
        timeout: u64,
    },
    /// Show where this project's memory is and what it holds
    Memory,
    /// Choose which CLI runs a stage: claude, opencode or codex
    Agent { stage: StageName, cli: CliName },
    /// Show or choose the model for each stage
    Model {
        stage: Option<StageName>,
        /// A name the stage's CLI knows, such as opus, or provider/model for OpenCode
        name: Option<String>,
        /// Go back to the CLI's default
        #[arg(long, requires = "stage", conflicts_with = "name")]
        reset: bool,
    },
    /// Choose how hard a stage's model thinks, such as low, medium or high
    Effort {
        stage: StageName,
        /// A level the model has
        level: Option<String>,
        /// Leave it to the CLI
        #[arg(long, conflicts_with = "level")]
        reset: bool,
    },
    /// Install, list or remove the skills of each stage
    #[command(subcommand)]
    Skill(SkillCmd),
}

#[derive(Clone, Copy, ValueEnum)]
enum Mode {
    /// Approve the plan and each task's changes
    Manual,
    /// Approve the plan
    Auto,
    /// Plan and run without asking
    Uninterrupted,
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
enum CliName {
    Claude,
    #[value(name = "opencode")]
    OpenCode,
    Codex,
}

impl From<CliName> for Cli {
    fn from(name: CliName) -> Self {
        match name {
            CliName::Claude => Cli::Claude,
            CliName::OpenCode => Cli::OpenCode,
            CliName::Codex => Cli::Codex,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum StageName {
    Plan,
    Work,
    Review,
    Test,
    Publish,
}

impl From<StageName> for Stage {
    fn from(name: StageName) -> Self {
        match name {
            StageName::Plan => Stage::Plan,
            StageName::Work => Stage::Work,
            StageName::Review => Stage::Review,
            StageName::Test => Stage::Test,
            StageName::Publish => Stage::Publish,
        }
    }
}

/// One stage, or all of them.
#[derive(Clone, Copy, ValueEnum)]
enum Target {
    Plan,
    Work,
    Review,
    Test,
    Publish,
    All,
}

impl Target {
    fn stages(self) -> Vec<Stage> {
        match self {
            Target::Plan => vec![Stage::Plan],
            Target::Work => vec![Stage::Work],
            Target::Review => vec![Stage::Review],
            Target::Test => vec![Stage::Test],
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
        Cmd::Agent { stage, cli } => {
            let data = memory::data_dir();
            let mut settings = Settings::load(&data)?;
            settings.set_cli(stage.into(), cli.into())?;
            settings.save(&data)?;
            model(None, None, false)
        }
        Cmd::Model { stage, name, reset } => model(stage.map(Stage::from), name, reset),
        Cmd::Effort {
            stage,
            level,
            reset,
        } => {
            let data = memory::data_dir();
            let mut settings = Settings::load(&data)?;
            if reset || level.is_some() {
                settings.set_effort(stage.into(), level)?;
                settings.save(&data)?;
            }
            model(None, None, false)
        }
        Cmd::Skill(command) => skill(command),
        Cmd::Run {
            goal,
            setup,
            test,
            planner,
            coder,
            reviewer,
            tester,
            publisher,
            mode,
            timeout,
        } => {
            let permission = match mode {
                Some(Mode::Manual) => Permission::Manual,
                Some(Mode::Auto) => Permission::Auto,
                Some(Mode::Uninterrupted) => Permission::Uninterrupted,
                None => Settings::load(&memory::data_dir())?.permission,
            };
            let timeout = Duration::from_secs(timeout * 60);
            let folder = args.project.canonicalize()?;
            if git::usable(&folder)?.is_none()
                && git::is_unborn(&folder)
                && !confirm("This repository has no commit yet. Make one of what is in it now?")?
            {
                bail!("a run needs a commit to start from");
            }
            let repo = git::prepare(&folder)?;
            let data = memory::data_dir();
            let memory = Memory::open(&data, &repo)?;
            let mut agents = Agents::load(&data)?;
            for (agent, chosen) in [
                (&mut agents.plan, planner),
                (&mut agents.work, coder),
                (&mut agents.review, reviewer),
                (&mut agents.test, tester),
                (&mut agents.publish, publisher),
            ] {
                if chosen.is_some() {
                    // The saved effort belongs to the saved model.
                    agent.effort = None;
                    agent.model = chosen;
                }
            }
            let clis = Clis::connect(&agents, timeout)?;
            let board = Board::new(agents.each().map(label));
            let on_event = |event| board.event(event);
            let pipeline = Pipeline {
                clis,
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
            for requirement in &plan.requirements {
                println!(
                    "Saved as a requirement of this project: {requirement}\n  ({})",
                    memory.dir.join("requirements.md").display()
                );
            }
            if plan.tasks.is_empty() {
                println!("\n{}", plan.answer);
                if plan.action == "run" {
                    let launch = run::detect(&pipeline.repo, "")?;
                    let _running = run::start(&pipeline.repo, &launch, |said| match said {
                        run::Said::Line(line) => println!("{line}"),
                        run::Said::Url(url) => println!("\nOpen {url}"),
                    })?;
                    confirm("Running. Press Enter to stop it.")?;
                }
                if plan.action == "test" {
                    let tried = pipeline.check_app(&goal);
                    board.stop(tried.is_ok());
                    let tried = tried?;
                    println!(
                        "\n{}\n{}",
                        if tried.passed {
                            "It works."
                        } else {
                            "It did NOT pass."
                        },
                        tried.report
                    );
                }
                if plan.action == "commit" && confirm("Commit the changes in your folder?")? {
                    git::commit_all(&pipeline.repo, &goal)?;
                }
                return Ok(());
            }
            println!("\n{}\n", plan.summary);
            for (i, task) in plan.tasks.iter().enumerate() {
                println!("{}. {}\n{}", i + 1, task.title, task.instructions);
                task.acceptance
                    .iter()
                    .for_each(|item| println!("   - {item}"));
                println!();
            }
            if permission != Permission::Uninterrupted && !confirm("Run this plan?")? {
                return Ok(());
            }

            board.set_tasks(plan.tasks.len());
            let result = pipeline.execute_with(&goal, &plan, &|approval| {
                if permission != Permission::Manual {
                    return Reply::Yes;
                }
                board.stop(true);
                println!("\n{}", approval.diff);
                let question =
                    format!("Commit task {} ({})?", approval.number, approval.task.title);
                if confirm(&question).unwrap_or(false) {
                    return Reply::Yes;
                }
                match ask("What should be different? (Enter stops the run)") {
                    Ok(wanted) if !wanted.is_empty() => Reply::Change(wanted),
                    _ => Reply::No,
                }
            });
            board.stop(result.is_ok());
            let outcome = result.and_then(|done| {
                for lesson in &done.lessons {
                    if confirm(&format!("Remember for this project: {lesson}"))? {
                        memory.add_lesson(lesson)?;
                    }
                }
                if let Some(tried) = &done.tried {
                    let verdict = match (tried.passed, tried.ran) {
                        (true, _) => "The app was run and works.",
                        (false, true) => "The app was run and did NOT pass.",
                        (false, false) => "The test could not run.",
                    };
                    println!("\n{verdict}\n{}", tried.report);
                }
                println!("\nDone. Review the files in {}", done.worktree.display());
                // The work goes onto the branch that is checked out, as it was asked for.
                let moved = !git::is_plain(&pipeline.repo)
                    && git::current_branch(&pipeline.repo)? != done.base_branch;
                if moved {
                    println!(
                        "You switched branches, so nothing was added. To add it: git merge {}",
                        done.branch
                    );
                    return Ok(());
                }
                let untested = done.tried.as_ref().is_some_and(|tried| !tried.passed);
                if untested && !confirm("It did not pass a test. Add it to your folder anyway?")? {
                    println!("Not added. The work is on branch {}.", done.branch);
                    return Ok(());
                }
                let mut applied = git::apply(&pipeline.repo, &done.branch, None)?;
                if let git::Applied::Clash(files) = &applied {
                    println!("These differ in your folder: {}", files.join(", "));
                    if confirm("Replace them with the run's version? (a copy is kept)")? {
                        applied = git::apply(&pipeline.repo, &done.branch, Some(git::Keep::Runs))?;
                    }
                }
                match applied {
                    git::Applied::Done(applied) => {
                        println!("Added to your folder.");
                        if confirm("Undo it?")? {
                            git::undo(&pipeline.repo, &applied)?;
                            println!("Undone. The work is on branch {}.", done.branch);
                        } else if let Err(error) = offer_publish(&pipeline, &board, &goal, &done) {
                            // The work is committed, so this is reported, not fatal.
                            board.stop(false);
                            println!("Not published: {error:#}");
                        }
                    }
                    git::Applied::Clash(_) => println!("Not added. Your folder is unchanged."),
                }
                Ok(())
            });
            let used = pipeline.usage.get();
            println!();
            for (name, used) in [
                ("Claude", used.claude),
                ("OpenCode", used.opencode),
                ("Codex", used.codex),
            ] {
                if used.calls > 0 {
                    print_usage(name, used);
                }
            }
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
    let draft = pipeline.draft(goal, &done.branch);
    board.stop(draft.is_ok());
    let draft = draft?;
    println!("{}\n\n{}\n", draft.title, draft.body);
    let branch = git::current_branch(&pipeline.repo)?.context("no branch is checked out")?;
    if !confirm("Push to origin and open this pull request?")? {
        return Ok(());
    }
    match publish::publish(&pipeline.repo, &branch, &draft)? {
        (_, Published::PullRequest(url)) => println!("Pull request: {url}"),
        (_, Published::Updated(url)) => println!("Updated the open pull request: {url}"),
        (head, Published::PushedOnly(why)) => {
            println!("Pushed {head}, but could not open the pull request:\n{why}")
        }
    }
    Ok(())
}

/// What the live view shows beside a stage name.
fn label(agent: &Agent) -> String {
    let model = format!(
        "{} {}",
        agent.cli.name(),
        agent.model.as_deref().unwrap_or("default")
    );
    let model = match &agent.effort {
        Some(effort) => format!("{model} {effort}"),
        None => model,
    };
    match agent.skills.as_ref().map_or(0, |s| s.names.len()) {
        0 => model,
        1 => format!("{model}, 1 skill"),
        n => format!("{model}, {n} skills"),
    }
}

fn model(stage: Option<Stage>, name: Option<String>, reset: bool) -> Result<()> {
    let data = memory::data_dir();
    let mut settings = Settings::load(&data)?;
    if let Some(stage) = stage {
        if reset || name.is_some() {
            settings.set_model(stage, name)?;
            settings.save(&data)?;
        }
    }
    for stage in Stage::ALL {
        println!(
            "{:<8} {:<9} {}{}",
            stage.name(),
            settings.cli(stage).name(),
            settings
                .models
                .get(&stage)
                .map_or("default", String::as_str),
            settings
                .efforts
                .get(&stage)
                .map_or_else(String::new, |e| format!(" ({e} effort)")),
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

/// Checks every CLI. Only one that a stage uses has to work.
fn doctor() -> Result<()> {
    let settings = Settings::load(&memory::data_dir())?;
    let used = |cli| Stage::ALL.iter().any(|&stage| settings.cli(stage) == cli);
    let timeout = Duration::from_secs(30);
    let mut ok = true;
    let mut report = |cli: Cli, name: &str, check: Result<String>| match check {
        Ok(text) => println!("{name:<9} {text}"),
        Err(error) => {
            ok &= !used(cli);
            let unused = if used(cli) { "" } else { " (not used)" };
            println!("{name:<9} {error:#}{unused}");
        }
    };
    let claude = locate::claude().and_then(|binary| {
        if !(Claude { binary, timeout }).signed_in()? {
            bail!("run: claude auth login");
        }
        Ok("signed in".to_owned())
    });
    report(Cli::Claude, "claude", claude);
    let opencode = locate::opencode().and_then(|binary| {
        let version = OpenCode { binary, timeout }.version()?;
        Ok(format!(
            "version {version}; check your login with: opencode auth list"
        ))
    });
    report(Cli::OpenCode, "opencode", opencode);
    let codex = locate::codex().and_then(|binary| {
        let codex = Codex { binary, timeout };
        if !codex.signed_in()? {
            bail!("run: codex login");
        }
        Ok(format!("{}, signed in", codex.version()?))
    });
    report(Cli::Codex, "codex", codex);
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
    Ok(ask(&format!("{question} [y/N]"))?.eq_ignore_ascii_case("y"))
}

fn ask(question: &str) -> Result<String> {
    print!("{question} ");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(answer.trim().to_owned())
}

use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use planforge_core::{
    claude::Claude,
    git, locate,
    memory::{self, Memory},
    opencode::OpenCode,
    pipeline::{Event, Pipeline},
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
        /// Claude model for planning and review, such as opus or sonnet
        #[arg(long)]
        planner: Option<String>,
        /// OpenCode model as provider/model; `opencode models` lists them
        #[arg(long)]
        coder: Option<String>,
        /// Time limit in minutes for each agent call
        #[arg(long, default_value_t = 20)]
        timeout: u64,
    },
    /// Show where this project's memory is and what it holds
    Memory,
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
        Cmd::Run {
            goal,
            setup,
            test,
            planner,
            coder,
            timeout,
        } => {
            let timeout = Duration::from_secs(timeout * 60);
            let claude = Claude {
                binary: locate::claude()?,
                model: planner,
                timeout,
            };
            let opencode = OpenCode {
                binary: locate::opencode()?,
                model: coder,
                timeout,
            };
            if !claude.signed_in()? {
                bail!("Claude Code is not signed in. Run `claude auth login` first.");
            }
            let repo = git::root(&args.project)?;
            let data = memory::data_dir();
            let memory = Memory::open(&data, &repo)?;
            let pipeline = Pipeline {
                claude,
                opencode,
                repo,
                data,
                memory: &memory,
                setup_command: setup,
                test_command: test,
                on_event: &print_event,
                usage: Default::default(),
            };

            let plan = pipeline.plan(&goal)?;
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

            let result = pipeline.execute(&goal, &plan);
            let used = pipeline.usage.get();
            println!();
            print_usage("Claude", used.claude);
            print_usage("OpenCode", used.opencode);
            println!("Run records: {}", memory.dir.join("runs").display());
            let done = result?;
            for lesson in &done.lessons {
                if confirm(&format!("Remember for this project: {lesson}"))? {
                    memory.add_lesson(lesson)?;
                }
            }
            println!("\nDone. Review the files in {}", done.worktree.display());
            println!("To keep the work: git merge {}", done.branch);
            Ok(())
        }
    }
}

fn doctor() -> Result<()> {
    let mut ok = true;
    let timeout = Duration::from_secs(30);
    match locate::claude() {
        Ok(binary) => {
            println!("claude    {}", binary.display());
            let signed_in = Claude {
                binary,
                model: None,
                timeout,
            }
            .signed_in()?;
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
                OpenCode {
                    binary,
                    model: None,
                    timeout
                }
                .version()?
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

fn print_event(event: Event) {
    match event {
        Event::Planning => println!("Claude is planning..."),
        Event::SettingUp => println!("Running the setup command..."),
        Event::Coding { task, attempt } => {
            println!("[{task}] OpenCode is coding (attempt {attempt})")
        }
        Event::Testing { task } => println!("[{task}] testing"),
        Event::Reviewing { task } => println!("[{task}] Claude is reviewing"),
        Event::Rejected { task, feedback } => println!("[{task}] rejected: {feedback}"),
        Event::Committed { task } => println!("[{task}] committed"),
        Event::Learning => println!("Claude is looking for lessons..."),
        Event::Warning { message } => println!("Warning: {message}"),
    }
}

fn confirm(question: &str) -> Result<bool> {
    print!("{question} [y/N] ");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(answer.trim().eq_ignore_ascii_case("y"))
}

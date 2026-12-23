# PlanForge

By default Claude plans and reviews and OpenCode writes the code. Claude Code, OpenCode or Codex can run any stage,
with the logins you already have. Ask a question and it just answers; describe a change and it plans it for your approval.

## Set up on Windows

You need Git, Claude Code and OpenCode installed (Codex too if you choose it). Sign in once:

    claude auth login
    opencode auth login

**Desktop app:** download `PlanForge-…-setup.exe` from the
[latest release](https://github.com/nooblk-98/planforge/releases/latest) and run it. It is not code-signed, so Windows
may warn you: choose "More info", then "Run anyway".

**Command line:** download `planforge.exe` from the [latest release](https://github.com/nooblk-98/planforge/releases/latest), put it in a
folder on your `PATH`, and run `planforge doctor` to check the setup.

Or, with Rust installed, build it from this folder:

    cargo install --path crates/cli
    planforge doctor

## Use the desktop app

Add any folder with code. It does not need git: for a folder without it, PlanForge keeps the history it needs in its
own data folder. Describe a change, approve the plan and watch every file read, command and edit as it happens. Each
run works on a copy and, when it finishes, is added to the branch you have checked out; Undo takes it back out. If its
test fails or cannot run, it waits for you to add it. The branch is shown under the message box, where you can switch
it. The panel on the right shows the stages, file changes, usage, and the Undo, Commit, Push and pull request buttons.

The planner decides how much a message needs. It answers a question itself, makes a small edit without a separate
review, offers a button when you ask to merge or commit, and hands anything larger to the coding and review stages.

"Settings" shows whether each subscription is signed in, and sets each stage's agent, model and skills. The model list
comes from your installed Claude Code, OpenCode or Codex. Ctrl K searches projects and past runs, Ctrl N starts a new
run, and the square button stops a running one. It shares settings, skills and project memory with the command line.

When a new version is out, the sidebar shows "Update to v…". It lists what changed, and "Update now" downloads the
installer, checks it against the release's checksum and starts it. The app asks GitHub for new releases when it starts
and every six hours, and sends nothing about you.

Closing the window does not stop an agent that is already working: press Stop first.

## Use the command line

From a project folder:

    planforge run "Add a /health endpoint" --test "pytest -q"

Each run starts in a fresh folder with only your committed files. If tests need installed dependencies, add a setup
command such as `--setup "npm ci"`. It must not change tracked files or leave files that `.gitignore` misses.

You approve the plan first. Work happens on a new branch in a separate folder, so your files stay untouched.

After each run PlanForge prints what Claude and OpenCode used, and saves a JSON record with the usage, attempts and
outcome. The dollar figures are the CLIs' estimates, not a subscription bill.

Right-click a project or chat to rename or remove it. "Run the project" in the chat runs it with the Test stage's
agent. "Settings", then "Agents", edits what each stage is told to do.

"Run app" starts the project and shows it beside the chat. A folder with an `index.html` is served on your computer
only. A `package.json` script runs through `npm`. Otherwise type the run command. A model never supplies it.

## The five stages

A run shows one line per stage with a spinner, then a tick or a cross and the time it took.

| Stage | Runs on | What it does |
| --- | --- | --- |
| Plan | Claude | Splits your goal into tasks. You approve them. |
| Work | OpenCode | Writes the code, then your test command runs. |
| Review | Claude | Reviews the diff and suggests lessons. |
| Test | Claude | Runs what was built and reports whether it works. |
| Publish | Claude | Writes the pull request. |

After a passing run, if the repository has an `origin` remote, PlanForge asks before it writes the pull request, and
asks again before it pushes. From your main branch, a pull request gets a new feature branch; from any other branch,
that branch is used. It opens the pull request with the GitHub CLI (`gh`) if you have it. It never merges on GitHub.

### Another CLI for a stage

Claude, OpenCode or Codex can run any stage. Pick it in the model picker or with:

    planforge agent review codex
    planforge agent work codex

Plan, review and publish are read-only on all three: Claude gets only reading tools, Codex runs in its read-only
sandbox, and OpenCode runs an agent that denies everything but reading. In the work stage they edit files in the
run's own worktree and may not commit or push.

### A model for each stage

    planforge model plan opus
    planforge model work opencode-go/glm-5.2
    planforge model review sonnet
    planforge model publish haiku
    planforge model

`opencode models` lists the work models. `planforge model plan --reset` goes back to the CLI's default. For one run,
use `--planner`, `--coder`, `--reviewer` or `--publisher`.

To set how hard a stage thinks, use the Thinking buttons in the model picker, or:

    planforge effort plan high
    planforge effort plan --reset

### Permission levels

Pick one under the message box, or with `planforge run "..." --mode manual|auto|uninterrupted`.

- Manual: you approve the plan, then each task's changes before they are committed.
- Auto (default): you approve the plan.
- Uninterrupted: it plans and runs without asking. Pushing and saving lessons still ask.

### Skills for each stage

    planforge skill add work C:\skills\tdd
    planforge skill add review https://github.com/you/your-skills
    planforge skill add all C:\skills\house-style
    planforge skill list
    planforge skill remove work tdd

A skill is a folder with a `SKILL.md` that starts with a `name` and a `description`. A stage's agent is told to use
every skill installed for it, and still has the skills you installed in Claude Code or OpenCode yourself. Claude stays
read-only whatever a skill says, and skills with `hooks` are refused. A work skill can make the work agent run commands,
so read a skill before you install it.

Project memory is stored in `%APPDATA%\PlanForge`. `planforge memory` shows it.

## Release

Add a section to `CHANGELOG.md`, raise `version` in `Cargo.toml`, run `cargo check` so `Cargo.lock` follows, and merge to `main`. The Release workflow
tests, builds and publishes `v<version>` with the Windows exe. A version that is already released is skipped.

## Build the desktop app

With Rust and Node installed:

    cd crates/desktop
    npm ci --prefix ui
    ui\node_modules\.bin\tauri build

## Safety

OpenCode can run commands as your Windows user, and there is no sandbox yet. Use it only on repos you trust.

# PlanForge

Claude plans and reviews. OpenCode writes the code. It uses the Claude Code and OpenCode logins you already have.

## Set up on Windows

You need Git, Claude Code and OpenCode installed. Sign in once:

    claude auth login
    opencode auth login

Download `planforge.exe` from the [latest release](https://github.com/nooblk-98/planforge/releases/latest), put it in a
folder on your `PATH`, and run `planforge doctor` to check the setup.

Or, with Rust installed, build it from this folder:

    cargo install --path crates/cli
    planforge doctor

## Use it

From a project folder:

    planforge run "Add a /health endpoint" --test "pytest -q" --planner opus --coder opencode-go/glm-5.2

Each run starts in a fresh folder with only your committed files. If tests need installed dependencies, add a setup
command such as `--setup "npm ci"`. It must not change tracked files or leave files that `.gitignore` misses.

You approve the plan first. Work happens on a new branch in a separate folder, so your files stay untouched.
`opencode models` lists the coder models you can use.

After each run PlanForge prints what Claude and OpenCode used, and saves a JSON record with the usage, attempts and
outcome. The dollar figures are the CLIs' estimates, not a subscription bill.

Project memory is stored in `%APPDATA%\PlanForge`. `planforge memory` shows it.

## Release

Raise `version` in `Cargo.toml`, run `cargo check` so `Cargo.lock` follows, and merge to `main`. The Release workflow
tests, builds and publishes `v<version>` with the Windows exe. A version that is already released is skipped.

## Safety

OpenCode can run commands as your Windows user, and there is no sandbox yet. Use it only on repos you trust.

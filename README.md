# PlanForge

Claude plans and reviews. OpenCode writes the code. It uses the Claude Code and OpenCode logins you already have.

## Set up on Windows

You need Git, Claude Code and OpenCode installed. Sign in once:

    claude auth login
    opencode auth login

With Rust installed, build it from this folder and check the setup:

    cargo install --path crates/cli
    planforge doctor

## Use it

From a project folder:

    planforge run "Add a /health endpoint" --test "pytest -q" --planner opus --coder opencode-go/glm-5.2

You approve the plan first. Work happens on a new branch in a separate folder, so your files stay untouched.
`opencode models` lists the coder models you can use.

Project memory is stored in `%APPDATA%\PlanForge`. `planforge memory` shows it.

## Safety

OpenCode can run commands as your Windows user, and there is no sandbox yet. Use it only on repos you trust.

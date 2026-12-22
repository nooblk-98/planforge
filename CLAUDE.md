# PlanForge

A Windows-first desktop app in Rust. Claude Code plans and reviews; OpenCode writes the code.
Both run as the user's installed CLIs with their existing sign-ins.

## Layout
- `crates/core`: the engine. No UI code.
- `crates/cli`: thin command-line front end.
- `crates/desktop`: Tauri app over the same engine. React UI in `ui/`. Plain `cargo` commands skip it; after changing
  it, run `npm run build` in `ui/`, then `cargo clippy -p planforge-desktop -- -D warnings`.
- `MEMORY.md`: decisions, facts and status. Read it first and keep it current.
- `docs/SCOPE.md`: what is in and out of scope.
- `docs/ROADMAP.md`: what is built and what comes next. Update it when a phase changes.

## Rules
- Never read, store or send Claude credentials, and never add a Claude login screen. Run the unmodified `claude` program.
- Keep removing `ANTHROPIC_API_KEY` from Claude's environment, or runs bill the API instead of the subscription.
- Only Claude and OpenCode are supported. Do not add a provider abstraction for others.
- Send prompts through stdin, never as arguments. Windows limits command lines.
- Claude gets read-only tools, plus `Skill` to load instructions. Only OpenCode edits files.
- The test command comes from the user, never from a model.
- Save a lesson only after the user approves it.
- Each run stays on its own branch and worktree. Never merge for the user. Push only the run's branch, only after
  the user says yes in the publish stage.
- Windows is the release target. Keep platform code behind `cfg` in `process.rs` and `locate.rs`.

## Before finishing a change
    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test

Tests use fake CLIs, so they never spend subscription usage.

## Code from T3 Code
It is MIT licensed (github.com/pingdotgg/t3code). When you copy a file, add its notice to
`THIRD_PARTY_NOTICES.md`. Never use the T3 name, logo or icons.

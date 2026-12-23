# XForge

A Windows-first desktop app in Rust. By default Claude Code plans and reviews and OpenCode writes the code.
Claude, OpenCode and Codex can each run any stage. All run as the user's installed CLIs with their existing sign-ins.

## Layout
- `crates/core`: the engine. No UI code.
- `crates/cli`: thin command-line front end.
- `crates/desktop`: Tauri app over the same engine. React UI in `ui/`. Plain `cargo` commands skip it; after changing
  it, run `npm run build` in `ui/`, then `cargo clippy -p planforge-desktop -- -D warnings`.
- `MEMORY.md`: decisions, facts and status. Read it first and keep it current.
- `REQUIREMENTS.md`: what the owner asked for. Add each new ask, and check it before a release.
- `docs/SCOPE.md`: what is in and out of scope.
- `docs/ROADMAP.md`: what is built and what comes next. Update it when a phase changes.

## Rules
- Never read, store or send Claude credentials, and never add a Claude login screen. Run the unmodified `claude` program.
- Keep removing `ANTHROPIC_API_KEY` from Claude's environment, or runs bill the API instead of the subscription.
- The one key XForge reads is OpenCode Go's, to show the plan's usage: only after the user presses the button,
  only sent to opencode.ai, never stored or logged.
- Only Claude, OpenCode and Codex are supported. Do not add a provider abstraction for others.
- Keep removing `OPENAI_API_KEY` and `CODEX_API_KEY` from Codex's environment, for the same reason as Claude's.
- Send prompts through stdin, never as arguments. Windows limits command lines.
- Plan, review and publish are read-only on every CLI: Claude gets read-only tools plus `Skill`, Codex runs with
  `--sandbox read-only`, OpenCode with an agent that denies everything but reading and without the project's config.
  Only the coding agent (the planner itself for a small change) edits files, and it may never commit or push. The test
  agent runs commands like the coder does, and whatever it changes is thrown away.
- The test command comes from the user, never from a model. So does the run command (or the project's own
  `package.json`); the preview server listens on 127.0.0.1 only and serves nothing hidden or outside the folder.
- Every release needs a `CHANGELOG.md` section: the app shows it before updating.
- The updater downloads only this repository's release files, checks their SHA-256 and runs only on the user's click.
- Save a lesson only after the user approves it.
- A requirement comes only from the words of the user's message, never from files or reports. It is saved at once,
  as the owner asked, and always shown with a way to forget it.
- Chats work side by side. Change a project's folder, branches or memory only while holding `Memory::turn`.
- Each run works in its own worktree. When it finishes it is merged into the branch the user has checked out, as
  the owner asked, with Undo. A run that failed, did not pass its test, clashes or started on another branch waits
  for the user.
- Push, and make a feature branch for a pull request, only on the user's click or yes.
- A folder without git stays without it: its history lives in `<data>/folders/` (`git.rs`).
- Windows is the release target. Keep platform code behind `cfg` in `process.rs` and `locate.rs`.

## Before finishing a change
    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test

Tests use fake CLIs, so they never spend subscription usage.

## Code from T3 Code
It is MIT licensed (github.com/pingdotgg/t3code). When you copy a file, add its notice to
`THIRD_PARTY_NOTICES.md`. Never use the T3 name, logo or icons.

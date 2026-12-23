# Project memory

Read this first in every session. Record decisions and facts here, not session logs. Rules are in `CLAUDE.md`,
scope in `docs/SCOPE.md`, phases in `docs/ROADMAP.md`.

## Goal
A desktop AI coding app. Claude plans, thinks and reviews on the owner's Claude subscription. OpenCode models write
the code on the owner's OpenCode subscription. Each project has its own memory. SSH servers can act as remote sandboxes.

## Decisions (2026-12-22)
- Rust. Windows release first, other platforms later.
- Claude, OpenCode and Codex. The owner asked for Codex on 2026-12-22. No other providers.
- Drive the installed CLIs with their own sign-in, as T3 Code does. No API keys for Claude.
- Reuse T3 Code's UI ideas and standalone components (MIT) under our own branding.
- Build the engine and CLI first, then the Tauri desktop app.
- "PlanForge" is a working name.

- Four stages: plan, review and publish on Claude, work on OpenCode. Each has its own model and skills, and uses all
  its skills by default. The owner asked for this on 2026-12-22.
- Publish asks first, then pushes and opens a PR with `gh`. It never merges on GitHub.
- Stage skills live in `<data>/skills/<stage>/`, a Claude plugin folder (`--plugin-dir`) that OpenCode reads through
  `skills.paths`.

- The owner wants both a CLI and a desktop GUI, in the manner of T3 Code (2026-12-22). The UI follows
  T3 Code's color tokens, layout and settings (Tailwind, Base UI, lucide); no T3 files are copied, because its screens
  depend on its own server. The owner said on 2026-12-22 that reusing its UI is fine, with the MIT notice.
- Any folder can be a project, without git (owner, 2026-12-22): plain folders get a git directory in
  `<data>/folders/`, used through `GIT_DIR`. Nothing is written into the folder.
- A finished run merges into the checked-out branch by itself, with Undo; feature branch only for a PR (owner,
  2026-12-22, "like Claude desktop"). The private worktree goes once the run is added;
  Undo brings it back.
- A run whose test failed or could not run is not merged by itself (owner, 2026-12-23). Small changes are not tested,
  so they still merge, unless they build on such a run.
- The planner picks per message: answer, small edit by itself (`direct`, no review), `action` apply or commit, or
  full hand-off. The owner rejected a manual simple/agentic toggle.
- Follow-ups stay in one chat; until applied, the next run starts from the previous run's worktree.
- Release after each finished piece of work, once every check passes (owner, 2026-12-23).
- A run lives in its record (`records.rs`), not in the app's memory: base and tip commit, undo, held and tasks. The
  desktop finds what a follow-up builds on, what Undo needs and what Continue can do from there. Finished tasks are
  counted by commits, so a record cut off by a crash still works. A record that says "running" while no run works is
  shown as cut off.
- Chats work side by side (0.18.0). Stop is a token per action, held by its thread (`process::Action`), so an action must
  stay on one thread. Events, answers and Stop go by chat id (`WORKING` in the desktop's `main.rs`); in the window each
  open chat is a `Work` (`session.ts`), looked after by a `Keeper`. What runs of a project share (its folder, branches
  and memory) is changed only while holding `Memory::turn`. There is no limit on how many work at once.
- Every git call sets `GIT_OPTIONAL_LOCKS=0` and tries again while `index.lock` is held: a `git status` for the window
  once made `merge --abort` fail and left the folder in the middle of a merge.
- Agents of two runs can want the same port, so the test prompt tells them to use one of their own.
- Each agent runs in a Windows job object (`process::Group`) that ends with it or with the app.
- OpenCode trusts the `PWD` variable over its working directory, so XForge removes it for every program it starts.
- Pictures are copied to a folder of their own, so an agent that may read them cannot read what lies beside them.
- The activity feed reads `stream-json` (Claude), `--json` (Codex) and `--format json` (OpenCode) in `activity.rs`.
- Model lists come from the CLIs: Claude's `initialize` control request (spends nothing), `opencode models`,
  `codex debug models`. Sign-in comes from each CLI's own status command.

- Codex 0.179.0 has no setting for an extra skills folder, so its prompt lists the stage's `SKILL.md` paths. Its
  flags were checked against `--help`; a signed-in run was only tried up to its
  usage limit.

- The planner answers a message that asks for no change (`Plan.answer`), so a greeting never starts the pipeline.
- Any of the three CLIs can run any stage (owner, 2026-12-22). Claude edits files only when picked for work.
  OpenCode's read-only stages use an agent that denies all but reading, with project config off. Neither has been
  tried signed in.

- Each stage has an optional effort, from the levels its CLI lists for the model (`--effort`,
  `model_reasoning_effort`, `--variant`). Permission levels: manual, auto (default), uninterrupted. Push always asks.

- Test stage between review and publish (owner, 2026-12-22): the agent runs the app in the worktree and ends with
  `RESULT: PASS` or `FAIL`; looped fixes; skipped for `direct` changes; never fails the run.

- Review and Test loop back to Work up to `rounds` (Settings, default 3). Stage instructions are editable
  (`settings.prompts`); goal, diff and safety lines are appended by the engine (owner, 2026-12-22).
- Publish means commit, push, or pull request (owner).

- "Run app" (owner, 2026-12-22, "like Claude desktop"): `run.rs` serves `index.html` or runs the `package.json`
  script, shown in an iframe preview. Planner action `run` starts it; `test` has an agent check it.
- A conversation is one saved chat (`<memory>/chats/`); only New starts another (owner, 2026-12-22). Usage in the
  right panel starts folded.
- Better components and layout, queued messages and notifications (owner, 2026-12-23, "Do all"). The queue lives in the
  window (`App.tsx`, `goesOn` in `session.ts`) and only ever follows the chat on screen. Notifications are Windows
  toasts (`process::notify`); a debug build shows them under PowerShell's name.
- The app was renamed from PlanForge to XForge (owner, 2026-12-23). Only what people see changed. Kept on purpose: the
  data folder `%APPDATA%\PlanForge`, `PLANFORGE_*` variables, the `planforge` command and crates, `planforge/<id>`
  branches, the bundle identifier `dev.planforge.desktop` (window data and notifications hang on it) and the repository
  name, which the updater in installed copies asks for. Windows sees a new product name as a new app, so
  `crates/desktop/installer.nsh` removes the old one. `test-update.ps1` checks that in CI by updating a real 0.15.1.
- The logo is `crates/desktop/icons/icon.svg` (copied to `ui/public/`). The other icons are made from it with
  `tauri icon` on a 1024 px PNG.
- Run records keep `base_commit` and `tip_commit`, because adding a run deletes its branch. An earlier run's changes
  are read back from them (`git::earlier`). Older records have neither.
- OpenCode Go usage reads the Go key from OpenCode's `auth.json`, only after the user turns it on. Not yet tried
  with a real key; the endpoint address is taken from OpenCode's docs and T3 Code, so both are tried.

## Facts worth keeping
- `claude -p` and the Agent SDK draw on the plan's normal limits when signed in with a plan. Anthropic announced and then
  paused a change to this in June 2026, so check again before a release:
  https://support.claude.com/en/articles/15036540
- Before publishing the app, check Anthropic's rules on third-party apps and plan sign-in:
  https://code.claude.com/docs/en/legal-and-compliance
- Flags were checked against Claude Code 2.1.354 and OpenCode 1.19.6. OpenCode 2 is a separate package
  (`@opencode/cli`) and is untested here.
- T3 Code's web app is about 424,000 lines tied to its own server, so forking it does not fit a Rust backend.

## Status
- Built: engine, CLI and the desktop app. The loop passes tests with fake CLIs. Run records hold usage and outcome; `--setup`
  prepares each new worktree.
- CI builds and tests on Windows, but the end-to-end tests with fake CLIs are Unix-only.
- Tried on Windows with real agents (2026-12-23): Claude plans from a pasted picture and reviews, OpenCode codes and
  tests, a real Codex usage limit, Continue with another agent and after a crash, a comment on a line, two chats at once in one project.
- Not yet done: a full Codex run, a pull request on GitHub made from the app, a stage skill loaded in a real run, SSH
  remotes, sandboxing.

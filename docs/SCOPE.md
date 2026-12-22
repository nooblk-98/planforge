# Project scope

## What it is
A desktop AI coding app that uses two subscriptions the owner already has. Claude does the thinking: planning,
reviewing and suggesting lessons. OpenCode models do the typing. The point is better results per unit of Claude usage
than Claude Code alone.

## Who it is for
First, the owner's own use. Publishing comes later and depends on the rules in `MEMORY.md`.

## In scope
| Feature | Requirement | State |
| --- | --- | --- |
| Subscriptions | Use the installed `claude` and `opencode` CLIs and their logins. No Claude API key. | Built |
| Planning | A question gets an answer. For a change, the planner reads the repo without write access and returns small tasks with acceptance checks. The user approves. | Built |
| Coding | OpenCode does one task at a time on a separate branch and worktree. | Built |
| Checking | Run the user's test command, then a Claude review of the diff. Two retries, then stop and ask. | Built |
| Project memory | Separate Markdown memory for each project. Lessons are saved only after approval. | Built |
| Stages | Plan, work, review and publish, each with its own model and skills, and a live view of progress. | Built |
| Publishing | After a yes, push the run's branch and open a pull request. | Built |
| Any CLI, any stage | Claude, OpenCode or Codex, with its own login, can run each stage. | Built |
| Desktop app | Windows app with projects, plan approval, live progress and diffs, in the style of T3 Code. | Built |
| SSH remotes | Add servers as SSH endpoints and run tasks there in a container. | Planned |
| macOS and Linux | Ports after the Windows release. | Later |

## Out of scope
- Agents other than Claude Code, OpenCode and Codex.
- A new coding agent, model gateway or token resale.
- A Claude login inside the app.
- Merging or pushing without the user's click or yes.
- Mobile apps, team accounts and cloud hosting.

## How it works
    goal -> Claude plans -> user approves
         -> for each task: OpenCode codes -> tests -> Claude reviews -> commit
                                ^______ feedback, at most 2 retries ____|
         -> Claude runs the app, one round of fixes if it fails
         -> Claude suggests lessons -> user approves -> project memory
         -> user says yes -> Claude writes the pull request -> user approves -> push

## Technology
Rust engine shared by the CLI and the desktop app. Tauri 2 with a React UI for the desktop app. Memory and run records
are files in `%APPDATA%\PlanForge`.

## Risks
- **Little advantage.** OpenCode and T3 Code already have desktop apps, and T3 Code can delegate between agents and
  run workflows. The planner and coder loop with project memory must prove itself first (roadmap phase 2).
- **Policy.** Subscription use through `claude -p` could change.
- **Safety.** Until sandboxing exists, OpenCode runs commands as the user.
- **CLI changes.** Both CLIs change quickly and may break flags or output formats.

## Done means
Version 1 is ready when a Windows user can install the app, add a project, approve a plan, watch it run, review the
diff and merge the branch without using a terminal.

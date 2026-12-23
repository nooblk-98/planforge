# Requirements

What the owner has asked XForge to do or be. Add each new ask here, and check the list before a release.

## Shape
- A CLI and a Windows desktop app over the same engine. Public repository.
- The interface follows T3 Code and other open-source coding desktop apps, with XForge's own name and branding.
- The app is called XForge (owner, 2026-12-23), and has a proper logo of its own.
- Components and arrangement are as good as in other desktop AI clients: one right panel with tabs, a clear state for
  each chat, nothing misleading, and usable in a small window, light and dark.
- Windows notifications when a run needs the user or ends while they are in another window, with a switch in Settings.
- In-app updater that shows the changelog. A version bump builds and releases the Windows files by itself.
- The app shows each CLI's sign-in status, and in the right panel how much of each subscription is used (OpenCode
Go too). It starts folded.

## Stages
- Plan, Work, Review, Test, Publish. Each has its own CLI (Claude, OpenCode or Codex), model (from the CLI's own
  list), thinking level, skills (all used by default) and instructions the user can edit.
- The composer shows a preset menu, the Plan → Publish row and an Edit button.
- The planner itself decides whether to answer, make a small change, or hand off. No mode switch, and a simple
  question is never an error.
- Review and Test send work back until it passes, up to a limit the user sets. A test failure goes back to Plan.
- Test runs the app. Publish means commit, push or create a pull request.
- Permission levels: manual, auto, uninterrupted.

## Working in a project
- Work lands on the branch that is checked out, like the Claude desktop app. A new branch is made only for a pull
  request. The branch is shown under the composer and can be switched there.
- Work that failed its test, or could not be tested, is not added by itself; the user can add it anyway.
- Stop ends the run and nothing else: the chats, branch switcher and usage keep working.
- Any folder, with or without git. Never set git up in the home folder, Documents or a system folder.
- Follow-ups stay in the same chat, in the order things happened; only New starts another, and the sidebar lists
  chats. Long messages fold behind an expand button.
- A message sent while a run is going waits and is sent when the run ends. After a failure, a stop or an open decision
  it waits for the user.
- A run that ended early can go on from its last finished task, also after a restart and with another agent.
- Chats work side by side, each with its own Stop and approvals. Closing the window during a run asks first.
- A waiting task can be sent back with what should be different, and changed lines can be commented on.
- Every read, edit and command shows while it happens, and so do file changes with their diffs.
- Attach or paste files and pictures, `@` names a file, drag and drop, open the folder.
- The right panel holds stage progress, file changes, Merge, Run app, See changes, Commit and Open folder, with the
  changes and the preview as tabs beside it. The chat
  has no result cards, only a line. Publishing is in the panel too.
- No test-command button under the composer.
- "Run app" starts the project and shows it in a preview beside the chat.
- Projects in the sidebar fold and unfold with a click, each on its own.
- The sidebar has New, Search and Projects, and a right-click menu (rename, delete and so on).
- XForge remembers what the user asks a project to always do, so it is said once.

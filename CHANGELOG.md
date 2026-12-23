# Changelog

## 0.18.0
- Chats work side by side, in one project or in several. Each has its own progress, Stop button, approvals and waiting
  messages, and you can start a new one while others work. More chats at once also use your plans' limits faster.
- Runs of the same project are added to your folder one after the other. If two changed the same lines, the second one
  asks whose version to keep, in its own chat.
- The sidebar marks every chat that works, needs you, or finished while you were looking at another one.
- Fixed: when a run clashed with your folder, the folder could be left in the middle of a merge. A merge you are doing
  yourself is never touched.

## 0.17.1
- Fixed: a project in the sidebar could be opened but not folded again. Clicking it now does both, several can be open
  at once, and XForge remembers which. To start a chat in a project, use its New chat button.

## 0.17.0
- Continue: a run that was stopped, failed, hit a usage limit or was cut off when the app closed can go on from its last
  finished task. You can choose another agent first. A test that could not run can be tried again by itself.
- Read other chats while a run works. There is still one run at a time.
- A task that waits for your approval can be sent back with what should be different. In Changes, click a line number
  to comment on that line, then send all comments at once. After a run they go out as your next message.
- Attach or paste pictures (PNG, JPG, GIF, WebP) as well as text files.
- Closing the window during a run asks first. No agent, or server it started, keeps running after it is done or after
  the app closes.
- Chats survive a restart: a follow-up still builds on work that is not in your folder yet, Undo still works, and the
  chat shows its last run with everything you can do with it.
- A pull request describes everything on its branch, not only the last run. If one is already open, it gets the new
  commits instead of an error. A push that is refused because origin is ahead says what to do.
- Fixed: started from a Git Bash window, OpenCode worked in the folder of that window instead of the run's own copy.
- Fixed: a crash or a full disk could leave half-written settings, chats or run records.
- When Codex or OpenCode answers in a form that cannot be read, it is asked once more before the run fails.
- A run's own copy of the files is removed once the run is in your folder, which saves disk space.

## 0.16.0
- PlanForge is now called XForge, with a new logo. The update replaces the installed app and keeps your chats, settings
  and memory. The command line is still `planforge`.
- A calmer look: finished activity folds to one line, only chats that need a look are marked, menus and dialogs open
  softly, and the dark theme is a soft black instead of pure black.
- A new chat offers a few things to start with. Pointing at an icon says what it does and its shortcut, and every
  project in the sidebar has its own New chat button.
- The right side is one panel with tabs: Run, Changes and Preview. In a small window it lies over the chat instead of
  squeezing it. Ctrl J shows or hides it, and Esc goes back from Changes or Preview.
- The top bar says where a chat stands, such as working, needs your approval, not added yet or did not finish.
- Send a message while a run is going: it waits above the message box and is sent when the run ends. It waits for you
  if the run failed, was stopped or needs a decision. You can edit or remove it.
- Windows tells you when a run needs you or ends while you are in another window. Turn it off in Settings, General.
- Each chat keeps its own unsent message, and an error stays with the chat it belongs to.
- Search finds chats by the name you gave them and by any message in them.
- While a run works in one project, the other projects say so and show their own branch.
- Branches and uncommitted changes are read again when you come back to the window.
- A chat you open again shows its last run's changes, and so does an earlier run. Runs made before this version do not.
- Changes have syntax colours. Plans, answers, memory and update notes are laid out instead of showing raw Markdown.
- When git refuses to switch branch, you see which files are in the way.
- The clock stops while a run waits for your approval. A small change says that it was not reviewed or tested.
- The window no longer opens taller than the screen.

## 0.15.1
- Fixed: after Stop, the chats, the branch switcher and OpenCode's usage disappeared until the next message.
- A run whose test failed or could not run is no longer added to your branch by itself. The chat says why, and you can
  still add it from the right panel. The command line asks first.

## 0.15.0
- OpenCode Go's session, week and month usage in the Usage panel. Press "Show Go plan limits" once: PlanForge then
  reads your Go key from OpenCode's file and sends it only to opencode.ai. You can turn it off there too.
- A new message stays in the open chat, and the sidebar lists chats, not single runs. Only New starts another.
- Usage starts folded. Click it to open it.
- While a run is going, the Result card says when its changes can be added.
- The stage card is no longer squeezed, shows all five stages, marks one as running at a time and no longer cuts off the agent's name.
- The Publish card is tidied, and offers to add a GitHub remote when there is none.

## 0.14.0
- A finished run is added to the branch you have checked out, by itself. Undo in the right panel takes the last one
  back out. While it runs, the agent still works in a private copy, so your own edits are safe.
- The branch is shown under the composer, and you can switch it there.
- A new branch is made only for "Create pull request" from your main branch. "Push" sends the branch you are on.

## 0.13.0
- When testing fails, the findings go back to Plan. The planned fix is coded, reviewed and tested again, up to your
  limit in Settings. If the tester itself cannot run, you now see why.
- The five model menus are now a preset (Default, Best quality, Balanced, Fast and cheap, or your own), the
  Plan to Publish row, and Edit for each step's model, thinking level and skills.
- The chat has no result cards. Merge, Run app, See changes, Open folder, Commit, Push branch and Create pull
  request are in the right panel.
- The "No test" button under the composer is gone. The Test stage works out how to test; a test or setup command can
  still be set in Settings, under Projects.
- The right panel shows usage for each connected subscription: Claude and Codex plan limits with reset times, and
  what OpenCode spent on this PC in the last 30 days.
- PlanForge remembers what you ask a project to always do, shows what it saved with a Forget button, and gives it to
  every later plan, task, review and test.

## 0.12.0
- "Run app": starts your project and shows it in a preview beside the chat, with its log, Stop, Reload and Open in
  browser. Type "run app" or press the button. Web pages are served by PlanForge; projects with a `package.json`
  run their `dev` or `start` script; for anything else, type the run command once.

## 0.11.0
- Ask it to run or check the project and it does, with the Test stage's agent, and reports what works.
- Review and Test send work back until it passes, up to the limit you set in Settings (3 by default).
- Publish offers three choices: commit to your folder, push the branch, or create a pull request.
- Right-click a project or chat: new chat, open folder, copy path, rename, remove or delete.
- Settings, Agents: edit each stage's instructions, or reset them to the default.

## 0.10.2
- When your folder has its own version of a file a run wrote, Apply now asks which to keep, instead of failing
  with an empty message. Replaced files are kept in a backup.
- "Open folder" opens your project folder on Windows, not Documents.
- A folder without git no longer shows a Commit box.
- No more "Remember for this project?" tips about PlanForge's own messages.

## 0.10.1
- Fixed: a run could fail with "No files were changed" while the files appeared in your own folder. The plan named
  your folder, so the coder wrote there instead of in the run's copy.
- Long messages, plans and test reports start folded, with "Show more".
- The right panel lists the files being created, changed and deleted while the run goes. Click one for its diff.
- The chat reads in order (planning, the plan, then the work) and follows the work as it happens.

## 0.10.0
- A Test stage before Publish runs what was built: it starts the app, tries it and runs your project's tests, then
  says whether it works. If it does not, the coder gets one round to fix it. It has its own agent, model and skills.
- A server an agent leaves running no longer keeps a step from finishing.

## 0.9.0
- Watch the agents work: every file read, search, command and edit appears in the chat as it happens.
- A panel on the right shows the four stages, with buttons to merge the changes into your folder and to commit.
- When a run finishes, "Apply to my folder" puts the changes into your project. No terminal needed.
- Keep chatting: the next message stays in the same conversation and builds on the last run.
- Folders no longer need git. PlanForge keeps its history in its own data folder and adds nothing to yours.
- The planner decides what a message needs: an answer, a small edit it makes itself, merging or committing
  (you press the button), or the full plan, code and review.

## 0.8.1
- Fixed: adding a folder could set up git in a folder above it, such as Documents, and try to commit everything
  there. Setup now stays inside the folder you choose, refuses your home, Documents, Desktop, Downloads, drives,
  system folders and very large folders, removes what it made if it fails, and shows short errors.
- Empty folders can be added.

## 0.8.0
- Permission levels: Manual asks before the plan runs and before each task is committed, Auto (the default) asks
  once for the plan, Uninterrupted plans and runs without asking. Pushing always asks. Command line: `--mode`.
- Choose how hard each stage thinks (low, medium, high and up) in the model picker, from the levels your Claude
  Code, OpenCode or Codex lists for that model. In the command line: `planforge effort plan high`.

## 0.7.0
- Ask a question or say hello and get an answer. Only a change goes through plan, work, review and publish.
- Claude, OpenCode and Codex can each run any of the four stages.
- The message box can attach text files (also by drag and drop), mention project files with @, switch or open
  project folders, show the folder in File Explorer and shows the branch. Up arrow brings back your last message.

## 0.6.0
- Better changes view: line numbers, side-by-side view, totals, expand or collapse all, copy path, drag to resize.
- A "files changed" bar above the message box brings the changes back after you close them.
- "Change plan" lets you say what to do differently before anything is written.
- Hide the sidebar with Ctrl B. Past runs show how long ago they started.
- Live step activity has an icon for each action, and the branch and folder can be copied.

## 0.5.0
- New interface and settings screen, in light and dark.
- Sidebar with New, Search (Ctrl K) and Projects. Past runs are listed under each project.
- Model picker that lists what your installed Claude Code, OpenCode and Codex offer.
- Subscriptions screen showing whether each one is signed in.
- Any folder can be a project. For one without git, the app asks, then sets it up.
- A Stop button for a running plan or run.
- Changes open in a panel beside the run.

## 0.4.0
- Codex can run any stage. Choose it under "Agents and skills", or with `planforge agent <stage> codex`.
- The desktop app tells you when a new version is out, shows what changed and installs it with "Update now".

## 0.3.0
- New desktop app for Windows: projects, plan approval, live steps, changes, lessons and publishing.
- Model and skill settings for each stage.

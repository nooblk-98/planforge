//! The desktop app. It calls the same engine as the CLI and keeps no logic of its own.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chats;
mod go_usage;
mod update;

use anyhow::{anyhow, bail, Context, Result};
use planforge_core::{
    account::{self, Model, Status},
    clis::Clis,
    context::{self, Turn},
    git,
    limits::{self, Limits},
    memory::{self, Memory},
    opencode,
    pipeline::{Approval, Event, Finished, Pipeline, Plan},
    process,
    publish::{self, Draft, Published},
    run, skills,
    stage::{Agents, Cli, Permission, Settings, Stage, BUILT_IN_PRESETS},
    update::Update,
    usage::Totals,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State, UserAttentionType};

const AGENT_TIMEOUT: Duration = Duration::from_secs(20 * 60);

#[derive(Clone, Serialize, Deserialize)]
struct Project {
    path: PathBuf,
    /// What the user renamed it to. `None` shows the folder's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    /// How to start it, when the user had to say. `None` keeps what was saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    run: Option<String>,
    /// Both commands are typed by the user, never suggested by a model.
    #[serde(default)]
    test: String,
    #[serde(default)]
    setup: String,
}

/// The run on screen, from its plan to its pull request.
struct Run {
    project: Project,
    goal: String,
    plan: Plan,
    finished: Option<Finished>,
    usage: Totals,
    /// Set when this follows up on a run whose changes are not in the folder yet.
    from: Option<Last>,
}

/// The newest finished run, which a follow-up message builds on until it is applied.
#[derive(Clone)]
struct Last {
    path: PathBuf,
    worktree: PathBuf,
    branch: String,
    base_branch: Option<String>,
}

/// One agent action at a time: a command holds this lock for as long as it works.
#[derive(Default)]
struct App(Arc<Mutex<Current>>);

#[derive(Default)]
struct Current {
    run: Option<Run>,
    last: Option<Last>,
    /// The newest applied run, so it can be taken back out.
    undo: Option<(String, PathBuf, git::Undo)>,
}

/// Where a run waiting for approval hears the user's answer.
#[derive(Default, Clone)]
struct Answer(Arc<Mutex<Option<mpsc::Sender<bool>>>>);

/// Shows one task's changes and waits for a yes or no. Stop counts as no.
fn ask_user(handle: &AppHandle, answer: &Answer, approval: Approval) -> bool {
    let (sender, receiver) = mpsc::channel();
    if let Ok(mut waiting) = answer.0.lock() {
        *waiting = Some(sender);
    }
    let _ = handle.emit(
        "approval",
        json!({ "task": approval.number, "title": approval.task.title, "diff": approval.diff }),
    );
    while !process::stopped() {
        match receiver.recv_timeout(Duration::from_millis(200)) {
            Ok(yes) => return yes,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    false
}

#[tauri::command]
fn answer_step(answer: State<'_, Answer>, approve: bool) {
    if let Some(sender) = answer.0.lock().ok().and_then(|mut w| w.take()) {
        let _ = sender.send(approve);
    }
}

#[tauri::command]
async fn permission() -> Result<Permission, String> {
    blocking(|| Ok(Settings::load(&memory::data_dir())?.permission)).await
}

#[tauri::command]
async fn set_permission(level: Permission) -> Result<(), String> {
    blocking(move || {
        let data = memory::data_dir();
        let mut settings = Settings::load(&data)?;
        settings.permission = level;
        settings.save(&data)
    })
    .await
}

/// Runs blocking work off the UI thread and turns errors into text.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

/// Like `blocking`, with the current run. Refuses while another action is working.
async fn with_run<T: Send + 'static>(
    app: &App,
    work: impl FnOnce(&mut Current) -> Result<T> + Send + 'static,
) -> Result<T, String> {
    let run = app.0.clone();
    blocking(move || {
        let mut run = run
            .try_lock()
            .map_err(|_| anyhow!("Another step is still running."))?;
        // Stop applies to this action, not to the next or to what the window reads after it.
        let _action = process::Action::start();
        work(&mut run)
    })
    .await
}

/// Builds the engine for one action and keeps count of what it spent.
fn with_pipeline<T>(
    handle: &AppHandle,
    project: &Project,
    from: Option<&Last>,
    usage: &mut Totals,
    work: impl FnOnce(&Pipeline) -> Result<T>,
) -> Result<T> {
    if git::usable(&project.path)?.is_none() && git::is_unborn(&project.path) {
        bail!("This repository has no commit yet. Remove the project and add it again.");
    }
    let repo = git::prepare(&project.path)?;
    let data = memory::data_dir();
    let memory = Memory::open(&data, &repo)?;
    let command = |text: &str| (!text.trim().is_empty()).then(|| text.trim().to_owned());
    let on_event = |event: Event| {
        let _ = handle.emit("run-event", &event);
    };
    let agents = Agents::load(&data)?;
    let pipeline = Pipeline {
        clis: Clis::connect(&agents, AGENT_TIMEOUT)?,
        agents,
        // A follow-up starts where the last run ended.
        repo: from.map_or(repo, |last| last.worktree.clone()),
        data,
        memory: &memory,
        setup_command: command(&project.setup),
        test_command: command(&project.test),
        on_event: &on_event,
        usage: (*usage).into(),
    };
    let result = work(&pipeline);
    *usage = pipeline.usage.get();
    result
}

// The arguments are the fields of one request from the window.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
async fn plan(
    handle: AppHandle,
    app: State<'_, App>,
    path: PathBuf,
    goal: String,
    test: String,
    setup: String,
    history: Vec<Turn>,
    files: Vec<PathBuf>,
    follow_up: bool,
) -> Result<Plan, String> {
    with_run(&app, move |current| {
        let project = Project {
            path,
            name: None,
            run: None,
            test,
            setup,
        };
        remember(&project)?;
        let before = current.run.take();
        let from = current
            .last
            .clone()
            .filter(|last| follow_up && last.path == project.path && last.worktree.is_dir());
        let mut usage = Totals::default();
        let mut context = context::build(&history, &files)?;
        if let Some(last) = &from {
            context += &format!(
                "The changes of the last run are on branch {} and are not in the user's folder yet.\n\n",
                last.branch
            );
        }
        let plan = with_pipeline(&handle, &project, from.as_ref(), &mut usage, |p| {
            p.plan_with(&goal, &context)
        })?;
        // An answer leaves nothing to run, unless it is a request to run the project.
        if !plan.tasks.is_empty() || plan.action == "test" {
            current.run = Some(Run {
                project,
                goal,
                plan: plan.clone(),
                finished: None,
                usage,
                from,
            });
        } else {
            // A question after a run leaves that run there to be published.
            current.run = before
                .filter(|run| run.finished.is_some() && run.project.path == project.path);
        }
        Ok(plan)
    })
    .await
}

/// The user approved the plan on screen, or chose not to be asked.
#[tauri::command]
async fn execute(
    handle: AppHandle,
    app: State<'_, App>,
    answer: State<'_, Answer>,
) -> Result<Value, String> {
    let answer = answer.inner().clone();
    with_run(&app, move |current| {
        let run = current.run.as_mut().context("Plan something first.")?;
        if run.finished.is_some() {
            bail!("This plan already ran.");
        }
        let manual = Settings::load(&memory::data_dir())?.permission == Permission::Manual;
        let approve = |approval: Approval| !manual || ask_user(&handle, &answer, approval);
        let mut done = with_pipeline(
            &handle,
            &run.project,
            run.from.as_ref(),
            &mut run.usage,
            |p| p.execute_with(&run.goal, &run.plan, &approve),
        )?;
        // A pull request still goes against the branch the first run started from.
        if let Some(from) = &run.from {
            done.base_branch.clone_from(&from.base_branch);
        }
        current.last = Some(Last {
            path: run.project.path.clone(),
            worktree: done.worktree.clone(),
            branch: done.branch.clone(),
            base_branch: done.base_branch.clone(),
        });
        let view = json!({
            "branch": done.branch,
            "worktree": done.worktree,
            "lessons": done.lessons,
            "tried": done.tried,
            "diff": done.diff()?,
            "canPublish": git::has_origin(&run.project.path)?,
            "usage": run.usage,
        });
        run.finished = Some(done);
        Ok(view)
    })
    .await
}

#[tauri::command]
async fn draft(handle: AppHandle, app: State<'_, App>) -> Result<Draft, String> {
    with_run(&app, move |current| {
        let run = current.run.as_mut().context("There is no finished run.")?;
        let done = run.finished.as_ref().context("The run has not finished.")?;
        with_pipeline(&handle, &run.project, None, &mut run.usage, |p| {
            p.draft(&run.goal, done)
        })
    })
    .await
}

/// The branch the folder is on, which is the one that gets pushed.
fn checked_out(repo: &Path) -> Result<String> {
    git::current_branch(repo)?.context("No branch is checked out. Switch to one first.")
}

/// The user pressed the button that says it pushes. Nothing here merges.
#[tauri::command]
async fn publish_run(app: State<'_, App>, draft: Draft) -> Result<Value, String> {
    with_run(&app, move |current| {
        let run = current.run.as_ref().context("There is no finished run.")?;
        run.finished.as_ref().context("The run has not finished.")?;
        let repo = git::root(&run.project.path)?;
        let (branch, published) = publish::publish(&repo, &checked_out(&repo)?, &draft)?;
        Ok(match published {
            Published::PullRequest(url) => json!({ "branch": branch, "url": url }),
            Published::PushedOnly(why) => json!({ "branch": branch, "pushedOnly": why }),
        })
    })
    .await
}

/// Puts a run's changes on the branch the folder has checked out.
#[tauri::command]
async fn apply_run(
    app: State<'_, App>,
    path: PathBuf,
    branch: String,
    keep: Option<String>,
) -> Result<Vec<String>, String> {
    with_run(&app, move |current| {
        let keep = match keep.as_deref() {
            Some("mine") => Some(git::Keep::Mine),
            Some("runs") => Some(git::Keep::Runs),
            _ => None,
        };
        let repo = git::root(&path)?;
        // Applied to another branch, it would bring the first one's commits along.
        let started = current
            .last
            .as_ref()
            .filter(|l| l.branch == branch)
            .and_then(|l| l.base_branch.clone());
        if let Some(started) = started {
            if !git::is_plain(&repo) && git::current_branch(&repo)?.as_ref() != Some(&started) {
                bail!("This run started on {started}. Switch back to it to add the changes.");
            }
        }
        match git::apply(&repo, &branch, keep)? {
            // Files that clash come back, for the user to choose whose version wins.
            git::Applied::Clash(files) => Ok(files),
            git::Applied::Done(undo) => {
                // The folder now has it, so the next message starts from the folder.
                if current.last.as_ref().is_some_and(|l| l.branch == branch) {
                    current.last = None;
                }
                current.undo = Some((branch, repo, undo));
                Ok(Vec::new())
            }
        }
    })
    .await
}

/// The user pressed Undo: takes the run just applied back out of their branch.
#[tauri::command]
async fn undo_run(app: State<'_, App>, branch: String) -> Result<(), String> {
    with_run(&app, move |current| {
        let (_, repo, undo) = current
            .undo
            .as_ref()
            .filter(|(applied, ..)| *applied == branch)
            .context("Only the last added run can be undone.")?;
        git::undo(repo, undo)?;
        current.undo = None;
        Ok(())
    })
    .await
}

/// The user picked another branch under the composer.
#[tauri::command]
async fn switch_branch(app: State<'_, App>, path: PathBuf, branch: String) -> Result<(), String> {
    with_run(&app, move |_| git::switch(&git::root(&path)?, &branch)).await
}

/// The user pressed Commit: commits what has changed in their folder.
#[tauri::command]
async fn commit_folder(app: State<'_, App>, path: PathBuf, message: String) -> Result<(), String> {
    with_run(&app, move |_| git::commit_all(&git::root(&path)?, &message)).await
}

/// Saves a lesson the user approved.
#[tauri::command]
async fn forget_requirement(path: PathBuf, requirement: String) -> Result<(), String> {
    blocking(move || {
        Memory::open(&memory::data_dir(), &git::root(&path)?)?.forget_requirement(&requirement)
    })
    .await
}

#[tauri::command]
async fn remember_lesson(path: PathBuf, lesson: String) -> Result<(), String> {
    blocking(move || Memory::open(&memory::data_dir(), &git::root(&path)?)?.add_lesson(&lesson))
        .await
}

fn projects_file() -> PathBuf {
    memory::data_dir().join("projects.json")
}

fn load_projects() -> Result<Vec<Project>> {
    let path = projects_file();
    if !path.exists() {
        return Ok(Vec::new());
    }
    Ok(serde_json::from_str(&fs::read_to_string(path)?)?)
}

fn save_projects(projects: &[Project]) -> Result<()> {
    fs::create_dir_all(memory::data_dir())?;
    fs::write(projects_file(), serde_json::to_string_pretty(projects)?)?;
    Ok(())
}

/// Adds the project, or updates its commands.
fn remember(project: &Project) -> Result<()> {
    let mut projects = load_projects()?;
    match projects.iter_mut().find(|p| p.path == project.path) {
        Some(saved) => {
            let name = project.name.clone().or_else(|| saved.name.take());
            let run = project.run.clone().or_else(|| saved.run.take());
            *saved = project.clone();
            saved.name = name;
            saved.run = run;
        }
        None => projects.push(project.clone()),
    }
    save_projects(&projects)
}

/// Past runs of one project, newest first, as recorded by the engine.
fn history(repo: &Path) -> Result<Vec<Value>> {
    let runs = Memory::open(&memory::data_dir(), repo)?.dir.join("runs");
    if !runs.is_dir() {
        return Ok(Vec::new());
    }
    let mut paths: Vec<PathBuf> = fs::read_dir(runs)?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .collect();
    // Named by start time, in milliseconds.
    paths.sort();
    Ok(paths
        .iter()
        .rev()
        .take(30)
        .filter_map(|path| serde_json::from_str(&fs::read_to_string(path).ok()?).ok())
        .collect())
}

#[tauri::command]
async fn projects() -> Result<Vec<Value>, String> {
    blocking(|| {
        load_projects()?
            .into_iter()
            .map(|p| {
                // A moved or deleted folder still shows, so it can be removed.
                let runs = history(&p.path).unwrap_or_default();
                let chats = chats::list(&p.path).unwrap_or_default();
                Ok(json!({ "path": p.path, "name": p.name, "run": p.run, "test": p.test, "setup": p.setup, "runs": runs, "chats": chats }))
            })
            .collect()
    })
    .await
}

/// Whether adding the folder would make the first commit in the user's own repository.
#[tauri::command]
async fn needs_setup(path: PathBuf) -> Result<bool, String> {
    blocking(move || Ok(git::usable(&path)?.is_none() && git::is_unborn(&path))).await
}

/// A folder without git stays without it. `set_up` is the user's yes to a first commit
/// in a repository of their own that has none.
#[tauri::command]
async fn add_project(path: PathBuf, set_up: bool) -> Result<PathBuf, String> {
    blocking(move || {
        if !set_up && git::usable(&path)?.is_none() && git::is_unborn(&path) {
            bail!("This repository has no commit yet.");
        }
        let path = git::prepare(&path)?;
        if !load_projects()?.iter().any(|p| p.path == path) {
            remember(&Project {
                path: path.clone(),
                name: None,
                run: None,
                test: String::new(),
                setup: String::new(),
            })?;
        }
        Ok(path)
    })
    .await
}

#[tauri::command]
async fn save_project(path: PathBuf, test: String, setup: String) -> Result<(), String> {
    blocking(move || {
        remember(&Project {
            path,
            name: None,
            run: None,
            test,
            setup,
        })
    })
    .await
}

#[tauri::command]
async fn project_memory(path: PathBuf) -> Result<Value, String> {
    blocking(move || {
        let memory = Memory::open(&memory::data_dir(), &git::root(&path)?)?;
        Ok(json!({ "folder": memory.dir, "text": memory.as_prompt()? }))
    })
    .await
}

/// What the message box shows about a project: its branch and the files to mention.
#[tauri::command]
async fn project_info(path: PathBuf) -> Result<Value, String> {
    blocking(move || {
        let plain = git::is_plain(&path);
        // A folder without git has no branch worth naming.
        let branch = if plain {
            None
        } else {
            git::current_branch(&path)?
        };
        Ok(json!({
            "branch": branch,
            "branches": git::branches(&path)?,
            "files": git::files(&path)?,
            "plain": plain,
            "changes": if plain { 0 } else { git::changes(&path)?.lines().count() },
        }))
    })
    .await
}

#[tauri::command]
async fn open_folder(path: PathBuf) -> Result<(), String> {
    blocking(move || process::reveal(&path)).await
}

#[tauri::command]
fn data_folder() -> PathBuf {
    memory::data_dir()
}

/// The Stop button. The running action ends with an error; with none running there is
/// nothing to stop.
#[tauri::command]
fn stop(app: State<'_, App>) {
    if app.0.try_lock().is_err() {
        process::stop();
    }
}

/// Only forgets the project. Its files and memory stay.
#[tauri::command]
async fn remove_project(path: PathBuf) -> Result<(), String> {
    blocking(move || {
        let mut projects = load_projects()?;
        projects.retain(|p| p.path != path);
        save_projects(&projects)
    })
    .await
}

#[tauri::command]
async fn rename_project(path: PathBuf, name: String) -> Result<(), String> {
    blocking(move || {
        let mut projects = load_projects()?;
        let project = projects
            .iter_mut()
            .find(|p| p.path == path)
            .context("That project is not in the list.")?;
        project.name = Some(name.trim().to_owned()).filter(|n| !n.is_empty());
        save_projects(&projects)
    })
    .await
}

/// The record of the run on `branch`, and its worktree's name.
fn run_record(path: &Path, branch: &str) -> Result<(PathBuf, String)> {
    let id = branch
        .strip_prefix("planforge/")
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()))
        .context("That is not a PlanForge run.")?;
    let runs = Memory::open(&memory::data_dir(), &git::root(path)?)?
        .dir
        .join("runs");
    Ok((runs.join(format!("{id}.json")), id.to_owned()))
}

/// What an earlier run changed, and whether the branch checked out now has it.
#[tauri::command]
async fn run_diff(path: PathBuf, branch: String) -> Result<Value, String> {
    blocking(move || {
        let (record, _) = run_record(&path, &branch)?;
        let run: Value = serde_json::from_str(&fs::read_to_string(record)?)?;
        let earlier = git::earlier(
            &git::root(&path)?,
            &branch,
            run["base_commit"].as_str(),
            run["tip_commit"].as_str(),
        );
        Ok(json!({ "diff": earlier.diff, "added": earlier.added, "kept": earlier.kept }))
    })
    .await
}

/// Tells the user, who is in another window, that a run needs them or has ended.
#[tauri::command]
async fn notify(handle: AppHandle, title: String, body: String) -> Result<(), String> {
    blocking(move || {
        let Some(window) = handle.get_webview_window("main") else {
            return Ok(());
        };
        let _ = window.request_user_attention(Some(UserAttentionType::Informational));
        process::notify(&title, &body, move || {
            let _ = window.unminimize();
            let _ = window.set_focus();
        })
    })
    .await
}

#[tauri::command]
async fn rename_run(path: PathBuf, branch: String, title: String) -> Result<(), String> {
    blocking(move || {
        let (record, _) = run_record(&path, &branch)?;
        let mut run: Value = serde_json::from_str(&fs::read_to_string(&record)?)?;
        run["title"] = json!(title.trim());
        fs::write(&record, serde_json::to_string_pretty(&run)?)?;
        Ok(())
    })
    .await
}

/// Removes a run's record and its copy of the files. Its branch stays, so work that was
/// never applied is not lost.
fn forget_run(current: &mut Current, path: &Path, branch: &str) -> Result<()> {
    let (record, id) = run_record(path, branch)?;
    let worktree = memory::data_dir().join("worktrees").join(id);
    if worktree.is_dir() {
        git::remove_worktree(&git::root(path)?, &worktree, None)?;
    }
    if record.is_file() {
        fs::remove_file(record)?;
    }
    if current.last.as_ref().is_some_and(|l| l.branch == branch) {
        current.last = None;
    }
    Ok(())
}

#[tauri::command]
async fn delete_run(app: State<'_, App>, path: PathBuf, branch: String) -> Result<(), String> {
    with_run(&app, move |current| forget_run(current, &path, &branch)).await
}

/// Keeps a conversation, so its next message continues it even after closing the app.
#[tauri::command]
async fn save_chat(path: PathBuf, chat: chats::Chat) -> Result<(), String> {
    blocking(move || chats::save(&path, chat)).await
}

#[tauri::command]
async fn rename_chat(path: PathBuf, id: String, title: String) -> Result<(), String> {
    blocking(move || chats::rename(&path, &id, title.trim())).await
}

#[tauri::command]
async fn delete_chat(app: State<'_, App>, path: PathBuf, id: String) -> Result<(), String> {
    with_run(&app, move |current| {
        for branch in chats::delete(&path, &id)? {
            forget_run(current, &path, &branch)?;
        }
        Ok(())
    })
    .await
}

/// The user typed the address of the repository to publish to.
#[tauri::command]
async fn add_remote(app: State<'_, App>, path: PathBuf, url: String) -> Result<(), String> {
    with_run(&app, move |_| {
        git::add_origin(&git::root(&path)?, url.trim())
    })
    .await
}

/// Runs the project as it is, because the user asked in the chat.
#[tauri::command]
async fn test_project(handle: AppHandle, app: State<'_, App>) -> Result<Value, String> {
    with_run(&app, move |current| {
        let run = current.run.as_mut().context("Ask again first.")?;
        let tried = with_pipeline(
            &handle,
            &run.project,
            run.from.as_ref(),
            &mut run.usage,
            |p| p.check_app(&run.goal),
        )?;
        Ok(json!(tried))
    })
    .await
}

/// The user chose Push: the branch they are on goes to `origin`, with no pull request.
#[tauri::command]
async fn push_run(app: State<'_, App>) -> Result<(), String> {
    with_run(&app, move |current| {
        let run = current.run.as_ref().context("There is no finished run.")?;
        run.finished.as_ref().context("There is no finished run.")?;
        let repo = git::root(&run.project.path)?;
        publish::push(&repo, &checked_out(&repo)?)
    })
    .await
}

fn settings_change(change: impl FnOnce(&mut Settings)) -> Result<Vec<Value>> {
    let data = memory::data_dir();
    let mut settings = Settings::load(&data)?;
    change(&mut settings);
    settings.save(&data)?;
    stage_views()
}

#[tauri::command]
async fn set_prompt(stage: Stage, prompt: Option<String>) -> Result<Vec<Value>, String> {
    blocking(move || settings_change(|s| s.set_prompt(stage, prompt))).await
}

/// The presets to choose from, and which one the stages match now.
fn preset_view() -> Result<Value> {
    let settings = Settings::load(&memory::data_dir())?;
    let saved: Vec<&String> = settings.presets.keys().collect();
    Ok(json!({
        "saved": saved,
        "builtIn": BUILT_IN_PRESETS,
        "active": settings.active_preset(),
    }))
}

#[tauri::command]
async fn presets() -> Result<Value, String> {
    blocking(preset_view).await
}

#[tauri::command]
async fn apply_preset(name: String) -> Result<Vec<Value>, String> {
    blocking(move || {
        let data = memory::data_dir();
        let mut settings = Settings::load(&data)?;
        settings.apply_preset(&name)?;
        settings.save(&data)?;
        stage_views()
    })
    .await
}

#[tauri::command]
async fn save_preset(name: String) -> Result<Value, String> {
    blocking(move || {
        let data = memory::data_dir();
        let mut settings = Settings::load(&data)?;
        settings.save_preset(&name)?;
        settings.save(&data)?;
        preset_view()
    })
    .await
}

#[tauri::command]
async fn delete_preset(name: String) -> Result<Value, String> {
    blocking(move || {
        let data = memory::data_dir();
        let mut settings = Settings::load(&data)?;
        settings.delete_preset(&name);
        settings.save(&data)?;
        preset_view()
    })
    .await
}

#[tauri::command]
async fn rounds() -> Result<u32, String> {
    blocking(|| Ok(Settings::load(&memory::data_dir())?.rounds())).await
}

#[tauri::command]
async fn set_rounds(rounds: u32) -> Result<(), String> {
    blocking(move || settings_change(|s| s.rounds = Some(rounds)).map(drop)).await
}

/// The project that was started and is still running.
#[derive(Default)]
struct Preview(Mutex<Option<run::Running>>);

/// Starts the project so the window can show it. A run that is not applied yet is
/// started from its own copy, so it can be seen first.
#[tauri::command]
async fn run_app(handle: AppHandle, path: PathBuf, command: String) -> Result<Value, String> {
    let app = handle.state::<App>().0.clone();
    blocking(move || {
        let mut projects = load_projects()?;
        let project = projects
            .iter_mut()
            .find(|p| p.path == path)
            .context("That project is not in the list.")?;
        project.run = Some(command.trim().to_owned());
        save_projects(&projects)?;
        // A step that is working holds the lock, and then the folder itself is run.
        let copy = app.try_lock().ok().and_then(|current| {
            let last = current.last.as_ref()?;
            (last.path == path && last.worktree.is_dir()).then(|| last.worktree.clone())
        });
        let dir = copy.clone().unwrap_or(path);
        let launch = run::detect(&dir, &command)?;
        let preview = handle.state::<Preview>();
        let mut running = preview.0.lock().unwrap_or_else(PoisonError::into_inner);
        *running = None;
        let output = handle.clone();
        *running = Some(run::start(&dir, &launch, move |said| {
            let _ = match said {
                run::Said::Line(line) => output.emit("app-line", line),
                run::Said::Url(url) => output.emit("app-url", url),
            };
        })?);
        Ok(json!({
            "command": match launch {
                run::Launch::Command(command) => Some(command),
                run::Launch::Pages(_) => None,
            },
            "copy": copy.is_some(),
        }))
    })
    .await
}

#[tauri::command]
fn stop_app(preview: State<'_, Preview>) {
    *preview.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

#[tauri::command]
fn open_app(url: String) -> Result<(), String> {
    run::open_in_browser(&url).map_err(|e| format!("{e:#}"))
}

fn stage_views() -> Result<Vec<Value>> {
    let data = memory::data_dir();
    let settings = Settings::load(&data)?;
    Stage::ALL
        .into_iter()
        .map(|stage| {
            Ok(json!({
                "stage": stage,
                "cli": settings.cli(stage),
                "prompt": settings.prompts.get(&stage),
                "defaultPrompt": stage.default_prompt(),
                "choices": stage.choices(),
                "model": settings.models.get(&stage),
                "effort": settings.efforts.get(&stage),
                "skills": skills::installed(&data, stage)?.map(|s| s.names).unwrap_or_default(),
            }))
        })
        .collect()
}

#[tauri::command]
async fn stages() -> Result<Vec<Value>, String> {
    blocking(stage_views).await
}

#[tauri::command]
async fn set_model(stage: Stage, model: Option<String>) -> Result<Vec<Value>, String> {
    blocking(move || {
        let data = memory::data_dir();
        let mut settings = Settings::load(&data)?;
        settings.set_model(stage, model)?;
        settings.save(&data)?;
        stage_views()
    })
    .await
}

#[tauri::command]
async fn set_effort(stage: Stage, effort: Option<String>) -> Result<Vec<Value>, String> {
    blocking(move || {
        let data = memory::data_dir();
        let mut settings = Settings::load(&data)?;
        settings.set_effort(stage, effort)?;
        settings.save(&data)?;
        stage_views()
    })
    .await
}

#[tauri::command]
async fn add_skill(stages: Vec<Stage>, source: String) -> Result<Vec<Value>, String> {
    blocking(move || {
        skills::add(&memory::data_dir(), &stages, source.trim())?;
        stage_views()
    })
    .await
}

#[tauri::command]
async fn remove_skill(stage: Stage, name: String) -> Result<Vec<Value>, String> {
    blocking(move || {
        skills::remove(&memory::data_dir(), &[stage], &name)?;
        stage_views()
    })
    .await
}

#[tauri::command]
async fn set_cli(stage: Stage, cli: Cli) -> Result<Vec<Value>, String> {
    blocking(move || {
        let data = memory::data_dir();
        let mut settings = Settings::load(&data)?;
        settings.set_cli(stage, cli)?;
        settings.save(&data)?;
        stage_views()
    })
    .await
}

/// The models the installed CLI says it offers.
#[tauri::command]
async fn models(cli: Cli) -> Result<Vec<Model>, String> {
    blocking(move || account::models(cli)).await
}

/// Whether one agent is installed and signed in.
#[tauri::command]
async fn status(cli: Cli) -> Result<Status, String> {
    blocking(move || Ok(account::status(cli))).await
}

/// How much of one subscription is used, asked of its CLI.
#[tauri::command]
async fn limits(cli: Cli) -> Result<Limits, String> {
    blocking(move || {
        let mut read = limits::read(cli)?;
        if cli == Cli::OpenCode {
            if Settings::load(&memory::data_dir())?.go_usage {
                match go_usage::read() {
                    Ok(windows) => read.windows = windows,
                    Err(error) => read.problem = Some(format!("{error:#}")),
                }
            } else {
                read.can_allow = opencode::go_key().is_some();
            }
        }
        Ok(read)
    })
    .await
}

/// The user let PlanForge ask OpenCode for their plan's usage, or took that back.
#[tauri::command]
async fn set_go_usage(allowed: bool) -> Result<(), String> {
    blocking(move || {
        let data = memory::data_dir();
        let mut settings = Settings::load(&data)?;
        settings.go_usage = allowed;
        settings.save(&data)
    })
    .await
}

#[tauri::command]
async fn check_update() -> Result<Option<Update>, String> {
    blocking(update::check).await
}

/// Installs the newest release, then closes so the installer can replace the app.
#[tauri::command]
async fn update_now(handle: AppHandle, app: State<'_, App>) -> Result<(), String> {
    with_run(&app, move |_| {
        let found = update::check()?.context("PlanForge is already up to date.")?;
        update::install(&found)?;
        handle.exit(0);
        Ok(())
    })
    .await
}

#[tauri::command]
fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(App::default())
        .manage(Answer::default())
        .manage(Preview::default())
        .invoke_handler(tauri::generate_handler![
            plan,
            execute,
            answer_step,
            permission,
            set_permission,
            draft,
            apply_run,
            undo_run,
            switch_branch,
            commit_folder,
            publish_run,
            remember_lesson,
            forget_requirement,
            limits,
            set_go_usage,
            projects,
            needs_setup,
            add_project,
            save_project,
            project_memory,
            data_folder,
            project_info,
            open_folder,
            run_diff,
            notify,
            stop,
            remove_project,
            stages,
            set_model,
            set_effort,
            add_skill,
            remove_skill,
            set_cli,
            models,
            status,
            check_update,
            update_now,
            app_version,
            rename_project,
            rename_run,
            delete_run,
            save_chat,
            rename_chat,
            delete_chat,
            add_remote,
            test_project,
            push_run,
            set_prompt,
            presets,
            apply_preset,
            save_preset,
            delete_preset,
            rounds,
            set_rounds,
            run_app,
            stop_app,
            open_app,
        ])
        .build(tauri::generate_context!())
        .expect("the window could not open")
        .run(|handle, event| {
            // A server the user started must not outlive the window.
            if let tauri::RunEvent::Exit = event {
                stop_app(handle.state::<Preview>());
            }
        });
}

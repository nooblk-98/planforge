//! The desktop app. It calls the same engine as the CLI and keeps no logic of its own.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod update;

use anyhow::{anyhow, bail, Context, Result};
use planforge_core::{
    account::{self, Model, Status},
    clis::Clis,
    context::{self, Turn},
    git,
    memory::{self, Memory},
    pipeline::{Approval, Event, Finished, Pipeline, Plan},
    process,
    publish::{self, Draft, Published},
    skills,
    stage::{Agents, Cli, Permission, Settings, Stage},
    update::Update,
    usage::Totals,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

const AGENT_TIMEOUT: Duration = Duration::from_secs(20 * 60);

#[derive(Clone, Serialize, Deserialize)]
struct Project {
    path: PathBuf,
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
}

/// One agent action at a time: a command holds this lock for as long as it works.
#[derive(Default)]
struct App(Arc<Mutex<Option<Run>>>);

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
    work: impl FnOnce(&mut Option<Run>) -> Result<T> + Send + 'static,
) -> Result<T, String> {
    let run = app.0.clone();
    blocking(move || {
        let mut run = run
            .try_lock()
            .map_err(|_| anyhow!("Another step is still running."))?;
        // Stop applies to one action, not to the next.
        process::resume();
        work(&mut run)
    })
    .await
}

/// Builds the engine for one action and keeps count of what it spent.
fn with_pipeline<T>(
    handle: &AppHandle,
    project: &Project,
    usage: &mut Totals,
    work: impl FnOnce(&Pipeline) -> Result<T>,
) -> Result<T> {
    let repo = git::usable(&project.path)?
        .context("This folder has no git history. Remove the project and add it again.")?;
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
        repo,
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
) -> Result<Plan, String> {
    with_run(&app, move |slot| {
        let project = Project { path, test, setup };
        remember(&project)?;
        *slot = None;
        let mut usage = Totals::default();
        let context = context::build(&history, &files)?;
        let plan = with_pipeline(&handle, &project, &mut usage, |p| {
            p.plan_with(&goal, &context)
        })?;
        // An answer leaves nothing to run.
        if !plan.tasks.is_empty() {
            *slot = Some(Run {
                project,
                goal,
                plan: plan.clone(),
                finished: None,
                usage,
            });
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
    with_run(&app, move |slot| {
        let run = slot.as_mut().context("Plan something first.")?;
        if run.finished.is_some() {
            bail!("This plan already ran.");
        }
        let manual = Settings::load(&memory::data_dir())?.permission == Permission::Manual;
        let approve = |approval: Approval| !manual || ask_user(&handle, &answer, approval);
        let done = with_pipeline(&handle, &run.project, &mut run.usage, |p| {
            p.execute_with(&run.goal, &run.plan, &approve)
        })?;
        let view = json!({
            "branch": done.branch,
            "worktree": done.worktree,
            "lessons": done.lessons,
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
    with_run(&app, move |slot| {
        let run = slot.as_mut().context("There is no finished run.")?;
        let done = run.finished.as_ref().context("The run has not finished.")?;
        with_pipeline(&handle, &run.project, &mut run.usage, |p| {
            p.draft(&run.goal, done)
        })
    })
    .await
}

/// The user pressed the button that says it pushes. Nothing here merges.
#[tauri::command]
async fn publish_run(app: State<'_, App>, draft: Draft) -> Result<Value, String> {
    with_run(&app, move |slot| {
        let run = slot.as_ref().context("There is no finished run.")?;
        let done = run.finished.as_ref().context("The run has not finished.")?;
        let repo = git::root(&run.project.path)?;
        let base = done.base_branch.as_deref();
        Ok(match publish::publish(&repo, &done.branch, base, &draft)? {
            Published::PullRequest(url) => json!({ "url": url }),
            Published::PushedOnly(why) => json!({ "pushedOnly": why }),
        })
    })
    .await
}

/// Saves a lesson the user approved.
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
        Some(saved) => *saved = project.clone(),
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
                Ok(json!({ "path": p.path, "test": p.test, "setup": p.setup, "runs": runs }))
            })
            .collect()
    })
    .await
}

/// Whether the folder needs `git init` and a first commit before it can be used.
#[tauri::command]
async fn needs_setup(path: PathBuf) -> Result<bool, String> {
    blocking(move || Ok(git::usable(&path)?.is_none())).await
}

/// `set_up` is the user's yes to creating a git repository in a plain folder.
#[tauri::command]
async fn add_project(path: PathBuf, set_up: bool) -> Result<PathBuf, String> {
    blocking(move || {
        let path = if set_up {
            git::prepare(&path)?
        } else {
            git::usable(&path)?.context("This folder needs git set up first.")?
        };
        if !load_projects()?.iter().any(|p| p.path == path) {
            remember(&Project {
                path: path.clone(),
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
    blocking(move || remember(&Project { path, test, setup })).await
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
        Ok(json!({ "branch": git::current_branch(&path)?, "files": git::files(&path)? }))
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

/// The Stop button. The running action ends with an error.
#[tauri::command]
fn stop() {
    process::stop();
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

fn stage_views() -> Result<Vec<Value>> {
    let data = memory::data_dir();
    let settings = Settings::load(&data)?;
    Stage::ALL
        .into_iter()
        .map(|stage| {
            Ok(json!({
                "stage": stage,
                "cli": settings.cli(stage),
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
        .invoke_handler(tauri::generate_handler![
            plan,
            execute,
            answer_step,
            permission,
            set_permission,
            draft,
            publish_run,
            remember_lesson,
            projects,
            needs_setup,
            add_project,
            save_project,
            project_memory,
            data_folder,
            project_info,
            open_folder,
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
        ])
        .run(tauri::generate_context!())
        .expect("the window could not open");
}

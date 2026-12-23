//! The desktop app. It calls the same engine as the CLI and keeps no logic of its own.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chats;
mod go_usage;
mod update;

use anyhow::{bail, Context, Result};
use planforge_core::{
    account::{self, Model, Status},
    clis::Clis,
    context::{self, Turn},
    git,
    limits::{self, Limits},
    memory::{self, Memory},
    opencode,
    pipeline::{can_resume, Approval, Event, Finished, Pipeline, Plan, Reply},
    process,
    publish::{self, Draft, Published},
    records, run, skills,
    stage::{Agents, Cli, Permission, Settings, Stage, BUILT_IN_PRESETS},
    update::Update,
    usage::Totals,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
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

/// What was planned last, which the user may run.
struct Run {
    project: Project,
    goal: String,
    plan: Plan,
    usage: Totals,
    /// The run it builds on, when that is not in the folder yet.
    from: Option<PathBuf>,
}

/// The plans that wait for a yes, by chat.
static PLANNED: Mutex<BTreeMap<String, Run>> = Mutex::new(BTreeMap::new());

/// A chat at work. Chats work side by side, each on one thing at a time.
struct Work {
    path: PathBuf,
    stop: process::Stop,
    /// The run it carries out, from when that starts. Its record says "running", and so
    /// does the record of a run that was cut off when the app closed.
    branch: Option<String>,
    /// Where a task waiting for approval hears the user's answer.
    answer: Option<mpsc::Sender<Reply>>,
}

static WORKING: Mutex<BTreeMap<String, Work>> = Mutex::new(BTreeMap::new());

fn lock<T>(shared: &'static Mutex<T>) -> MutexGuard<'static, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The chat is at work until this is dropped.
struct Seat(String);

impl Seat {
    fn take(chat: &str, path: &Path, stop: &process::Stop) -> Result<Self> {
        let mut working = lock(&WORKING);
        if working.contains_key(chat) {
            bail!("This chat is still working.");
        }
        let work = Work {
            path: path.to_owned(),
            stop: stop.clone(),
            branch: None,
            answer: None,
        };
        working.insert(chat.to_owned(), work);
        Ok(Self(chat.to_owned()))
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        lock(&WORKING).remove(&self.0);
    }
}

fn is_working(branch: &str) -> bool {
    lock(&WORKING)
        .values()
        .any(|work| work.branch.as_deref() == Some(branch))
}

const CUT_OFF: &str = "XForge was closed before this run ended.";

/// A run's record as it stands, also when nothing was there to finish it.
fn settled(mut record: Value) -> Value {
    let branch = record["branch"].as_str().unwrap_or_default();
    if record["outcome"] == "running" && !is_working(branch) {
        record["outcome"] = json!("failed");
        record["error"] = json!(CUT_OFF);
    }
    record
}

fn worktree(id: &str) -> PathBuf {
    memory::data_dir().join("worktrees").join(id)
}

/// The newest finished run of a chat, when it still waits to be added to the folder. The
/// next message builds on it, in its copy.
fn waiting(repo: &Path, branches: &[String]) -> Result<Option<(String, PathBuf)>> {
    for branch in branches.iter().rev() {
        let (file, id) = run_record(repo, branch)?;
        let Ok(record) = records::read(&file) else {
            continue;
        };
        if record["outcome"] != "passed" {
            continue;
        }
        let added = record["tip_commit"]
            .as_str()
            .is_some_and(|tip| git::has(repo, tip));
        if added || !git::has_branch(repo, branch) {
            return Ok(None);
        }
        let copy = worktree(&id);
        let base = record["base_commit"].as_str().unwrap_or_default();
        git::restore_worktree(repo, &copy, branch, base)?;
        return Ok(Some((branch.clone(), copy)));
    }
    Ok(None)
}

/// Whether a finished run must not be added by itself: its test failed or could not run.
/// A small change is not tested, so on top of such a run it waits too.
fn must_wait(runs: &Path, record: &Value) -> bool {
    if let Some(passed) = record["app_test"]["passed"].as_bool() {
        return !passed;
    }
    let base = &record["base_commit"];
    let files = fs::read_dir(runs).into_iter().flatten().flatten();
    base.is_string()
        && files
            .filter_map(|file| records::read(&file.path()).ok())
            .any(|other| other["tip_commit"] == *base && other["held"] == true)
}

/// A finished run as the window shows it.
fn result_view(repo: &Path, record: &Value, lessons: &[String]) -> Result<Value> {
    let text = |name: &str| record[name].as_str().unwrap_or_default();
    let earlier = git::earlier(
        repo,
        text("branch"),
        record["base_commit"].as_str(),
        record["tip_commit"].as_str(),
    );
    Ok(json!({
        "branch": record["branch"],
        "lessons": lessons,
        "tried": record["app_test"],
        "held": record["held"] == true,
        "diff": earlier.diff,
        "canPublish": git::has_origin(repo)?,
        "usage": record["usage"],
    }))
}

/// Notes whether a run that just finished waits for the user, and describes it.
fn finish(path: &Path, done: &Finished) -> Result<Value> {
    let repo = git::root(path)?;
    let (file, _) = run_record(path, &done.branch)?;
    let mut record = records::read(&file)?;
    record["held"] = json!(must_wait(file.parent().unwrap_or(Path::new("")), &record));
    records::save(&file, &record)?;
    result_view(&repo, &record, &done.lessons)
}

/// The user's answer to a task that is ready.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StepAnswer {
    approve: bool,
    /// What should be different, instead of a yes or a no.
    change: Option<String>,
}

/// Shows one task's changes and waits for a yes or no. Stop counts as no.
fn ask_user(handle: &AppHandle, chat: &str, approval: Approval) -> Reply {
    let (sender, receiver) = mpsc::channel();
    if let Some(work) = lock(&WORKING).get_mut(chat) {
        work.answer = Some(sender);
    }
    let _ = handle.emit(
        "approval",
        json!({ "chat": chat, "task": approval.number, "title": approval.task.title, "diff": approval.diff }),
    );
    while !process::stopped() {
        match receiver.recv_timeout(Duration::from_millis(200)) {
            Ok(reply) => return reply,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    Reply::No
}

/// Asks about each task, when the user chose to be asked.
fn approver(handle: &AppHandle, chat: &str) -> Result<impl Fn(Approval) -> Reply> {
    let manual = Settings::load(&memory::data_dir())?.permission == Permission::Manual;
    let (handle, chat) = (handle.clone(), chat.to_owned());
    Ok(move |approval: Approval| {
        if manual {
            ask_user(&handle, &chat, approval)
        } else {
            Reply::Yes
        }
    })
}

#[tauri::command]
fn answer_step(chat: String, reply: StepAnswer) {
    let reply = match reply.change {
        Some(wanted) => Reply::Change(wanted),
        None if reply.approve => Reply::Yes,
        None => Reply::No,
    };
    let sender = lock(&WORKING)
        .get_mut(&chat)
        .and_then(|work| work.answer.take());
    if let Some(sender) = sender {
        let _ = sender.send(reply);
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

/// Like `blocking`, as the work of one chat, which Stop can end. Refuses while that chat
/// is at work already.
async fn in_chat<T: Send + 'static>(
    chat: String,
    path: PathBuf,
    work: impl FnOnce(&str) -> Result<T> + Send + 'static,
) -> Result<T, String> {
    blocking(move || {
        let stop = process::Stop::default();
        let _seat = Seat::take(&chat, &path, &stop)?;
        let _action = process::Action::start(stop);
        work(&chat)
    })
    .await
}

fn memory_of(path: &Path) -> Result<Memory> {
    Memory::open(&memory::data_dir(), &git::root(path)?)
}

/// Like `blocking`, for what changes a project's folder or branches. Waits for its turn, as
/// another chat may be doing the same.
async fn in_folder<T: Send + 'static>(
    path: PathBuf,
    work: impl FnOnce(&Path) -> Result<T> + Send + 'static,
) -> Result<T, String> {
    blocking(move || {
        let _turn = memory_of(&path)?.turn()?;
        work(&path)
    })
    .await
}

/// Builds the engine for one action and keeps count of what it spent.
fn with_pipeline<T>(
    handle: &AppHandle,
    chat: &str,
    project: &Project,
    from: Option<&Path>,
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
        if let Event::Started { branch } = &event {
            if let Some(work) = lock(&WORKING).get_mut(chat) {
                work.branch = Some(branch.clone());
            }
        }
        let _ = handle.emit("run-event", json!({ "chat": chat, "event": event }));
    };
    let agents = Agents::load(&data)?;
    let pipeline = Pipeline {
        clis: Clis::connect(&agents, AGENT_TIMEOUT)?,
        agents,
        // A follow-up starts where the last run ended.
        repo: from.map_or(repo, Path::to_path_buf),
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
    chat: String,
    path: PathBuf,
    goal: String,
    test: String,
    setup: String,
    history: Vec<Turn>,
    files: Vec<PathBuf>,
    branches: Vec<String>,
) -> Result<Value, String> {
    in_chat(chat, path.clone(), move |chat| {
        let project = Project {
            path,
            name: None,
            run: None,
            test,
            setup,
        };
        remember(&project)?;
        lock(&PLANNED).remove(chat);
        let repo = git::prepare(&project.path)?;
        let turn = memory_of(&repo)?.turn()?;
        let from = waiting(&repo, &branches)?;
        drop(turn);
        let mut usage = Totals::default();
        let (texts, images) = context::split(files);
        let mut context = context::build(&history, &texts)?;
        if let Some((branch, _)) = &from {
            context += &format!(
                "The changes of the last run are on branch {branch} and are not in the user's folder yet.\n\n"
            );
        }
        let (branch, from) = from.unzip();
        let plan = with_pipeline(&handle, chat, &project, from.as_deref(), &mut usage, |p| {
            p.plan_with(&goal, &context, &images)
        })?;
        let mut view = json!(plan);
        view["pending"] = json!(branch);
        // An answer leaves nothing to run, unless it is a request to run the project.
        if !plan.tasks.is_empty() || plan.action == "test" {
            let run = Run {
                project,
                goal,
                plan,
                usage,
                from,
            };
            lock(&PLANNED).insert(chat.to_owned(), run);
        }
        Ok(view)
    })
    .await
}

/// The user approved the plan on screen, or chose not to be asked.
#[tauri::command]
async fn execute(handle: AppHandle, chat: String, path: PathBuf) -> Result<Value, String> {
    in_chat(chat, path, move |chat| {
        // Once it starts, what is left of it is carried on with `resume_run`.
        let mut run = lock(&PLANNED)
            .remove(chat)
            .context("Send the message again to plan it.")?;
        let approve = approver(&handle, chat)?;
        let done = with_pipeline(
            &handle,
            chat,
            &run.project,
            run.from.as_deref(),
            &mut run.usage,
            |p| p.execute_with(&run.goal, &run.plan, &approve),
        )?;
        finish(&run.project.path, &done)
    })
    .await
}

fn saved_project(path: &Path) -> Result<Project> {
    load_projects()?
        .into_iter()
        .find(|p| p.path == path)
        .context("That project is not in the list.")
}

/// The user pressed Continue on a run that was stopped, failed or cut off.
#[tauri::command]
async fn resume_run(
    handle: AppHandle,
    chat: String,
    path: PathBuf,
    branch: String,
) -> Result<Value, String> {
    in_chat(chat, path.clone(), move |chat| {
        let approve = approver(&handle, chat)?;
        let project = saved_project(&path)?;
        let done = with_pipeline(&handle, chat, &project, None, &mut Totals::default(), |p| {
            p.resume(&branch, &approve)
        })?;
        finish(&path, &done)
    })
    .await
}

#[tauri::command]
async fn draft(
    handle: AppHandle,
    chat: String,
    path: PathBuf,
    branch: String,
) -> Result<Draft, String> {
    in_chat(chat, path.clone(), move |chat| {
        let record = records::read(&run_record(&path, &branch)?.0)?;
        let mut usage = serde_json::from_value(record["usage"].clone()).unwrap_or_default();
        let goal = record["goal"].as_str().unwrap_or_default();
        with_pipeline(
            &handle,
            chat,
            &saved_project(&path)?,
            None,
            &mut usage,
            |p| p.draft(goal, &branch),
        )
    })
    .await
}

/// The branch the folder is on, which is the one that gets pushed.
fn checked_out(repo: &Path) -> Result<String> {
    git::current_branch(repo)?.context("No branch is checked out. Switch to one first.")
}

/// The user pressed the button that says it pushes. Nothing here merges.
#[tauri::command]
async fn publish_run(path: PathBuf, draft: Draft) -> Result<Value, String> {
    in_folder(path, move |path| {
        let repo = git::root(path)?;
        let (branch, published) = publish::publish(&repo, &checked_out(&repo)?, &draft)?;
        Ok(match published {
            Published::PullRequest(url) => json!({ "branch": branch, "url": url }),
            Published::Updated(url) => json!({ "branch": branch, "url": url, "updated": true }),
            Published::PushedOnly(why) => json!({ "branch": branch, "pushedOnly": why }),
        })
    })
    .await
}

/// Puts a run's changes on the branch the folder has checked out.
#[tauri::command]
async fn apply_run(
    handle: AppHandle,
    path: PathBuf,
    branch: String,
    keep: Option<String>,
) -> Result<Vec<String>, String> {
    in_folder(path, move |path| {
        if is_working(&branch) {
            bail!("This run is still working.");
        }
        let keep = match keep.as_deref() {
            Some("mine") => Some(git::Keep::Mine),
            Some("runs") => Some(git::Keep::Runs),
            _ => None,
        };
        let repo = git::root(path)?;
        // Applied to another branch, it would bring the first one's commits along.
        let (file, id) = run_record(path, &branch)?;
        // Runs from before records were kept have none.
        let mut record = records::read(&file).unwrap_or_default();
        if let Some(started) = record["base_branch"].as_str() {
            let here = git::current_branch(&repo)?;
            let named = !git::is_plain(&repo) && !started.starts_with("planforge/");
            if named && here.as_deref() != Some(started) {
                bail!("This run started on {started}. Switch back to it to add the changes.");
            }
        }
        match git::apply(&repo, &branch, keep)? {
            // Files that clash come back, for the user to choose whose version wins.
            git::Applied::Clash(files) => Ok(files),
            git::Applied::Done(undo) => {
                if record.is_object() {
                    record["undo"] = json!(undo);
                    records::save(&file, &record)?;
                }
                // The folder now has the work, so its copy only takes up space, unless the
                // app that is running was started from it.
                let copy = worktree(&id);
                let preview = handle.state::<Preview>();
                let shown = preview.0.lock().unwrap_or_else(PoisonError::into_inner);
                if copy.is_dir() && shown.as_ref().is_none_or(|(dir, _)| *dir != copy) {
                    let _ = git::remove_worktree(&repo, &copy, None);
                }
                Ok(Vec::new())
            }
        }
    })
    .await
}

/// The user pressed Undo: takes the run just applied back out of their branch.
#[tauri::command]
async fn undo_run(path: PathBuf, branch: String) -> Result<(), String> {
    in_folder(path, move |path| {
        let repo = git::root(path)?;
        let (file, id) = run_record(path, &branch)?;
        let mut record = records::read(&file)?;
        let undo: git::Undo = serde_json::from_value(record["undo"].take())
            .context("This run is not in your folder.")?;
        git::undo(&repo, &undo)?;
        records::save(&file, &record)?;
        // The next message can build on it again.
        let base = record["base_commit"].as_str().unwrap_or_default();
        git::restore_worktree(&repo, &worktree(&id), &branch, base)
    })
    .await
}

/// The user picked another branch under the composer.
#[tauri::command]
async fn switch_branch(path: PathBuf, branch: String) -> Result<(), String> {
    in_folder(path, move |path| git::switch(&git::root(path)?, &branch)).await
}

/// The user pressed Commit: commits what has changed in their folder.
#[tauri::command]
async fn commit_folder(path: PathBuf, message: String) -> Result<(), String> {
    in_folder(path, move |path| {
        git::commit_all(&git::root(path)?, &message)
    })
    .await
}

/// Saves a lesson the user approved.
#[tauri::command]
async fn forget_requirement(path: PathBuf, requirement: String) -> Result<(), String> {
    blocking(move || memory_of(&path)?.forget_requirement(&requirement)).await
}

#[tauri::command]
async fn remember_lesson(path: PathBuf, lesson: String) -> Result<(), String> {
    blocking(move || memory_of(&path)?.add_lesson(&lesson)).await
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
    records::write(&projects_file(), &serde_json::to_string_pretty(projects)?)
}

/// Changes the list of projects, one change at a time.
fn change_projects<T>(change: impl FnOnce(&mut Vec<Project>) -> Result<T>) -> Result<T> {
    static LIST: Mutex<()> = Mutex::new(());
    let _one = lock(&LIST);
    let mut projects = load_projects()?;
    let done = change(&mut projects)?;
    save_projects(&projects)?;
    Ok(done)
}

/// Adds the project, or updates its commands.
fn remember(project: &Project) -> Result<()> {
    change_projects(|projects| {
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
        Ok(())
    })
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
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .take(30)
        .filter_map(|path| records::read(path).ok())
        .map(settled)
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
        let memory = memory_of(&path)?;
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

/// The Stop button of one chat, or of all of them when the window closes. What it is doing
/// ends with an error; a chat that is not at work has nothing to stop.
#[tauri::command]
fn stop(chat: Option<String>) {
    for (id, work) in lock(&WORKING).iter() {
        if chat.as_ref().is_none_or(|chat| chat == id) {
            work.stop.press();
        }
    }
}

/// Only forgets the project. Its files and memory stay.
#[tauri::command]
async fn remove_project(path: PathBuf) -> Result<(), String> {
    blocking(move || {
        if lock(&WORKING).values().any(|work| work.path == path) {
            bail!("A chat is still working in this project. Stop it first.");
        }
        change_projects(|projects| {
            projects.retain(|p| p.path != path);
            Ok(())
        })
    })
    .await
}

#[tauri::command]
async fn rename_project(path: PathBuf, name: String) -> Result<(), String> {
    blocking(move || {
        change_projects(|projects| {
            let project = projects
                .iter_mut()
                .find(|p| p.path == path)
                .context("That project is not in the list.")?;
            project.name = Some(name.trim().to_owned()).filter(|n| !n.is_empty());
            Ok(())
        })
    })
    .await
}

/// The record of the run on `branch`, and its worktree's name.
fn run_record(path: &Path, branch: &str) -> Result<(PathBuf, String)> {
    let memory = memory_of(path)?;
    records::file(&memory.dir, branch)
}

/// An earlier run: what it was asked, how it ended and what can be done with it now.
#[tauri::command]
async fn open_run(path: PathBuf, branch: String) -> Result<Value, String> {
    blocking(move || {
        let repo = git::root(&path)?;
        let (file, id) = run_record(&path, &branch)?;
        let record = settled(records::read(&file)?);
        let result = result_view(&repo, &record, &[])?;
        let tip = record["tip_commit"].as_str();
        let undo = serde_json::from_value::<git::Undo>(record["undo"].clone());
        Ok(json!({
            "goal": record["goal"],
            "plan": record["plan"],
            "outcome": record["outcome"],
            "error": record["error"],
            "diff": result["diff"],
            "added": tip.is_some_and(|tip| git::has(&repo, tip)),
            "kept": git::has_branch(&repo, &branch),
            "undoable": undo.is_ok_and(|undo| git::can_undo(&repo, &undo)),
            "resumable": record["outcome"] != "running" && can_resume(&record, &worktree(&id)),
            "result": result,
        }))
    })
    .await
}

fn pasted() -> PathBuf {
    std::env::temp_dir().join("xforge-pasted")
}

/// Keeps a picture pasted into the message box as a file, to attach it like any other.
#[tauri::command]
fn keep_picture(request: tauri::ipc::Request<'_>) -> Result<PathBuf, String> {
    let kind = request.headers().get("kind").and_then(|v| v.to_str().ok());
    let kind = match kind {
        Some("image/png") => "png",
        Some("image/jpeg") => "jpg",
        Some("image/gif") => "gif",
        Some("image/webp") => "webp",
        _ => return Err("Only PNG, JPG, GIF and WebP pictures can be attached.".into()),
    };
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("That picture could not be read.".into());
    };
    let save = || -> Result<PathBuf> {
        fs::create_dir_all(pasted())?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_micros();
        let file = pasted().join(format!("pasted-{now}.{kind}"));
        fs::write(&file, bytes)?;
        Ok(file)
    };
    save().map_err(|e| format!("{e:#}"))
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
        let mut run = records::read(&record)?;
        run["title"] = json!(title.trim());
        records::save(&record, &run)
    })
    .await
}

/// Removes a run's record and its copy of the files. Its branch stays, so work that was
/// never applied is not lost.
fn forget_run(path: &Path, branch: &str) -> Result<()> {
    let (record, id) = run_record(path, branch)?;
    let worktree = worktree(&id);
    if worktree.is_dir() {
        git::remove_worktree(&git::root(path)?, &worktree, None)?;
    }
    if record.is_file() {
        fs::remove_file(record)?;
    }
    Ok(())
}

#[tauri::command]
async fn delete_run(path: PathBuf, branch: String) -> Result<(), String> {
    in_folder(path, move |path| {
        if is_working(&branch) {
            bail!("This run is still working. Stop it first.");
        }
        forget_run(path, &branch)
    })
    .await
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
async fn delete_chat(path: PathBuf, id: String) -> Result<(), String> {
    in_folder(path, move |path| {
        if lock(&WORKING).contains_key(&id) {
            bail!("This chat is still working. Stop it first.");
        }
        lock(&PLANNED).remove(&id);
        for branch in chats::delete(path, &id)? {
            forget_run(path, &branch)?;
        }
        Ok(())
    })
    .await
}

/// The user typed the address of the repository to publish to.
#[tauri::command]
async fn add_remote(path: PathBuf, url: String) -> Result<(), String> {
    in_folder(path, move |path| {
        git::add_origin(&git::root(path)?, url.trim())
    })
    .await
}

/// Runs the project as it is, because the user asked in the chat.
#[tauri::command]
async fn test_project(handle: AppHandle, chat: String, path: PathBuf) -> Result<Value, String> {
    in_chat(chat, path, move |chat| {
        let mut run = lock(&PLANNED).remove(chat).context("Ask again first.")?;
        let tried = with_pipeline(
            &handle,
            chat,
            &run.project,
            run.from.as_deref(),
            &mut run.usage,
            |p| p.check_app(&run.goal),
        )?;
        Ok(json!(tried))
    })
    .await
}

/// The user chose Push: the branch they are on goes to `origin`, with no pull request.
#[tauri::command]
async fn push_run(path: PathBuf) -> Result<(), String> {
    in_folder(path, move |path| {
        let repo = git::root(path)?;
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

/// The project that was started and is still running, and the folder it runs in.
#[derive(Default)]
struct Preview(Mutex<Option<(PathBuf, run::Running)>>);

/// Starts the project so the window can show it. A run that is not applied yet is
/// started from its own copy, so it can be seen first.
#[tauri::command]
async fn run_app(
    handle: AppHandle,
    path: PathBuf,
    command: String,
    branches: Vec<String>,
) -> Result<Value, String> {
    blocking(move || {
        change_projects(|projects| {
            let project = projects
                .iter_mut()
                .find(|p| p.path == path)
                .context("That project is not in the list.")?;
            project.run = Some(command.trim().to_owned());
            Ok(())
        })?;
        let turn = memory_of(&path)?.turn()?;
        let copy = waiting(&git::root(&path)?, &branches)?.map(|(_, copy)| copy);
        drop(turn);
        let dir = copy.clone().unwrap_or(path);
        let launch = run::detect(&dir, &command)?;
        let preview = handle.state::<Preview>();
        let mut running = preview.0.lock().unwrap_or_else(PoisonError::into_inner);
        *running = None;
        let output = handle.clone();
        let started = run::start(&dir, &launch, move |said| {
            let _ = match said {
                run::Said::Line(line) => output.emit("app-line", line),
                run::Said::Url(url) => output.emit("app-url", url),
            };
        })?;
        *running = Some((dir, started));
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

/// The user let XForge ask OpenCode for their plan's usage, or took that back.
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
async fn update_now(handle: AppHandle) -> Result<(), String> {
    blocking(move || {
        if !lock(&WORKING).is_empty() {
            bail!("A chat is still working.");
        }
        let found = update::check()?.context("XForge is already up to date.")?;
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
            open_run,
            resume_run,
            notify,
            keep_picture,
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
                let _ = fs::remove_dir_all(pasted());
            }
        });
}

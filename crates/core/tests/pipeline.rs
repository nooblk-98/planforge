//! Runs the whole loop against fake CLIs, so no subscription is used.
#![cfg(unix)]
use planforge_core::{
    claude::Claude,
    clis::Clis,
    codex::Codex,
    git as repo_git,
    memory::Memory,
    opencode::OpenCode,
    pipeline::*,
    publish::{self, Published},
    skills,
    stage::{Agent, Agents, Cli, Settings, Stage},
};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

const CLAUDE: &str = r#"
prompt=$(cat)
say() { printf '{"type":"result","is_error":false,"total_cost_usd":0.5,"usage":{"input_tokens":10,"output_tokens":5,"cache_read_input_tokens":3,"cache_creation_input_tokens":2},"structured_output":%s}' "$1"; }
case "$prompt" in
  "Plan this"*) say '{"summary":"s","tasks":[{"title":"Add hello","instructions":"write hello.txt","acceptance":["says hello"]}]}' ;;
  "Review this"*) say '{"approved":true,"feedback":""}' ;;
  "From this run"*) say '{"lessons":["Always end with a newline."]}' ;;
  "Try the app"*) printf '{"type":"result","is_error":false,"result":"ran it\\nRESULT: PASS"}' ;;
esac
"#;

/// Wrong on the first attempt, right once it is shown the test failure.
const OPENCODE: &str = r#"
case "$(cat)" in
  *"attempt was rejected"*) echo hello > hello.txt ;;
  *) echo wrong > hello.txt ;;
esac
echo '{"type":"step_finish","part":{"cost":0.25,"tokens":{"input":7,"output":4,"reasoning":1,"cache":{"read":6,"write":0}}}}'
echo '{"type":"text","part":{"text":"done"}}'
"#;

struct Setup {
    dir: tempfile::TempDir,
    repo: PathBuf,
}

fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    git(&repo, &["config", "user.email", "t@example.com"]);
    git(&repo, &["config", "user.name", "t"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "first"]);
    Setup { dir, repo }
}

fn run(
    setup: &Setup,
    opencode: &str,
    timeout: Duration,
) -> (anyhow::Result<Finished>, Vec<String>) {
    run_with_setup(setup, opencode, timeout, None)
}

fn run_with_setup(
    setup: &Setup,
    opencode: &str,
    timeout: Duration,
    setup_command: Option<&str>,
) -> (anyhow::Result<Finished>, Vec<String>) {
    let bin = setup.dir.path();
    let data = bin.join("data");
    let memory = Memory::open(&data, &setup.repo).unwrap();
    let events = RefCell::new(Vec::new());
    let on_event = |e: Event| {
        // What the agents are doing is tested where it is read, in `activity`.
        if matches!(
            e,
            Event::Activity { .. } | Event::Changes { .. } | Event::Started { .. }
        ) {
            return;
        }
        let name = format!("{e:?}");
        events
            .borrow_mut()
            .push(name.split([' ', '{']).next().unwrap().to_owned());
    };
    let pipeline = Pipeline {
        clis: Clis {
            claude: Some(Claude {
                binary: script(bin, "claude", CLAUDE),
                timeout,
            }),
            opencode: Some(OpenCode {
                binary: script(bin, "opencode", opencode),
                timeout,
            }),
            codex: None,
        },
        agents: Agents::default(),
        repo: setup.repo.clone(),
        data,
        memory: &memory,
        setup_command: setup_command.map(str::to_owned),
        test_command: Some("grep -q hello hello.txt".into()),
        on_event: &on_event,
        usage: Default::default(),
    };
    let plan = pipeline.plan("say hello").unwrap();
    let result = pipeline.execute("say hello", &plan);
    drop(pipeline);
    let seen = events.borrow().clone();
    (result, seen)
}

#[test]
fn failed_test_is_retried_then_reviewed_and_committed() {
    let s = setup();
    let (result, events) = run(&s, OPENCODE, Duration::from_secs(20));
    let done = result.unwrap();
    assert_eq!(
        events,
        [
            "Planning",
            "Coding",
            "Testing",
            "Rejected",
            "Coding",
            "Testing",
            "Reviewing",
            "Committed",
            "Trying",
            "Tried",
            "Learning"
        ]
    );
    assert_eq!(
        git(&s.repo, &["show", &format!("{}:hello.txt", done.branch)]),
        "hello\n"
    );
    assert!(
        !s.repo.join("hello.txt").exists(),
        "the user's checkout must stay untouched"
    );
    assert_eq!(done.lessons, ["Always end with a newline."]);
}

#[test]
fn stops_after_the_allowed_retries_without_committing() {
    let s = setup();
    let (result, events) = run(
        &s,
        "cat >/dev/null; echo wrong > hello.txt",
        Duration::from_secs(20),
    );
    assert!(result
        .err()
        .unwrap()
        .to_string()
        .contains("still fails after 3 retries"));
    assert_eq!(events.iter().filter(|e| *e == "Coding").count(), 4);
    assert!(!events.contains(&"Committed".to_owned()));
}

#[test]
fn a_stuck_agent_is_stopped_with_its_children() {
    let s = setup();
    let (result, _) = run(&s, "sleep 60 & sleep 60", Duration::from_secs(1));
    assert!(result
        .err()
        .unwrap()
        .to_string()
        .contains("did not finish within 1 seconds"));
}

/// The single run record written under `data`.
fn record(setup: &Setup) -> Value {
    let projects = setup.dir.path().join("data/projects");
    let project = fs::read_dir(projects).unwrap().next().unwrap().unwrap();
    let mut runs = fs::read_dir(project.path().join("runs")).unwrap();
    let text = fs::read_to_string(runs.next().unwrap().unwrap().path()).unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn a_passed_run_records_usage_and_results() {
    let s = setup();
    run(&s, OPENCODE, Duration::from_secs(20)).0.unwrap();
    let record = record(&s);
    assert_eq!(record["outcome"], "passed");
    assert_eq!(record["tasks"][0]["attempts"], 2);
    assert_eq!(record["tasks"][0]["passed"], true);
    assert_eq!(
        record["tasks"][0]["rejections"].as_array().unwrap().len(),
        1
    );
    // Plan, review and lessons.
    assert_eq!(
        record["usage"]["claude"],
        json!({"calls":4,"input_tokens":30,"output_tokens":15,"cache_read_tokens":9,
            "cache_write_tokens":6,"cost_usd":1.5})
    );
    assert_eq!(
        record["usage"]["opencode"],
        json!({"calls":2,"input_tokens":14,"output_tokens":10,"cache_read_tokens":12,
            "cache_write_tokens":0,"cost_usd":0.5})
    );
}

#[test]
fn a_failed_run_is_recorded_with_its_reason() {
    let s = setup();
    let (result, _) = run(
        &s,
        "cat >/dev/null; echo wrong > hello.txt",
        Duration::from_secs(20),
    );
    assert!(result.is_err());
    let record = record(&s);
    assert_eq!(record["outcome"], "failed");
    assert!(record["error"].as_str().unwrap().contains("still fails"));
    assert_eq!(record["tasks"][0]["passed"], false);
    assert_eq!(record["usage"]["opencode"]["calls"], 4);
}

#[test]
fn setup_runs_in_the_worktree_before_coding() {
    let s = setup();
    fs::write(s.repo.join(".gitignore"), "deps\n").unwrap();
    git(&s.repo, &["add", ".gitignore"]);
    git(&s.repo, &["commit", "-qm", "ignore deps"]);
    // OpenCode only succeeds if the dependency is already there.
    let opencode = "cat >/dev/null; test -f deps && echo hello > hello.txt";
    let (result, events) =
        run_with_setup(&s, opencode, Duration::from_secs(20), Some("touch deps"));
    result.unwrap();
    assert_eq!(events[..3], ["Planning", "SettingUp", "Coding"]);
    assert!(!s.repo.join("deps").exists());
}

#[test]
fn setup_that_fails_or_leaves_files_stops_before_coding() {
    for (command, message) in [("exit 1", "failed"), ("touch stray", "would be committed")] {
        let s = setup();
        let (result, events) = run_with_setup(&s, OPENCODE, Duration::from_secs(20), Some(command));
        assert!(result.err().unwrap().to_string().contains(message));
        assert!(!events.contains(&"Coding".to_owned()));
        assert_eq!(record(&s)["outcome"], "failed");
    }
}

/// Each stage's fake call records its arguments and prompt, so we can see what it was given.
#[test]
fn each_stage_gets_its_own_model_and_skills_and_can_publish() {
    let s = setup();
    let bin = s.dir.path();
    let data = bin.join("data");
    let source = bin.join("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(
        source.join("SKILL.md"),
        "---\nname: tdd\ndescription: Test first\n---\n",
    )
    .unwrap();
    skills::add(&data, &[Stage::Work], source.to_str().unwrap()).unwrap();

    let log = bin.join("log");
    let record_call = format!(
        "printf '%s\\n' \"$0 $*\" \"$OPENCODE_CONFIG_CONTENT\" >> {}\n",
        log.display()
    );
    let claude = CLAUDE.replace(
        "case \"$prompt\" in",
        "case \"$prompt\" in\n  \"Write the pull\"*) say '{\"title\":\"Add hello\",\"body\":\"b\"}' ;;",
    );
    let agent = |model: &str, stage| Agent {
        cli: Agent::new(stage).cli,
        model: Some(model.into()),
        effort: Some(format!("{}-effort", stage.name())),
        skills: skills::installed(&data, stage).unwrap(),
        images: Vec::new(),
    };
    let memory = Memory::open(&data, &s.repo).unwrap();
    let pipeline = Pipeline {
        clis: Clis {
            claude: Some(Claude {
                binary: script(bin, "claude", &format!("{record_call}{claude}")),
                timeout: Duration::from_secs(20),
            }),
            opencode: Some(OpenCode {
                binary: script(
                    bin,
                    "opencode",
                    &format!(
                        "{record_call}cat >> {}\necho hello > hello.txt",
                        log.display()
                    ),
                ),
                timeout: Duration::from_secs(20),
            }),
            codex: None,
        },
        agents: Agents {
            plan: agent("planner", Stage::Plan),
            work: agent("a/coder", Stage::Work),
            review: agent("reviewer", Stage::Review),
            test: agent("tester", Stage::Test),
            publish: agent("publisher", Stage::Publish),
            ..Agents::default()
        },
        repo: s.repo.clone(),
        data: data.clone(),
        memory: &memory,
        setup_command: None,
        test_command: None,
        on_event: &|_| {},
        usage: Default::default(),
    };
    let plan = pipeline.plan("say hello").unwrap();
    let done = pipeline.execute("say hello", &plan).unwrap();
    let draft = pipeline.draft("say hello", &done.branch).unwrap();
    assert_eq!(draft.title, "Add hello");

    let calls = fs::read_to_string(&log).unwrap();
    for model in ["planner", "a/coder", "reviewer", "publisher"] {
        assert!(calls.contains(&format!("--model {model}")), "{model}");
    }
    for flag in [
        "--effort plan-effort",
        "--variant work-effort",
        "--effort review-effort",
    ] {
        assert!(calls.contains(flag), "{flag}");
    }
    assert!(calls.contains("installed for this step: tdd"));
    assert!(calls.contains("\"skills\":{\"paths\":["));
    // Only the work stage has a skill.
    assert!(!calls.contains("--plugin-dir"));
    assert_eq!(record(&s)["skills"]["work"], json!(["tdd"]));
    assert_eq!(record(&s)["usage"]["claude"]["calls"], 4);

    // From the main branch, a pull request gets a feature branch of its own.
    let origin = bin.join("origin.git");
    git(bin, &["init", "-q", "--bare", origin.to_str().unwrap()]);
    assert!(!repo_git::has_origin(&s.repo).unwrap());
    git(
        &s.repo,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    let main = repo_git::current_branch(&s.repo).unwrap().unwrap();
    repo_git::push(&s.repo, &main).unwrap();
    git(
        &origin,
        &["symbolic-ref", "HEAD", &format!("refs/heads/{main}")],
    );
    repo_git::apply(&s.repo, &done.branch, None).unwrap();
    let (head, published) = publish::publish(&s.repo, &main, &draft).unwrap();
    assert_eq!(head, "feature/add-hello");
    assert_eq!(repo_git::current_branch(&s.repo).unwrap().unwrap(), main);
    // `gh` cannot open a pull request against a local folder.
    assert!(matches!(published, Published::PushedOnly(_)));
    let heads = git(&origin, &["for-each-ref", "--format=%(refname)"]);
    assert_eq!(heads.lines().count(), 2, "{heads}");
    assert!(heads.contains("refs/heads/feature/add-hello"));
}

/// Answers each stage by the opening words of its prompt, in Codex's JSON lines.
const CODEX: &str = r#"
prompt=$(cat)
printf '%s\n' "$*" "$prompt" "key=$OPENAI_API_KEY" >> "$(dirname "$0")/log"
say() { printf '{"type":"item.completed","item":{"type":"agent_message","text":"%s"}}\n' "$1"; echo '{"type":"turn.completed","usage":{"input_tokens":10,"cached_input_tokens":4,"output_tokens":3}}'; }
case "$prompt" in
  "Plan this"*) say '{\"summary\":\"s\",\"tasks\":[{\"title\":\"Add hello\",\"instructions\":\"i\",\"acceptance\":[]}]}' ;;
  "Review this"*) say '{\"approved\":true,\"feedback\":\"\"}' ;;
  "Try the app"*) say 'RESULT: PASS' ;;
  *) echo hello > hello.txt; say done ;;
esac
"#;

#[test]
fn codex_can_run_every_stage() {
    let s = setup();
    let bin = s.dir.path();
    let data = bin.join("data");
    let mut settings = Settings::default();
    for stage in Stage::ALL {
        settings.set_cli(stage, Cli::Codex).unwrap();
    }
    settings
        .set_effort(Stage::Work, Some("High".into()))
        .unwrap();
    assert!(settings
        .set_effort(Stage::Work, Some("a b".into()))
        .is_err());
    settings.save(&data).unwrap();

    let source = bin.join("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(
        source.join("SKILL.md"),
        "---\nname: tdd\ndescription: Test first\n---\n",
    )
    .unwrap();
    skills::add(&data, &[Stage::Review], source.to_str().unwrap()).unwrap();

    let memory = Memory::open(&data, &s.repo).unwrap();
    let pipeline = Pipeline {
        clis: Clis {
            codex: Some(Codex {
                binary: script(bin, "codex", CODEX),
                timeout: Duration::from_secs(20),
            }),
            ..Clis::default()
        },
        agents: Agents::load(&data).unwrap(),
        repo: s.repo.clone(),
        data,
        memory: &memory,
        setup_command: None,
        test_command: None,
        on_event: &|_| {},
        usage: Default::default(),
    };
    let plan = pipeline.plan("say hello").unwrap();
    pipeline.execute("say hello", &plan).unwrap();

    let calls = fs::read_to_string(bin.join("log")).unwrap();
    assert_eq!(calls.matches("--sandbox read-only").count(), 2);
    assert_eq!(calls.matches("--sandbox workspace-write").count(), 2);
    assert_eq!(calls.matches(r#"model_reasoning_effort="high""#).count(), 1);
    assert!(calls.contains("skills/tdd/SKILL.md"));
    let record = record(&s);
    assert_eq!(record["clis"]["work"], "codex");
    assert_eq!(
        record["usage"]["codex"],
        json!({"calls":4,"input_tokens":24,"output_tokens":12,"cache_read_tokens":16,
            "cache_write_tokens":0,"cost_usd":0.0})
    );
}

/// OpenCode answers and plans with a read-only agent; Claude does the work.
const READER: &str = r#"
printf '%s\n' "$*" "$OPENCODE_CONFIG_CONTENT" "project=$OPENCODE_DISABLE_PROJECT_CONFIG" >> "$(dirname "$0")/log"
say() { printf '{"type":"text","part":{"text":"%s"}}\n' "$1"; }
prompt=$(cat)
case "$prompt" in
  *"Goal
hi"*) say 'Sure: {\"summary\":\"greeting\",\"tasks\":[],\"answer\":\"Hello!\"}' ;;
  "Plan this"*) say '```json\n{\"summary\":\"s\",\"tasks\":[{\"title\":\"Add hello\",\"instructions\":\"i\",\"acceptance\":[]}]}\n```' ;;
  "Review this"*) say '{\"approved\":true,\"feedback\":\"\"}' ;;
esac
"#;

const WORKER: &str = r#"
cat > /dev/null
printf '%s\n' "$*" >> "$(dirname "$0")/log"
echo hello > hello.txt
printf '{"type":"result","is_error":false,"result":"done"}'
"#;

#[test]
fn a_question_is_answered_and_any_cli_takes_any_stage() {
    let s = setup();
    let bin = s.dir.path();
    let data = bin.join("data");
    let mut settings = Settings::default();
    settings.set_cli(Stage::Plan, Cli::OpenCode).unwrap();
    settings.set_cli(Stage::Review, Cli::OpenCode).unwrap();
    settings.set_cli(Stage::Work, Cli::Claude).unwrap();
    settings.save(&data).unwrap();
    let memory = Memory::open(&data, &s.repo).unwrap();
    let pipeline = Pipeline {
        clis: Clis {
            claude: Some(Claude {
                binary: script(bin, "claude", WORKER),
                timeout: Duration::from_secs(20),
            }),
            opencode: Some(OpenCode {
                binary: script(bin, "opencode", READER),
                timeout: Duration::from_secs(20),
            }),
            codex: None,
        },
        agents: Agents::load(&data).unwrap(),
        repo: s.repo.clone(),
        data,
        memory: &memory,
        setup_command: None,
        test_command: None,
        on_event: &|_| {},
        usage: Default::default(),
    };

    let reply = pipeline.plan("hi").unwrap();
    assert!(reply.tasks.is_empty());
    assert_eq!(reply.answer, "Hello!");

    let plan = pipeline.plan("say hello").unwrap();
    assert_eq!(plan.tasks.len(), 1);
    pipeline.execute("say hello", &plan).unwrap();

    let calls = fs::read_to_string(bin.join("log")).unwrap();
    assert!(calls.contains("--agent planforge-read"));
    assert!(calls.contains("\"*\":\"deny\""));
    assert!(calls.contains("project=1"));
    assert!(calls.contains("--permission-mode acceptEdits"));
    assert!(calls.contains("Bash(git push:*)"));
}

#[test]
fn a_task_the_user_turns_down_is_not_committed() {
    let s = setup();
    let bin = s.dir.path();
    let data = bin.join("data");
    let memory = Memory::open(&data, &s.repo).unwrap();
    let pipeline = Pipeline {
        clis: Clis {
            claude: Some(Claude {
                binary: script(bin, "claude", CLAUDE),
                timeout: Duration::from_secs(20),
            }),
            opencode: Some(OpenCode {
                binary: script(bin, "opencode", OPENCODE),
                timeout: Duration::from_secs(20),
            }),
            codex: None,
        },
        agents: Agents::default(),
        repo: s.repo.clone(),
        data,
        memory: &memory,
        setup_command: None,
        test_command: None,
        on_event: &|_| {},
        usage: Default::default(),
    };
    let plan = pipeline.plan("say hello").unwrap();
    let seen = RefCell::new(String::new());
    let result = pipeline.execute_with("say hello", &plan, &|approval| {
        seen.borrow_mut().push_str(approval.diff);
        Reply::No
    });
    assert!(result
        .err()
        .unwrap()
        .to_string()
        .contains("did not approve"));
    assert!(seen.borrow().contains("hello.txt"));
    let branch = record(&s)["branch"].as_str().unwrap().to_owned();
    assert_eq!(git(&s.repo, &["rev-list", "--count", &branch]).trim(), "1");
}

/// Says the app is broken until the planner has been sent the report and the coder its fix. It also leaves a
/// file behind, which must not end up in the project.
const TESTER: &str = r##"
prompt=$(cat)
say() { printf '{"type":"result","is_error":false,"structured_output":%s}' "$1"; }
case "$prompt" in
  "Plan this"*"# Testing failed"*"no greeting"*)
    say '{"summary":"s","tasks":[{"title":"Fix the greeting","instructions":"make it greet","acceptance":[]}],"direct":true}' ;;
  "Plan this"*) say '{"summary":"s","tasks":[{"title":"Add hello","instructions":"i","acceptance":[]}]}' ;;
  "Review this"*) say '{"approved":true,"feedback":""}' ;;
  "Try the app"*)
    echo junk > junk.txt
    if grep -q fixed hello.txt; then verdict=PASS; else verdict=FAIL; fi
    printf '{"type":"result","is_error":false,"result":"no greeting\\n**RESULT: %s**"}' $verdict ;;
esac
"##;

const FIXER: &str = r#"
case "$(cat)" in
  *"make it greet"*) echo "hello fixed" > hello.txt ;;
  *) echo hello > hello.txt ;;
esac
"#;

#[test]
fn what_testing_finds_goes_back_to_the_planner_and_leftovers_are_dropped() {
    let s = setup();
    let bin = s.dir.path();
    let data = bin.join("data");
    let memory = Memory::open(&data, &s.repo).unwrap();
    let seen = std::cell::RefCell::new(Vec::new());
    let pipeline = Pipeline {
        clis: Clis {
            claude: Some(Claude {
                binary: script(bin, "claude", TESTER),
                timeout: Duration::from_secs(20),
            }),
            opencode: Some(OpenCode {
                binary: script(bin, "opencode", FIXER),
                timeout: Duration::from_secs(20),
            }),
            codex: None,
        },
        agents: Agents::default(),
        repo: s.repo.clone(),
        data,
        memory: &memory,
        setup_command: None,
        test_command: None,
        on_event: &|event| {
            seen.borrow_mut().push(match event {
                Event::Trying { .. } => "test",
                Event::Replanning { .. } => "plan",
                Event::Coding { .. } => "work",
                Event::Reviewing { .. } => "review",
                _ => return,
            })
        },
        usage: Default::default(),
    };
    let plan = pipeline.plan("say hello").unwrap();
    let done = pipeline.execute("say hello", &plan).unwrap();
    // The fix is reviewed even though the planner called it small.
    assert_eq!(
        *seen.borrow(),
        ["work", "review", "test", "plan", "work", "review", "test"]
    );
    let tried = done.tried.unwrap();
    assert!(tried.passed, "{}", tried.report);
    assert_eq!(tried.report, "no greeting");
    let files = git(
        &s.repo,
        &["ls-tree", "-r", "--name-only", done.branch.as_str()],
    );
    assert_eq!(files, "hello.txt\n");
    assert!(!done.worktree.join("junk.txt").exists());
}

/// Passes only on its third run, so work has to go back twice.
const SLOW_TESTER: &str = r#"
prompt=$(cat)
say() { printf '{"type":"result","is_error":false,"structured_output":%s}' "$1"; }
case "$prompt" in
  "Plan this"*) say '{"summary":"s","tasks":[{"title":"Add hello","instructions":"i","acceptance":[]}]}' ;;
  "Review this"*) say '{"approved":true,"feedback":""}' ;;
  "Try the app"*)
    if [ "$(wc -l < hello.txt)" -ge 3 ]; then verdict=PASS; else verdict=FAIL; fi
    printf '{"type":"result","is_error":false,"result":"RESULT: %s"}' $verdict ;;
esac
"#;

#[test]
fn testing_sends_work_back_until_it_passes() {
    let s = setup();
    let bin = s.dir.path();
    let data = bin.join("data");
    let memory = Memory::open(&data, &s.repo).unwrap();
    let pipeline = Pipeline {
        clis: Clis {
            claude: Some(Claude {
                binary: script(bin, "claude", SLOW_TESTER),
                timeout: Duration::from_secs(20),
            }),
            opencode: Some(OpenCode {
                binary: script(bin, "opencode", "cat >/dev/null; echo more >> hello.txt"),
                timeout: Duration::from_secs(20),
            }),
            codex: None,
        },
        agents: Agents::default(),
        repo: s.repo.clone(),
        data: data.clone(),
        memory: &memory,
        setup_command: None,
        test_command: None,
        on_event: &|_| {},
        usage: Default::default(),
    };
    let plan = pipeline.plan("say hello").unwrap();
    let done = pipeline.execute("say hello", &plan).unwrap();
    assert!(done.tried.unwrap().passed);
    let log = git(&s.repo, &["log", "--format=%s", done.branch.as_str()]);
    // The first task and two fixes the planner asked for.
    assert_eq!(log.matches("Add hello").count(), 3);

    // Asked to run the project, it does so in a copy that is gone afterwards.
    git(&s.repo, &["merge", "-q", done.branch.as_str()]);
    let worktrees = git(&s.repo, &["worktree", "list"]);
    assert!(pipeline.check_app("run it").unwrap().passed);
    assert_eq!(git(&s.repo, &["worktree", "list"]), worktrees);
    assert!(!git(&s.repo, &["branch"]).contains("check-"));
}

#[test]
fn a_tester_that_cannot_run_says_why_and_sends_nothing_back() {
    let s = setup();
    let bin = s.dir.path();
    let data = bin.join("data");
    let memory = Memory::open(&data, &s.repo).unwrap();
    let tester = TESTER.replace("echo junk > junk.txt", "echo 'model not found' >&2; exit 1");
    let replanned = std::cell::Cell::new(false);
    let pipeline = Pipeline {
        clis: Clis {
            claude: Some(Claude {
                binary: script(bin, "claude", &tester),
                timeout: Duration::from_secs(20),
            }),
            opencode: Some(OpenCode {
                binary: script(bin, "opencode", FIXER),
                timeout: Duration::from_secs(20),
            }),
            codex: None,
        },
        agents: Agents::default(),
        repo: s.repo.clone(),
        data,
        memory: &memory,
        setup_command: None,
        test_command: None,
        on_event: &|event| {
            if matches!(event, Event::Replanning { .. }) {
                replanned.set(true);
            }
        },
        usage: Default::default(),
    };
    let plan = pipeline.plan("say hello").unwrap();
    let tried = pipeline.execute("say hello", &plan).unwrap().tried.unwrap();
    assert!(!tried.ran && !tried.passed);
    assert!(tried.report.contains("model not found"), "{}", tried.report);
    assert!(!replanned.get());
}

/// Plans two tasks. The first is done; at the second the coder hits its limit until the file
/// `renewed` is there.
const TWO_TASKS: &str = r#"
prompt=$(cat)
say() { printf '{"type":"result","is_error":false,"structured_output":%s}' "$1"; }
case "$prompt" in
  "Plan this"*) say '{"summary":"s","tasks":[{"title":"First","instructions":"write one","acceptance":[]},{"title":"Second","instructions":"write two","acceptance":[]}]}' ;;
  "Review this"*) say '{"approved":true,"feedback":""}' ;;
  "From this run"*) say '{"lessons":[]}' ;;
  "Try the app"*) printf '{"type":"result","is_error":false,"result":"RESULT: PASS"}' ;;
esac
"#;

fn two_step_pipeline<'a>(s: &Setup, memory: &'a Memory, coder: &str) -> Pipeline<'a> {
    let bin = s.dir.path();
    let timeout = Duration::from_secs(20);
    Pipeline {
        clis: Clis {
            claude: Some(Claude {
                binary: script(bin, "claude", TWO_TASKS),
                timeout,
            }),
            opencode: Some(OpenCode {
                binary: script(bin, "opencode", coder),
                timeout,
            }),
            codex: None,
        },
        agents: Agents::default(),
        repo: s.repo.clone(),
        data: bin.join("data"),
        memory,
        setup_command: None,
        test_command: None,
        on_event: &|_| {},
        usage: Default::default(),
    }
}

#[test]
fn a_run_that_hit_a_limit_goes_on_from_its_finished_task() {
    let s = setup();
    let bin = s.dir.path().display().to_string();
    let coder = format!(
        r#"
prompt=$(cat)
echo "$prompt" >> {bin}/prompts
case "$prompt" in
  *"write one"*) echo one > one.txt; echo x >> {bin}/first ;;
  *"write two"*)
    echo half > two.txt
    if [ ! -f {bin}/renewed ]; then echo '{{"type":"error","error":{{"data":{{"message":"usage limit reached"}}}}}}'; exit 1; fi
    echo two > two.txt ;;
esac
echo '{{"type":"text","part":{{"text":"done"}}}}'
"#
    );
    let memory = Memory::open(&s.dir.path().join("data"), &s.repo).unwrap();
    let pipeline = two_step_pipeline(&s, &memory, &coder);
    let plan = pipeline.plan("say both").unwrap();
    let error = format!("{:#}", pipeline.execute("say both", &plan).err().unwrap());
    assert!(error.contains("usage limit"), "{error}");
    let branch = record(&s)["branch"].as_str().unwrap().to_owned();

    // As after a crash: the record still says that it runs.
    let (file, _) = planforge_core::records::file(&memory.dir, &branch).unwrap();
    let mut cut = record(&s);
    cut["outcome"] = json!("running");
    cut["tasks"] = Value::Null;
    planforge_core::records::save(&file, &cut).unwrap();

    fs::write(s.dir.path().join("renewed"), "").unwrap();
    let done = two_step_pipeline(&s, &memory, &coder)
        .resume(&branch, &|_| Reply::Yes)
        .unwrap();
    assert_eq!(done.branch, branch);
    assert_eq!(
        git(&s.repo, &["show", &format!("{branch}:two.txt")]),
        "two\n"
    );
    // The first task was not done again, and the coder was told about the half-done one.
    let first = fs::read_to_string(s.dir.path().join("first")).unwrap();
    assert_eq!(first.lines().count(), 1);
    let prompts = fs::read_to_string(s.dir.path().join("prompts")).unwrap();
    assert!(prompts.contains("cut short") && prompts.contains("usage limit"));
    let record = record(&s);
    assert_eq!(record["outcome"], "passed");
    assert_eq!(record["error"], Value::Null);
    assert_eq!(record["tasks"].as_array().unwrap().len(), 2);
    assert_eq!(record["base_branch"], "main");
    // A run that is done has nothing to go on with.
    let again = two_step_pipeline(&s, &memory, &coder).resume(&branch, &|_| Reply::Yes);
    assert!(again.is_err());
}

#[test]
fn the_user_can_ask_for_changes_before_a_task_is_committed() {
    let s = setup();
    let coder = r#"
case "$(cat)" in
  *"make it blue"*) echo blue > one.txt ;;
  *"write two"*) echo two >> two.txt ;;
  *) echo red > one.txt ;;
esac
echo '{"type":"text","part":{"text":"done"}}'
"#;
    let memory = Memory::open(&s.dir.path().join("data"), &s.repo).unwrap();
    let pipeline = two_step_pipeline(&s, &memory, coder);
    let plan = pipeline.plan("say both").unwrap();
    let asked = RefCell::new(0);
    let done = pipeline
        .execute_with("say both", &plan, &|_| {
            *asked.borrow_mut() += 1;
            match *asked.borrow() {
                1 => Reply::Change("make it blue".into()),
                _ => Reply::Yes,
            }
        })
        .unwrap();
    assert_eq!(*asked.borrow(), 3);
    let show = |file: &str| git(&s.repo, &["show", &format!("{}:{file}", done.branch)]);
    assert_eq!(show("one.txt"), "blue\n");
    assert_eq!(show("two.txt"), "two\n");

    // Added, undone, and built on again: it still belongs to the user's branch.
    let repo_git::Applied::Done(undo) = repo_git::apply(&s.repo, &done.branch, None).unwrap()
    else {
        panic!("it clashed")
    };
    repo_git::remove_worktree(&s.repo, &done.worktree, None).unwrap();
    assert!(repo_git::can_undo(&s.repo, &undo));
    repo_git::undo(&s.repo, &undo).unwrap();
    let base = record(&s)["base_commit"].as_str().unwrap().to_owned();
    repo_git::restore_worktree(&s.repo, &done.worktree, &done.branch, &base).unwrap();
    let mut next = two_step_pipeline(&s, &memory, coder);
    next.repo = done.worktree.clone();
    let after = next.execute("say more", &plan);
    assert_eq!(
        after
            .unwrap_or_else(|e| panic!("{e:#}"))
            .base_branch
            .as_deref(),
        Some("main")
    );
}

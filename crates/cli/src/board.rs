//! The live view of a run: one line per stage, like the steps of a CI job.
use console::style;
use indicatif::{MultiProgress, ProgressBar, ProgressState, ProgressStyle};
use planforge_core::{pipeline::Event, stage::Stage};
use std::cell::RefCell;
use std::fmt::Write;
use std::io::IsTerminal;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    Waiting,
    Running,
    Done,
    Failed,
}

#[derive(Clone)]
struct Line {
    state: State,
    detail: String,
    started: Option<Instant>,
    spent: Duration,
}

impl Line {
    fn set(&mut self, state: State) {
        if let Some(started) = self.started.take() {
            self.spent += started.elapsed();
        }
        if state == State::Running {
            self.started = Some(Instant::now());
        }
        self.state = state;
    }
}

struct Inner {
    lines: [Line; 5],
    /// Model and skill count, shown beside each stage name.
    labels: [String; 5],
    tasks: usize,
    /// Present while the view is animating.
    live: Option<(MultiProgress, Vec<ProgressBar>)>,
}

pub struct Board {
    inner: RefCell<Inner>,
    /// Without a terminal, events are printed as plain lines.
    animate: bool,
}

impl Board {
    pub fn new(labels: [String; 5]) -> Self {
        let line = Line {
            state: State::Waiting,
            detail: String::new(),
            started: None,
            spent: Duration::ZERO,
        };
        Board {
            inner: RefCell::new(Inner {
                lines: std::array::from_fn(|_| line.clone()),
                labels,
                tasks: 0,
                live: None,
            }),
            animate: std::io::stderr().is_terminal(),
        }
    }

    pub fn set_tasks(&self, tasks: usize) {
        self.inner.borrow_mut().tasks = tasks;
    }

    pub fn event(&self, event: Event) {
        if matches!(event, Event::Changes { .. }) {
            return;
        }
        let mut inner = self.inner.borrow_mut();
        if let Event::Replanned { total } = event {
            inner.tasks = total;
            apply(&mut inner, &event);
            return;
        }
        let note = note(&event);
        let printed = plain(&event, inner.tasks);
        apply(&mut inner, &event);
        if !self.animate {
            println!("{printed}");
            return;
        }
        inner.start();
        inner.draw();
        if let (Some(note), Some((multi, _))) = (note, &inner.live) {
            let _ = multi.println(note);
        }
    }

    /// Ends the animation before the user is asked something. A stage that is still
    /// running is marked done or failed.
    pub fn stop(&self, ok: bool) {
        let mut inner = self.inner.borrow_mut();
        for line in &mut inner.lines {
            if line.state == State::Running {
                line.set(if ok { State::Done } else { State::Failed });
            }
        }
        inner.draw();
        if let Some((_, bars)) = inner.live.take() {
            bars.iter().for_each(ProgressBar::abandon);
            eprintln!();
        }
    }
}

impl Inner {
    fn start(&mut self) {
        if self.live.is_some() {
            return;
        }
        let multi = MultiProgress::new();
        let bars = (0..Stage::ALL.len())
            .map(|_| multi.add(ProgressBar::new_spinner()))
            .collect();
        self.live = Some((multi, bars));
    }

    fn draw(&self) {
        let Some((_, bars)) = &self.live else {
            return;
        };
        for (i, stage) in Stage::ALL.into_iter().enumerate() {
            let line = &self.lines[i];
            let bar = &bars[i];
            // `console` drops the colors where the terminal cannot show them.
            let mark = match line.state {
                State::Waiting => style("○").for_stderr().dim().to_string(),
                State::Running => "{spinner:.yellow}".into(),
                State::Done => style("✓").for_stderr().green().to_string(),
                State::Failed => style("✗").for_stderr().red().to_string(),
            };
            let time = match line.state {
                State::Waiting => "",
                State::Running => " {running:.dim}",
                _ => " {prefix:.dim}",
            };
            let template = format!("{mark} {{msg}}{time}");
            bar.set_style(
                ProgressStyle::with_template(&template)
                    .expect("fixed template")
                    .with_key("running", |state: &ProgressState, out: &mut dyn Write| {
                        let _ = out.write_str(&clock(state.elapsed()));
                    })
                    .tick_chars("⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏ "),
            );
            bar.set_prefix(clock(line.spent));
            bar.set_message(format!(
                "{:<8} {:<34} {}",
                title(stage),
                self.labels[i],
                // A finished stage needs no "testing" or "task 2/2" beside its mark.
                if line.state == State::Done {
                    ""
                } else {
                    &line.detail
                }
            ));
            if line.state == State::Running {
                // The timer counts this turn; finished lines show the total.
                if let Some(started) = line.started {
                    if started.elapsed() < Duration::from_millis(50) {
                        bar.reset_elapsed();
                    }
                }
                bar.enable_steady_tick(Duration::from_millis(100));
            } else {
                bar.disable_steady_tick();
                bar.tick();
            }
        }
    }
}

fn apply(inner: &mut Inner, event: &Event) {
    let tasks = inner.tasks;
    let of = |task: &usize| format!("task {task}/{tasks}");
    let [plan, work, review, test, publish] = &mut inner.lines;
    let run = |line: &mut Line, detail: String| {
        if line.state != State::Running {
            line.set(State::Running);
        }
        line.detail = detail;
    };
    let finish = |line: &mut Line, state: State| {
        if line.state == State::Running {
            line.set(state);
        }
    };
    match event {
        Event::Planning => run(plan, String::new()),
        Event::SettingUp => run(work, "setup command".into()),
        Event::Coding { task, attempt } => {
            if review.state != State::Waiting {
                review.set(State::Waiting);
                review.detail.clear();
            }
            let again = match attempt {
                1 => String::new(),
                _ => format!(", attempt {attempt}"),
            };
            run(work, format!("{}{again}", of(task)));
        }
        Event::Testing { task } => run(work, format!("{}, testing", of(task))),
        Event::Reviewing { task } => {
            finish(work, State::Done);
            run(review, of(task));
        }
        Event::Rejected { task, .. } => {
            // A failed test never reaches review, so it counts against the work.
            let line = if review.state == State::Running {
                review
            } else {
                work
            };
            line.detail = format!("{} rejected", of(task));
            finish(line, State::Failed);
        }
        Event::Committed { .. } => {
            finish(work, State::Done);
            finish(review, State::Done);
        }
        Event::Learning => run(review, "looking for lessons".into()),
        Event::Trying { .. } => {
            finish(work, State::Done);
            finish(review, State::Done);
            run(test, "running the app".into());
        }
        Event::Tried { passed, ran, .. } => {
            let state = if *passed { State::Done } else { State::Failed };
            test.detail = match (passed, ran) {
                (true, _) => "",
                (false, true) => "did not pass",
                (false, false) => "could not run",
            }
            .into();
            finish(test, state);
        }
        Event::Describing => {
            finish(review, State::Done);
            run(publish, "writing the pull request".into());
        }
        Event::Replanning { round } => {
            finish(test, State::Failed);
            run(plan, format!("fixing, round {round}"));
        }
        // Only the count changes, which `event` keeps.
        Event::Replanned { .. } => finish(plan, State::Done),
        Event::Started { .. } | Event::Warning { .. } | Event::Changes { .. } => {}
        Event::Activity { text, .. } => {
            let text = text.lines().next().unwrap_or("");
            let text: String = text.chars().take(50).collect();
            for line in [plan, work, review, test, publish] {
                if line.state == State::Running {
                    line.detail.clone_from(&text);
                }
            }
        }
    }
}

/// Text worth keeping on screen above the live lines.
fn note(event: &Event) -> Option<String> {
    match event {
        Event::Rejected { task, feedback } => Some(format!("Task {task} rejected: {feedback}")),
        Event::Warning { message } => Some(format!("Warning: {message}")),
        _ => None,
    }
}

fn plain(event: &Event, tasks: usize) -> String {
    match event {
        Event::Planning => "[plan] planning".into(),
        Event::SettingUp => "[work] running the setup command".into(),
        Event::Coding { task, attempt } => {
            format!("[work] task {task}/{tasks}: coding (attempt {attempt})")
        }
        Event::Testing { task } => format!("[work] task {task}/{tasks}: testing"),
        Event::Reviewing { task } => format!("[review] task {task}/{tasks}: reviewing"),
        Event::Rejected { task, feedback } => format!("[review] task {task} rejected: {feedback}"),
        Event::Committed { task } => format!("[review] task {task}/{tasks} committed"),
        Event::Learning => "[review] looking for lessons".into(),
        Event::Trying { .. } => "[test] running the app".into(),
        Event::Tried { passed: true, .. } => "[test] the app works".into(),
        Event::Tried {
            ran: false, report, ..
        } => format!("[test] could not run: {report}"),
        Event::Tried { passed: false, .. } => "[test] the app did not pass".into(),
        Event::Replanning { round } => format!("[plan] planning the fix (round {round})"),
        Event::Replanned { .. } => String::new(),
        Event::Describing => "[publish] writing the pull request".into(),
        Event::Warning { message } => format!("Warning: {message}"),
        Event::Started { .. } | Event::Changes { .. } => String::new(),
        Event::Activity { stage, text } => format!("[{}] {text}", stage.name()),
    }
}

fn title(stage: Stage) -> &'static str {
    match stage {
        Stage::Plan => "Plan",
        Stage::Work => "Work",
        Stage::Review => "Review",
        Stage::Test => "Test",
        Stage::Publish => "Publish",
    }
}

fn clock(time: Duration) -> String {
    let seconds = time.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn states(board: &Board) -> [State; 5] {
        std::array::from_fn(|i| board.inner.borrow().lines[i].state)
    }

    #[test]
    fn stages_follow_the_run_including_a_rejected_attempt() {
        use State::{Done, Failed, Running, Waiting};
        let mut board = Board::new(Default::default());
        board.animate = false;
        board.set_tasks(1);
        board.event(Event::Planning);
        board.stop(true);
        assert_eq!(states(&board), [Done, Waiting, Waiting, Waiting, Waiting]);
        board.event(Event::Coding {
            task: 1,
            attempt: 1,
        });
        board.event(Event::Reviewing { task: 1 });
        board.event(Event::Rejected {
            task: 1,
            feedback: "no".into(),
        });
        assert_eq!(states(&board), [Done, Done, Failed, Waiting, Waiting]);
        board.event(Event::Coding {
            task: 1,
            attempt: 2,
        });
        assert_eq!(states(&board), [Done, Running, Waiting, Waiting, Waiting]);
        board.event(Event::Reviewing { task: 1 });
        board.event(Event::Committed { task: 1 });
        board.event(Event::Describing);
        board.stop(false);
        assert_eq!(states(&board), [Done, Done, Done, Waiting, Failed]);
    }
}

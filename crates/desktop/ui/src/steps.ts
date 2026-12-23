// The four stages as the run goes, like the steps of a CI job. Mirrors the CLI's board.
import type { StageName } from "./api";

export type RunEvent =
  | { type: "planning" | "setting_up" | "learning" | "describing" }
  | { type: "started"; branch: string }
  | { type: "coding"; task: number; attempt: number }
  | { type: "testing" | "reviewing" | "committed"; task: number }
  | { type: "rejected"; task: number; feedback: string }
  | { type: "warning"; message: string }
  | { type: "trying"; attempt: number }
  | { type: "tried"; passed: boolean; ran: boolean; report: string }
  | { type: "replanning"; round: number }
  | { type: "replanned"; total: number }
  | { type: "activity"; stage: StageName; text: string }
  | { type: "changes"; diff: string };

/** One line of the live feed under the message. */
export type Line = { stage: StageName; text: string };

/** How many lines are kept, so a long run does not slow the window down. */
const KEPT = 500;

/** `asking` is a stage that stopped until the user answers; its clock stands still. */
export type State = "waiting" | "running" | "asking" | "done" | "failed";
export type Step = { state: State; detail: string; since: number; spent: number; log: string[] };
export type Steps = Record<StageName, Step>;

export const STAGES: StageName[] = ["plan", "work", "review", "test", "publish"];
export const TITLES: Record<StageName, string> = { plan: "Plan", work: "Work", review: "Review", test: "Test", publish: "Publish" };

const idle = (): Step => ({ state: "waiting", detail: "", since: 0, spent: 0, log: [] });
export const freshSteps = (): Steps => ({ plan: idle(), work: idle(), review: idle(), test: idle(), publish: idle() });

function moveTo(step: Step, state: State, now: number): Step {
  const spent = step.spent + (step.state === "running" ? now - step.since : 0);
  return { ...step, state, spent, since: now };
}

const active = (step: Step) => step.state === "running" || step.state === "asking";

/** The run waits for the user to approve what was reviewed. */
export function ask(steps: Steps, now = Date.now()): Steps {
  const name = STAGES.find((stage) => steps[stage].state === "running");
  return name ? { ...steps, [name]: moveTo(steps[name], "asking", now) } : steps;
}

/** Marks whatever is still running as done or failed, when a command returns. */
export function settle(steps: Steps, ok: boolean, now = Date.now()): Steps {
  const next = { ...steps };
  for (const name of STAGES) {
    if (active(next[name])) next[name] = moveTo(next[name], ok ? "done" : "failed", now);
  }
  return next;
}

/** What an event adds to the live feed, if anything. */
export function feedLine(event: RunEvent, tasks: number): Line | null {
  if (event.type === "changes" || event.type === "started") return null;
  if (event.type === "activity") return { stage: event.stage, text: event.text };
  const steps = apply(freshSteps(), event, tasks);
  if (event.type === "rejected") return { stage: "review", text: `Rejected: ${event.feedback}` };
  if (event.type === "committed") return { stage: "work", text: `Committed task ${event.task}/${tasks}` };
  if (event.type === "tried") {
    const [text] = steps.test.log;
    return text ? { stage: "test", text } : null;
  }
  for (const stage of STAGES) {
    const [text] = steps[stage].log;
    if (text) return { stage, text };
  }
  return null;
}

export const addLine = (feed: Line[], line: Line) => [...feed, line].slice(-KEPT);

export function apply(steps: Steps, event: RunEvent, tasks: number, now = Date.now()): Steps {
  const next = { ...steps };
  const run = (name: StageName, detail: string, line: string) => {
    const step = next[name].state === "running" ? next[name] : moveTo(next[name], "running", now);
    next[name] = { ...step, detail, log: [...step.log, line] };
  };
  const finish = (name: StageName, state: State) => {
    if (active(next[name])) next[name] = moveTo(next[name], state, now);
  };
  const of = (task: number) => `task ${task}/${tasks}`;

  switch (event.type) {
    case "activity": {
      const step = next[event.stage];
      next[event.stage] = { ...step, log: [...step.log, event.text].slice(-KEPT) };
      break;
    }
    case "planning":
      run("plan", "reading the code", "Reading the code and planning");
      break;
    case "setting_up":
      finish("plan", "done");
      run("work", "setup command", "Running the setup command");
      break;
    case "coding": {
      // With nothing to approve, planning is still marked as running here.
      finish("plan", "done");
      if (next.review.state !== "waiting") next.review = { ...next.review, state: "waiting", detail: "" };
      const again = event.attempt > 1 ? `, attempt ${event.attempt}` : "";
      run("work", of(event.task) + again, `Coding ${of(event.task)}${again}`);
      break;
    }
    case "testing":
      run("work", `${of(event.task)}, testing`, `Testing ${of(event.task)}`);
      break;
    case "reviewing":
      finish("work", "done");
      run("review", of(event.task), `Reviewing ${of(event.task)}`);
      break;
    case "rejected": {
      // A failed test never reaches review, so it counts against the work.
      const name = next.review.state === "running" ? "review" : "work";
      next[name] = {
        ...next[name],
        detail: `${of(event.task)} rejected`,
        log: [...next[name].log, `Rejected: ${event.feedback}`],
      };
      finish(name, "failed");
      break;
    }
    case "committed":
      finish("work", "done");
      finish("review", "done");
      next.review = { ...next.review, log: [...next.review.log, `Committed ${of(event.task)}`] };
      break;
    case "learning":
      run("review", "looking for lessons", "Looking for lessons");
      break;
    case "trying":
      finish("plan", "done");
      finish("work", "done");
      finish("review", "done");
      run("test", event.attempt > 1 ? `round ${event.attempt}` : "running the app", event.attempt > 1 ? `Running the app again (round ${event.attempt})` : "Running the app to test it");
      break;
    case "tried": {
      const detail = event.passed ? "" : event.ran ? "did not pass" : "could not run";
      const why = event.passed ? [] : [event.ran ? `Did not pass: ${event.report}` : `Could not run: ${event.report}`];
      next.test = { ...next.test, detail, log: [...next.test.log, ...why] };
      finish("test", event.passed ? "done" : "failed");
      break;
    }
    case "replanning":
      finish("test", "failed");
      run("plan", `fixing, round ${event.round}`, `Testing failed: planning the fix (round ${event.round})`);
      break;
    case "replanned":
      finish("plan", "done");
      break;
    case "describing":
      finish("review", "done");
      run("publish", "writing the pull request", "Writing the pull request");
      break;
    case "warning":
      next.work = { ...next.work, log: [...next.work.log, `Warning: ${event.message}`] };
      break;
  }
  return next;
}

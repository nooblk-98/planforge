import type { Approval, Draft, Plan, Result, Turn } from "./api";
import { addLine, apply, feedLine, freshSteps, type Line, type RunEvent, type Steps } from "./steps";
import type { Tone } from "./ui";

/** The run on screen, filled in as each step returns. */
export type Session = {
  path: string;
  /** Which conversation this is, and the runs it has had so far. */
  chat: string;
  branches: string[];
  /** The newest message; empty when a saved chat was just opened. */
  goal: string;
  /** Earlier messages of this conversation and their answers. */
  history: Turn[];
  files: string[];
  plan?: Plan;
  /** What running the project on request showed. */
  tried?: { passed: boolean; ran: boolean; report: string };
  approved?: boolean;
  /** The branch this message's run works on, from when it starts. */
  branch?: string;
  /** The run ended early and can go on from its last finished task. */
  resumable?: boolean;
  /** What a run that ended early had changed, when its chat was opened again. */
  diff?: string;
  result?: Result;
  /** The run before this message, which a question leaves there to undo or publish. */
  last?: Result;
  /** Why the approved run ended without a result. */
  failed?: string;
  draft?: Draft;
  published?: { branch: string; url?: string; updated?: boolean; pushedOnly?: string };
  /** The branch went to origin without a pull request. */
  pushed?: boolean;
};

/** The run ended because the user pressed Stop. */
export const isStop = (error: string) => error.includes("Stopped by you");

/** A message waiting for the run before it to end. */
export type Queued = { id: number; path: string; chat: string; goal: string; files: string[] };

/** Whether the next message can follow by itself: nothing is left for the user to decide or repair. */
export const goesOn = ({ goal, plan, result, failed }: Session, applied: string[]) =>
  !!goal && !failed && !!plan && (!plan.tasks.length || (!!result && (!!result.held || applied.includes(result.branch))));

/** Where a chat stands, for its header and its row in the sidebar. */
export function standing(
  { plan, approved, result, failed }: Session,
  now: { busy: boolean; asking: boolean; applied: string[] },
): { tone: Tone; label: string } | null {
  if (now.asking) return { tone: "warning", label: "Needs your approval" };
  if (now.busy) return { tone: "running", label: "Working" };
  if (failed) return isStop(failed) ? { tone: "idle", label: "Stopped" } : { tone: "error", label: "Did not finish" };
  if (result) {
    if (now.applied.includes(result.branch)) return { tone: "success", label: "Added" };
    return { tone: "warning", label: "Not added yet" };
  }
  return plan?.tasks.length && !approved ? { tone: "warning", label: "Plan ready" } : null;
}

/** One open chat and what it is doing. Several can work at once. */
export type Work = {
  session: Session;
  /** An agent works in it, or its run is being added to the folder. */
  busy: boolean;
  steps: Steps;
  feed: Line[];
  /** What its run has changed so far. */
  changed: string;
  approval: Approval | null;
  /** It ended while another chat was on screen, and was not looked at since. */
  unseen: boolean;
  /** How many tasks its run has. */
  tasks: number;
  /** What went wrong in it that is not a run's failure. */
  problem: string;
};

/** What a chat shows of a run, before that starts. */
export const nothingYet = () => ({ steps: freshSteps(), feed: [], changed: "", approval: null, unseen: false, tasks: 0, problem: "" });

/** Takes in what the engine reports about the run of this chat. */
export function takeEvent(work: Work, event: RunEvent): Work {
  if (event.type === "changes") return { ...work, changed: event.diff };
  if (event.type === "started") return { ...work, session: { ...work.session, branch: event.branch } };
  const tasks = event.type === "replanned" ? event.total : work.tasks;
  const steps = apply(work.steps, event, tasks);
  const line = feedLine(event, tasks);
  if (!line) return { ...work, tasks, steps };
  // A rejection belongs to whichever stage was busy: a failed check never reaches review.
  const stage = event.type === "rejected" ? (work.feed.at(-1)?.stage ?? line.stage) : line.stage;
  return { ...work, tasks, steps, feed: addLine(work.feed, { ...line, stage }) };
}

export const queueOf = (queue: Queued[], { session }: Work) => queue.filter((q) => q.chat === session.chat);

/** Whether the first waiting message goes out now: the run before it is over and in the folder. */
export const follows = (work: Work, waiting: Queued[], applied: string[]) =>
  !work.busy && waiting.length > 0 && goesOn(work.session, applied);

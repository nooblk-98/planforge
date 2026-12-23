import type { Draft, Plan, Result, Turn } from "./api";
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
  /** The branch of an earlier run of this conversation that is not in the folder yet. */
  pending?: string;
  plan?: Plan;
  /** What running the project on request showed. */
  tried?: { passed: boolean; ran: boolean; report: string };
  approved?: boolean;
  result?: Result;
  /** The run before this message, which a question leaves there to undo or publish. */
  last?: Result;
  /** Why the approved run ended without a result. */
  failed?: string;
  draft?: Draft;
  published?: { branch: string; url?: string; pushedOnly?: string };
  /** The branch went to origin without a pull request. */
  pushed?: boolean;
};

/** Runs that wait for the user, because what they built did not pass its test. */
const held = new Set<string>();

/**
 * Marks a finished run that must not be added by itself: its test failed or could not run.
 * A small change is not tested, so on top of a held run it is held too.
 */
export function withHeld(result: Result, pending?: string): Result {
  const wait = result.tried ? !result.tried.passed : !!pending && held.has(pending);
  if (wait) held.add(result.branch);
  return { ...result, held: wait };
}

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
  if (now.busy && !result) return { tone: "running", label: "Working" };
  if (failed) return isStop(failed) ? { tone: "idle", label: "Stopped" } : { tone: "error", label: "Did not finish" };
  if (result) {
    if (now.applied.includes(result.branch)) return { tone: "success", label: "Added" };
    return { tone: "warning", label: "Not added yet" };
  }
  return plan?.tasks.length && !approved ? { tone: "warning", label: "Plan ready" } : null;
}

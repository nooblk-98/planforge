import type { Draft, Plan, Result, Turn } from "./api";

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

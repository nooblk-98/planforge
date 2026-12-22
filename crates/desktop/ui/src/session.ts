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

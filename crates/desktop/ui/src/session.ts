import type { Draft, Plan, Result, Turn } from "./api";

/** The run on screen, filled in as each step returns. */
export type Session = {
  path: string;
  goal: string;
  /** Earlier messages of this conversation and their answers. */
  history: Turn[];
  files: string[];
  /** The branch of an earlier run of this conversation that is not in the folder yet. */
  pending?: string;
  plan?: Plan;
  approved?: boolean;
  result?: Result;
  draft?: Draft;
  published?: { url?: string; pushedOnly?: string };
};

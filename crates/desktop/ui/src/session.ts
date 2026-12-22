import type { Draft, Plan, Result } from "./api";

/** The run on screen, filled in as each step returns. */
export type Session = {
  path: string;
  goal: string;
  plan?: Plan;
  approved?: boolean;
  result?: Result;
  draft?: Draft;
  published?: { url?: string; pushedOnly?: string };
};

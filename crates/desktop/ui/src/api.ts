import { invoke } from "@tauri-apps/api/core";

export type StageName = "plan" | "work" | "review" | "publish";

export type Cli = "claude" | "opencode" | "codex";
export const CLI_NAMES: Record<Cli, string> = { claude: "Claude", opencode: "OpenCode", codex: "Codex" };

export type Stage = {
  stage: StageName;
  cli: Cli;
  choices: Cli[];
  model: string | null;
  skills: string[];
};
export type Task = { title: string; instructions: string; acceptance: string[] };
export type Plan = { summary: string; tasks: Task[] };
export type Draft = { title: string; body: string };
export type Usage = { calls: number; input_tokens: number; output_tokens: number; cost_usd: number };

export type PastRun = {
  goal: string;
  branch: string;
  plan: Plan;
  outcome: string;
  error?: string | null;
  seconds?: number;
  tasks?: { title: string; passed: boolean; attempts: number; rejections: string[] }[];
};

export type Project = { path: string; test: string; setup: string; runs: PastRun[] };

export type Result = {
  branch: string;
  worktree: string;
  lessons: string[];
  diff: string;
  canPublish: boolean;
  usage: { claude: Usage; opencode: Usage; codex: Usage };
};

export type Check = { ok: boolean; text: string };
export type Update = { version: string; changelog: string };

export const api = {
  plan: (path: string, goal: string, test: string, setup: string) =>
    invoke<Plan>("plan", { path, goal, test, setup }),
  execute: () => invoke<Result>("execute"),
  draft: () => invoke<Draft>("draft"),
  publish: (draft: Draft) => invoke<{ url?: string; pushedOnly?: string }>("publish_run", { draft }),
  rememberLesson: (path: string, lesson: string) => invoke<void>("remember_lesson", { path, lesson }),
  projects: () => invoke<Project[]>("projects"),
  addProject: (path: string) => invoke<string>("add_project", { path }),
  removeProject: (path: string) => invoke<void>("remove_project", { path }),
  stages: () => invoke<Stage[]>("stages"),
  setModel: (stage: StageName, model: string | null) => invoke<Stage[]>("set_model", { stage, model }),
  addSkill: (stages: StageName[], source: string) => invoke<Stage[]>("add_skill", { stages, source }),
  removeSkill: (stage: StageName, name: string) => invoke<Stage[]>("remove_skill", { stage, name }),
  checkUpdate: () => invoke<Update | null>("check_update"),
  updateNow: () => invoke<void>("update_now"),
  version: () => invoke<string>("app_version"),
  setCli: (stage: StageName, cli: Cli) => invoke<Stage[]>("set_cli", { stage, cli }),
  models: (cli: Cli) => invoke<string[]>("models", { cli }),
  doctor: () => invoke<Record<Cli, Check>>("doctor"),
};

import { invoke } from "@tauri-apps/api/core";

export type StageName = "plan" | "work" | "review" | "test" | "publish";

export type Cli = "claude" | "opencode" | "codex";
export const CLI_NAMES: Record<Cli, string> = { claude: "Claude", opencode: "OpenCode", codex: "Codex" };

export type Limits = {
  plan: string | null;
  windows: { label: string; used_percent: number; resets_at: number | string | null }[];
  spent: [string, string][];
  can_allow: boolean;
  problem: string | null;
};

export type Presets = { saved: string[]; builtIn: string[]; active: string | null };

export type Stage = {
  stage: StageName;
  cli: Cli;
  choices: Cli[];
  model: string | null;
  effort: string | null;
  /** The user's own instructions, when they replaced the default ones. */
  prompt: string | null;
  defaultPrompt: string;
  skills: string[];
};
export type Task = { title: string; instructions: string; acceptance: string[] };
export type Plan = {
  summary: string;
  tasks: Task[];
  answer: string;
  direct?: boolean;
  /** What this message added to the project's requirements. */
  requirements: string[];
  /** "apply" or "commit": something the user can do to their folder with one click. */
  action?: string;
  /** The branch of an earlier run of this chat that this builds on, as it is not in the folder yet. */
  pending?: string | null;
};
/** What the user says to a task that is ready. `change` asks for something different. */
export type StepAnswer = { approve: boolean; change?: string };
export type Turn = { message: string; reply: string };
export type Draft = { title: string; body: string };
export type Permission = "manual" | "auto" | "uninterrupted";
export type Approval = { task: number; title: string; diff: string };
export type Usage = { calls: number; input_tokens: number; output_tokens: number; cost_usd: number };

export type PastRun = {
  goal: string;
  /** What the user renamed it to. */
  title?: string;
  branch: string;
  plan: Plan;
  outcome: string;
  error?: string | null;
  seconds?: number;
  /** What testing it showed. */
  app_test?: { passed: boolean; ran: boolean; report: string } | null;
  tasks?: { title: string; passed: boolean; attempts: number; rejections: string[] }[];
};

export type ProjectInfo = {
  branch: string | null;
  /** The branches to switch between; none for a folder without git. */
  branches: string[];
  files: string[];
  /** A folder without git of its own. */
  plain: boolean;
  /** Uncommitted changes in the user's own repository. */
  changes: number;
};

/** One conversation: every message in it, and the runs they led to. */
export type Chat = { id: string; title?: string | null; turns: Turn[]; branches: string[] };
export type Project = {
  path: string;
  name?: string | null;
  run?: string | null;
  test: string;
  setup: string;
  runs: PastRun[];
  chats: Chat[];
};

export type Result = {
  branch: string;
  lessons: string[];
  /** What running the built app showed. Missing for a small change. */
  tried?: { passed: boolean; ran: boolean; report: string } | null;
  /** It did not pass its test, so it is added only when the user says so. */
  held?: boolean;
  diff: string;
  canPublish: boolean;
  usage: { claude: Usage; opencode: Usage; codex: Usage };
};

/** An earlier run, read back from its record. */
export type OpenedRun = {
  goal: string;
  plan: Plan;
  outcome: string;
  error?: string | null;
  diff: string;
  /** The branch checked out now has all of it. */
  added: boolean;
  /** Its own branch is still there to add. */
  kept: boolean;
  undoable: boolean;
  /** It left something to continue with. */
  resumable: boolean;
  result: Result;
};

export type Status = {
  cli: Cli;
  installed: boolean;
  connected: boolean;
  detail: string;
  version: string | null;
};
export type Model = { id: string; name: string; detail: string; efforts: string[] };
export type Update = { version: string; changelog: string };

export const api = {
  /** `chat` names the conversation, which Stop, answers and events go by. */
  plan: (chat: string, path: string, goal: string, test: string, setup: string, history: Turn[], files: string[], branches: string[]) =>
    invoke<Plan>("plan", { chat, path, goal, test, setup, history, files, branches }),
  projectInfo: (path: string) => invoke<ProjectInfo>("project_info", { path }),
  /** Returns the files that clash, or none when the changes were applied. */
  applyRun: (path: string, branch: string, keep?: "mine" | "runs") =>
    invoke<string[]>("apply_run", { path, branch, keep }),
  undoRun: (path: string, branch: string) => invoke<void>("undo_run", { path, branch }),
  switchBranch: (path: string, branch: string) => invoke<void>("switch_branch", { path, branch }),
  saveChat: (path: string, chat: Chat) => invoke<void>("save_chat", { path, chat }),
  renameChat: (path: string, id: string, title: string) => invoke<void>("rename_chat", { path, id, title }),
  deleteChat: (path: string, id: string) => invoke<void>("delete_chat", { path, id }),
  addRemote: (path: string, url: string) => invoke<void>("add_remote", { path, url }),
  commitFolder: (path: string, message: string) => invoke<void>("commit_folder", { path, message }),
  openRun: (path: string, branch: string) => invoke<OpenedRun>("open_run", { path, branch }),
  /** Carries on a run that was stopped, failed or cut off. */
  resumeRun: (chat: string, path: string, branch: string) => invoke<Result>("resume_run", { chat, path, branch }),
  /** Keeps a pasted picture as a file, to attach it. */
  keepPicture: (bytes: ArrayBuffer, kind: string) => invoke<string>("keep_picture", bytes, { headers: { kind } }),
  notify: (title: string, body: string) => invoke<void>("notify", { title, body }),
  openFolder: (path: string) => invoke<void>("open_folder", { path }),
  execute: (chat: string, path: string) => invoke<Result>("execute", { chat, path }),
  draft: (chat: string, path: string, branch: string) => invoke<Draft>("draft", { chat, path, branch }),
  publish: (path: string, draft: Draft) =>
    invoke<{ branch: string; url?: string; updated?: boolean; pushedOnly?: string }>("publish_run", { path, draft }),
  /** Stops one chat, or all of them. */
  stop: (chat?: string) => invoke<void>("stop", { chat }),
  forgetRequirement: (path: string, requirement: string) =>
    invoke<void>("forget_requirement", { path, requirement }),
  rememberLesson: (path: string, lesson: string) => invoke<void>("remember_lesson", { path, lesson }),
  projects: () => invoke<Project[]>("projects"),
  needsSetup: (path: string) => invoke<boolean>("needs_setup", { path }),
  addProject: (path: string, setUp: boolean) => invoke<string>("add_project", { path, setUp }),
  saveProject: (path: string, test: string, setup: string) => invoke<void>("save_project", { path, test, setup }),
  removeProject: (path: string) => invoke<void>("remove_project", { path }),
  projectMemory: (path: string) => invoke<{ folder: string; text: string }>("project_memory", { path }),
  dataFolder: () => invoke<string>("data_folder"),
  stages: () => invoke<Stage[]>("stages"),
  setCli: (stage: StageName, cli: Cli) => invoke<Stage[]>("set_cli", { stage, cli }),
  setModel: (stage: StageName, model: string | null) => invoke<Stage[]>("set_model", { stage, model }),
  addSkill: (stages: StageName[], source: string) => invoke<Stage[]>("add_skill", { stages, source }),
  removeSkill: (stage: StageName, name: string) => invoke<Stage[]>("remove_skill", { stage, name }),
  answerStep: (chat: string, reply: StepAnswer) => invoke<void>("answer_step", { chat, reply }),
  permission: () => invoke<Permission>("permission"),
  setPermission: (level: Permission) => invoke<void>("set_permission", { level }),
  setEffort: (stage: StageName, effort: string | null) => invoke<Stage[]>("set_effort", { stage, effort }),
  models: (cli: Cli) => invoke<Model[]>("models", { cli }),
  status: (cli: Cli) => invoke<Status>("status", { cli }),
  checkUpdate: () => invoke<Update | null>("check_update"),
  updateNow: () => invoke<void>("update_now"),
  renameProject: (path: string, name: string) => invoke<void>("rename_project", { path, name }),
  renameRun: (path: string, branch: string, title: string) => invoke<void>("rename_run", { path, branch, title }),
  deleteRun: (path: string, branch: string) => invoke<void>("delete_run", { path, branch }),
  testProject: (chat: string, path: string) =>
    invoke<{ passed: boolean; ran: boolean; report: string }>("test_project", { chat, path }),
  push: (path: string) => invoke<void>("push_run", { path }),
  setGoUsage: (allowed: boolean) => invoke<void>("set_go_usage", { allowed }),
  limits: (cli: Cli) => invoke<Limits>("limits", { cli }),
  presets: () => invoke<Presets>("presets"),
  applyPreset: (name: string) => invoke<Stage[]>("apply_preset", { name }),
  savePreset: (name: string) => invoke<Presets>("save_preset", { name }),
  deletePreset: (name: string) => invoke<Presets>("delete_preset", { name }),
  setPrompt: (stage: StageName, prompt: string | null) => invoke<Stage[]>("set_prompt", { stage, prompt }),
  rounds: () => invoke<number>("rounds"),
  setRounds: (rounds: number) => invoke<void>("set_rounds", { rounds }),
  /** `command` is what ran; null when XForge serves the pages itself. */
  runApp: (path: string, command: string, branches: string[]) =>
    invoke<{ command: string | null; copy: boolean }>("run_app", { path, command, branches }),
  stopApp: () => invoke<void>("stop_app"),
  openApp: (url: string) => invoke<void>("open_app", { url }),
  version: () => invoke<string>("app_version"),
};

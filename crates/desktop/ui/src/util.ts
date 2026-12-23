import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Chat, Project } from "./api";

export const folderName = (path: string) => path.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || path;

export const clock = (ms: number) => {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
};

export type Theme = "system" | "light" | "dark";

/** Remembered in the webview, applied to the page and the window frame. */
export function useTheme() {
  const [theme, setTheme] = useState<Theme>(() => (localStorage.getItem("theme") as Theme) || "system");
  useEffect(() => {
    localStorage.setItem("theme", theme);
    const system = matchMedia("(prefers-color-scheme: dark)");
    const apply = () =>
      document.documentElement.classList.toggle("dark", theme === "dark" || (theme === "system" && system.matches));
    apply();
    getCurrentWindow()
      .setTheme(theme === "system" ? null : theme)
      .catch(() => {});
    system.addEventListener("change", apply);
    return () => system.removeEventListener("change", apply);
  }, [theme]);
  return [theme, setTheme] as const;
}

/** How long ago a run started, read from its branch name, `planforge/<milliseconds>`. */
export const ago = (branch: string, now = Date.now()) => {
  const started = Number(branch.split("/").pop());
  if (!(started > 1e12)) return "";
  const minutes = Math.max(0, Math.floor((now - started) / 60000));
  if (minutes < 1) return "now";
  if (minutes < 60) return `${minutes}m`;
  if (minutes < 1440) return `${Math.floor(minutes / 60)}h`;
  return `${Math.floor(minutes / 1440)}d`;
};

/** The goal as a one-line title, without any change requested afterwards. */
export const titleOf = (goal: string) => goal.split("\n")[0];

/** The name the user gave a project, or else its folder's. */
export const projectName = (project: { path: string; name?: string | null }) => project.name || folderName(project.path);

/** A model's own name, without the provider in front of it. */
export const modelName = (id: string) => id.split("/").pop() || id;

export const chatTitle = (chat: Chat) => chat.title || titleOf(chat.turns[0]?.message ?? "Chat");

/** How a reply starts when its run ended with an error. */
export const UNFINISHED = "Did not finish: ";

/** The runs to list on their own. One that belongs to a chat is inside it. */
export function looseRuns(project: Project, also: string[]) {
  const inChats = new Set(project.chats.flatMap((c) => c.branches));
  also.forEach((branch) => inChats.add(branch));
  const failed = new Set(
    project.chats.flatMap((c) => c.turns.filter((t) => t.reply.startsWith(UNFINISHED)).map((t) => t.message)),
  );
  return project.runs.filter(
    (run) => run.outcome !== "running" && !inChats.has(run.branch) && !(run.outcome !== "passed" && failed.has(run.goal)),
  );
}

/** Changes twice a minute, for the times shown beside chats. */
export function useNow() {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 30_000);
    return () => clearInterval(timer);
  }, []);
  return now;
}

/** Whether the user wants to be told, by Windows, when a run needs them or ends. */
export const notifies = () => localStorage.getItem("notify") !== "off";

/** Whether the window is too narrow for the right panel to stand beside the chat. */
export function useNarrow() {
  const [query] = useState(() => matchMedia("(max-width: 1100px)"));
  const [narrow, setNarrow] = useState(query.matches);
  useEffect(() => {
    const change = () => setNarrow(query.matches);
    query.addEventListener("change", change);
    return () => query.removeEventListener("change", change);
  }, [query]);
  return narrow;
}

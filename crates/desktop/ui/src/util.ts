import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";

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

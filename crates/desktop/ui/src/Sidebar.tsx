import { ArrowUpCircle, ChevronRight, Folder, GalleryVerticalEnd, Plus, Search, Settings } from "lucide-react";
import type { ReactNode } from "react";
import type { PastRun, Project } from "./api";
import type { Session } from "./session";
import { cn, Dot } from "./ui";
import type { Updater } from "./update";
import { ago, folderName, titleOf } from "./util";

type Props = {
  projects: Project[];
  selected: string | null;
  page: string;
  session: Session | null;
  past: PastRun | null;
  busy: boolean;
  updater: Updater;
  onNew: () => void;
  onSearch: () => void;
  onProjects: () => void;
  onSettings: () => void;
  onProject: (path: string) => void;
  onRun: (path: string, run: PastRun | null) => void;
  onUpdate: () => void;
};

function Item(props: { icon: ReactNode; label: string; hint?: string; active?: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={props.onClick}
      className={cn(
        "group flex h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-left text-sm [&_svg]:size-4 [&_svg]:text-muted-foreground",
        props.active ? "bg-sidebar-active shadow-xs" : "hover:bg-sidebar-hover",
      )}
    >
      {props.icon}
      <span className="flex-1 truncate">{props.label}</span>
      {props.hint && <kbd className="font-sans text-[10px] text-muted-foreground opacity-0 group-hover:opacity-100">{props.hint}</kbd>}
    </button>
  );
}

export function Sidebar(props: Props) {
  const { projects, session, past, busy, updater } = props;
  return (
    <aside className="flex min-h-0 w-64 shrink-0 flex-col border-r bg-sidebar p-2">
      <div className="flex items-center gap-2 px-2.5 pt-1 pb-3 text-sm font-semibold">
        <span className="grid size-5 place-items-center rounded-md bg-primary text-[9px] font-bold text-white">PF</span>
        PlanForge
      </div>
      <Item icon={<Plus />} label="New" hint="Ctrl N" onClick={props.onNew} />
      <Item icon={<Search />} label="Search" hint="Ctrl K" onClick={props.onSearch} />
      <Item icon={<GalleryVerticalEnd />} label="Projects" active={props.page === "projects"} onClick={props.onProjects} />

      <div className="mt-3 min-h-0 flex-1 overflow-y-auto">
        {projects.map((project) => {
          const open = project.path === props.selected;
          const runs = project.runs.filter(
            (run) => run.branch !== session?.result?.branch && run.outcome !== "running",
          );
          return (
            <div key={project.path} className="mb-1">
              <button
                type="button"
                title={project.path}
                onClick={() => props.onProject(project.path)}
                className="flex h-7 w-full items-center gap-1.5 rounded-lg px-2 text-xs font-medium text-muted-foreground hover:bg-sidebar-hover"
              >
                <ChevronRight className={cn("size-3 transition-transform", open && "rotate-90")} />
                <Folder className="size-3.5" />
                <span className="truncate">{folderName(project.path)}</span>
              </button>
              {open && (
                <div className="ml-3.5 flex flex-col gap-px border-l pl-1.5">
                  {session?.path === project.path && (
                    <Thread
                      title={titleOf(session.goal)}
                      tone={busy ? "running" : session.result ? "success" : "idle"}
                      active={props.page === "thread" && !past}
                      onClick={() => props.onRun(project.path, null)}
                    />
                  )}
                  {runs.map((run) => (
                    <Thread
                      key={run.branch}
                      title={titleOf(run.goal)}
                      time={ago(run.branch)}
                      tone={run.outcome === "passed" ? "success" : "error"}
                      active={props.page === "thread" && past?.branch === run.branch}
                      onClick={() => props.onRun(project.path, run)}
                    />
                  ))}
                  {!runs.length && session?.path !== project.path && (
                    <span className="px-2 py-1 text-xs text-muted-foreground">No runs yet</span>
                  )}
                </div>
              )}
            </div>
          );
        })}
      </div>

      {updater.update && (
        <button
          type="button"
          onClick={props.onUpdate}
          className="mb-1 flex h-9 items-center gap-2 rounded-lg bg-primary px-3 text-sm font-medium text-white"
        >
          <ArrowUpCircle className="size-4" /> Update to v{updater.update.version}
        </button>
      )}
      <Item icon={<Settings />} label="Settings" hint="Ctrl ," active={props.page === "settings"} onClick={props.onSettings} />
    </aside>
  );
}

function Thread(props: { title: string; time?: string; tone: "success" | "error" | "running" | "idle"; active: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={props.onClick}
      className={cn(
        "flex h-7 w-full items-center gap-2 rounded-md px-2 text-left text-[13px]",
        props.active ? "bg-sidebar-active shadow-xs" : "text-muted-foreground hover:bg-sidebar-hover",
      )}
    >
      <Dot tone={props.tone} />
      <span className="min-w-0 flex-1 truncate">{props.title}</span>
      {props.time && <span className="text-[10px] text-muted-foreground tabular-nums">{props.time}</span>}
    </button>
  );
}

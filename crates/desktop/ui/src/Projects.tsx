import { FolderPlus } from "lucide-react";
import type { Project } from "./api";
import { Button } from "./ui";
import { projectName } from "./util";

const count = (n: number, one: string) => `${n} ${n === 1 ? one : `${one}s`}`;

export function Projects(props: { projects: Project[]; onOpen: (path: string) => void; onAdd: () => void; onManage: () => void }) {
  return (
    <div className="mx-auto w-full max-w-[44rem] px-6 py-6">
      <div className="mb-3 flex items-center gap-2">
        <h2 className="m-0 flex-1 text-lg font-semibold">Projects</h2>
        <Button variant="ghost" onClick={props.onManage}>Manage</Button>
        <Button variant="primary" onClick={props.onAdd}>
          <FolderPlus /> Add project
        </Button>
      </div>
      <div className="grid grid-cols-[repeat(auto-fill,minmax(16rem,1fr))] gap-3">
        {props.projects.map((p) => (
          <button key={p.path} type="button" onClick={() => props.onOpen(p.path)} className="rounded-xl border bg-card p-4 text-left transition hover:border-input hover:shadow-md">
            <span className="grid size-8 place-items-center rounded-lg bg-primary/10 text-sm font-semibold text-primary uppercase dark:text-blue-400">
              {projectName(p)[0]}
            </span>
            <div className="mt-2 text-sm font-medium">{projectName(p)}</div>
            <div className="truncate text-xs text-muted-foreground">{p.path}</div>
            <div className="mt-2 text-xs text-muted-foreground">{count(p.chats.length, "chat")} · {count(p.runs.length, "run")}</div>
          </button>
        ))}
      </div>
      {!props.projects.length && <p className="text-sm text-muted-foreground">Any folder with code can be a project.</p>}
    </div>
  );
}

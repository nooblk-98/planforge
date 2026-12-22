import { Folder, FolderPlus } from "lucide-react";
import type { Project } from "./api";
import { Button } from "./ui";
import { folderName } from "./util";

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
      <div className="grid grid-cols-2 gap-3">
        {props.projects.map((p) => (
          <button key={p.path} type="button" onClick={() => props.onOpen(p.path)} className="rounded-xl border bg-card p-4 text-left hover:border-input hover:bg-accent">
            <Folder className="size-5 text-muted-foreground" />
            <div className="mt-2 text-sm font-medium">{folderName(p.path)}</div>
            <div className="truncate text-xs text-muted-foreground">{p.path}</div>
            <div className="mt-2 text-xs text-muted-foreground">{p.runs.length} runs</div>
          </button>
        ))}
      </div>
      {!props.projects.length && <p className="text-sm text-muted-foreground">Any folder with code can be a project.</p>}
    </div>
  );
}

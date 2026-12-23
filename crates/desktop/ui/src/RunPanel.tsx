import {
  Check,
  FileDiff as DiffIcon,
  FileMinus,
  FilePen,
  FilePlus,
  FolderOpen,
  GitBranch,
  GitCommitHorizontal,
  GitMerge,
  Play,
  Undo2,
} from "lucide-react";
import { useState, type ReactNode } from "react";
import { UsageCard } from "./UsageCard";
import type { Cli, ProjectInfo, Stage, Status } from "./api";
import type { FileDiff } from "./diff";
import type { Steps } from "./steps";
import { CARD, StepList } from "./Thread";
import { Button, cn, Input } from "./ui";

type Props = {
  steps: Steps | null;
  /** A small change, which the planner makes itself and nothing reviews or tests. */
  direct: boolean;
  stages: Stage[];
  statuses: Partial<Record<Cli, Status>>;
  busy: boolean;
  /** The run on screen is still going. */
  running: boolean;
  /** The finished run that can be merged into the folder. */
  branch?: string;
  /** Why it was not added by itself. */
  held: boolean;
  applied: boolean;
  /** Takes the added run back out; only for the newest one. */
  onUndo?: () => void;
  info: ProjectInfo | null;
  /** The files the run has created, changed or deleted so far. */
  files: FileDiff[];
  onApply: (branch: string) => void;
  /** Resolves to whether it worked. */
  onCommit: (message: string) => Promise<boolean>;
  /** Opens the changes view at one file. */
  onChanges: (file: number) => void;
  onOpenFolder: () => void;
  onRun: () => void;
  /** What to do with a finished run's branch. */
  publish?: ReactNode;
};

function Title({ icon, children }: { icon: ReactNode; children: ReactNode }) {
  return (
    <h3 className="m-0 flex items-center gap-2 text-sm font-semibold [&_svg]:size-4">
      {icon}
      {children}
    </h3>
  );
}

/** How the run is going, what it made, and the folder it goes into. */
export function RunPanel({
  steps,
  direct,
  stages,
  statuses,
  busy,
  running,
  branch,
  held,
  applied,
  info,
  files,
  ...on
}: Props) {
  const [message, setMessage] = useState("");
  const [committed, setCommitted] = useState(false);
  const uncommitted = info && !info.plain ? info.changes : 0;
  const into = info?.branch ?? "my folder";
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-3 *:shrink-0">
      {steps && <StepList steps={steps} stages={stages} direct={direct} />}

      {(steps || branch) && (branch || files.length > 0 || running) && (
        <div className={cn(CARD, "p-3")}>
          <Title icon={<DiffIcon />}>
            Changes
            {files.length > 0 && <span className="font-normal text-muted-foreground">{files.length}</span>}
          </Title>
          {files.length > 0 ? (
            <div className="-mx-1.5 mt-1.5 max-h-64 overflow-y-auto">
              {files.map((file, i) => {
                const Icon = file.status === "new" ? FilePlus : file.status === "deleted" ? FileMinus : FilePen;
                const what = file.status === "new" ? "Created" : file.status === "deleted" ? "Deleted" : "Modified";
                return (
                  <button
                    key={file.name}
                    type="button"
                    onClick={() => on.onChanges(i)}
                    title={`${what}: ${file.name}. Click to see the changes.`}
                    className="flex h-7 w-full items-center gap-2 rounded-md px-1.5 text-left text-xs hover:bg-accent"
                  >
                    <Icon
                      className={cn(
                        "size-3.5 shrink-0",
                        file.status === "new" && "text-success",
                        file.status === "deleted" && "text-error",
                        !file.status && "text-warning",
                      )}
                    />
                    <span
                      className={cn("min-w-0 flex-1 truncate font-mono", file.status === "deleted" && "line-through")}
                    >
                      {file.name}
                    </span>
                    <span className="text-success tabular-nums">+{file.added}</span>
                    <span className="text-error tabular-nums">-{file.removed}</span>
                  </button>
                );
              })}
            </div>
          ) : (
            running && <p className="mt-1.5 mb-0 text-xs text-muted-foreground">No files changed yet.</p>
          )}

          {branch && applied && (
            <div className="mt-2 flex items-center gap-2 rounded-lg bg-success/10 py-1 pr-1 pl-2.5 text-sm">
              <Check className="size-4 shrink-0 text-success" />
              <span className="min-w-0 flex-1 truncate">Added to {into}</span>
              {on.onUndo && (
                <Button variant="ghost" size="sm" disabled={busy} onClick={on.onUndo}>
                  <Undo2 /> Undo
                </Button>
              )}
            </div>
          )}
          {branch && !applied && (
            <>
              {held && (
                <p className="mt-2 mb-0 text-xs text-muted-foreground">It did not pass a test, so it waits for you.</p>
              )}
              <Button variant="primary" className="mt-2 w-full" disabled={busy} onClick={() => on.onApply(branch)}>
                <GitMerge /> <span className="truncate">Add to {into}</span>
              </Button>
            </>
          )}
          {!branch && files.length > 0 && (
            <p className="mt-2 mb-0 text-xs text-muted-foreground">
              {running
                ? "You can add these when the run finishes."
                : "This run did not finish, so its changes were not added to your folder."}
            </p>
          )}
          {files.length > 0 && (
            <Button className="mt-2 w-full" onClick={() => on.onChanges(0)}>
              See changes
            </Button>
          )}
        </div>
      )}

      {on.publish}

      <div className={cn(CARD, "p-3")}>
        <Title icon={<FolderOpen />}>Your folder</Title>
        {info?.branch && (
          <p className="mt-1.5 mb-0 flex items-center gap-1.5 text-xs text-muted-foreground">
            <GitBranch className="size-3.5 shrink-0" />
            <span className="min-w-0 truncate" title={info.branch}>
              {info.branch}
            </span>
            <span aria-hidden>·</span>
            <span className="shrink-0">
              {uncommitted
                ? `${uncommitted} uncommitted ${uncommitted === 1 ? "change" : "changes"}`
                : committed
                  ? "Committed"
                  : "nothing to commit"}
            </span>
          </p>
        )}
        <div className="mt-2 grid grid-cols-2 gap-2">
          <Button onClick={on.onRun}>
            <Play /> Run app
          </Button>
          <Button onClick={on.onOpenFolder}>
            <FolderOpen /> Open folder
          </Button>
        </div>
        {uncommitted > 0 && (
          <form
            className="mt-2 flex gap-2 border-t pt-3"
            onSubmit={async (e) => {
              e.preventDefault();
              if (!(await on.onCommit(message.trim() || "Update"))) return;
              setMessage("");
              setCommitted(true);
              setTimeout(() => setCommitted(false), 4000);
            }}
          >
            <Input value={message} placeholder="Commit message" onChange={(e) => setMessage(e.target.value)} />
            <Button type="submit" disabled={busy}>
              <GitCommitHorizontal /> Commit
            </Button>
          </form>
        )}
      </div>

      <UsageCard statuses={statuses} busy={busy} />
    </div>
  );
}

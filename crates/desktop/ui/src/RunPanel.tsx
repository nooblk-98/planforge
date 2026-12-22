import { FileDiff as DiffIcon, FileMinus, FilePen, FilePlus, FolderOpen, GitBranch, GitCommitHorizontal, GitMerge, Play, Undo2 } from "lucide-react";
import { useState, type ReactNode } from "react";
import { UsageCard } from "./UsageCard";
import type { Cli, ProjectInfo, Stage, Status } from "./api";
import type { FileDiff } from "./diff";
import type { Steps } from "./steps";
import { CARD, StepList } from "./Thread";
import { Button, cn, Input } from "./ui";

type Props = {
  steps: Steps | null;
  stages: Stage[];
  statuses: Partial<Record<Cli, Status>>;
  busy: boolean;
  /** The finished run that can be merged into the folder. */
  branch?: string;
  applied: boolean;
  /** Takes the added run back out; only for the newest one. */
  onUndo?: () => void;
  info: ProjectInfo | null;
  /** The files the run has created, changed or deleted so far. */
  files: FileDiff[];
  onApply: (branch: string) => void;
  onCommit: (message: string) => void;
  /** Opens the diff view at one file. */
  onChanges: (file: number) => void;
  onOpenFolder: () => void;
  onRun: () => void;
  /** What to do with a finished run's branch. */
  publish?: ReactNode;
};

/** The right side: how the run is going, and what to do with what it made. */
export function RunPanel({ steps, stages, statuses, busy, branch, applied, info, files, ...on }: Props) {
  const [message, setMessage] = useState("");
  const uncommitted = info && !info.plain ? info.changes : 0;
  return (
    <aside className="flex w-80 shrink-0 flex-col gap-3 overflow-y-auto border-l p-3 *:shrink-0">
      {steps && <StepList steps={steps} stages={stages} />}

      {steps && (
        <div className={cn(CARD, "p-3")}>
          <h3 className="m-0 mb-2 flex items-center gap-2 text-sm font-semibold">
            <DiffIcon className="size-4" /> File changes
            {files.length > 0 && <span className="font-normal text-muted-foreground">{files.length}</span>}
          </h3>
          {!files.length && <p className="my-0 text-xs text-muted-foreground">No files changed yet.</p>}
          <div className="max-h-64 overflow-y-auto">
            {files.map((file, i) => {
              const Icon = file.status === "new" ? FilePlus : file.status === "deleted" ? FileMinus : FilePen;
              const what = file.status === "new" ? "Created" : file.status === "deleted" ? "Deleted" : "Modified";
              return (
                <button
                  key={file.name}
                  type="button"
                  onClick={() => on.onChanges(i)}
                  title={`${what}: ${file.name}. Click to see the diff.`}
                  className="flex w-full items-center gap-2 rounded-md px-1.5 py-1 text-left text-xs hover:bg-accent"
                >
                  <Icon
                    className={cn(
                      "size-3.5 shrink-0",
                      file.status === "new" && "text-success",
                      file.status === "deleted" && "text-error",
                      !file.status && "text-warning",
                    )}
                  />
                  <span className={cn("min-w-0 flex-1 truncate font-mono", file.status === "deleted" && "line-through")}>
                    {file.name}
                  </span>
                  <span className="text-success tabular-nums">+{file.added}</span>
                  <span className="text-error tabular-nums">-{file.removed}</span>
                </button>
              );
            })}
          </div>
        </div>
      )}

      <div className={cn(CARD, "p-3")}>
        <h3 className="m-0 mb-2 flex items-center gap-2 text-sm font-semibold">
          <GitMerge className="size-4" /> Result
        </h3>
        {branch ? (
          <p className="my-1 flex items-center gap-1.5 text-xs break-all text-muted-foreground">
            <GitBranch className="size-3.5 shrink-0" /> {branch}
          </p>
        ) : (
          <p className="my-1 text-xs text-muted-foreground">
            {!files.length
              ? "Nothing to apply yet."
              : busy
                ? "You can add these changes when the run finishes."
                : "This run did not finish, so its changes were not added to your folder."}
          </p>
        )}
        <div className="mt-2 flex flex-col gap-2">
          <Button variant="primary" disabled={busy || !branch || applied} onClick={() => branch && on.onApply(branch)}>
            <GitMerge /> {applied ? "Added" : `Add to ${info?.branch ?? "my folder"}`}
          </Button>
          {applied && on.onUndo && (
            <Button disabled={busy} onClick={on.onUndo}>
              <Undo2 /> Undo
            </Button>
          )}
          <Button onClick={on.onRun}>
            <Play /> Run app
          </Button>
          <Button disabled={!files.length} onClick={() => on.onChanges(0)}>
            <DiffIcon /> See changes
          </Button>
          <Button variant="ghost" onClick={on.onOpenFolder}>
            <FolderOpen /> Open folder
          </Button>
        </div>
      </div>

      {on.publish}

      {/* A folder without git has nothing to commit to. */}
      {!info?.plain && (
      <div className={cn(CARD, "p-3")}>
        <h3 className="m-0 mb-2 flex items-center gap-2 text-sm font-semibold">
          <GitCommitHorizontal className="size-4" /> Commit
        </h3>
          <form
            className="flex flex-col gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              on.onCommit(message.trim() || "Update");
              setMessage("");
            }}
          >
            <p className="my-0 text-xs text-muted-foreground">
              {uncommitted
                ? `${uncommitted} uncommitted ${uncommitted === 1 ? "change" : "changes"} in your folder.`
                : "Your folder has no uncommitted changes."}
            </p>
            <Input value={message} placeholder="Commit message" onChange={(e) => setMessage(e.target.value)} />
            <Button type="submit" disabled={busy || !uncommitted}>
              <GitCommitHorizontal /> Commit
            </Button>
          </form>
      </div>
      )}

      <UsageCard statuses={statuses} busy={busy} />
    </aside>
  );
}

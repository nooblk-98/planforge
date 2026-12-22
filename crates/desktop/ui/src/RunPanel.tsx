import { FileDiff, FolderOpen, GitBranch, GitCommitHorizontal, GitMerge } from "lucide-react";
import { useState } from "react";
import type { ProjectInfo, Stage } from "./api";
import type { Steps } from "./steps";
import { CARD, StepList } from "./Thread";
import { Button, cn, Input } from "./ui";

type Props = {
  steps: Steps | null;
  stages: Stage[];
  busy: boolean;
  /** The finished run that can be merged into the folder. */
  branch?: string;
  applied: boolean;
  info: ProjectInfo | null;
  changedFiles: number;
  onApply: (branch: string) => void;
  onCommit: (message: string) => void;
  onChanges: () => void;
  onOpenFolder: () => void;
};

/** The right side: how the run is going, and what to do with what it made. */
export function RunPanel({ steps, stages, busy, branch, applied, info, changedFiles, ...on }: Props) {
  const [message, setMessage] = useState("");
  const uncommitted = info && !info.plain ? info.changes : 0;
  return (
    <aside className="flex w-80 shrink-0 flex-col gap-3 overflow-y-auto border-l p-3">
      {steps && <StepList steps={steps} stages={stages} />}

      <div className={cn(CARD, "p-3")}>
        <h3 className="m-0 mb-2 flex items-center gap-2 text-sm font-semibold">
          <GitMerge className="size-4" /> Result
        </h3>
        {branch ? (
          <p className="my-1 flex items-center gap-1.5 text-xs break-all text-muted-foreground">
            <GitBranch className="size-3.5 shrink-0" /> {branch}
          </p>
        ) : (
          <p className="my-1 text-xs text-muted-foreground">Nothing to apply yet.</p>
        )}
        <div className="mt-2 flex flex-col gap-2">
          <Button variant="primary" disabled={busy || !branch || applied} onClick={() => branch && on.onApply(branch)}>
            <GitMerge /> {applied ? "Applied" : "Merge into my folder"}
          </Button>
          {changedFiles > 0 && (
            <Button onClick={on.onChanges}>
              <FileDiff /> See changes ({changedFiles} {changedFiles === 1 ? "file" : "files"})
            </Button>
          )}
          <Button variant="ghost" onClick={on.onOpenFolder}>
            <FolderOpen /> Open folder
          </Button>
        </div>
      </div>

      <div className={cn(CARD, "p-3")}>
        <h3 className="m-0 mb-2 flex items-center gap-2 text-sm font-semibold">
          <GitCommitHorizontal className="size-4" /> Commit
        </h3>
        {info?.plain ? (
          <p className="my-0 text-xs text-muted-foreground">This folder has no git, so there is nothing to commit.</p>
        ) : (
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
        )}
      </div>
    </aside>
  );
}

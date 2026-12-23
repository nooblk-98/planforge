import { ChevronRight, ChevronsDownUp, ChevronsUpDown, Columns2, Rows2 } from "lucide-react";
import { useState } from "react";
import { splitRows, totals, type FileDiff, type Line } from "./diff";
import { tokens } from "./highlight";
import { Button, cn, CopyButton, Segmented } from "./ui";

const LIMIT = 600;
const tint = (line?: Line) => cn(line?.kind === "add" && "bg-success/10", line?.kind === "del" && "bg-error/10");
const Num = ({ n }: { n?: number }) => (
  <span className="w-10 shrink-0 pr-2 text-right text-muted-foreground/70 select-none">{n}</span>
);
const Hunk = ({ text }: { text: string }) => <div className="bg-muted px-3 text-muted-foreground">{text}</div>;

const Code = ({ text, file }: { text: string; file: string }) =>
  tokens(text, file).map((t, i) => (t.kind ? <span key={i} className={`tok-${t.kind}`}>{t.text}</span> : t.text));

function Unified({ lines, file }: { lines: Line[]; file: string }) {
  return (
    <div className="w-max min-w-full">
      {lines.map((line, i) =>
        line.kind === "hunk" ? (
          <Hunk key={i} text={line.text} />
        ) : (
          <div key={i} className={cn("flex pr-3", tint(line))}>
            <Num n={line.before} />
            <Num n={line.after} />
            <span className="w-4 shrink-0 select-none">{line.kind === "add" ? "+" : line.kind === "del" ? "-" : ""}</span>
            <span className="whitespace-pre"><Code text={line.text} file={file} /></span>
          </div>
        ),
      )}
    </div>
  );
}

function Split({ lines, file }: { lines: Line[]; file: string }) {
  const side = (line: Line | undefined, n: number | undefined) => (
    <div className={cn("flex min-w-0 flex-1 basis-0", line ? line.kind !== "same" && tint(line) : "bg-muted")}>
      <Num n={n} />
      <span className="min-w-0 whitespace-pre-wrap [overflow-wrap:anywhere]">{line && <Code text={line.text} file={file} />}</span>
    </div>
  );
  return (
    <>
      {splitRows(lines).map((row, i) =>
        row.hunk ? (
          <Hunk key={i} text={row.hunk.text} />
        ) : (
          <div key={i} className="flex gap-px">
            {side(row.left, row.left?.before)}
            {side(row.right, row.right?.after)}
          </div>
        ),
      )}
    </>
  );
}

function File({ file, open, split, onToggle }: { file: FileDiff; open: boolean; split: boolean; onToggle: () => void }) {
  const lines = file.lines.slice(0, LIMIT);
  return (
    <div className="border-b">
      <div className="sticky top-0 z-10 flex h-9 items-center bg-background pr-2 hover:bg-accent">
        <button type="button" onClick={onToggle} className="flex h-full min-w-0 flex-1 items-center gap-2 pl-3 text-left">
          <ChevronRight className={cn("size-3.5 shrink-0 text-muted-foreground transition-transform", open && "rotate-90")} />
          <span className="truncate font-mono text-xs" title={file.name}>
            {file.name}
          </span>
          {file.status && <span className="rounded border px-1 text-[10px] text-muted-foreground">{file.status}</span>}
          <span className="flex-1" />
          <span className="text-xs text-success tabular-nums">+{file.added}</span>
          <span className="mr-1 text-xs text-error tabular-nums">-{file.removed}</span>
        </button>
        <CopyButton text={file.name} title="Copy path" />
      </div>
      {open && (
        <div className="overflow-x-auto pb-2 font-mono text-xs leading-5">
          {split ? <Split lines={lines} file={file.name} /> : <Unified lines={lines} file={file.name} />}
          {file.lines.length > LIMIT && (
            <p className="m-0 px-3 py-1 text-muted-foreground">{file.lines.length - LIMIT} more lines not shown.</p>
          )}
        </div>
      )}
    </div>
  );
}

/** What the run changed, file by file. */
export function DiffPanel({ files, first = 0 }: { files: FileDiff[]; first?: number }) {
  const [open, setOpen] = useState<Set<number>>(() => new Set([first]));
  const [split, setSplit] = useState(() => localStorage.getItem("diff-split") === "1");
  const sum = totals(files);
  const allOpen = open.size === files.length;

  const toggle = (i: number) => {
    const next = new Set(open);
    if (!next.delete(i)) next.add(i);
    setOpen(next);
  };

  if (!files.length) return <p className="m-auto px-6 text-center text-sm text-muted-foreground">No files changed yet.</p>;
  return (
    <>
      <div className="flex h-10 shrink-0 items-center gap-2 border-b px-3">
        <span className="truncate text-xs text-muted-foreground">
          {files.length} {files.length === 1 ? "file" : "files"}
        </span>
        <span className="text-xs text-success tabular-nums">+{sum.added}</span>
        <span className="text-xs text-error tabular-nums">-{sum.removed}</span>
        <span className="flex-1" />
        <Segmented
          value={split ? "split" : "unified"}
          options={[
            { value: "unified", label: <Rows2 aria-label="Unified view" /> },
            { value: "split", label: <Columns2 aria-label="Split view" /> },
          ]}
          onChange={(value) => {
            setSplit(value === "split");
            localStorage.setItem("diff-split", value === "split" ? "1" : "0");
          }}
        />
        <Button
          variant="muted"
          size="icon"
          title={allOpen ? "Collapse all" : "Expand all"}
          onClick={() => setOpen(new Set(allOpen ? [] : files.map((_, i) => i)))}
        >
          {allOpen ? <ChevronsDownUp /> : <ChevronsUpDown />}
        </Button>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto">
        {files.map((file, i) => (
          <File key={file.name} file={file} open={open.has(i)} split={split} onToggle={() => toggle(i)} />
        ))}
      </div>
    </>
  );
}

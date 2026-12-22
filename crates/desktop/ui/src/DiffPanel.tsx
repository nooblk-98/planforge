import { ChevronRight, ChevronsDownUp, ChevronsUpDown, Columns2, Rows2, X } from "lucide-react";
import { useMemo, useState } from "react";
import { parseDiff, splitRows, totals, type FileDiff, type Line } from "./diff";
import { Button, cn, CopyButton, Segmented } from "./ui";

const LIMIT = 600;
const tint = (line?: Line) => cn(line?.kind === "add" && "bg-success/10", line?.kind === "del" && "bg-error/10");
const Num = ({ n }: { n?: number }) => (
  <span className="w-10 shrink-0 pr-2 text-right text-muted-foreground/70 select-none">{n}</span>
);
const Hunk = ({ text }: { text: string }) => <div className="bg-muted px-3 text-muted-foreground">{text}</div>;

function Unified({ lines }: { lines: Line[] }) {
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
            <span className="whitespace-pre">{line.text}</span>
          </div>
        ),
      )}
    </div>
  );
}

function Split({ lines }: { lines: Line[] }) {
  const side = (line: Line | undefined, n: number | undefined) => (
    <div className={cn("flex min-w-0 flex-1 basis-0", line ? line.kind !== "same" && tint(line) : "bg-muted")}>
      <Num n={n} />
      <span className="min-w-0 break-all whitespace-pre-wrap">{line?.text}</span>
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
          {split ? <Split lines={lines} /> : <Unified lines={lines} />}
          {file.lines.length > LIMIT && (
            <p className="m-0 px-3 py-1 text-muted-foreground">{file.lines.length - LIMIT} more lines not shown.</p>
          )}
        </div>
      )}
    </div>
  );
}

export function DiffPanel({ diff, first = 0, onClose }: { diff: string; first?: number; onClose: () => void }) {
  const files = useMemo(() => parseDiff(diff), [diff]);
  const [open, setOpen] = useState<Set<number>>(() => new Set([first]));
  const [split, setSplit] = useState(() => localStorage.getItem("diff-split") === "1");
  const [width, setWidth] = useState(() => Number(localStorage.getItem("diff-width")) || 480);
  const sum = totals(files);
  const allOpen = open.size === files.length;

  const toggle = (i: number) => {
    const next = new Set(open);
    if (!next.delete(i)) next.add(i);
    setOpen(next);
  };

  const resize = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
    const next = Math.round(Math.min(Math.max(window.innerWidth - e.clientX, 320), window.innerWidth * 0.65));
    setWidth(next);
    localStorage.setItem("diff-width", String(next));
  };

  return (
    <aside className="diff relative flex min-h-0 max-w-[65vw] shrink-0 flex-col border-l bg-background" style={{ width }}>
      <div
        className="absolute inset-y-0 -left-1 z-20 w-2 cursor-col-resize hover:bg-primary/40"
        onPointerDown={(e) => e.currentTarget.setPointerCapture(e.pointerId)}
        onPointerMove={resize}
      />
      <div className="flex h-13 shrink-0 items-center gap-2 border-b px-3">
        <span className="text-sm font-semibold">Changes</span>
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
        <Button variant="muted" size="icon" title="Close" onClick={onClose}>
          <X />
        </Button>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto">
        {files.map((file, i) => (
          <File key={file.name} file={file} open={open.has(i)} split={split} onToggle={() => toggle(i)} />
        ))}
      </div>
    </aside>
  );
}

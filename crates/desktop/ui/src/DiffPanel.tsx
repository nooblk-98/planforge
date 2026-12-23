import { ChevronRight, ChevronsDownUp, ChevronsUpDown, Columns2, MessageSquarePlus, Pencil, Rows2, X } from "lucide-react";
import { useState, type ReactNode } from "react";
import { splitRows, totals, type FileDiff, type Line } from "./diff";
import { tokens } from "./highlight";
import { Button, cn, CopyButton, Segmented } from "./ui";

const LIMIT = 600;
const tint = (line?: Line) => cn(line?.kind === "add" && "bg-success/10", line?.kind === "del" && "bg-error/10");
const Num = ({ n, onPick }: { n?: number; onPick?: () => void }) =>
  onPick && n ? (
    <button
      type="button"
      onClick={onPick}
      title={`Comment on line ${n}`}
      className="w-10 shrink-0 cursor-pointer pr-2 text-right text-muted-foreground/70 select-none hover:bg-primary/20 hover:font-semibold"
    >
      {n}
    </button>
  ) : (
    <span className="w-10 shrink-0 pr-2 text-right text-muted-foreground/70 select-none">{n}</span>
  );

/** What the user wants different at one line. `old` is a line the run removed. */
export type Note = { file: string; line: number; old: boolean; code: string; text: string };
/** The notes as one message for the agent. */
export const asMessage = (notes: Note[]) =>
  notes
    .map((n) => `In ${n.file}, ${n.old ? "removed line" : "line"} ${n.line} (\`${n.code.trim().slice(0, 200)}\`): ${n.text}`)
    .join("\n");

type Notes = {
  /** What to show under a line, if anything. */
  under: (line: Line) => ReactNode;
  pick?: (line: Line) => void;
};
const same = (note: Note, file: string, line: Line) =>
  note.file === file && note.old === (line.kind === "del") && note.line === (line.kind === "del" ? line.before : line.after);

function NoteBox({ text, onSave, onCancel }: { text: string; onSave: (text: string) => void; onCancel: () => void }) {
  const [value, setValue] = useState(text);
  const save = () => (value.trim() ? onSave(value.trim()) : onCancel());
  return (
    <div className="sticky left-0 w-[min(32rem,100%)] px-3 py-2 font-sans">
      <textarea
        autoFocus
        rows={2}
        value={value}
        placeholder="What should be different here?"
        onChange={(e) => setValue(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.preventDefault();
            e.stopPropagation();
            onCancel();
          } else if (e.key === "Enter" && !e.shiftKey) {
            e.preventDefault();
            save();
          }
        }}
        className="w-full resize-none rounded-lg border border-input bg-popover p-2 text-sm outline-none focus:border-primary"
      />
      <div className="mt-1 flex gap-1.5">
        <Button size="sm" variant="primary" disabled={!value.trim()} onClick={save}>
          Add comment
        </Button>
        <Button size="sm" variant="ghost" onClick={onCancel}>
          Cancel
        </Button>
      </div>
    </div>
  );
}

const Hunk = ({ text }: { text: string }) => <div className="bg-muted px-3 text-muted-foreground">{text}</div>;

const Code = ({ text, file }: { text: string; file: string }) =>
  tokens(text, file).map((t, i) => (t.kind ? <span key={i} className={`tok-${t.kind}`}>{t.text}</span> : t.text));

function Unified({ lines, file, notes }: { lines: Line[]; file: string; notes: Notes }) {
  return (
    <div className="w-max min-w-full">
      {lines.map((line, i) =>
        line.kind === "hunk" ? (
          <Hunk key={i} text={line.text} />
        ) : (
          <div key={i}>
          <div className={cn("flex pr-3", tint(line))}>
            <Num n={line.before} onPick={line.kind === "del" && notes.pick ? () => notes.pick?.(line) : undefined} />
            <Num n={line.after} onPick={notes.pick && (() => notes.pick?.(line))} />
            <span className="w-4 shrink-0 select-none">{line.kind === "add" ? "+" : line.kind === "del" ? "-" : ""}</span>
            <span className="whitespace-pre"><Code text={line.text} file={file} /></span>
          </div>
          {notes.under(line)}
          </div>
        ),
      )}
    </div>
  );
}

function Split({ lines, file, notes }: { lines: Line[]; file: string; notes: Notes }) {
  const side = (line: Line | undefined, n: number | undefined) => (
    <div className={cn("flex min-w-0 flex-1 basis-0", line ? line.kind !== "same" && tint(line) : "bg-muted")}>
      <Num n={n} onPick={line && notes.pick && (n === line.after || line.kind === "del") ? () => notes.pick?.(line) : undefined} />
      <span className="min-w-0 whitespace-pre-wrap [overflow-wrap:anywhere]">{line && <Code text={line.text} file={file} />}</span>
    </div>
  );
  return (
    <>
      {splitRows(lines).map((row, i) =>
        row.hunk ? (
          <Hunk key={i} text={row.hunk.text} />
        ) : (
          <div key={i}>
            <div className="flex gap-px">
              {side(row.left, row.left?.before)}
              {side(row.right, row.right?.after)}
            </div>
            {row.left?.kind === "del" && notes.under(row.left)}
            {row.right && notes.under(row.right)}
          </div>
        ),
      )}
    </>
  );
}

function File({ file, open, split, notes, onToggle }: { file: FileDiff; open: boolean; split: boolean; notes: Notes; onToggle: () => void }) {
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
          {split ? <Split lines={lines} file={file.name} notes={notes} /> : <Unified lines={lines} file={file.name} notes={notes} />}
          {file.lines.length > LIMIT && (
            <p className="m-0 px-3 py-1 text-muted-foreground">{file.lines.length - LIMIT} more lines not shown.</p>
          )}
        </div>
      )}
    </div>
  );
}

type Props = {
  files: FileDiff[];
  first?: number;
  notes: Note[];
  onNotes: (notes: Note[]) => void;
  /** Sends the comments. Missing when nothing can be changed here. */
  onSend?: () => void;
  /** What sending them does. */
  sendLabel: string;
};

/** What the run changed, file by file, with the user's comments on its lines. */
export function DiffPanel({ files, first = 0, notes, onNotes, onSend, sendLabel }: Props) {
  const [open, setOpen] = useState<Set<number>>(() => new Set([first]));
  const [split, setSplit] = useState(() => localStorage.getItem("diff-split") === "1");
  const [writing, setWriting] = useState<{ file: string; line: Line } | null>(null);
  const notesOf = (file: string): Notes => ({
    pick: onSend && ((line) => setWriting({ file, line })),
    under: (line) => {
      const note = notes.find((n) => same(n, file, line));
      const rest = notes.filter((n) => n !== note);
      const at = writing?.file === file && writing.line.kind === line.kind && writing.line.before === line.before && writing.line.after === line.after;
      if (at)
        return (
          <NoteBox
            text={note?.text ?? ""}
            onCancel={() => setWriting(null)}
            onSave={(text) => {
              const old = line.kind === "del";
              onNotes([...rest, { file, old, line: (old ? line.before : line.after) ?? 0, code: line.text, text }]);
              setWriting(null);
            }}
          />
        );
      return (
        note && (
          <div className="sticky left-0 my-1 ml-3 flex w-[min(32rem,calc(100%-1.5rem))] items-start gap-1 rounded-lg border bg-card py-1 pr-1 pl-2.5 font-sans text-sm">
            <span className="min-w-0 flex-1 py-0.5 break-words whitespace-pre-wrap">{note.text}</span>
            <Button variant="muted" size="icon" className="size-6 [&_svg]:size-3.5" title="Edit comment" onClick={() => setWriting({ file, line })}>
              <Pencil />
            </Button>
            <Button variant="muted" size="icon" className="size-6 [&_svg]:size-3.5" title="Remove comment" onClick={() => onNotes(rest)}>
              <X />
            </Button>
          </div>
        )
      );
    },
  });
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
          <File key={file.name} file={file} open={open.has(i)} split={split} notes={notesOf(file.name)} onToggle={() => toggle(i)} />
        ))}
      </div>
      {onSend && (
        <div className="flex shrink-0 items-center gap-2 border-t px-3 py-2 text-xs text-muted-foreground">
          <MessageSquarePlus className="size-3.5 shrink-0" />
          <span className="min-w-0 flex-1">
            {notes.length
              ? `${notes.length} ${notes.length === 1 ? "comment" : "comments"}`
              : "Click a line number to say what should be different."}
          </span>
          {notes.length > 0 && (
            <Button size="sm" variant="primary" onClick={onSend}>
              {sendLabel}
            </Button>
          )}
        </div>
      )}
    </>
  );
}

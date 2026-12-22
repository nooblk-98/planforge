import { ChevronRight, X } from "lucide-react";
import { useState } from "react";
import { Button, cn } from "./ui";

function File({ text, first }: { text: string; first: boolean }) {
  const [open, setOpen] = useState(first);
  const lines = text.split("\n");
  const name = lines[0]?.split(" b/").pop() ?? "file";
  const start = lines.findIndex((l) => l.startsWith("@@"));
  const body = start < 0 ? [] : lines.slice(start).filter((l) => l !== "");
  const added = body.filter((l) => l.startsWith("+")).length;
  const removed = body.filter((l) => l.startsWith("-")).length;
  return (
    <div className="border-b">
      <button type="button" onClick={() => setOpen(!open)} className="flex h-9 w-full items-center gap-2 px-3 text-left hover:bg-accent">
        <ChevronRight className={cn("size-3.5 text-muted-foreground transition-transform", open && "rotate-90")} />
        <span className="min-w-0 flex-1 truncate font-mono text-xs">{name}</span>
        <span className="text-xs text-success tabular-nums">+{added}</span>
        <span className="text-xs text-error tabular-nums">-{removed}</span>
      </button>
      {open && (
        <pre className="m-0 overflow-x-auto pb-2 font-mono text-xs leading-5">
          {body.slice(0, 600).map((line, i) => (
            <div
              key={i}
              className={cn(
                "w-max min-w-full px-3",
                line[0] === "+" && "bg-success/10",
                line[0] === "-" && "bg-error/10",
                line[0] === "@" && "text-muted-foreground",
              )}
            >
              {line}
            </div>
          ))}
        </pre>
      )}
    </div>
  );
}

export function DiffPanel({ diff, onClose }: { diff: string; onClose: () => void }) {
  const files = diff.split(/^(?=diff --git )/m).filter(Boolean);
  return (
    <aside className="diff flex min-h-0 w-[min(30rem,40vw)] shrink-0 flex-col border-l bg-background">
      <div className="flex h-13 shrink-0 items-center gap-2 border-b px-3">
        <span className="text-sm font-semibold">Changes</span>
        <span className="text-xs text-muted-foreground">{files.length} files</span>
        <span className="flex-1" />
        <Button variant="muted" size="icon" title="Close" onClick={onClose}>
          <X />
        </Button>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto">
        {files.map((file, i) => (
          <File key={i} text={file} first={i === 0} />
        ))}
      </div>
    </aside>
  );
}

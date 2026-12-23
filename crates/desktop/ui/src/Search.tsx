import { Dialog } from "@base-ui/react/dialog";
import { FolderOpen, MessageSquare, Plus, Search as Icon, Settings } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import type { Chat, PastRun, Project } from "./api";
import { cn, Dot } from "./ui";
import { chatTitle, looseRuns, projectName, titleOf } from "./util";

/** `more` is searched but not shown. */
type Entry = { key: string; icon: ReactNode; title: string; hint: string; more?: string; run: () => void };

type Props = {
  open: boolean;
  projects: Project[];
  onClose: () => void;
  onChat: (path: string, chat: Chat) => void;
  onRun: (path: string, run: PastRun) => void;
  onProject: (path: string) => void;
  onNew: () => void;
  onSettings: () => void;
};

/** A command palette over actions, projects and chats. */
export function Search(props: Props) {
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const picked = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    setQuery("");
    setIndex(0);
  }, [props.open]);

  const entries: Entry[] = [
    { key: "new", icon: <Plus />, title: "New chat", hint: "Action", run: props.onNew },
    { key: "settings", icon: <Settings />, title: "Settings", hint: "Action", run: props.onSettings },
    ...props.projects.map((p) => ({
      key: p.path,
      icon: <FolderOpen />,
      title: projectName(p),
      hint: "Project",
      run: () => props.onProject(p.path),
    })),
    ...props.projects.flatMap((p) => [
      ...p.chats.map((chat) => ({
        key: `${p.path} ${chat.id}`,
        icon: <MessageSquare />,
        title: chatTitle(chat),
        hint: projectName(p),
        more: chat.turns.map((t) => t.message).join("\n"),
        run: () => props.onChat(p.path, chat),
      })),
      ...looseRuns(p, []).map((run) => ({
        key: `${p.path} ${run.branch}`,
        icon: <Dot tone={run.outcome === "passed" ? "success" : "error"} />,
        title: run.title || titleOf(run.goal),
        hint: projectName(p),
        more: run.goal,
        run: () => props.onRun(p.path, run),
      })),
    ]),
  ];
  const needle = query.trim().toLowerCase();
  // What shows the words in its name comes before what only has them inside.
  const named = entries.filter((e) => `${e.title} ${e.hint}`.toLowerCase().includes(needle));
  const inside = entries.filter((e) => !named.includes(e) && e.more?.toLowerCase().includes(needle));
  const found = [...named, ...inside].slice(0, 30);

  useEffect(() => picked.current?.scrollIntoView({ block: "nearest" }), [index]);

  const pick = (entry?: Entry) => {
    if (!entry) return;
    props.onClose();
    entry.run();
  };

  return (
    <Dialog.Root open={props.open} onOpenChange={(open) => !open && props.onClose()}>
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 z-40 bg-black/40 backdrop-blur-xs fade" />
        <Dialog.Popup className="fixed top-[12vh] left-1/2 z-50 w-[min(36rem,calc(100vw-2rem))] -translate-x-1/2 overflow-hidden rounded-2xl border bg-popover shadow-2xl outline-none pop">
          <div className="flex items-center gap-2.5 border-b px-3.5">
            <Icon className="size-4 text-muted-foreground" />
            <input
              autoFocus
              value={query}
              placeholder="Search chats, projects and actions"
              onChange={(e) => {
                setQuery(e.target.value);
                setIndex(0);
              }}
              onKeyDown={(e) => {
                if (e.key === "ArrowDown") setIndex(Math.min(index + 1, found.length - 1));
                else if (e.key === "ArrowUp") setIndex(Math.max(index - 1, 0));
                else if (e.key === "Enter") pick(found[index]);
                else return;
                e.preventDefault();
              }}
              className="h-12 flex-1 bg-transparent text-sm outline-none"
            />
          </div>
          <div className="max-h-[50vh] overflow-y-auto p-1.5">
            {found.map((entry, i) => (
              <button
                key={entry.key}
                ref={i === index ? picked : undefined}
                type="button"
                onMouseMove={() => setIndex(i)}
                onClick={() => pick(entry)}
                className={cn(
                  "flex h-9 w-full items-center gap-2.5 rounded-lg px-2.5 text-left text-sm [&_svg]:size-4 [&_svg]:text-muted-foreground",
                  i === index && "bg-accent",
                )}
              >
                <span className="grid size-4 place-items-center">{entry.icon}</span>
                <span className="min-w-0 flex-1 truncate">{entry.title}</span>
                <span className="max-w-48 truncate text-xs text-muted-foreground">{entry.hint}</span>
              </button>
            ))}
            {!found.length && <p className="px-2.5 text-sm text-muted-foreground">Nothing matches.</p>}
          </div>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

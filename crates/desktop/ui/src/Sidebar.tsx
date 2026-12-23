import {
  ArrowUpCircle,
  ChevronRight,
  Copy,
  Folder,
  FolderOpen,
  GalleryVerticalEnd,
  Pencil,
  Plus,
  Search,
  Settings,
  SquarePen,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, type Chat, type PastRun, type Project } from "./api";
import { RowMenu } from "./RowMenu";
import type { Work } from "./session";
import { Button, cn, Dialog, Dot, Input, Keys, Logo, type Tone } from "./ui";
import type { Updater } from "./update";
import { ago, chatTitle, looseRuns, projectName, titleOf, useNow } from "./util";

type Props = {
  projects: Project[];
  selected: string | null;
  page: string;
  /** The chats that are open. Several can be at work. */
  works: Work[];
  past: PastRun | null;
  /** The chat on screen. */
  shown?: string;
  /** Where each open chat stands, when that is worth a mark. */
  tones: Record<string, Tone>;
  updater: Updater;
  onNew: () => void;
  onSearch: () => void;
  onProjects: () => void;
  onSettings: () => void;
  onRun: (path: string, run: PastRun) => void;
  /** Show a chat that is open. */
  onOpen: (path: string, chat: string) => void;
  onChat: (path: string, chat: Chat) => void;
  onChatDeleted: (id: string) => void;
  onUpdate: () => void;
  /** Read the list again after it was changed. */
  onChanged: () => void;
  onError: (error: string) => void;
  /** Start an empty chat in a project. */
  onNewIn: (path: string) => void;
  /** Put away an open chat. */
  onCloseChat: (id: string) => void;
  onDeleted: (branch: string) => void;
};

type Asking =
  | { kind: "rename"; title: string; value: string; save: (value: string) => Promise<void> }
  | { kind: "delete"; title: string; detail: string; confirm: string; run: () => Promise<void> };

function Item(props: { icon: ReactNode; label: string; hint?: string; active?: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={props.onClick}
      className={cn(
        "group flex h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-left text-sm [&_svg]:size-4 [&_svg]:text-muted-foreground",
        props.active ? "bg-sidebar-active shadow-xs" : "hover:bg-sidebar-hover",
      )}
    >
      {props.icon}
      <span className="flex-1 truncate">{props.label}</span>
      {props.hint && <Keys keys={props.hint} className="opacity-0 group-hover:opacity-100" />}
    </button>
  );
}

type Folds = Record<string, boolean>;

function readFolds(): Folds {
  try {
    return JSON.parse(localStorage.getItem("folds") ?? "{}") as Folds;
  } catch {
    return {};
  }
}

/** Which projects show their chats. The user folds each one; until then only the selected one is open. */
function useFolds(selected: string | null) {
  const [folds, setFolds] = useState(readFolds);
  const before = useRef(selected);
  useEffect(() => localStorage.setItem("folds", JSON.stringify(folds)), [folds]);
  useEffect(() => {
    const last = before.current;
    before.current = selected;
    // Going to another project shows its chats and leaves the last one as it was. Starting the app folds nothing.
    if (last && selected && last !== selected)
      setFolds((all) => ({ ...all, [last]: all[last] ?? true, [selected]: true }));
  }, [selected]);
  const isOpen = (path: string) => folds[path] ?? path === selected;
  const toggle = (path: string) => setFolds((all) => ({ ...all, [path]: !(all[path] ?? path === selected) }));
  return { isOpen, toggle };
}

export function Sidebar(props: Props) {
  const { projects, works, past, tones, updater } = props;
  const now = useNow();
  const { isOpen, toggle } = useFolds(props.selected);
  const [asking, setAsking] = useState<Asking | null>(null);
  const done = (work: Promise<unknown>) => {
    setAsking(null);
    void work.then(props.onChanged, (e) => props.onError(String(e)));
  };
  const copy = (text: string) => void navigator.clipboard.writeText(text);
  return (
    <aside className="flex min-h-0 w-64 shrink-0 flex-col border-r bg-sidebar p-2">
      <div className="flex items-center gap-2 px-2.5 pt-1 pb-3 text-sm font-semibold">
        <Logo className="size-6" />
        XForge
      </div>
      <Item icon={<Plus />} label="New chat" hint="Ctrl N" onClick={props.onNew} />
      <Item icon={<Search />} label="Search" hint="Ctrl K" onClick={props.onSearch} />
      <Item
        icon={<GalleryVerticalEnd />}
        label="Projects"
        active={props.page === "projects"}
        onClick={props.onProjects}
      />

      <div className="mt-3 min-h-0 flex-1 overflow-y-auto">
        {projects.map((project) => {
          const open = isOpen(project.path);
          const here = works.filter((w) => w.session.path === project.path);
          const runs = looseRuns(
            project,
            here.flatMap(({ session }) => session.branch ?? []),
          );
          const unsaved = here.filter(({ session: s }) => s.goal && !project.chats.some((c) => c.id === s.chat));
          const marks = here.map(({ session }) => tones[session.chat]);
          const mark = (["warning", "running"] as const).find((tone) => marks.includes(tone));
          return (
            <div key={project.path} className="mb-1">
              <RowMenu
                actions={[
                  { label: "New chat", icon: <SquarePen />, run: () => props.onNewIn(project.path) },
                  {
                    label: "Open folder",
                    icon: <FolderOpen />,
                    run: () => void api.openFolder(project.path).catch((e) => props.onError(String(e))),
                  },
                  { label: "Copy path", icon: <Copy />, run: () => copy(project.path) },
                  {
                    label: "Rename",
                    icon: <Pencil />,
                    run: () =>
                      setAsking({
                        kind: "rename",
                        title: "Rename project",
                        value: projectName(project),
                        save: (name) => api.renameProject(project.path, name),
                      }),
                  },
                  {
                    label: "Remove project",
                    icon: <Trash2 />,
                    danger: true,
                    run: () =>
                      setAsking({
                        kind: "delete",
                        title: `Remove ${projectName(project)}?`,
                        detail: "It leaves this list. Your folder and its files stay as they are.",
                        confirm: "Remove",
                        run: () => api.removeProject(project.path),
                      }),
                  },
                ]}
              >
                <div className="group relative">
                  <button
                    type="button"
                    title={project.path}
                    aria-expanded={open}
                    onClick={() => toggle(project.path)}
                    className="flex h-7 w-full items-center gap-1.5 rounded-lg pr-8 pl-2 text-xs font-medium text-muted-foreground hover:bg-sidebar-hover hover:text-foreground"
                  >
                    <ChevronRight className={cn("size-3 transition-transform", open && "rotate-90")} />
                    <Folder className="size-3.5" />
                    <span className="min-w-0 flex-1 truncate text-left">{projectName(project)}</span>
                    {/* Its chats are folded away, so the project says that one is at work or waits. */}
                    {!open && mark && <Dot tone={mark} />}
                  </button>
                  <Button
                    variant="muted"
                    size="icon"
                    title={`New chat in ${projectName(project)}`}
                    className="absolute top-0.5 right-1 size-6 opacity-0 group-hover:opacity-100 focus-visible:opacity-100 [&_svg]:size-3.5"
                    onClick={() => props.onNewIn(project.path)}
                  >
                    <Plus />
                  </Button>
                </div>
              </RowMenu>
              {open && (
                <div className="ml-3.5 flex flex-col gap-px border-l pl-1.5">
                  {unsaved.map(({ session: { chat, goal } }) => (
                    <Thread
                      key={chat}
                      title={titleOf(goal)}
                      tone={tones[chat] ?? "idle"}
                      active={props.page === "thread" && !past && props.shown === chat}
                      onClick={() => props.onOpen(project.path, chat)}
                    />
                  ))}
                  {project.chats.map((chat) => {
                    const idle = here.some((w) => w.session.chat === chat.id && !w.busy);
                    const title = chatTitle(chat);
                    return (
                      <RowMenu
                        key={chat.id}
                        actions={[
                          ...(idle ? [{ label: "Close chat", icon: <X />, run: () => props.onCloseChat(chat.id) }] : []),
                          {
                            label: "Rename",
                            icon: <Pencil />,
                            run: () =>
                              setAsking({
                                kind: "rename",
                                title: "Rename chat",
                                value: title,
                                save: (name) => api.renameChat(project.path, chat.id, name),
                              }),
                          },
                          {
                            label: "Delete chat",
                            icon: <Trash2 />,
                            danger: true,
                            run: () =>
                              setAsking({
                                kind: "delete",
                                title: "Delete this chat?",
                                detail:
                                  "It leaves the list with its runs' copies of the files. Your folder and its branches stay as they are.",
                                confirm: "Delete",
                                run: () =>
                                  api.deleteChat(project.path, chat.id).then(() => props.onChatDeleted(chat.id)),
                              }),
                          },
                        ]}
                      >
                        <Thread
                          title={title}
                          time={ago(chat.id, now)}
                          tone={tones[chat.id] ?? "idle"}
                          active={props.page === "thread" && !past && props.shown === chat.id}
                          onClick={() => props.onChat(project.path, chat)}
                        />
                      </RowMenu>
                    );
                  })}
                  {runs.map((run) => (
                    <RowMenu
                      key={run.branch}
                      actions={[
                        {
                          label: "Rename",
                          icon: <Pencil />,
                          run: () =>
                            setAsking({
                              kind: "rename",
                              title: "Rename chat",
                              value: run.title || titleOf(run.goal),
                              save: (title) => api.renameRun(project.path, run.branch, title),
                            }),
                        },
                        { label: "Copy branch name", icon: <Copy />, run: () => copy(run.branch) },
                        {
                          label: "Delete chat",
                          icon: <Trash2 />,
                          danger: true,
                          run: () =>
                            setAsking({
                              kind: "delete",
                              title: "Delete this chat?",
                              detail: `It leaves the list and its copy of the files is removed. Your folder stays as it is, and the branch ${run.branch} is kept.`,
                              confirm: "Delete",
                              run: () =>
                                api.deleteRun(project.path, run.branch).then(() => props.onDeleted(run.branch)),
                            }),
                        },
                      ]}
                    >
                      <Thread
                        title={run.title || titleOf(run.goal)}
                        time={ago(run.branch, now)}
                        tone={run.outcome === "passed" ? "idle" : "error"}
                        active={props.page === "thread" && past?.branch === run.branch}
                        onClick={() => props.onRun(project.path, run)}
                      />
                    </RowMenu>
                  ))}
                  {!runs.length && !project.chats.length && !unsaved.length && (
                    <span className="px-2 py-1 text-xs text-muted-foreground">No chats yet</span>
                  )}
                </div>
              )}
            </div>
          );
        })}
      </div>

      {updater.update && (
        <button
          type="button"
          onClick={props.onUpdate}
          className="mb-1 flex h-9 items-center gap-2 rounded-lg bg-primary px-3 text-sm font-medium text-white"
        >
          <ArrowUpCircle className="size-4" /> Update to v{updater.update.version}
        </button>
      )}
      <Item
        icon={<Settings />}
        label="Settings"
        hint="Ctrl ,"
        active={props.page === "settings"}
        onClick={props.onSettings}
      />

      <Dialog open={!!asking} title={asking?.title ?? ""} onClose={() => setAsking(null)}>
        {asking?.kind === "rename" && (
          <form
            className="flex flex-col gap-3"
            onSubmit={(e) => {
              e.preventDefault();
              done(asking.save(asking.value));
            }}
          >
            <Input
              autoFocus
              onFocus={(e) => e.target.select()}
              value={asking.value}
              onChange={(e) => setAsking({ ...asking, value: e.target.value })}
            />
            <div className="flex justify-end gap-2">
              <Button variant="ghost" onClick={() => setAsking(null)}>
                Cancel
              </Button>
              <Button type="submit" variant="primary">
                Rename
              </Button>
            </div>
          </form>
        )}
        {asking?.kind === "delete" && (
          <>
            <p className="text-sm leading-relaxed text-muted-foreground">{asking.detail}</p>
            <div className="flex justify-end gap-2">
              <Button variant="ghost" onClick={() => setAsking(null)}>
                Cancel
              </Button>
              <Button variant="danger" onClick={() => done(asking.run())}>
                {asking.confirm}
              </Button>
            </div>
          </>
        )}
      </Dialog>
    </aside>
  );
}

function Thread(props: { title: string; time?: string; tone: Tone; active: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={props.onClick}
      className={cn(
        "flex h-7 w-full items-center gap-2 rounded-md px-2 text-left text-[13px]",
        props.active ? "bg-sidebar-active shadow-xs" : "text-muted-foreground hover:bg-sidebar-hover",
      )}
    >
      {/* Only a chat that needs a look gets a mark. */}
      <span className={cn("grid", props.tone === "idle" && "invisible")}>
        <Dot tone={props.tone} />
      </span>
      <span className="min-w-0 flex-1 truncate">{props.title}</span>
      {props.time && <span className="text-[10px] text-muted-foreground tabular-nums">{props.time}</span>}
    </button>
  );
}

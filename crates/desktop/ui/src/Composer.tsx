import { Menu } from "@base-ui/react/menu";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import {
  ArrowUp,
  AtSign,
  Clock,
  CornerDownLeft,
  Check,
  ChevronDown,
  ExternalLink,
  Folder,
  FolderPlus,
  GitBranch,
  Paperclip,
  Pencil,
  ShieldCheck,
  Square,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api, type Cli, type Permission, type Project, type ProjectInfo, type Stage, type Status } from "./api";
import { PresetBar } from "./PresetBar";
import type { Queued } from "./session";
import { Button, cn, Spinner } from "./ui";
import { folderName, projectName } from "./util";

type Props = {
  project: Project;
  projects: Project[];
  stages: Stage[];
  statuses: Partial<Record<Cli, Status>>;
  busy: boolean;
  /** The chat on screen is the one at work, so a message can wait for it. */
  running: boolean;
  /** The chat at work, when it is not the one on screen. */
  elsewhere: { title: string; open: () => void } | null;
  /** Whose unsent text this is: a chat, or a project's next new one. */
  draftKey: string;
  info: ProjectInfo | null;
  /** This chat's messages that wait for their turn. */
  queue: Queued[];
  /** They stopped following by themselves, so the user decides. */
  paused: boolean;
  /** A suggestion the user picked, to put in the box. */
  starter: { text: string } | null;
  onUnqueue: (id: number) => void;
  onSendNow: () => void;
  onStages: (stages: Stage[]) => void;
  onError: (error: string) => void;
  permission: Permission;
  onPermission: (level: Permission) => void;
  onProject: (path: string) => void;
  onAddProject: () => void;
  onSwitch: (branch: string) => void;
  onSkills: () => void;
  onSend: (project: Project, goal: string, files: string[]) => void;
};

const ITEM =
  "flex h-8 cursor-default items-center gap-2 rounded-md px-2 text-sm outline-none data-[highlighted]:bg-accent [&_svg]:size-4 [&_svg]:text-muted-foreground";

const LEVELS: { id: Permission; name: string; detail: string }[] = [
  { id: "manual", name: "Manual", detail: "Approve the plan and each task" },
  { id: "auto", name: "Auto", detail: "Approve the plan, then it runs" },
  { id: "uninterrupted", name: "Uninterrupted", detail: "Plans and runs without asking. Push still asks." },
];

type Draft = { goal: string; files: string[] };
/** What was typed but not sent, by chat, while the app is open. */
const drafts = new Map<string, Draft>();
/** The last message sent, for the Up key. */
let lastSent = "";

/** The `@name` being typed just before the cursor. */
const mentionAt = (text: string, cursor: number) => /(?:^|\s)@([^\s@]*)$/.exec(text.slice(0, cursor))?.[1] ?? null;

export function Composer(props: Props) {
  const { project, stages, statuses, busy, running, elsewhere, draftKey, info, onStages, onError } = props;
  const [goal, setGoal] = useState(() => drafts.get(draftKey)?.goal ?? "");
  const [files, setFiles] = useState<string[]>(() => drafts.get(draftKey)?.files ?? []);
  const [cursor, setCursor] = useState(0);
  const [picked, setPicked] = useState(0);
  const [dragging, setDragging] = useState(false);
  const box = useRef<HTMLTextAreaElement>(null);

  // Another chat is another box: its own text is put in it when it opens.
  useEffect(() => box.current?.focus(), []);
  useEffect(() => {
    if (goal || files.length) drafts.set(draftKey, { goal, files });
    else drafts.delete(draftKey);
  }, [draftKey, goal, files]);

  useEffect(() => {
    if (!props.starter) return;
    setGoal(props.starter.text);
    box.current?.focus();
  }, [props.starter]);

  const attach = (paths: string[]) => setFiles((current) => [...new Set([...current, ...paths])]);

  useEffect(() => {
    const stop = getCurrentWebview().onDragDropEvent(({ payload }) => {
      setDragging(payload.type === "enter" || payload.type === "over");
      if (payload.type === "drop") attach(payload.paths);
    });
    return () => void stop.then((unlisten) => unlisten());
  }, []);

  const pickFiles = async () => {
    const chosen = await open({ multiple: true, title: "Attach text files or pictures" });
    if (chosen) attach([chosen].flat());
    box.current?.focus();
  };

  const mention = mentionAt(goal, cursor);
  const matches =
    mention === null ? [] : (info?.files ?? []).filter((f) => f.toLowerCase().includes(mention.toLowerCase())).slice(0, 8);

  const insert = (file: string) => {
    const before = goal.slice(0, cursor).replace(/@[^\s@]*$/, `@${file} `);
    setGoal(before + goal.slice(cursor));
    setCursor(before.length);
    setPicked(0);
    requestAnimationFrame(() => {
      box.current?.focus();
      box.current?.setSelectionRange(before.length, before.length);
    });
  };

  const startMention = () => {
    const next = goal && !goal.endsWith(" ") ? `${goal} @` : `${goal}@`;
    setGoal(next);
    setCursor(next.length);
    setPicked(0);
    box.current?.focus();
  };

  const ready = !!goal.trim() && (!busy || running);
  const send = () => {
    if (!ready) return;
    lastSent = goal.trim();
    // Sending the first message opens a chat, which replaces this box before it can clear.
    drafts.delete(draftKey);
    props.onSend(project, lastSent, files);
    setGoal("");
    setFiles([]);
  };

  return (
    <div className="relative mx-auto w-full max-w-[48rem] px-4 pb-4">
      {matches.length > 0 && (
        <div className="absolute inset-x-4 bottom-full z-30 mb-1 rounded-xl border bg-popover p-1 shadow-xl">
          {matches.map((file, i) => (
            <button
              key={file}
              type="button"
              onMouseDown={(e) => e.preventDefault()}
              onMouseMove={() => setPicked(i)}
              onClick={() => insert(file)}
              className={cn(
                "block w-full truncate rounded-md px-2 py-1 text-left font-mono text-xs",
                i === picked && "bg-accent",
              )}
            >
              {file}
            </button>
          ))}
        </div>
      )}
      {elsewhere && (
        <div className="mb-2 flex items-center gap-2 rounded-xl border bg-card py-1.5 pr-1.5 pl-3 text-sm">
          <Spinner className="size-3.5 text-primary" />
          <span className="min-w-0 flex-1 truncate text-muted-foreground">
            Working on <span className="text-foreground">{elsewhere.title}</span>. One run at a time.
          </span>
          <Button variant="ghost" size="sm" onClick={elsewhere.open}>
            Open
          </Button>
          <Button variant="ghost" size="sm" onClick={() => void api.stop()}>
            Stop it
          </Button>
        </div>
      )}
      {props.queue.length > 0 && (
        <div className="mb-2 rounded-xl border bg-card p-1 text-sm">
          {props.queue.map((message, i) => (
            <div key={message.id} className="flex h-8 items-center gap-2 rounded-lg pl-2">
              <Clock className="size-3.5 shrink-0 text-muted-foreground" />
              <span className="shrink-0 text-xs text-muted-foreground">{i ? "Then" : "Next"}</span>
              <span className="min-w-0 flex-1 truncate" title={message.goal}>{message.goal}</span>
              {i === 0 && props.paused && (
                <Button variant="ghost" size="sm" onClick={props.onSendNow}>
                  <CornerDownLeft /> Send now
                </Button>
              )}
              <Button
                variant="muted"
                size="icon"
                className="size-7 [&_svg]:size-3.5"
                title="Put it back in the message box"
                onClick={() => {
                  setGoal([goal.trim(), message.goal].filter(Boolean).join("\n"));
                  attach(message.files);
                  props.onUnqueue(message.id);
                  box.current?.focus();
                }}
              >
                <Pencil />
              </Button>
              <Button variant="muted" size="icon" className="size-7 [&_svg]:size-3.5" title="Remove" onClick={() => props.onUnqueue(message.id)}>
                <X />
              </Button>
            </div>
          ))}
        </div>
      )}
      <div
        className={cn(
          "@container rounded-2xl border bg-card p-2.5 shadow-lg shadow-black/5 transition-[border-color,box-shadow] focus-within:border-primary/50 focus-within:ring-3 focus-within:ring-primary/10 dark:shadow-black/60",
          dragging && "border-dashed border-primary",
        )}
      >
        {files.length > 0 && (
          <div className="mb-1.5 flex flex-wrap gap-1.5">
            {files.map((file) => (
              <span key={file} title={file} className="flex h-6 items-center gap-1.5 rounded-md border bg-muted pl-2 text-xs">
                <Paperclip className="size-3 text-muted-foreground" />
                <span className="max-w-48 truncate">{folderName(file)}</span>
                <button
                  type="button"
                  title="Remove"
                  className="grid h-full w-6 place-items-center text-muted-foreground hover:text-foreground"
                  onClick={() => setFiles(files.filter((f) => f !== file))}
                >
                  <X className="size-3" />
                </button>
              </span>
            ))}
          </div>
        )}
        <textarea
          ref={box}
          onPaste={(e) => {
            const pictures = [...e.clipboardData.files].filter((file) => file.type.startsWith("image/"));
            if (!pictures.length) return;
            e.preventDefault();
            for (const picture of pictures)
              void picture
                .arrayBuffer()
                .then((bytes) => api.keepPicture(bytes, picture.type))
                .then((file) => attach([file]))
                .catch((error) => onError(String(error)));
          }}
          value={goal}
          rows={2}
          placeholder={
            running ? "Write the next message. It is sent when this run ends." : "Ask a question or describe a change. @ names a file."
          }
          onChange={(e) => {
            setGoal(e.target.value);
            setCursor(e.target.selectionStart);
            setPicked(0);
          }}
          onSelect={(e) => setCursor(e.currentTarget.selectionStart)}
          onKeyDown={(e) => {
            if (matches.length && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
              e.preventDefault();
              setPicked((picked + (e.key === "ArrowDown" ? 1 : matches.length - 1)) % matches.length);
            } else if (matches.length && (e.key === "Enter" || e.key === "Tab")) {
              e.preventDefault();
              insert(matches[picked] ?? matches[0]!);
            } else if (matches.length && e.key === "Escape") {
              e.stopPropagation();
              setCursor(0);
            } else if (e.key === "ArrowUp" && !goal && lastSent) {
              e.preventDefault();
              setGoal(lastSent);
            } else if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              send();
            }
          }}
          className="max-h-48 w-full resize-none bg-transparent px-1.5 py-1 text-sm leading-relaxed outline-none [field-sizing:content] placeholder:text-muted-foreground"
        />
        <div className="flex items-center gap-0.5">
          <Button variant="muted" size="icon" title="Attach text files or pictures" onClick={() => void pickFiles()}>
            <Paperclip />
          </Button>
          <Button variant="muted" size="icon" title="Mention a file" onClick={startMention}>
            <AtSign />
          </Button>
          <span className="mx-1 h-4 border-l" />
          <PresetBar
            stages={stages}
            statuses={statuses}
            onStages={onStages}
            onError={onError}
            onSkills={props.onSkills}
          />
          {running && (
            <Button size="icon" className="rounded-full" title="Stop this run" onClick={() => void api.stop()}>
              <Square className="size-3.5! fill-current" />
            </Button>
          )}
          {(!running || ready) && (
            <Button
              variant="primary"
              size="icon"
              className="ml-1 rounded-full"
              title={running ? "Send when this run ends" : elsewhere ? "Another chat is at work" : "Send"}
              disabled={!ready}
              onClick={send}
            >
              <ArrowUp />
            </Button>
          )}
        </div>
      </div>
      <div className="mt-1.5 flex items-center gap-0.5">
        <Menu.Root>
          <Menu.Trigger render={<Button variant="muted" size="sm" title={project.path} />}>
            <Folder />
            <span className="max-w-48 truncate">{projectName(project)}</span>
            <ChevronDown className="size-3!" />
          </Menu.Trigger>
          <Menu.Portal>
            <Menu.Positioner side="top" align="start" sideOffset={4} className="z-30">
              <Menu.Popup className="max-h-72 min-w-56 overflow-y-auto rounded-xl border bg-popover p-1 shadow-xl outline-none pop">
                {props.projects.map((p) => (
                  <Menu.Item key={p.path} title={p.path} className={ITEM} onClick={() => props.onProject(p.path)}>
                    <Folder />
                    <span className="flex-1 truncate">{projectName(p)}</span>
                    {p.path === project.path && <Check />}
                  </Menu.Item>
                ))}
                <Menu.Separator className="my-1 border-t" />
                <Menu.Item
                  className={ITEM}
                  onClick={() => void api.openFolder(project.path).catch((e) => onError(String(e)))}
                >
                  <ExternalLink /> Show in File Explorer
                </Menu.Item>
                <Menu.Item className={ITEM} onClick={props.onAddProject}>
                  <FolderPlus /> Open another folder…
                </Menu.Item>
              </Menu.Popup>
            </Menu.Positioner>
          </Menu.Portal>
        </Menu.Root>
        <Menu.Root>
          <Menu.Trigger render={<Button variant="muted" size="sm" title="Permission level" />}>
            <ShieldCheck />
            {LEVELS.find((l) => l.id === props.permission)?.name}
            <ChevronDown className="size-3!" />
          </Menu.Trigger>
          <Menu.Portal>
            <Menu.Positioner side="top" align="start" sideOffset={4} className="z-30">
              <Menu.Popup className="w-72 rounded-xl border bg-popover p-1 shadow-xl outline-none pop">
                {LEVELS.map((level) => (
                  <Menu.Item
                    key={level.id}
                    className={cn(ITEM, "h-auto py-1.5")}
                    onClick={() => props.onPermission(level.id)}
                  >
                    <span className="min-w-0 flex-1">
                      <span className="block font-medium">{level.name}</span>
                      <span className="block text-xs text-muted-foreground">{level.detail}</span>
                    </span>
                    {props.permission === level.id && <Check />}
                  </Menu.Item>
                ))}
              </Menu.Popup>
            </Menu.Positioner>
          </Menu.Portal>
        </Menu.Root>
        <span className="flex-1" />
        {info?.branch && (
          <Menu.Root>
            <Menu.Trigger
              render={<Button variant="muted" size="sm" className="min-w-0 shrink!" title="Switch branch" disabled={busy} />}
            >
              <GitBranch />
              <span className="max-w-48 truncate">{info.branch}</span>
              <ChevronDown className="size-3!" />
            </Menu.Trigger>
            <Menu.Portal>
              <Menu.Positioner side="top" align="end" sideOffset={4} className="z-30">
                <Menu.Popup className="max-h-72 min-w-56 overflow-y-auto rounded-xl border bg-popover p-1 shadow-xl outline-none pop">
                  {info.branches.map((name) => (
                    <Menu.Item key={name} className={ITEM} onClick={() => name !== info.branch && props.onSwitch(name)}>
                      <GitBranch />
                      <span className="flex-1 truncate">{name}</span>
                      {name === info.branch && <Check />}
                    </Menu.Item>
                  ))}
                </Menu.Popup>
              </Menu.Positioner>
            </Menu.Portal>
          </Menu.Root>
        )}
      </div>
    </div>
  );
}

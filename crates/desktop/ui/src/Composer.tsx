import { Menu } from "@base-ui/react/menu";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import {
  ArrowUp,
  AtSign,
  Check,
  ChevronDown,
  ExternalLink,
  Folder,
  FolderPlus,
  GitBranch,
  Paperclip,
  ShieldCheck,
  Square,
  Terminal,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api, type Cli, type Permission, type Project, type Stage, type Status } from "./api";
import { ModelPicker } from "./ModelPicker";
import { TITLES } from "./steps";
import { Button, cn } from "./ui";
import { folderName, projectName } from "./util";

type Props = {
  project: Project;
  projects: Project[];
  stages: Stage[];
  statuses: Partial<Record<Cli, Status>>;
  busy: boolean;
  onStages: (stages: Stage[]) => void;
  onError: (error: string) => void;
  permission: Permission;
  onPermission: (level: Permission) => void;
  onProject: (path: string) => void;
  onAddProject: () => void;
  onPlan: (project: Project, goal: string, test: string, setup: string, files: string[]) => void;
};

const ITEM =
  "flex h-8 cursor-default items-center gap-2 rounded-md px-2 text-sm outline-none data-[highlighted]:bg-accent [&_svg]:size-4 [&_svg]:text-muted-foreground";

const LEVELS: { id: Permission; name: string; detail: string }[] = [
  { id: "manual", name: "Manual", detail: "Approve the plan and each task" },
  { id: "auto", name: "Auto", detail: "Approve the plan, then it runs" },
  { id: "uninterrupted", name: "Uninterrupted", detail: "Plans and runs without asking. Push still asks." },
];

/** The `@name` being typed just before the cursor. */
const mentionAt = (text: string, cursor: number) => /(?:^|\s)@([^\s@]*)$/.exec(text.slice(0, cursor))?.[1] ?? null;

export function Composer(props: Props) {
  const { project, stages, statuses, busy, onStages, onError } = props;
  const [goal, setGoal] = useState("");
  const [test, setTest] = useState(project.test);
  const [setup, setSetup] = useState(project.setup);
  const [commands, setCommands] = useState(false);
  const [files, setFiles] = useState<string[]>([]);
  const [info, setInfo] = useState<{ branch: string | null; files: string[] }>({ branch: null, files: [] });
  const [cursor, setCursor] = useState(0);
  const [picked, setPicked] = useState(0);
  const [dragging, setDragging] = useState(false);
  const sent = useRef("");
  const box = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    setTest(project.test);
    setSetup(project.setup);
    box.current?.focus();
  }, [project.path, project.test, project.setup]);

  useEffect(() => setFiles([]), [project.path]);

  // Read again after each run, which may have added files or changed branch.
  useEffect(() => {
    if (busy) return;
    api
      .projectInfo(project.path)
      .then(setInfo)
      .catch(() => setInfo({ branch: null, files: [] }));
  }, [project.path, busy]);

  const attach = (paths: string[]) => setFiles((current) => [...new Set([...current, ...paths])]);

  useEffect(() => {
    const stop = getCurrentWebview().onDragDropEvent(({ payload }) => {
      setDragging(payload.type === "enter" || payload.type === "over");
      if (payload.type === "drop") attach(payload.paths);
    });
    return () => void stop.then((unlisten) => unlisten());
  }, []);

  const pickFiles = async () => {
    const chosen = await open({ multiple: true, title: "Attach text files" });
    if (chosen) attach([chosen].flat());
    box.current?.focus();
  };

  const mention = mentionAt(goal, cursor);
  const matches =
    mention === null ? [] : info.files.filter((f) => f.toLowerCase().includes(mention.toLowerCase())).slice(0, 8);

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

  const send = () => {
    if (busy || !goal.trim()) return;
    sent.current = goal.trim();
    props.onPlan(project, goal.trim(), test, setup, files);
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
      <div
        className={cn(
          "rounded-2xl border bg-card p-2.5 shadow-lg shadow-black/5 focus-within:border-input dark:shadow-black/60",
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
          value={goal}
          rows={2}
          placeholder="Ask a question or describe a change. @ names a file."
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
            } else if (e.key === "ArrowUp" && !goal && sent.current) {
              e.preventDefault();
              setGoal(sent.current);
            } else if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              send();
            }
          }}
          className="max-h-48 w-full resize-none bg-transparent px-1.5 py-1 text-sm leading-relaxed outline-none [field-sizing:content] placeholder:text-muted-foreground"
        />
        {commands && (
          <div className="mb-1.5 grid grid-cols-2 gap-2 border-t pt-2">
            {(
              [
                ["Test", test, setTest, "cargo test"],
                ["Setup", setup, setSetup, "npm ci"],
              ] as const
            ).map(([name, value, set, hint]) => (
              <label key={name} className="flex items-center gap-2 rounded-lg bg-muted px-2 text-xs text-muted-foreground">
                {name}
                <input
                  value={value}
                  placeholder={hint}
                  onChange={(e) => set(e.target.value)}
                  className="h-7 min-w-0 flex-1 bg-transparent font-mono text-foreground outline-none"
                />
              </label>
            ))}
          </div>
        )}
        <div className="flex items-center gap-0.5">
          <Button variant="muted" size="icon" title="Attach files" onClick={() => void pickFiles()}>
            <Paperclip />
          </Button>
          <Button variant="muted" size="icon" title="Mention a file" onClick={startMention}>
            <AtSign />
          </Button>
          <span className="mx-1 h-4 border-l" />
          <div className="flex min-w-0 flex-1 flex-wrap items-center gap-0.5">
            {stages.map((stage) => (
              <ModelPicker
                key={stage.stage}
                stage={stage}
                label={TITLES[stage.stage]}
                statuses={statuses}
                onStages={onStages}
                onError={onError}
              />
            ))}
          </div>
          {busy ? (
            <Button variant="primary" size="icon" className="rounded-full" title="Stop" onClick={() => void api.stop()}>
              <Square className="fill-current" />
            </Button>
          ) : (
            <Button variant="primary" size="icon" className="rounded-full" title="Send" disabled={!goal.trim()} onClick={send}>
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
              <Menu.Popup className="max-h-72 min-w-56 overflow-y-auto rounded-xl border bg-popover p-1 shadow-xl outline-none">
                {props.projects.map((p) => (
                  <Menu.Item key={p.path} title={p.path} className={ITEM} onClick={() => props.onProject(p.path)}>
                    <Folder />
                    <span className="flex-1 truncate">{projectName(p)}</span>
                    {p.path === project.path && <Check />}
                  </Menu.Item>
                ))}
                <Menu.Separator className="my-1 border-t" />
                <Menu.Item className={ITEM} onClick={props.onAddProject}>
                  <FolderPlus /> Open another folder…
                </Menu.Item>
              </Menu.Popup>
            </Menu.Positioner>
          </Menu.Portal>
        </Menu.Root>
        <Button
          variant="muted"
          size="sm"
          title="Show the project folder in File Explorer"
          onClick={() => void api.openFolder(project.path).catch((e) => onError(String(e)))}
        >
          <ExternalLink /> Open folder
        </Button>
        <Button
          variant="muted"
          size="sm"
          title="Test and setup commands"
          className={cn(commands && "bg-accent")}
          onClick={() => setCommands(!commands)}
        >
          <Terminal />
          {test ? <span className="max-w-32 truncate font-mono font-normal">{test}</span> : "No test"}
        </Button>
        <Menu.Root>
          <Menu.Trigger render={<Button variant="muted" size="sm" title="Permission level" />}>
            <ShieldCheck />
            {LEVELS.find((l) => l.id === props.permission)?.name}
            <ChevronDown className="size-3!" />
          </Menu.Trigger>
          <Menu.Portal>
            <Menu.Positioner side="top" align="start" sideOffset={4} className="z-30">
              <Menu.Popup className="w-72 rounded-xl border bg-popover p-1 shadow-xl outline-none">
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
        {info.branch && (
          <span className="flex min-w-0 items-center gap-1 text-xs text-muted-foreground" title="Current branch">
            <GitBranch className="size-3.5 shrink-0" />
            <span className="truncate">{info.branch}</span>
          </span>
        )}
      </div>
    </div>
  );
}

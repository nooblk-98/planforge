import { open } from "@tauri-apps/plugin-dialog";
import {
  ArrowLeft, Bot, BrainCircuit, FolderOpen, Info, Monitor, Moon, Plug, RefreshCw, Sparkles, Sun, Trash2,
} from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { CLIS } from "./agents";
import { api, CLI_NAMES, type Cli, type Project, type Stage, type StageName, type Status } from "./api";
import { ModelPicker } from "./ModelPicker";
import { Markdown } from "./Markdown";
import { STAGES, TITLES } from "./steps";
import { Button, cn, Dot, Input, Keys, Logo, Segmented, Spinner } from "./ui";
import type { Updater } from "./update";
import { notifies, projectName, type Theme } from "./util";

export const SECTIONS = [
  { id: "general", label: "General", icon: <Monitor /> },
  { id: "providers", label: "Subscriptions", icon: <Plug /> },
  { id: "agents", label: "Agents", icon: <Bot /> },
  { id: "skills", label: "Skills", icon: <Sparkles /> },
  { id: "projects", label: "Projects", icon: <FolderOpen /> },
  { id: "memory", label: "Memory", icon: <BrainCircuit /> },
  { id: "about", label: "About", icon: <Info /> },
] as const;

const SHORTCUTS = [
  ["Ctrl N", "New chat"],
  ["Ctrl K", "Search"],
  ["Ctrl B", "Sidebar"],
  ["Ctrl J", "Right panel"],
  ["Ctrl ,", "Settings"],
  ["Esc", "Back"],
];

export type Section = (typeof SECTIONS)[number]["id"];

const ABOUT: Record<StageName, string> = {
  plan: "Reads the code and splits your goal into tasks.",
  work: "Writes the code, one task at a time.",
  review: "Checks each diff and suggests lessons.",
  test: "Runs what was built and reports whether it works.",
  publish: "Writes the pull request.",
};

export function SettingsNav(props: { section: Section; onSection: (s: Section) => void; onBack: () => void }) {
  return (
    <aside className="flex w-64 shrink-0 flex-col gap-px border-r bg-sidebar p-2">
      <button type="button" onClick={props.onBack} className="mb-2 flex h-8 items-center gap-2 rounded-lg px-2.5 text-sm font-semibold hover:bg-sidebar-hover">
        <ArrowLeft className="size-4" /> Settings
      </button>
      {SECTIONS.map((s) => (
        <button
          key={s.id}
          type="button"
          onClick={() => props.onSection(s.id)}
          className={cn(
            "flex h-8 items-center gap-2.5 rounded-lg px-2.5 text-left text-sm [&_svg]:size-4 [&_svg]:text-muted-foreground",
            props.section === s.id ? "bg-sidebar-active shadow-xs" : "hover:bg-sidebar-hover",
          )}
        >
          {s.icon}
          {s.label}
        </button>
      ))}
    </aside>
  );
}

function Group({ title, action, children }: { title: string; action?: ReactNode; children: ReactNode }) {
  return (
    <section className="mb-6">
      <div className="mb-1.5 flex min-h-7 items-center justify-between px-1">
        <h3 className="m-0 text-sm font-semibold">{title}</h3>
        {action}
      </div>
      <div className="divide-y divide-border overflow-hidden rounded-xl border bg-card">{children}</div>
    </section>
  );
}

function Row({ title, detail, children }: { title: ReactNode; detail?: ReactNode; children?: ReactNode }) {
  return (
    <div className="flex items-center gap-6 px-4 py-3">
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2 text-sm font-medium">{title}</div>
        {detail && <div className="mt-0.5 text-xs break-words text-muted-foreground">{detail}</div>}
      </div>
      {children && <div className="flex shrink-0 items-center gap-2">{children}</div>}
    </div>
  );
}

type Props = {
  section: Section;
  stages: Stage[];
  statuses: Partial<Record<Cli, Status>>;
  projects: Project[];
  theme: Theme;
  updater: Updater;
  onTheme: (theme: Theme) => void;
  onRefreshStatuses: () => void;
  onStages: (stages: Stage[]) => void;
  onError: (error: string) => void;
  onRefresh: () => Promise<void>;
  onAddProject: () => void;
  onUpdate: () => void;
};

export function Settings(props: Props) {
  const { section, stages, statuses, updater } = props;
  const [data, setData] = useState("");
  const [notify, setNotify] = useState(notifies);
  useEffect(() => {
    api.dataFolder().then(setData, () => {});
  }, []);

  return (
    <div className="settings mx-auto w-full max-w-[44rem] px-6 py-6">
      {section === "general" && (
        <Group title="General">
          <Row title="Theme" detail="System follows your Windows setting.">
            <Segmented<Theme>
              value={props.theme}
              onChange={props.onTheme}
              options={[
                { value: "system", label: <><Monitor /> System</> },
                { value: "light", label: <><Sun /> Light</> },
                { value: "dark", label: <><Moon /> Dark</> },
              ]}
            />
          </Row>
          <Row title="Notifications" detail="Windows tells you when a run needs you or ends while you are in another window.">
            <Segmented
              value={notify ? "on" : "off"}
              onChange={(value) => {
                localStorage.setItem("notify", value);
                setNotify(value === "on");
              }}
              options={[
                { value: "on", label: "On" },
                { value: "off", label: "Off" },
              ]}
            />
          </Row>
          <Rounds onError={props.onError} />
          <Row title="Data folder" detail={data}>
            <Button size="sm" onClick={() => void api.openFolder(data).catch((e) => props.onError(String(e)))}>
              <FolderOpen /> Open
            </Button>
          </Row>
<Row
            title="Shortcuts"
            detail={
              <span className="mt-1.5 grid grid-cols-2 gap-x-8 gap-y-1.5">
                {SHORTCUTS.map(([keys, what]) => (
                  <span key={keys} className="flex items-center justify-between">
                    {what} <Keys keys={keys} />
                  </span>
                ))}
              </span>
            }
          />
        </Group>
      )}

      {section === "providers" && (
        <Group
          title="Subscriptions"
          action={
            <Button variant="muted" size="sm" onClick={props.onRefreshStatuses}>
              <RefreshCw /> Check again
            </Button>
          }
        >
          {CLIS.map((cli) => {
            const status = statuses[cli];
            return (
              <Row
                key={cli}
                title={
                  <>
                    {CLI_NAMES[cli]}
                    {status?.version && <span className="text-xs font-normal text-muted-foreground">{status.version}</span>}
                  </>
                }
                detail={status?.detail ?? "Checking…"}
              >
                {!status ? (
                  <Spinner className="text-muted-foreground" />
                ) : (
                  <span className="flex items-center gap-2 text-xs font-medium">
                    <Dot tone={status.connected ? "success" : status.installed ? "warning" : "idle"} />
                    {status.connected ? "Connected" : status.installed ? "Not signed in" : "Not installed"}
                  </span>
                )}
              </Row>
            );
          })}
          <Row title="Signing in" detail="Each agent keeps its own sign-in. XForge does not read your password or keys, except your OpenCode Go key if you turn on its usage." />
        </Group>
      )}

      {section === "agents" && (
        <Group title="Agents">
          {stages.map((stage) => (
            <div key={stage.stage}>
              <Row title={TITLES[stage.stage]} detail={ABOUT[stage.stage]}>
                <ModelPicker stage={stage} variant="outline" statuses={statuses} onStages={props.onStages} onError={props.onError} label={CLI_NAMES[stage.cli]} />
              </Row>
              <Instructions stage={stage} onStages={props.onStages} onError={props.onError} />
            </div>
          ))}
        </Group>
      )}

      {section === "skills" && <Skills {...props} />}

      {section === "projects" && (
        <Group title="Projects" action={<Button size="sm" onClick={props.onAddProject}>Add project</Button>}>
          {props.projects.map((p) => (
            <ProjectRow key={p.path} project={p} onRefresh={props.onRefresh} onError={props.onError} />
          ))}
          {!props.projects.length && <Row title="No projects yet" />}
        </Group>
      )}

      {section === "memory" && <MemorySection projects={props.projects} onError={props.onError} />}

      {section === "about" && (
        <Group title="About">
          <Row
            title={
              <>
                <Logo className="size-6" /> XForge <span className="font-normal text-muted-foreground">{updater.version}</span>
              </>
            }
            detail={updater.status || "Checks for updates at start and every six hours."}>
            {updater.update ? (
              <Button variant="primary" size="sm" onClick={props.onUpdate}>
                Update to v{updater.update.version}
              </Button>
            ) : (
              <Button size="sm" onClick={() => void updater.check(true)}>
                Check for updates
              </Button>
            )}
          </Row>
          <Row title="Open source" detail="Colors and layout follow T3 Code (MIT, T3 Tools Inc.). XForge is not affiliated with it." />
        </Group>
      )}
    </div>
  );
}

function Skills({ stages, onStages, onError }: Props) {
  const [source, setSource] = useState("");
  const [target, setTarget] = useState<StageName | "all">("all");
  const [installing, setInstalling] = useState(false);
  const change = (work: Promise<Stage[]>) =>
    work.then(
      (next) => (onStages(next), onError(""), true),
      (e) => (onError(String(e)), false),
    );
  return (
    <>
      <Group title="Install a skill">
        <div className="flex flex-col gap-2.5 p-4">
          <div className="flex gap-2">
            <Input value={source} placeholder="Folder or git URL" onChange={(e) => setSource(e.target.value)} />
            <Button
              onClick={async () => {
                const folder = await open({ directory: true, title: "Choose a skill folder" });
                if (typeof folder === "string") setSource(folder);
              }}
            >
              Browse
            </Button>
          </div>
          <div className="flex items-center justify-between gap-2">
            <Segmented<StageName | "all">
              value={target}
              onChange={setTarget}
              options={[{ value: "all", label: "All" }, ...STAGES.map((s) => ({ value: s, label: TITLES[s] }))]}
            />
            <Button
              variant="primary"
              disabled={!source.trim() || installing}
              onClick={async () => {
                setInstalling(true);
                if (await change(api.addSkill(target === "all" ? STAGES : [target], source))) setSource("");
                setInstalling(false);
              }}
            >
              {installing && <Spinner />} Install
            </Button>
          </div>
        </div>
      </Group>
      <Group title="Installed">
        {stages.map((stage) => (
          <Row key={stage.stage} title={TITLES[stage.stage]} detail={stage.skills.length ? undefined : "None"}>
            <div className="flex max-w-96 flex-wrap justify-end gap-1.5">
              {stage.skills.map((name) => (
                <span key={name} className="flex items-center gap-1 rounded-md border py-0.5 pr-0.5 pl-2 text-xs">
                  {name}
                  <Button variant="muted" size="sm" className="h-5 px-1" title={`Remove ${name}`} onClick={() => void change(api.removeSkill(stage.stage, name))}>
                    <Trash2 />
                  </Button>
                </span>
              ))}
            </div>
          </Row>
        ))}
      </Group>
      <p className="px-1 text-xs text-muted-foreground">
        Every agent uses all the skills installed for its stage, plus those in Claude Code, OpenCode or Codex itself.
        Read a skill before you install it: a work skill can make the work agent run commands.
      </p>
    </>
  );
}

function Rounds({ onError }: { onError: (e: string) => void }) {
  const [rounds, setRounds] = useState(3);
  useEffect(() => {
    api.rounds().then(setRounds, () => {});
  }, []);
  return (
    <Row title="Fix rounds" detail="How many times Review or Test may send work back before the run gives up.">
      <Segmented<string>
        value={String(rounds)}
        onChange={(value) => {
          setRounds(Number(value));
          void api.setRounds(Number(value)).catch((e) => onError(String(e)));
        }}
        options={["1", "2", "3", "5", "10"].map((n) => ({ value: n, label: n }))}
      />
    </Row>
  );
}

/** What a stage's agent is told to do, editable. */
function Instructions({ stage, onStages, onError }: { stage: Stage; onStages: (s: Stage[]) => void; onError: (e: string) => void }) {
  const [open, setOpen] = useState(false);
  const [text, setText] = useState(stage.prompt ?? stage.defaultPrompt);
  const save = (prompt: string | null) =>
    api.setPrompt(stage.stage, prompt).then(
      (next) => {
        onStages(next);
        onError("");
        if (prompt === null) setText(stage.defaultPrompt);
      },
      (e) => onError(String(e)),
    );
  return (
    <div className="px-4 pb-3">
      <button type="button" onClick={() => setOpen(!open)} className="text-xs font-medium text-primary hover:underline">
        {open ? "Hide instructions" : stage.prompt ? "Instructions (yours)" : "Edit instructions"}
      </button>
      {open && (
        <div className="mt-2 flex flex-col gap-2">
          <textarea
            rows={8}
            value={text}
            onChange={(e) => setText(e.target.value)}
            onBlur={() => void save(text)}
            className="rounded-lg border border-input bg-popover p-2.5 text-xs leading-relaxed outline-none focus:border-primary"
          />
          <div className="flex items-center gap-2">
            <span className="flex-1 text-xs text-muted-foreground">
              Saved when you click away. The goal, the diff and the safety rules are added after your text.
            </span>
            <Button variant="ghost" size="sm" disabled={!stage.prompt} onClick={() => void save(null)}>
              Reset to default
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}

function ProjectRow({ project, onRefresh, onError }: { project: Project; onRefresh: () => Promise<void>; onError: (e: string) => void }) {
  const [test, setTest] = useState(project.test);
  const [setup, setSetup] = useState(project.setup);
  const save = () => {
    if (test === project.test && setup === project.setup) return;
    api.saveProject(project.path, test, setup).then(onRefresh, (e) => onError(String(e)));
  };
  return (
    <div className="p-4">
      <div className="flex items-center gap-2">
        <div className="min-w-0 flex-1">
          <div className="text-sm font-medium">{projectName(project)}</div>
          <div className="truncate text-xs text-muted-foreground">{project.path}</div>
        </div>
        <Button variant="muted" size="sm" title="Forgets the project. Its files stay." onClick={() => void api.removeProject(project.path).then(onRefresh)}>
          <Trash2 /> Remove
        </Button>
      </div>
      <div className="mt-2.5 grid grid-cols-2 gap-2">
        <Input value={test} placeholder="Test command" className="font-mono text-xs" onChange={(e) => setTest(e.target.value)} onBlur={save} />
        <Input value={setup} placeholder="Setup command" className="font-mono text-xs" onChange={(e) => setSetup(e.target.value)} onBlur={save} />
      </div>
    </div>
  );
}

function MemorySection({ projects, onError }: { projects: Project[]; onError: (e: string) => void }) {
  const [memories, setMemories] = useState<Record<string, { folder: string; text: string }>>({});
  useEffect(() => {
    for (const p of projects) {
      api.projectMemory(p.path).then(
        (memory) => setMemories((all) => ({ ...all, [p.path]: memory })),
        () => {},
      );
    }
  }, [projects]);
  return (
    <>
      {projects.map((p) => (
        <Group
          key={p.path}
          title={projectName(p)}
          action={
            memories[p.path] && (
              <Button
                variant="muted"
                size="sm"
                title="The files can be edited there"
                onClick={() => void api.openFolder(memories[p.path]!.folder).catch((e) => onError(String(e)))}
              >
                <FolderOpen /> Open files
              </Button>
            )
          }
        >
          <div className="p-4 text-sm leading-relaxed">
            {memories[p.path]?.text.trim() ? (
              <Markdown text={memories[p.path]!.text} />
            ) : (
              <span className="text-muted-foreground">Nothing remembered yet.</span>
            )}
          </div>
        </Group>
      ))}
      {!projects.length && <p className="text-sm text-muted-foreground">Add a project to see what XForge remembers about it.</p>}
    </>
  );
}

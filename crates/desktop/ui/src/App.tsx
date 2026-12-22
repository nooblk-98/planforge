import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { FileDiff, FolderPlus, PanelLeft, PanelRight } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useStatuses } from "./agents";
import { api, type Approval, type PastRun, type Permission, type Project, type Stage, type Turn } from "./api";
import { Composer } from "./Composer";
import { parseDiff, totals } from "./diff";
import { DiffPanel } from "./DiffPanel";
import { Projects } from "./Projects";
import { Search } from "./Search";
import type { Session } from "./session";
import { Settings, SettingsNav, type Section } from "./Settings";
import { Sidebar } from "./Sidebar";
import { apply, freshSteps, settle, type RunEvent, type Steps } from "./steps";
import { Live, Past } from "./Thread";
import { Button, Dialog } from "./ui";
import { useUpdate } from "./update";
import { folderName, titleOf, useTheme } from "./util";

type Page = "thread" | "projects" | "settings";

export function App() {
  const [projects, setProjects] = useState<Project[]>([]);
  const [stages, setStages] = useState<Stage[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [page, setPage] = useState<Page>("thread");
  const [section, setSection] = useState<Section>("general");
  const [past, setPast] = useState<PastRun | null>(null);
  const [session, setSession] = useState<Session | null>(null);
  const [steps, setSteps] = useState<Steps>(freshSteps);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [search, setSearch] = useState(false);
  const [changes, setChanges] = useState(false);
  const [updating, setUpdating] = useState(false);
  const [sidebar, setSidebar] = useState(() => localStorage.getItem("sidebar") !== "hidden");
  const [toSetUp, setToSetUp] = useState<string | null>(null);
  const [theme, setTheme] = useTheme();
  const { statuses, refresh: refreshStatuses } = useStatuses();
  const updater = useUpdate();
  const [permission, setPermission] = useState<Permission>("auto");
  const [approval, setApproval] = useState<Approval | null>(null);
  const tasks = useRef(0);
  const end = useRef<HTMLDivElement>(null);

  const refresh = useCallback(async () => {
    const [nextProjects, nextStages] = await Promise.all([api.projects(), api.stages()]);
    setProjects(nextProjects);
    setStages(nextStages);
    setSelected((current) =>
      nextProjects.some((p) => p.path === current) ? current : (nextProjects[0]?.path ?? null),
    );
  }, []);

  useEffect(() => {
    refresh().catch((e) => setError(String(e)));
    const stop = listen<RunEvent>("run-event", ({ payload }) =>
      setSteps((current) => apply(current, payload, tasks.current)),
    );
    const stopApprovals = listen<Approval>("approval", ({ payload }) => setApproval(payload));
    api.permission().then(setPermission, () => {});
    return () => {
      void stop.then((unlisten) => unlisten());
      void stopApprovals.then((unlisten) => unlisten());
    };
  }, [refresh]);

  /** Runs one agent action. Only one at a time, and a failure marks the running stage. */
  const act = async (work: () => Promise<void>) => {
    setBusy(true);
    setError("");
    try {
      await work();
      setSteps((current) => settle(current, true));
    } catch (e) {
      setSteps((current) => settle(current, false));
      setError(String(e));
    } finally {
      setBusy(false);
      setApproval(null);
      await refresh().catch(() => {});
    }
  };

  const startPlan = (
    project: Project,
    goal: string,
    test: string,
    setup: string,
    files: string[],
    history: Turn[],
  ) => {
    tasks.current = 0;
    setSteps(freshSteps());
    setSession({ path: project.path, goal, history, files });
    setPast(null);
    setChanges(false);
    void act(async () => {
      const plan = await api.plan(project.path, goal, test, setup, history, files);
      tasks.current = plan.tasks.length;
      setSession({ path: project.path, goal, history, files, plan });
      if (permission !== "uninterrupted" || !plan.tasks.length) return;
      const approved = { path: project.path, goal, history, files, plan, approved: true };
      setSession(approved);
      const result = await api.execute();
      setSession({ ...approved, result });
      setChanges(true);
      // Writing the pull request sends nothing. Pushing it still takes a click.
      if (result.canPublish) setSession({ ...approved, result, draft: await api.draft() });
    });
  };

  useEffect(() => localStorage.setItem("sidebar", sidebar ? "shown" : "hidden"), [sidebar]);

  const openProject = (path: string) => {
    setSelected(path);
    setPast(null);
    setPage("thread");
  };
  const openRun = (path: string, run: PastRun | null) => {
    setSelected(path);
    setPast(run);
    setPage("thread");
  };
  const [composing, setComposing] = useState(true);
  const newRun = () => {
    setPast(null);
    setPage("thread");
    setComposing(true);
  };
  const openSettings = () => setPage("settings");

  const add = async (path: string, setUp: boolean) => {
    try {
      const added = await api.addProject(path, setUp);
      await refresh();
      openProject(added);
      setError("");
    } catch (e) {
      setError(String(e));
    }
  };

  const addProject = async () => {
    const folder = await open({ directory: true, title: "Choose a project folder" });
    if (typeof folder !== "string") return;
    try {
      if (await api.needsSetup(folder)) setToSetUp(folder);
      else await add(folder, false);
    } catch (e) {
      setError(String(e));
    }
  };

  // Keeps a new pull request draft, or its result, in view.
  useEffect(() => {
    if (session?.draft || session?.published || approval) end.current?.scrollIntoView({ block: "end" });
  }, [!!session?.draft, !!session?.published, approval]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const command = e.ctrlKey || e.metaKey;
      if (command && e.key === "k") setSearch(true);
      else if (command && e.key === "n") newRun();
      else if (command && e.key === "b") setSidebar((shown) => !shown);
      else if (command && e.key === ",") openSettings();
      else if (e.key === "Escape" && page !== "thread") setPage("thread");
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [page]);

  const project = projects.find((p) => p.path === selected) ?? null;
  // The run on screen belongs to one project; "New" shows an empty thread instead.
  const live = !past && !composing && session?.path === selected ? session : null;
  const diff = approval?.diff ?? live?.result?.diff;
  const files = useMemo(() => (diff ? parseDiff(diff) : []), [diff]);
  const sum = totals(files);

  return (
    <div className="flex h-screen overflow-hidden">
      {page === "settings" ? (
        <SettingsNav section={section} onSection={setSection} onBack={() => setPage("thread")} />
      ) : !sidebar ? null : (
        <Sidebar
          projects={projects}
          selected={selected}
          page={composing && !past && page === "thread" ? "new" : page}
          session={session}
          past={past}
          busy={busy}
          updater={updater}
          onNew={newRun}
          onSearch={() => setSearch(true)}
          onProjects={() => setPage("projects")}
          onSettings={openSettings}
          onProject={openProject}
          onRun={(path, run) => {
            setComposing(false);
            openRun(path, run);
          }}
          onUpdate={() => setUpdating(true)}
        />
      )}

      <main className="flex min-w-0 flex-1 flex-col">
        {page === "thread" && project && (
          <header className="flex h-13 shrink-0 items-center gap-3 border-b px-4">
            <Button variant="muted" size="icon" title="Show or hide sidebar (Ctrl B)" onClick={() => setSidebar(!sidebar)}>
              <PanelLeft />
            </Button>
            <h2 className="m-0 truncate text-sm font-semibold">{titleOf(past?.goal ?? live?.goal ?? "New run")}</h2>
            <span className="truncate rounded-md border px-1.5 py-0.5 text-xs text-muted-foreground" title={project.path}>
              {folderName(project.path)}
            </span>
            <span className="flex-1" />
            {diff && (
              <Button variant="ghost" size="sm" onClick={() => setChanges(!changes)}>
                <PanelRight /> Changes
              </Button>
            )}
          </header>
        )}

        <div className="min-h-0 flex-1 overflow-y-auto">
          {page === "settings" && (
            <Settings
              section={section}
              stages={stages}
              statuses={statuses}
              projects={projects}
              theme={theme}
              updater={updater}
              onTheme={setTheme}
              onRefreshStatuses={refreshStatuses}
              onStages={setStages}
              onError={setError}
              onRefresh={refresh}
              onAddProject={addProject}
              onUpdate={() => setUpdating(true)}
            />
          )}
          {page === "projects" && (
            <Projects
              projects={projects}
              onOpen={openProject}
              onAdd={addProject}
              onManage={() => {
                setSection("projects");
                setPage("settings");
              }}
            />
          )}
          {page === "thread" && !project && (
            <div className="flex h-full flex-col items-center justify-center gap-3 text-center">
              <h1 className="m-0 text-2xl font-semibold">Ask anything, or describe a change.</h1>
              <p className="m-0 text-muted-foreground">Add a folder with your code to start.</p>
              <Button variant="primary" onClick={addProject}>
                <FolderPlus /> Add project
              </Button>
            </div>
          )}
          {page === "thread" && project && (
            <div className="timeline mx-auto flex min-h-full w-full max-w-[48rem] flex-col gap-3 px-4 py-5">
              {past ? (
                <Past run={past} />
              ) : live ? (
                <Live
                  session={live}
                  steps={steps}
                  stages={stages}
                  busy={busy}
                  onSession={(next) => {
                    setSession(next);
                    if (!next) setComposing(true);
                  }}
                  onAct={act}
                  onChanges={() => setChanges(true)}
                  approval={approval}
                  onAnswer={(approve) => {
                    setApproval(null);
                    setChanges(false);
                    void api.answerStep(approve);
                  }}
                  onRevise={(feedback) =>
                    startPlan(
                      project,
                      `${live.goal}\n\nChange requested to the plan "${live.plan?.summary}": ${feedback}`,
                      project.test,
                      project.setup,
                      live.files,
                      live.history,
                    )
                  }
                />
              ) : (
                <div className="m-auto text-center">
                  <h1 className="m-0 mb-1 text-2xl font-semibold">What should we build in {folderName(project.path)}?</h1>
                  <p className="m-0 text-muted-foreground">Questions get an answer. For a change, you approve the plan before anything is written.</p>
                </div>
              )}
              <div ref={end} />
            </div>
          )}
        </div>

        {error && (
          <div className="mx-auto mb-2 flex w-[min(46rem,calc(100%-2rem))] items-start gap-2 rounded-xl border border-error/30 bg-error/10 px-3 py-2 text-sm">
            <span className="min-w-0 flex-1 whitespace-pre-wrap">{error}</span>
            <Button variant="muted" size="sm" onClick={() => setError("")}>
              Dismiss
            </Button>
          </div>
        )}
        {page === "thread" && project && files.length > 0 && !changes && (
          <button
            type="button"
            onClick={() => setChanges(true)}
            className="mx-auto mb-1.5 flex w-[min(46rem,calc(100%-2rem))] items-center gap-2 rounded-lg border bg-card px-3 py-1.5 text-xs hover:bg-accent"
          >
            <FileDiff className="size-3.5 text-muted-foreground" />
            {files.length} {files.length === 1 ? "file" : "files"} changed
            <span className="text-success tabular-nums">+{sum.added}</span>
            <span className="text-error tabular-nums">-{sum.removed}</span>
            <span className="flex-1" />
            <span className="text-muted-foreground">Review changes</span>
          </button>
        )}
        {page === "thread" && project && (
          <Composer
            project={project}
            stages={stages}
            statuses={statuses}
            busy={busy}
            onStages={setStages}
            onError={setError}
            projects={projects}
            permission={permission}
            onPermission={(level) => {
              setPermission(level);
              void api.setPermission(level).catch((e) => setError(String(e)));
            }}
            onProject={openProject}
            onAddProject={addProject}
            onPlan={(p, goal, test, setup, files) => {
              // A message sent under an answer carries the conversation on.
              const chat = live?.plan && !live.plan.tasks.length ? live : null;
              const history = chat
                ? [...chat.history, { message: chat.goal, reply: chat.plan!.answer }]
                : [];
              setComposing(false);
              startPlan(p, goal, test, setup, files, history);
            }}
          />
        )}
      </main>

      {page === "thread" && changes && diff && <DiffPanel diff={diff} onClose={() => setChanges(false)} />}

      <Search
        open={search}
        projects={projects}
        onClose={() => setSearch(false)}
        onRun={(path, run) => {
          setComposing(false);
          openRun(path, run);
        }}
        onProject={openProject}
        onNew={newRun}
        onSettings={openSettings}
      />

      <Dialog open={!!toSetUp} title="Set up git in this folder?" onClose={() => setToSetUp(null)}>
        <p className="text-sm leading-relaxed text-muted-foreground">
          <b className="font-medium break-all text-foreground">{toSetUp}</b> has no git history. PlanForge needs one so
          each run works on a copy and your files stay as they are. It runs <code>git init</code> and saves a first
          commit on this computer. Nothing is uploaded.
        </p>
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={() => setToSetUp(null)}>
            Cancel
          </Button>
          <Button
            variant="primary"
            onClick={() => {
              const folder = toSetUp!;
              setToSetUp(null);
              void add(folder, true);
            }}
          >
            Set up and add
          </Button>
        </div>
      </Dialog>

      <Dialog
        open={updating && !!updater.update}
        title={`PlanForge v${updater.update?.version} is available`}
        onClose={() => setUpdating(false)}
      >
        <pre className="max-h-[45vh] overflow-auto font-sans text-sm leading-relaxed whitespace-pre-wrap">
          {updater.update?.changelog}
        </pre>
        {updater.status && <p className="text-xs text-muted-foreground">{updater.status}</p>}
        <div className="flex items-center justify-end gap-2">
          {busy && <span className="text-xs text-muted-foreground">Wait for the current step to finish.</span>}
          <Button variant="ghost" disabled={updater.installing} onClick={() => setUpdating(false)}>
            Later
          </Button>
          <Button variant="primary" disabled={busy || updater.installing} onClick={updater.install}>
            Update now
          </Button>
        </div>
      </Dialog>
    </div>
  );
}

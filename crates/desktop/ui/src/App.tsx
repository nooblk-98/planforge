import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderPlus, PanelLeft, PanelRight, Play } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useStatuses } from "./agents";
import {
  api,
  type Approval,
  type Chat,
  type PastRun,
  type Permission,
  type Project,
  type ProjectInfo,
  type Stage,
  type Turn,
} from "./api";
import { Composer } from "./Composer";
import { parseDiff } from "./diff";
import { DiffPanel } from "./DiffPanel";
import { Preview, type App as Started } from "./Preview";
import { Projects } from "./Projects";
import { RunPanel } from "./RunPanel";
import { Search } from "./Search";
import { withHeld, type Session } from "./session";
import { Settings, SettingsNav, type Section } from "./Settings";
import { Sidebar } from "./Sidebar";
import { addLine, apply, feedLine, freshSteps, settle, type Line, type RunEvent, type Steps } from "./steps";
import { Live, Past, Publish } from "./Thread";
import { Button, Dialog } from "./ui";
import { useUpdate } from "./update";
import { projectName, titleOf, useTheme } from "./util";

type Page = "thread" | "projects" | "settings";

/** What a finished message came to, so the next one knows. */
function replyOf({ plan, result }: Session) {
  if (!plan) return "That did not finish.";
  if (!plan.tasks.length) return plan.answer;
  if (!result) return `Planned, but not run: ${plan.summary}`;
  const files = parseDiff(result.diff).map((f) => f.name);
  // What the test found is kept, so that "fix it" is enough of an answer.
  const why = result.held && result.tried ? `\n${result.tried.ran ? `The test did not pass: ${result.tried.report}` : result.tried.report}` : "";
  return `Done: ${plan.summary}\nChanged: ${files.join(", ")}${why}`;
}

const branchesOf = ({ branches, result }: Session) => [...new Set([...branches, ...(result ? [result.branch] : [])])];

/** A saved chat as it is put back on screen. */
const chatSession = (path: string, chat: Chat): Session => ({
  path,
  chat: chat.id,
  branches: chat.branches,
  goal: "",
  history: chat.turns,
  files: [],
});

export function App() {
  const [projects, setProjects] = useState<Project[]>([]);
  const [stages, setStages] = useState<Stage[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [page, setPage] = useState<Page>("thread");
  const [section, setSection] = useState<Section>("general");
  const [past, setPast] = useState<PastRun | null>(null);
  const [session, setSession] = useState<Session | null>(null);
  const [steps, setSteps] = useState<Steps>(freshSteps);
  const [feed, setFeed] = useState<Line[]>([]);
  const [applied, setApplied] = useState<string[]>([]);
  const [info, setInfo] = useState<ProjectInfo | null>(null);
  /** What the run on screen has changed so far. */
  const [changed, setChanged] = useState("");
  const [viewing, setViewing] = useState(0);
  const [started, setStarted] = useState<Started | null>(null);
  const [preview, setPreview] = useState(false);
  /** Files that differ in the folder from what Apply would write. */
  const [undoable, setUndoable] = useState<string | null>(null);
  const [clash, setClash] = useState<{ branch: string; files: string[] } | null>(null);
  const [panel, setPanel] = useState(() => localStorage.getItem("panel") !== "hidden");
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
    const stop = listen<RunEvent>("run-event", ({ payload }) => {
      if (payload.type === "changes") return setChanged(payload.diff);
      if (payload.type === "replanned") tasks.current = payload.total;
      setSteps((current) => apply(current, payload, tasks.current));
      const line = feedLine(payload, tasks.current);
      if (!line) return;
      // A rejection belongs to whichever stage was busy: a failed check never reaches review.
      setFeed((current) =>
        addLine(current, payload.type === "rejected" ? { ...line, stage: current.at(-1)?.stage ?? line.stage } : line),
      );
    });
    const stopApprovals = listen<Approval>("approval", ({ payload }) => setApproval(payload));
    const stopLines = listen<string>("app-line", ({ payload }) =>
      setStarted((app) => app && { ...app, log: [...app.log, payload].slice(-300) }),
    );
    const stopUrls = listen<string>("app-url", ({ payload }) => setStarted((app) => app && { ...app, url: payload }));
    api.permission().then(setPermission, () => {});
    return () => {
      void stop.then((unlisten) => unlisten());
      void stopApprovals.then((unlisten) => unlisten());
      void stopLines.then((unlisten) => unlisten());
      void stopUrls.then((unlisten) => unlisten());
    };
  }, [refresh]);

  /** Starts the project and shows it beside the chat. */
  const startApp = async (path: string, command: string) => {
    setPreview(true);
    setChanges(false);
    setStarted({ path, command, ran: null, url: null, log: [], running: true, copy: false, error: "", reload: 0 });
    try {
      const { command: ran, copy } = await api.runApp(path, command);
      setStarted((app) => app && { ...app, ran, copy });
    } catch (e) {
      setStarted((app) => app && { ...app, running: false, error: String(e) });
    }
  };
  const runCommandOf = (path: string) =>
    started?.path === path ? started.command : (projects.find((p) => p.path === path)?.run ?? "");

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
    followUp: boolean,
    chat: { chat: string; branches: string[] },
    pending?: string,
  ) => {
    tasks.current = 0;
    setSteps(freshSteps());
    setFeed([]);
    setChanged("");
    const asked = { path: project.path, goal, history, files, pending, ...chat };
    setSession(asked);
    setPast(null);
    setChanges(false);
    void act(async () => {
      const plan = await api.plan(project.path, goal, test, setup, history, files, followUp);
      tasks.current = plan.tasks.length;
      setSession({ ...asked, plan });
      // "Run it" needs no plan to approve, except when every step is to be asked about.
      if (plan.action === "run" && permission !== "manual") await startApp(project.path, runCommandOf(project.path));
      if (plan.action === "test" && permission !== "manual") {
        setSession({ ...asked, plan, tried: await api.testProject() });
        return;
      }
      if (permission !== "uninterrupted" || !plan.tasks.length) return;
      const approved = { ...asked, plan, approved: true };
      setSession(approved);
      const result = withHeld(await api.execute(), asked.pending);
      setSession({ ...approved, result });
      // Writing the pull request sends nothing. Pushing it still takes a click.
      if (result.canPublish) setSession({ ...approved, result, draft: await api.draft() });
    });
  };

  useEffect(() => localStorage.setItem("sidebar", sidebar ? "shown" : "hidden"), [sidebar]);

  useEffect(() => localStorage.setItem("panel", panel ? "shown" : "hidden"), [panel]);

  // The folder's branch and uncommitted changes, read again after anything that may change them.
  const readInfo = useCallback(() => {
    if (!selected) return setInfo(null);
    api.projectInfo(selected).then(setInfo, () => setInfo(null));
  }, [selected]);
  useEffect(readInfo, [readInfo, busy, past]);

  const applyBranch = (branch: string, keep?: "mine" | "runs") => {
    if (!selected) return;
    void act(async () => {
      const files = await api.applyRun(selected, branch, keep);
      if (files.length) setClash({ branch, files });
      else {
        setApplied((current) => [...current, branch]);
        setUndoable(branch);
      }
      readInfo();
    });
  };
  const undo = (branch: string) =>
    void act(async () => {
      await api.undoRun(branch);
      setApplied((current) => current.filter((b) => b !== branch));
      setUndoable(null);
      readInfo();
    });
  // A finished run goes straight onto the branch that is checked out. Undo takes it back.
  // One that did not pass its test waits for the user.
  const added = useRef(new Set<string>());
  useEffect(() => {
    const branch = session?.result?.branch;
    if (!branch || busy || session.path !== selected || added.current.has(branch) || session.result?.held) return;
    added.current.add(branch);
    applyBranch(branch);
  }, [session?.result?.branch, busy, selected]);
  const commit = (message: string) => {
    if (selected) void act(() => api.commitFolder(selected, message));
  };
  const openFolder = () => {
    if (selected) void api.openFolder(selected).catch((e) => setError(String(e)));
  };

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
  const openChat = (path: string, chat: Chat) => {
    setSelected(path);
    setPast(null);
    setPage("thread");
    if (session?.chat !== chat.id || session?.path !== path) {
      // The step on screen writes into its own chat until it ends.
      if (busy) return setError("Wait for this step to finish, or press Stop, before opening another chat.");
      setSession(chatSession(path, chat));
      setSteps(freshSteps());
      setFeed([]);
      setChanged("");
    }
    setComposing(false);
  };

  // Every message is kept with its chat.
  useEffect(() => {
    if (!session?.goal) return;
    const turns = [...session.history, { message: session.goal, reply: replyOf(session) }];
    api
      .saveChat(session.path, { id: session.chat, turns, branches: branchesOf(session) })
      .then(refresh)
      .catch((e) => setError(String(e)));
  }, [session?.chat, session?.goal, session?.plan, session?.result]);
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

  // Follows the work as it comes in, unless the user has scrolled up to read.
  useEffect(() => {
    const view = end.current?.closest(".overflow-y-auto");
    if (view && view.scrollHeight - view.scrollTop - view.clientHeight < 240) end.current?.scrollIntoView({ block: "end" });
  }, [feed, session?.result, session?.plan]);
  // Approving a plan jumps to where the work shows.
  useEffect(() => {
    if (session?.approved) end.current?.scrollIntoView({ block: "end" });
  }, [session?.approved]);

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
  const diff = approval?.diff ?? live?.result?.diff ?? (live && changed ? changed : undefined);
  // What the Merge button would merge: the run on screen, or the last one of this chat.
  const branch = past ? (past.outcome === "passed" ? past.branch : undefined) : (live?.result?.branch ?? live?.pending);
  const files = useMemo(() => (diff ? parseDiff(diff) : []), [diff]);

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
          onChat={openChat}
          onChanged={() => void refresh().catch((e) => setError(String(e)))}
          onError={setError}
          onNewIn={(path) => {
            openProject(path);
            setComposing(true);
          }}
          onCloseChat={() => {
            setSession(null);
            setComposing(true);
          }}
          onDeleted={(branch) => setPast((current) => (current?.branch === branch ? null : current))}
          onChatDeleted={(id) => {
            if (session?.chat !== id) return;
            setSession(null);
            setComposing(true);
          }}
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
              {projectName(project)}
            </span>
            <span className="flex-1" />
            <Button
              variant="ghost"
              size="sm"
              title="Start this project and see it here"
              onClick={() => {
                if (started?.path === project.path && started.running) setPreview(!preview);
                else void startApp(project.path, runCommandOf(project.path));
              }}
            >
              <Play /> Run app
            </Button>
            <Button
              variant="muted"
              size="icon"
              title="Show or hide the run panel"
              onClick={() => {
                setChanges(false);
                setPreview(false);
                setPanel(changes || preview || !panel);
              }}
            >
              <PanelRight />
            </Button>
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
                  feed={feed}
                  busy={busy}
                  applied={applied}
                  current={info?.branch ?? null}
                  onApply={applyBranch}
                  onCommit={() => commit(live.goal.length < 60 ? live.goal : "Update")}
                  onRun={() => void startApp(project.path, runCommandOf(project.path))}
                  onShowPanel={() => {
                    setPanel(true);
                    setChanges(false);
                    setPreview(false);
                  }}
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
                      !!live.pending,
                      { chat: live.chat, branches: live.branches },
                      live.pending,
                    )
                  }
                />
              ) : (
                <div className="m-auto text-center">
                  <h1 className="m-0 mb-1 text-2xl font-semibold">What should we build in {projectName(project)}?</h1>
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
        {page === "thread" && project && (
          <Composer
            project={project}
            stages={stages}
            statuses={statuses}
            busy={busy}
            onStages={setStages}
            onError={setError}
            onSkills={() => {
              setSection("skills");
              openSettings();
            }}
            projects={projects}
            permission={permission}
            onPermission={(level) => {
              setPermission(level);
              void api.setPermission(level).catch((e) => setError(String(e)));
            }}
            onProject={openProject}
            onAddProject={addProject}
            onSwitched={readInfo}
            onPlan={(p, goal, test, setup, files) => {
              // A message carries on the chat that is open, or the one a past run belongs to.
              // Only New starts another.
              let chat = live && p.path === live.path ? live : null;
              if (past && p.path === selected) {
                const owner = p.chats.find((c) => c.branches.includes(past.branch));
                chat = owner
                  ? chatSession(p.path, owner)
                  : chatSession(p.path, {
                      id: past.branch.split("/")[1] ?? String(Date.now()),
                      turns: [{ message: past.goal, reply: past.plan.summary }],
                      branches: [past.branch],
                    });
              }
              const history = chat
                ? [...chat.history, ...(chat.goal ? [{ message: chat.goal, reply: replyOf(chat) }] : [])]
                : [];
              const last = chat?.result?.branch ?? chat?.pending;
              const pending = last && applied.includes(last) ? undefined : last;
              const same = { chat: chat?.chat ?? String(Date.now()), branches: chat ? branchesOf(chat) : [] };
              setComposing(false);
              startPlan(p, goal, test, setup, files, history, !!pending, same, pending);
            }}
          />
        )}
      </main>

      {page === "thread" && project && changes && diff && (
        <DiffPanel key={viewing} diff={diff} first={viewing} onClose={() => setChanges(false)} />
      )}
      {page === "thread" && project && preview && !(changes && diff) && started?.path === project.path && (
        <Preview
          app={started}
          onCommand={(command) => setStarted({ ...started, command })}
          onStart={() => void startApp(project.path, started.command)}
          onStop={() => {
            void api.stopApp();
            setStarted({ ...started, running: false, url: null });
          }}
          onReload={() => setStarted({ ...started, reload: started.reload + 1 })}
          onBrowser={(url) => void api.openApp(url).catch((e) => setError(String(e)))}
          onClose={() => setPreview(false)}
        />
      )}
      {page === "thread" && project && panel && !(changes && diff) && !(preview && started?.path === project.path) && (
        <RunPanel
          steps={live?.goal ? steps : null}
          stages={stages}
          statuses={statuses}
          busy={busy}
          branch={branch}
          applied={!!branch && applied.includes(branch)}
          onUndo={branch && branch === undoable ? () => undo(branch) : undefined}
          info={info}
          files={files}
          onApply={applyBranch}
          onCommit={commit}
          onChanges={(file) => {
            setViewing(file);
            setChanges(true);
          }}
          onOpenFolder={openFolder}
          onRun={() => void startApp(project.path, runCommandOf(project.path))}
          publish={
            live?.result && (
              <Publish
                session={live}
                result={live.result}
                busy={busy}
                applied={applied}
                current={info?.branch ?? null}
                plain={!!info?.plain}
                onSession={setSession}
                onAct={act}
              />
            )
          }
        />
      )}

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

      <Dialog open={!!clash} title="These files differ in your folder" onClose={() => setClash(null)}>
        <ul className="m-0 max-h-40 overflow-auto pl-5 font-mono text-xs leading-6">
          {clash?.files.map((file) => <li key={file}>{file}</li>)}
        </ul>
        <p className="text-sm leading-relaxed text-muted-foreground">
          Your folder has its own version of these. Choose which to keep. Everything else from the run is applied either
          way, and nothing of yours is lost: replaced files stay in PlanForge's backup or your folder's history.
        </p>
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={() => setClash(null)}>
            Cancel
          </Button>
          {(["mine", "runs"] as const).map((keep) => (
            <Button
              key={keep}
              variant={keep === "runs" ? "primary" : "ghost"}
              disabled={busy}
              onClick={() => {
                const { branch } = clash!;
                setClash(null);
                applyBranch(branch, keep);
              }}
            >
              {keep === "runs" ? "Use the run's version" : "Keep mine"}
            </Button>
          ))}
        </div>
      </Dialog>

      <Dialog open={!!toSetUp} title="Make the first commit?" onClose={() => setToSetUp(null)}>
        <p className="text-sm leading-relaxed text-muted-foreground">
          <b className="font-medium break-all text-foreground">{toSetUp}</b> is a git repository with no commit yet.
          Each run works on a copy, which needs one commit of what is there now. It stays on this computer.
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
            Commit and add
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

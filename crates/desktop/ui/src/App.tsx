import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { ChevronRight, FolderPlus, PanelLeft, PanelRight, Play } from "lucide-react";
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
import { Markdown } from "./Markdown";
import { RunPanel } from "./RunPanel";
import { Search } from "./Search";
import { goesOn, isStop, standing, withHeld, type Queued, type Session } from "./session";
import { Settings, SettingsNav, type Section } from "./Settings";
import { SidePanel, type Side } from "./SidePanel";
import { Sidebar } from "./Sidebar";
import { addLine, apply, ask, feedLine, freshSteps, settle, type Line, type RunEvent, type Steps } from "./steps";
import { Live, Past, Publish } from "./Thread";
import { Badge, Button, Dialog, Logo } from "./ui";
import { useUpdate } from "./update";
import { chatTitle, notifies, projectName, titleOf, UNFINISHED, useNarrow, useTheme } from "./util";

type Page = "thread" | "projects" | "settings";

/** What a finished message came to, so the next one knows. */
function replyOf({ plan, result, failed }: Session) {
  if (failed) return `${UNFINISHED}${failed}`;
  if (!plan) return "That did not finish.";
  if (!plan.tasks.length) return plan.answer;
  if (!result) return `Planned, but not run: ${plan.summary}`;
  const files = parseDiff(result.diff).map((f) => f.name);
  // What the test found is kept, so that "fix it" is enough of an answer.
  const why =
    result.held && result.tried
      ? `\n${result.tried.ran ? `The test did not pass: ${result.tried.report}` : result.tried.report}`
      : "";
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

/** A failure already shown in its chat, so it needs no message below. */
class Told extends Error {}

/** Something to begin with, for an empty chat. */
const STARTERS = [
  "Explain how this project is put together",
  "Look for bugs and tell me what you find",
  "Add tests for the parts that have none",
];

/** What Windows says when a chat stops working and the user is in another window. */
const NEWS = {
  approval: "A task is ready. It needs your approval.",
  plan: "The plan is ready. It needs your approval.",
  answer: "Answered.",
  added: "Done, and added to your folder.",
  waiting: "Done, but not added to your folder. Open it to decide.",
  failed: "The run did not finish.",
};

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
  /** Files that differ in the folder from what Apply would write. */
  const [undoable, setUndoable] = useState<string | null>(null);
  const [clash, setClash] = useState<{ path: string; branch: string; files: string[] } | null>(null);
  const [panel, setPanel] = useState(() => localStorage.getItem("panel") !== "hidden");
  // In a narrow window the panel lies over the chat, so it opens only when asked for.
  const narrow = useNarrow();
  const [drawer, setDrawer] = useState(false);
  const panelShown = narrow ? drawer : panel;
  const showPanel = (shown: boolean) => (narrow ? setDrawer(shown) : setPanel(shown));
  const openSide = (next: Side) => {
    setSide(next);
    showPanel(true);
  };
  useEffect(() => setDrawer(false), [narrow]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [search, setSearch] = useState(false);
  const [side, setSide] = useState<Side>("run");
  const [queue, setQueue] = useState<Queued[]>([]);
  /** The changes of an earlier run, read back from its branch. */
  const [saved, setSaved] = useState<{ branch: string; diff: string; there: boolean } | null>(null);
  const [updating, setUpdating] = useState(false);
  const [sidebar, setSidebar] = useState(() => localStorage.getItem("sidebar") !== "hidden");
  const [toSetUp, setToSetUp] = useState<string | null>(null);
  const [theme, setTheme] = useTheme();
  const { statuses, refresh: refreshStatuses } = useStatuses();
  const updater = useUpdate();
  const [permission, setPermission] = useState<Permission>("auto");
  const [approval, setApproval] = useState<Approval | null>(null);
  const tasks = useRef(0);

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
    const stopApprovals = listen<Approval>("approval", ({ payload }) => {
      setApproval(payload);
      setSteps((current) => ask(current));
    });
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
    openSide("preview");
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
      if (!(e instanceof Told)) setError(String(e));
    } finally {
      setBusy(false);
      setApproval(null);
      await refresh().catch(() => {});
    }
  };

  /** Work of one chat. Why it failed is kept there. */
  const actIn = (asked: Session, work: () => Promise<void>) =>
    act(async () => {
      try {
        await work();
      } catch (e) {
        setSession((current) => (current?.chat === asked.chat ? { ...current, failed: String(e) } : current));
        throw new Told();
      }
    });

  const executePlan = async (planned: Session) => {
    const approved = { ...planned, approved: true, failed: undefined };
    setSession(approved);
    const result = withHeld(await api.execute(), planned.pending);
    setSession({ ...approved, result });
    return { ...approved, result };
  };

  const startPlan = (
    project: Project,
    goal: string,
    files: string[],
    history: Turn[],
    chat: { chat: string; branches: string[]; last?: Session["last"] },
    pending?: string,
  ) => {
    tasks.current = 0;
    setSteps(freshSteps());
    setFeed([]);
    setChanged("");
    const asked: Session = { path: project.path, goal, history, files, pending, ...chat };
    setSession(asked);
    void actIn(asked, async () => {
      const plan = await api.plan(project.path, goal, project.test, project.setup, history, files, !!pending);
      tasks.current = plan.tasks.length;
      setSession({ ...asked, plan });
      // "Run it" needs no plan to approve, except when every step is to be asked about.
      if (plan.action === "run" && permission !== "manual") await startApp(project.path, runCommandOf(project.path));
      if (plan.action === "test" && permission !== "manual") {
        setSession({ ...asked, plan, tried: await api.testProject() });
        return;
      }
      if (permission !== "uninterrupted" || !plan.tasks.length) return;
      const done = await executePlan({ ...asked, plan });
      // Writing the pull request sends nothing. Pushing it still takes a click.
      if (!done.result.canPublish) return;
      await api.draft().then(
        (draft) => setSession({ ...done, draft }),
        (e) => setError(String(e)),
      );
    });
  };

  /** Sends a message in a chat, or in a new one. */
  const send = (to: Project, chat: Session | null, goal: string, files: string[]) => {
    const history = chat ? [...chat.history, ...(chat.goal ? [{ message: chat.goal, reply: replyOf(chat) }] : [])] : [];
    const last = chat?.result?.branch ?? chat?.pending;
    const pending = last && applied.includes(last) ? undefined : last;
    const same = {
      chat: chat?.chat ?? String(Date.now()),
      branches: chat ? branchesOf(chat) : [],
      last: chat?.result ?? chat?.last,
    };
    startPlan(to, goal, files, history, same, pending);
  };

  useEffect(() => localStorage.setItem("sidebar", sidebar ? "shown" : "hidden"), [sidebar]);

  useEffect(() => localStorage.setItem("panel", panel ? "shown" : "hidden"), [panel]);

  // The folder's branch and uncommitted changes, read again after anything that may change
  // them, which includes the user coming back from an editor or a terminal.
  const asks = useRef(0);
  const readInfo = useCallback(() => {
    const ask = ++asks.current;
    const answer = (next: ProjectInfo | null) => ask === asks.current && setInfo(next);
    if (!selected) return void answer(null);
    api.projectInfo(selected).then(answer, () => answer(null));
  }, [selected]);
  // Never another project's branch while this one's is being read.
  useEffect(() => setInfo(null), [selected]);
  useEffect(() => {
    window.addEventListener("focus", readInfo);
    return () => window.removeEventListener("focus", readInfo);
  }, [readInfo]);

  const switchBranch = async (branch: string) => {
    if (!selected) return;
    await api.switchBranch(selected, branch).then(
      () => setError(""),
      (e) => setError(String(e)),
    );
    readInfo();
  };

  const applyBranch = (path: string, branch: string, keep?: "mine" | "runs") =>
    void act(async () => {
      const files = await api.applyRun(path, branch, keep);
      if (files.length) setClash({ path, branch, files });
      else {
        setApplied((current) => [...current, branch]);
        setUndoable(branch);
      }
    });
  const undo = (branch: string) =>
    void act(async () => {
      await api.undoRun(branch);
      setApplied((current) => current.filter((b) => b !== branch));
      setUndoable(null);
    });
  // A finished run goes straight onto the branch that is checked out. Undo takes it back.
  // One that did not pass its test waits for the user.
  const added = useRef(new Set<string>());
  useEffect(() => {
    const branch = session?.result?.branch;
    if (!branch || busy || added.current.has(branch) || session.result?.held) return;
    added.current.add(branch);
    applyBranch(session.path, branch);
  }, [session?.result?.branch, busy]);

  // The next message goes out once the run before it is over and in the folder.
  const waiting = session ? queue.filter((q) => q.path === session.path && q.chat === session.chat) : [];
  const follows = !busy && !!session && waiting.length > 0 && goesOn(session, applied);
  const sendNext = () => {
    const next = waiting[0];
    const to = projects.find((p) => p.path === next?.path);
    if (!next || !to || busy) return;
    setQueue((all) => all.filter((q) => q.id !== next.id));
    send(to, session, next.goal, next.files);
  };
  useEffect(() => {
    if (follows) sendNext();
  }, [follows]);

  const commit = async (message: string) => {
    let done = false;
    if (selected)
      await act(async () => {
        await api.commitFolder(selected, message);
        done = true;
      });
    return done;
  };
  const openFolder = () => {
    if (selected) void api.openFolder(selected).catch((e) => setError(String(e)));
  };

  const [composing, setComposing] = useState(true);
  const [starter, setStarter] = useState<{ text: string } | null>(null);
  /** Shows something else in the middle. What went wrong before stays behind. */
  const go = (to: { path?: string; past?: PastRun | null; composing: boolean }) => {
    if (to.path) setSelected(to.path);
    setPast(to.past ?? null);
    setComposing(to.composing);
    setPage("thread");
    setSide("run");
    setDrawer(false);
    setStarter(null);
    setError("");
    atEnd.current = true;
  };
  const newChat = (path?: string) => go({ path, composing: true });
  const openProject = (path: string) =>
    path === selected ? setPage("thread") : go({ path, composing: session?.path !== path });
  const openRun = (path: string, run: PastRun | null) => go({ path, past: run, composing: false });
  const openChat = (path: string, chat: Chat) => {
    if (session?.chat !== chat.id || session?.path !== path) {
      // The step on screen writes into its own chat until it ends.
      if (busy) return setError("Wait for this step to finish, or press Stop, before opening another chat.");
      setSession(chatSession(path, chat));
      setSteps(freshSteps());
      setFeed([]);
      setChanged("");
    }
    go({ path, composing: false });
  };
  useEffect(readInfo, [readInfo, busy, past, composing]);

  // Every message is kept with its chat.
  useEffect(() => {
    if (!session?.goal) return;
    const turns = [...session.history, { message: session.goal, reply: replyOf(session) }];
    api
      .saveChat(session.path, { id: session.chat, turns, branches: branchesOf(session) })
      .then(refresh)
      .catch((e) => setError(String(e)));
  }, [session?.chat, session?.goal, session?.plan, session?.result, session?.failed]);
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

  // Stays at the end of the chat as it grows or the window changes, unless the user has
  // scrolled up to read.
  const view = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const atEnd = useRef(true);
  const lastTop = useRef(0);
  const toEnd = () => {
    if (view.current && atEnd.current) view.current.scrollTop = view.current.scrollHeight;
  };
  useEffect(() => {
    if (!view.current || !content.current) return;
    const watcher = new ResizeObserver(toEnd);
    watcher.observe(view.current);
    watcher.observe(content.current);
    return () => watcher.disconnect();
  }, [!!selected]);
  // Something new to answer, or the start of the work, is worth jumping to.
  useEffect(() => {
    atEnd.current = true;
    toEnd();
  }, [session?.goal, session?.history, session?.approved, approval]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const command = e.ctrlKey || e.metaKey;
      if (command && e.key === "k") setSearch(true);
      else if (command && e.key === "n") newChat();
      else if (command && e.key === "b") setSidebar((shown) => !shown);
      else if (command && e.key === "j") showPanel(!panelShown);
      else if (command && e.key === ",") openSettings();
      else if (e.key === "Escape") {
        // An open menu or dialog closes first, by itself.
        if (e.defaultPrevented || document.querySelector('[role="dialog"], [role="menu"]')) return;
        if (page !== "thread") setPage("thread");
        else if (narrow && drawer) setDrawer(false);
        else if (side !== "run") setSide("run");
        else return;
      } else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [page, side, narrow, drawer, panel]);

  const project = projects.find((p) => p.path === selected) ?? null;
  // The run on screen belongs to one project; "New" shows an empty thread instead.
  const live = !past && !composing && session?.path === selected ? session : null;
  // What the right side shows as finished. A question leaves the run before it there.
  const answered = !!live?.plan && !live.plan.tasks.length && live.plan.action !== "test";
  const result = live?.result ?? (answered ? live.last : undefined);
  // An earlier run on screen, or the last one of a chat that was opened again.
  const earlier = past?.branch ?? (live && !live.goal ? live.branches.at(-1) : undefined);
  useEffect(() => {
    setSaved(null);
    if (!earlier || !selected) return;
    let current = true;
    api.runDiff(selected, earlier).then(
      ({ diff, added, kept }) => {
        if (!current) return;
        setSaved({ branch: earlier, diff, there: added || kept });
        if (added) setApplied((all) => (all.includes(earlier) ? all : [...all, earlier]));
      },
      () => {}, // A run without a record has nothing to show.
    );
    return () => void (current = false);
  }, [earlier, selected]);
  const diff = earlier
    ? saved?.diff
    : ((live && approval?.diff) ?? result?.diff ?? (live && changed ? changed : undefined));
  // What the Merge button would merge: the run on screen, or the last one of this chat.
  const read = saved?.branch === earlier && saved?.there ? earlier : undefined;
  const branch = past ? (past.outcome === "passed" ? read : undefined) : (result?.branch ?? live?.pending ?? read);
  const files = useMemo(() => (diff ? parseDiff(diff) : []), [diff]);

  const chatName = (at: Session) => {
    const kept = projects.find((p) => p.path === at.path)?.chats.find((c) => c.id === at.chat);
    return kept ? chatTitle(kept) : titleOf(at.history[0]?.message ?? at.goal);
  };
  const now = { busy, asking: !!approval, applied };
  const stands = session?.goal ? standing(session, now) : null;
  const title = past ? past.title || titleOf(past.goal) : live ? chatName(live) : "New chat";
  const running = busy && !!live;
  const draftKey = past ? past.branch : live ? `${live.path} ${live.chat}` : `new ${selected}`;

  // Told by Windows when the chat needs the user or ends, if they are in another window.
  const news = ((): keyof typeof NEWS | null => {
    if (!session?.goal) return null;
    if (approval) return "approval";
    const { plan, result, failed } = session;
    const adding = result && !result.held && !added.current.has(result.branch);
    if (busy || follows || adding) return null;
    if (failed) return isStop(failed) ? null : "failed";
    if (result) return applied.includes(result.branch) ? "added" : "waiting";
    return !plan ? null : plan.tasks.length ? "plan" : "answer";
  })();
  const told = useRef("");
  useEffect(() => {
    if (!news || !session) return;
    const key = [session.chat, session.history.length, news, approval?.task, approval?.diff.length].join(" ");
    if (told.current === key) return;
    told.current = key;
    if (!document.hasFocus() && notifies()) void api.notify(chatName(session), NEWS[news]).catch(() => {});
  }, [news, approval, session?.chat, session?.history]);

  const here = started?.path === selected ? started : null;
  const tabs: { id: Side; label: string }[] = [
    { id: "run", label: "Run" },
    ...(files.length ? [{ id: "changes" as const, label: `Changes ${files.length}` }] : []),
    ...(here ? [{ id: "preview" as const, label: "Preview" }] : []),
  ];
  const shownSide = tabs.some((t) => t.id === side) ? side : "run";
  const seeChanges = (file: number) => {
    setViewing(file);
    openSide("changes");
  };

  return (
    <div className="relative flex h-screen overflow-hidden">
      {page === "settings" ? (
        <SettingsNav section={section} onSection={setSection} onBack={() => setPage("thread")} />
      ) : !sidebar ? null : (
        <Sidebar
          projects={projects}
          selected={selected}
          page={composing && !past && page === "thread" ? "new" : page}
          session={session}
          past={past}
          tone={stands?.tone}
          updater={updater}
          onNew={() => newChat()}
          onSearch={() => setSearch(true)}
          onProjects={() => setPage("projects")}
          onSettings={openSettings}
          onProject={openProject}
          onRun={openRun}
          onUpdate={() => setUpdating(true)}
          onChat={openChat}
          onChanged={() => void refresh().catch((e) => setError(String(e)))}
          onError={setError}
          onNewIn={newChat}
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
          <header className="@container flex h-13 shrink-0 items-center gap-2 border-b px-3">
            <Button variant="muted" size="icon" title="Sidebar (Ctrl B)" onClick={() => setSidebar(!sidebar)}>
              <PanelLeft />
            </Button>
            <span
              className="hidden max-w-40 shrink-0 truncate text-sm text-muted-foreground @2xl:block"
              title={project.path}
            >
              {projectName(project)}
            </span>
            <ChevronRight className="hidden size-3.5 shrink-0 text-muted-foreground/60 @2xl:block" />
            <h2 className="m-0 min-w-0 truncate text-sm font-semibold" title={title}>
              {title}
            </h2>
            {live && stands && <Badge tone={stands.tone}>{stands.label}</Badge>}
            <span className="flex-1" />
            <Button
              variant="ghost"
              size="sm"
              title="Start this project and see it here"
              onClick={() =>
                here?.running ? openSide("preview") : void startApp(project.path, runCommandOf(project.path))
              }
            >
              <Play /> {here?.running ? "Show app" : "Run app"}
            </Button>
            <Button variant="muted" size="icon" title="Right panel (Ctrl J)" onClick={() => showPanel(!panelShown)}>
              <PanelRight />
            </Button>
          </header>
        )}

        {page !== "thread" && (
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
          </div>
        )}
        {/* Hidden, not removed, behind the other pages, so the chat keeps its place. */}
        <div
          ref={view}
          onScroll={({ currentTarget: at }) => {
            if (!at.clientHeight) return;
            // Growing below is not the user scrolling away; only moving up is.
            if (at.scrollHeight - at.scrollTop - at.clientHeight < 80) atEnd.current = true;
            else if (at.scrollTop < lastTop.current) atEnd.current = false;
            lastTop.current = at.scrollTop;
          }}
          className={
            page === "thread" ? "min-h-0 flex-1 overflow-y-auto [scrollbar-gutter:stable_both-edges]" : "hidden"
          }
        >
          {!project && (
            <div className="flex h-full flex-col items-center justify-center gap-3 text-center">
              <Logo className="mb-1 size-16" />
              <h1 className="m-0 text-2xl font-semibold">Ask anything, or describe a change.</h1>
              <p className="m-0 text-muted-foreground">Add a folder with your code to start.</p>
              <Button variant="primary" onClick={addProject}>
                <FolderPlus /> Add project
              </Button>
            </div>
          )}
          {project && (
            <div
              ref={content}
              className="timeline mx-auto flex min-h-full w-full max-w-[48rem] flex-col gap-3 px-4 py-5"
            >
              {past ? (
                <Past run={past} onChanges={files.length ? () => seeChanges(0) : undefined} />
              ) : live ? (
                <Live
                  session={live}
                  feed={feed}
                  busy={busy}
                  applied={applied}
                  current={info?.branch ?? null}
                  onApply={(branch) => applyBranch(live.path, branch)}
                  onCommit={() => void commit(live.goal.length < 60 ? live.goal : "Update")}
                  onRun={() => void startApp(project.path, runCommandOf(project.path))}
                  onShowPanel={() => openSide("run")}
                  onExecute={() => void actIn(live, async () => void (await executePlan(live)))}
                  onSession={(next) => {
                    setSession(next);
                    if (!next) setComposing(true);
                  }}
                  onAct={act}
                  onChanges={() => seeChanges(0)}
                  approval={approval}
                  onAnswer={(approve) => {
                    setApproval(null);
                    setSide("run");
                    void api.answerStep(approve);
                  }}
                  onRevise={(feedback) =>
                    startPlan(
                      project,
                      `${live.goal}\n\nChange requested to the plan "${live.plan?.summary}": ${feedback}`,
                      live.files,
                      live.history,
                      { chat: live.chat, branches: live.branches, last: live.last },
                      live.pending,
                    )
                  }
                />
              ) : (
                <div className="m-auto flex flex-col items-center text-center">
                  <Logo className="mb-4 size-12" />
                  <h1 className="m-0 mb-1 text-2xl font-semibold">What should we build in {projectName(project)}?</h1>
                  <p className="m-0 text-muted-foreground">
                    Questions get an answer.{" "}
                    {permission === "uninterrupted"
                      ? "A change is planned, built, tested and added to your folder without asking."
                      : "For a change, you approve the plan before anything is written."}
                  </p>
                  <div className="mt-5 flex flex-wrap justify-center gap-2">
                    {STARTERS.map((text) => (
                      <Button
                        key={text}
                        size="sm"
                        className="h-8 px-3 font-normal"
                        onClick={() => setStarter({ text })}
                      >
                        {text}
                      </Button>
                    ))}
                  </div>
                </div>
              )}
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
            key={draftKey}
            draftKey={draftKey}
            busy={busy}
            running={running}
            elsewhere={
              busy && session && !live ? { title: chatName(session), open: () => openRun(session.path, null) } : null
            }
            info={info}
            starter={starter}
            queue={live ? waiting : []}
            paused={!busy && !follows}
            onUnqueue={(id) => setQueue((all) => all.filter((q) => q.id !== id))}
            onSendNow={sendNext}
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
            onSwitch={(branch) => void switchBranch(branch)}
            onSend={(p, goal, files) => {
              if (busy) {
                if (live)
                  setQueue((all) => [...all, { id: Date.now(), path: live.path, chat: live.chat, goal, files }]);
                return;
              }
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
              go({ composing: false });
              send(p, chat, goal, files);
            }}
          />
        )}
      </main>

      {page === "thread" && project && panelShown && (
        <SidePanel side={shownSide} tabs={tabs} over={narrow} onSide={setSide} onClose={() => showPanel(false)}>
          {shownSide === "changes" && <DiffPanel key={`${viewing} ${draftKey}`} files={files} first={viewing} />}
          {shownSide === "preview" && here && (
            <Preview
              app={here}
              onCommand={(command) => setStarted({ ...here, command })}
              onStart={() => void startApp(project.path, here.command)}
              onStop={() => {
                void api.stopApp();
                setStarted({ ...here, running: false, url: null });
              }}
              onReload={() => setStarted({ ...here, reload: here.reload + 1 })}
              onBrowser={(url) => void api.openApp(url).catch((e) => setError(String(e)))}
            />
          )}
          {shownSide === "run" && (
            <RunPanel
              key={project.path}
              // A question has no stages to follow.
              steps={live?.goal && !(live.plan && !live.plan.tasks.length && !running) ? steps : null}
              direct={!!live?.plan?.direct}
              running={running}
              held={!!result?.held}
              stages={stages}
              statuses={statuses}
              busy={busy}
              branch={branch}
              applied={!!branch && applied.includes(branch)}
              onUndo={branch && branch === undoable ? () => undo(branch) : undefined}
              info={info}
              files={files}
              onApply={(branch) => applyBranch(project.path, branch)}
              onCommit={commit}
              onChanges={seeChanges}
              onOpenFolder={openFolder}
              onRun={() => void startApp(project.path, runCommandOf(project.path))}
              publish={
                live &&
                result && (
                  <Publish
                    session={live}
                    result={result}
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
        </SidePanel>
      )}

      <Search
        open={search}
        projects={projects}
        onClose={() => setSearch(false)}
        onRun={openRun}
        onChat={openChat}
        onProject={openProject}
        onNew={() => newChat()}
        onSettings={openSettings}
      />

      <Dialog open={!!clash} title="These files differ in your folder" onClose={() => setClash(null)}>
        <ul className="m-0 max-h-40 overflow-auto pl-5 font-mono text-xs leading-6">
          {clash?.files.map((file) => (
            <li key={file}>{file}</li>
          ))}
        </ul>
        <p className="text-sm leading-relaxed text-muted-foreground">
          Your folder has its own version of these. Choose which to keep. Everything else from the run is applied either
          way, and nothing of yours is lost: replaced files stay in XForge's backup or your folder's history.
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
                const { path, branch } = clash!;
                setClash(null);
                applyBranch(path, branch, keep);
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
        title={`XForge v${updater.update?.version} is available`}
        onClose={() => setUpdating(false)}
      >
        <div className="max-h-[45vh] overflow-auto text-sm leading-relaxed">
          <Markdown text={updater.update?.changelog ?? ""} breaks={false} />
        </div>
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

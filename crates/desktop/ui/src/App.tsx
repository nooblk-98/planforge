import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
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
  type StepAnswer,
  type Turn,
} from "./api";
import { Composer } from "./Composer";
import { parseDiff } from "./diff";
import { asMessage, DiffPanel, type Note } from "./DiffPanel";
import { Keeper } from "./Keeper";
import { Preview, type App as Started } from "./Preview";
import { Projects } from "./Projects";
import { Markdown } from "./Markdown";
import { RunPanel } from "./RunPanel";
import { Search } from "./Search";
import { follows, nothingYet, queueOf, standing, takeEvent, type Queued, type Session, type Work } from "./session";
import { Settings, SettingsNav, type Section } from "./Settings";
import { SidePanel, type Side } from "./SidePanel";
import { Sidebar } from "./Sidebar";
import { ask, settle, type RunEvent } from "./steps";
import { Live, Past, Publish } from "./Thread";
import { Badge, Button, Dialog, Logo, type Tone } from "./ui";
import { useUpdate } from "./update";
import { chatTitle, projectName, titleOf, UNFINISHED, useNarrow, useTheme } from "./util";

/** A run that waits for the user to choose whose version of some files to keep. */
type Clash = { path: string; branch: string; chat?: string; files: string[] };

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
      ? `\n${result.tried.ran ? `The test did not pass: ${result.tried.report}` : `The test could not run: ${result.tried.report}`}`
      : "";
  return `Done: ${plan.summary}\nChanged: ${files.join(", ")}${why}`;
}

const branchesOf = ({ branches, branch }: Session) => [...new Set([...branches, ...(branch ? [branch] : [])])];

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

export function App() {
  const [projects, setProjects] = useState<Project[]>([]);
  const [stages, setStages] = useState<Stage[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [page, setPage] = useState<Page>("thread");
  const [section, setSection] = useState<Section>("general");
  const [past, setPast] = useState<PastRun | null>(null);
  /** The open chats, by id. Each one works on its own. */
  const [works, setWorks] = useState<Record<string, Work>>({});
  /** The open chat that was looked at last. */
  const [on, setOn] = useState<string | null>(null);
  const [notes, setNotes] = useState<Note[]>([]);
  const [closing, setClosing] = useState<"asking" | "stopping" | null>(null);
  const [applied, setApplied] = useState<string[]>([]);
  const [info, setInfo] = useState<ProjectInfo | null>(null);
  const [viewing, setViewing] = useState(0);
  const [started, setStarted] = useState<Started | null>(null);
  /** The run added last in each project, which can be taken back out. */
  const [undoable, setUndoable] = useState<Record<string, string>>({});
  /** Files that differ in the folder from what adding a run would write. */
  const [clashes, setClashes] = useState<Clash[]>([]);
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
  /** Something is being done to a folder that belongs to no open chat. */
  const [acting, setActing] = useState(false);
  const [error, setError] = useState("");
  const [search, setSearch] = useState(false);
  const [side, setSide] = useState<Side>("run");
  const [queue, setQueue] = useState<Queued[]>([]);
  /** The changes of an earlier run, read back from its branch. */
  const [saved, setSaved] = useState<{ branch: string; diff: string; there: boolean; resumable: boolean } | null>(null);
  const [updating, setUpdating] = useState(false);
  const [sidebar, setSidebar] = useState(() => localStorage.getItem("sidebar") !== "hidden");
  const [toSetUp, setToSetUp] = useState<string | null>(null);
  const [theme, setTheme] = useTheme();
  const { statuses, refresh: refreshStatuses } = useStatuses();
  const updater = useUpdate();
  const [permission, setPermission] = useState<Permission>("auto");

  const edit = useCallback(
    (chat: string, change: (work: Work) => Work) =>
      setWorks((all) => (all[chat] ? { ...all, [chat]: change(all[chat]) } : all)),
    [],
  );
  /** Adds to a chat, whatever is on screen by now. */
  const patch = (chat: string, more: Partial<Session>) =>
    edit(chat, (work) => ({ ...work, session: { ...work.session, ...more } }));
  /** Opens a chat, or starts its next message, with nothing done yet. */
  const put = (session: Session) =>
    setWorks((all) => ({ ...all, [session.chat]: { busy: false, ...nothingYet(), session } }));
  const drop = (chat: string) => {
    setWorks(({ [chat]: _, ...rest }) => rest);
    setQueue((all) => all.filter((q) => q.chat !== chat));
    if (on === chat) setComposing(true);
  };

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
    const stop = listen<{ chat: string; event: RunEvent }>("run-event", ({ payload: { chat, event } }) =>
      edit(chat, (work) => takeEvent(work, event)),
    );
    const stopApprovals = listen<Approval & { chat: string }>("approval", ({ payload: { chat, ...approval } }) =>
      edit(chat, (work) => ({ ...work, approval, steps: ask(work.steps) })),
    );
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
  const startApp = async (path: string, command: string, branches: string[], show = true) => {
    if (show) openSide("preview");
    setStarted({ path, command, ran: null, url: null, log: [], running: true, copy: false, error: "", reload: 0 });
    try {
      const { command: ran, copy } = await api.runApp(path, command, branches);
      setStarted((app) => app && { ...app, ran, copy });
    } catch (e) {
      setStarted((app) => app && { ...app, running: false, error: String(e) });
    }
  };
  const runCommandOf = (path: string) =>
    started?.path === path ? started.command : (projects.find((p) => p.path === path)?.run ?? "");

  const [composing, setComposing] = useState(true);
  // The chat on screen. "New" shows an empty one instead.
  const at = on ? works[on] : undefined;
  const live = !past && !composing && at?.session.path === selected ? at.session : null;
  const approval = live ? at!.approval : null;
  const running = !!live && at!.busy;
  const busy = running || acting;
  const shown = useRef<string | undefined>(undefined);
  shown.current = live?.chat;
  useEffect(() => {
    if (live) edit(live.chat, (work) => ({ ...work, unseen: false }));
  }, [live?.chat]);

  /** Does something to a folder that belongs to no open chat. */
  const act = async (work: () => Promise<void>) => {
    setActing(true);
    setError("");
    try {
      await work();
    } catch (e) {
      setError(String(e));
    } finally {
      setActing(false);
      await refresh().catch(() => {});
    }
  };

  /** Works in one chat, beside any others. A failure marks its running stage and stays with it. */
  const inChat = async (chat: string, work: () => Promise<void>) => {
    edit(chat, (at) => ({ ...at, busy: true, problem: "" }));
    let ok = false;
    try {
      await work();
      ok = true;
    } catch (e) {
      if (!(e instanceof Told)) edit(chat, (at) => ({ ...at, problem: String(e) }));
    } finally {
      const unseen = shown.current !== chat;
      edit(chat, (at) => ({ ...at, busy: false, approval: null, unseen, steps: settle(at.steps, ok) }));
      await refresh().catch(() => {});
    }
  };

  /** As they are now, for work that began a while ago. */
  const openNow = useRef(works);
  openNow.current = works;
  /** Runs agents in one chat. Why they failed is kept there. */
  const actIn = (asked: Session, work: () => Promise<void>) =>
    inChat(asked.chat, async () => {
      try {
        await work();
      } catch (e) {
        // Whether something is left to go on with is in the run's record.
        const branch = openNow.current[asked.chat]?.session.branch;
        if (branch)
          void api.openRun(asked.path, branch).then(
            ({ resumable }) => patch(asked.chat, { resumable }),
            () => {},
          );
        patch(asked.chat, { failed: String(e) });
        throw new Told();
      }
    });

  const executePlan = async (planned: Session) => {
    patch(planned.chat, { approved: true, failed: undefined });
    const result = await api.execute(planned.chat, planned.path);
    patch(planned.chat, { result });
    return result;
  };

  /** Carries on a run that ended early, from its last finished task. */
  const resume = (at: Session) => {
    const branch = at.branch;
    if (!branch) return;
    const going = { ...at, approved: true, failed: undefined, result: undefined, diff: undefined, resumable: false };
    put(going);
    edit(at.chat, (work) => ({ ...work, tasks: at.plan?.tasks.length ?? 0 }));
    void actIn(going, async () => {
      const result = await api.resumeRun(at.chat, at.path, branch);
      offered.current.delete(branch);
      patch(at.chat, { result });
    });
  };

  const startPlan = (
    project: Project,
    goal: string,
    files: string[],
    history: Turn[],
    chat: { chat: string; branches: string[]; last?: Session["last"] },
  ) => {
    const asked: Session = { path: project.path, goal, history, files, ...chat };
    const id = asked.chat;
    put(asked);
    void actIn(asked, async () => {
      const plan = await api.plan(id, project.path, goal, project.test, project.setup, history, files, chat.branches);
      edit(id, (work) => ({ ...work, tasks: plan.tasks.length }));
      patch(id, { plan });
      // "Run it" needs no plan to approve, except when every step is to be asked about.
      if (plan.action === "run" && permission !== "manual")
        await startApp(project.path, runCommandOf(project.path), chat.branches, shown.current === id);
      if (plan.action === "test" && permission !== "manual") {
        patch(id, { tried: await api.testProject(id, project.path) });
        return;
      }
      if (permission !== "uninterrupted" || !plan.tasks.length) return;
      const done = await executePlan(asked);
      // Writing the pull request sends nothing. Pushing it still takes a click.
      if (!done.canPublish || done.held) return;
      await api.draft(id, project.path, done.branch).then(
        (draft) => patch(id, { draft }),
        (e) => edit(id, (work) => ({ ...work, problem: String(e) })),
      );
    });
  };

  /** Sends a message in a chat, or in a new one, and returns which chat that is. */
  const send = (to: Project, chat: Session | null, goal: string, files: string[]) => {
    const history = chat ? [...chat.history, ...(chat.goal ? [{ message: chat.goal, reply: replyOf(chat) }] : [])] : [];
    const same = {
      chat: chat?.chat ?? String(Date.now()),
      branches: chat ? branchesOf(chat) : [],
      last: chat?.result ?? chat?.last,
    };
    startPlan(to, goal, files, history, same);
    return same.chat;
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

  /** Adds a run to the folder, as the work of its chat when that is open. */
  const applyBranch = (path: string, branch: string, chat?: string, keep?: "mine" | "runs") => {
    const work = async () => {
      const files = await api.applyRun(path, branch, keep);
      if (files.length) return setClashes((all) => [...all, { path, branch, chat, files }]);
      setApplied((current) => [...current, branch]);
      setUndoable((all) => ({ ...all, [path]: branch }));
    };
    void (chat ? inChat(chat, work) : act(work));
  };
  const undo = (path: string, branch: string, chat?: string) => {
    const work = async () => {
      await api.undoRun(path, branch);
      setApplied((current) => current.filter((b) => b !== branch));
      setUndoable(({ [path]: _, ...rest }) => rest);
    };
    void (chat ? inChat(chat, work) : act(work));
  };
  /** The runs that were offered to the folder, which happens once. */
  const offered = useRef(new Set<string>());

  const sendNext = (work: Work) => {
    const next = queueOf(queue, work)[0];
    const to = projects.find((p) => p.path === next?.path);
    if (!next || !to || work.busy) return;
    setQueue((all) => all.filter((q) => q.id !== next.id));
    send(to, work.session, next.goal, next.files);
  };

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

  const [starter, setStarter] = useState<{ text: string } | null>(null);
  /** Shows something else in the middle. What went wrong before stays behind. */
  const go = (to: { path?: string; past?: PastRun | null; chat?: string; composing: boolean }) => {
    if (to.path) setSelected(to.path);
    setPast(to.past ?? null);
    if (to.chat) setOn(to.chat);
    setNotes([]);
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
    path === selected ? setPage("thread") : go({ path, composing: at?.session.path !== path });
  const openRun = (path: string, run: PastRun) => go({ path, past: run, composing: false });
  const openWork = (path: string, chat: string) => go({ path, chat, composing: false });
  const openChat = (path: string, chat: Chat) => {
    openWork(path, chat.id);
    if (works[chat.id]) return;
    const opened = chatSession(path, chat);
    put(opened);
    restore(opened);
  };
  /** Puts the last run of a saved chat back as it was, with what can still be done with it. */
  const restore = (opened: Session) => {
    const branch = opened.branches.at(-1);
    const turn = opened.history.at(-1);
    if (!branch || !turn) return;
    void api.openRun(opened.path, branch).then(
      (run) => {
        const passed = run.outcome === "passed" && (run.added || run.kept);
        if (run.added) setApplied((all) => (all.includes(branch) ? all : [...all, branch]));
        if (run.undoable) setUndoable((all) => ({ ...all, [opened.path]: branch }));
        // It was offered to the folder when it ended. Opening it does not do that again.
        if (passed) offered.current.add(branch);
        const ended = passed || run.outcome === "failed";
        const next: Session =
          ended && run.goal === turn.message
            ? {
                ...opened,
                goal: turn.message,
                history: opened.history.slice(0, -1),
                plan: run.plan,
                approved: true,
                branch,
                ...(passed
                  ? { result: run.result }
                  : { failed: run.error ?? "It ended early.", diff: run.diff, resumable: run.resumable }),
              }
            : { ...opened, last: passed ? run.result : undefined };
        edit(opened.chat, (work) => (work.session === opened ? { ...work, session: next } : work));
      },
      () => {}, // A run without a record has nothing to put back.
    );
  };
  const working = Object.values(works).filter((work) => work.busy);
  useEffect(readInfo, [readInfo, working.length, acting, past, composing]);

  const save = (session: Session) => {
    const turns = [...session.history, { message: session.goal, reply: replyOf(session) }];
    api
      .saveChat(session.path, { id: session.chat, turns, branches: branchesOf(session) })
      .then(refresh)
      .catch((e) => edit(session.chat, (work) => ({ ...work, problem: String(e) })));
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
  }, [live?.goal, live?.history, live?.approved, approval]);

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
  // What the right side shows as finished. A question leaves the run before it there.
  const answered = !!live && (!live.goal || (!!live.plan && !live.plan.tasks.length && live.plan.action !== "test"));
  const result = live?.result ?? (answered ? live.last : undefined);
  const earlier = past?.branch;
  useEffect(() => {
    setSaved(null);
    if (!earlier || !selected) return;
    let current = true;
    api.openRun(selected, earlier).then(
      ({ diff, added, kept, undoable, resumable }) => {
        if (!current) return;
        setSaved({ branch: earlier, diff, there: added || kept, resumable });
        if (undoable) setUndoable((all) => ({ ...all, [selected]: earlier }));
        if (added) setApplied((all) => (all.includes(earlier) ? all : [...all, earlier]));
      },
      () => {}, // A run without a record has nothing to show.
    );
    return () => void (current = false);
  }, [earlier, selected]);
  const diff = earlier
    ? saved?.diff
    : (approval?.diff || result?.diff || (live && at?.changed) || live?.diff || undefined);
  // What the Merge button would merge: the run on screen, or the last one of this chat.
  const read = saved?.branch === earlier && saved?.there ? earlier : undefined;
  const branch = past ? (past.outcome === "passed" ? read : undefined) : (result?.branch ?? live?.plan?.pending ?? undefined);
  const files = useMemo(() => (diff ? parseDiff(diff) : []), [diff]);

  const chatName = (at: Session) => {
    const kept = projects.find((p) => p.path === at.path)?.chats.find((c) => c.id === at.chat);
    return kept ? chatTitle(kept) : titleOf(at.history[0]?.message ?? at.goal);
  };
  const standsOf = ({ session, busy, approval }: Work) =>
    session.goal ? standing(session, { busy, asking: !!approval, applied }) : null;
  const tones: Record<string, Tone> = {};
  for (const work of Object.values(works)) {
    const tone = standsOf(work)?.tone ?? "idle";
    // Good news is marked only until it was looked at.
    tones[work.session.chat] = tone !== "idle" && tone !== "success" ? tone : work.unseen ? "success" : "idle";
  }
  const stands = live ? standsOf(at!) : null;
  const waiting = live ? queueOf(queue, at!) : [];
  const title = past ? past.title || titleOf(past.goal) : live ? chatName(live) : "New chat";
  const draftKey = past ? past.branch : live ? `${live.path} ${live.chat}` : `new ${selected}`;

  /** Sends what was typed, or the comments on lines, to the chat on screen. */
  const submit = (p: Project, goal: string, files: string[]) => {
    if (running) {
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
    go({ chat: send(p, chat, goal, files), composing: false });
  };
  const answer = (reply: StepAnswer) => {
    if (!live) return;
    edit(live.chat, (work) => ({ ...work, approval: null }));
    setNotes([]);
    setSide("run");
    void api.answerStep(live.chat, reply);
  };
  const asksHere = !!approval;
  const sendNotes = () => {
    const text = asMessage(notes);
    if (asksHere) return answer({ approve: false, change: text });
    if (project) submit(project, `Change this:\n${text}`, []);
    setNotes([]);
    setSide("run");
  };

  // Closing the window ends the runs in it, so that is asked first.
  const anyBusy = working.length > 0 || acting;
  const atWork = useRef(false);
  atWork.current = anyBusy;
  useEffect(() => {
    const stop = getCurrentWindow().onCloseRequested((event) => {
      if (!atWork.current) return;
      event.preventDefault();
      setClosing((now) => now ?? "asking");
    });
    return () => void stop.then((unlisten) => unlisten());
  }, []);
  useEffect(() => {
    if (closing !== "stopping") return;
    const close = () => void getCurrentWindow().destroy();
    if (!anyBusy) return close();
    // A step that does not end is not waited for. The run can go on later either way.
    const timer = setTimeout(close, 10_000);
    return () => clearTimeout(timer);
  }, [closing, anyBusy]);

  const problem = error || (live && at!.problem);
  // A clash is asked about in the chat it came from.
  const clash = clashes.find((c) => !c.chat || c.chat === live?.chat);
  const settleClash = () => setClashes((all) => all.filter((c) => c !== clash));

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
      {Object.values(works).map((work) => (
        <Keeper
          key={work.session.chat}
          work={work}
          name={chatName(work.session)}
          waiting={queueOf(queue, work)}
          applied={applied}
          offered={offered.current}
          onSave={() => save(work.session)}
          onAdd={(branch) => applyBranch(work.session.path, branch, work.session.chat)}
          onNext={() => sendNext(work)}
        />
      ))}
      {page === "settings" ? (
        <SettingsNav section={section} onSection={setSection} onBack={() => setPage("thread")} />
      ) : !sidebar ? null : (
        <Sidebar
          projects={projects}
          selected={selected}
          page={composing && !past && page === "thread" ? "new" : page}
          works={Object.values(works)}
          past={past}
          shown={live?.chat}
          tones={tones}
          updater={updater}
          onNew={() => newChat()}
          onSearch={() => setSearch(true)}
          onProjects={() => setPage("projects")}
          onSettings={openSettings}
          onRun={openRun}
          onOpen={openWork}
          onUpdate={() => setUpdating(true)}
          onChat={openChat}
          onChanged={() => void refresh().catch((e) => setError(String(e)))}
          onError={setError}
          onNewIn={newChat}
          onCloseChat={drop}
          onDeleted={(branch) => setPast((current) => (current?.branch === branch ? null : current))}
          onChatDeleted={drop}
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
            {stands && <Badge tone={stands.tone}>{stands.label}</Badge>}
            <span className="flex-1" />
            <Button
              variant="ghost"
              size="sm"
              title="Start this project and see it here"
              onClick={() =>
                here?.running ? openSide("preview") : void startApp(project.path, runCommandOf(project.path), live ? branchesOf(live) : [])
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
                <Past
                  run={past}
                  busy={busy}
                  onChanges={files.length ? () => seeChanges(0) : undefined}
                  onContinue={
                    saved?.branch === past.branch && saved.resumable
                      ? () => {
                          const chat = past.branch.split("/")[1] ?? String(Date.now());
                          go({ chat, composing: false });
                          resume({
                            path: project.path,
                            chat,
                            branches: [past.branch],
                            branch: past.branch,
                            goal: past.goal,
                            history: [],
                            files: [],
                            plan: past.plan,
                          });
                        }
                      : undefined
                  }
                />
              ) : live ? (
                <Live
                  key={live.chat}
                  session={live}
                  feed={at!.feed}
                  busy={busy}
                  working={running}
                  applied={applied}
                  current={info?.branch ?? null}
                  onApply={(branch) => applyBranch(live.path, branch, live.chat)}
                  onCommit={() => void commit(live.goal.length < 60 ? live.goal : "Update")}
                  onRun={() => void startApp(project.path, runCommandOf(project.path), branchesOf(live))}
                  onShowPanel={() => openSide("run")}
                  onExecute={() => void actIn(live, async () => void (await executePlan(live)))}
                  onSession={(next) => (next ? patch(live.chat, next) : drop(live.chat))}
                  onAct={(work) => inChat(live.chat, work)}
                  onChanges={() => seeChanges(0)}
                  approval={approval}
                  onAnswer={answer}
                  onContinue={() => resume(live)}
                  onRevise={(feedback) =>
                    startPlan(
                      project,
                      `${live.goal}\n\nChange requested to the plan "${live.plan?.summary}": ${feedback}`,
                      live.files,
                      live.history,
                      { chat: live.chat, branches: live.branches, last: live.last },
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

        {problem && (
          <div className="mx-auto mb-2 flex w-[min(46rem,calc(100%-2rem))] items-start gap-2 rounded-xl border border-error/30 bg-error/10 px-3 py-2 text-sm">
            <span className="min-w-0 flex-1 whitespace-pre-wrap">{problem}</span>
            <Button
              variant="muted"
              size="sm"
              onClick={() => {
                setError("");
                if (live) edit(live.chat, (work) => ({ ...work, problem: "" }));
              }}
            >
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
            info={info}
            starter={starter}
            queue={waiting}
            paused={!busy && !!live && !follows(at!, waiting, applied)}
            onUnqueue={(id) => setQueue((all) => all.filter((q) => q.id !== id))}
            onSendNow={() => at && sendNext(at)}
            onStop={() => void api.stop(live?.chat)}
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
            onSend={submit}
          />
        )}
      </main>

      {page === "thread" && project && panelShown && (
        <SidePanel side={shownSide} tabs={tabs} over={narrow} onSide={setSide} onClose={() => showPanel(false)}>
          {shownSide === "changes" && (
            <DiffPanel
              key={`${viewing} ${draftKey}`}
              files={files}
              first={viewing}
              notes={notes}
              onNotes={setNotes}
              onSend={sendNotes}
              sendLabel={asksHere ? "Ask for these changes" : running ? "Send when this run ends" : "Send"}
            />
          )}
          {shownSide === "preview" && here && (
            <Preview
              app={here}
              onCommand={(command) => setStarted({ ...here, command })}
              onStart={() => void startApp(project.path, here.command, live ? branchesOf(live) : [])}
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
              steps={
                live?.goal && (running || at!.feed.length > 0) && !(live.plan && !live.plan.tasks.length && !running)
                  ? at!.steps
                  : null
              }
              direct={!!live?.plan?.direct}
              running={running}
              held={!!result?.held}
              stages={stages}
              statuses={statuses}
              busy={busy}
              branch={branch}
              applied={!!branch && applied.includes(branch)}
              onUndo={branch && branch === undoable[project.path] ? () => undo(project.path, branch, live?.chat) : undefined}
              info={info}
              files={files}
              onApply={(branch) => applyBranch(project.path, branch, live?.chat)}
              onCommit={commit}
              onChanges={seeChanges}
              onOpenFolder={openFolder}
              onRun={() => void startApp(project.path, runCommandOf(project.path), live ? branchesOf(live) : [])}
              publish={
                live &&
                result && (
                  <Publish
                    key={live.chat}
                    session={live}
                    result={result}
                    busy={busy}
                    applied={applied}
                    current={info?.branch ?? null}
                    plain={!!info?.plain}
                    onSession={(next) => patch(live.chat, next)}
                    onAct={(work) => inChat(live.chat, work)}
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

      <Dialog open={!!clash} title="These files differ in your folder" onClose={settleClash}>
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
          <Button variant="ghost" onClick={settleClash}>
            Cancel
          </Button>
          {(["mine", "runs"] as const).map((keep) => (
            <Button
              key={keep}
              variant={keep === "runs" ? "primary" : "ghost"}
              disabled={busy}
              onClick={() => {
                const { path, branch, chat } = clash!;
                settleClash();
                applyBranch(path, branch, chat, keep);
              }}
            >
              {keep === "runs" ? "Use the run's version" : "Keep mine"}
            </Button>
          ))}
        </div>
      </Dialog>

      <Dialog
        open={!!closing}
        title={closing === "stopping" ? "Stopping…" : working.length > 1 ? `Close while ${working.length} chats are working?` : "Close while a run is working?"}
        onClose={() => setClosing((now) => (now === "stopping" ? now : null))}
      >
        <p className="text-sm leading-relaxed text-muted-foreground">
          {working.some(({ session }) => session.approved && !session.result)
            ? "What is running stops. Finished tasks are kept, and the chat has a Continue button when you come back."
            : "What it is doing now stops, and you would have to ask again."}
        </p>
        <div className="flex justify-end gap-2">
          <Button variant="ghost" disabled={closing === "stopping"} onClick={() => setClosing(null)}>
            Keep working
          </Button>
          <Button
            variant="primary"
            disabled={closing === "stopping"}
            onClick={() => {
              setClosing("stopping");
              setQueue([]);
              void api.stop();
            }}
          >
            Stop and close
          </Button>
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
          {anyBusy && <span className="text-xs text-muted-foreground">Wait until no chat is working.</span>}
          <Button variant="ghost" disabled={updater.installing} onClick={() => setUpdating(false)}>
            Later
          </Button>
          <Button variant="primary" disabled={anyBusy || updater.installing} onClick={updater.install}>
            Update now
          </Button>
        </div>
      </Dialog>
    </div>
  );
}

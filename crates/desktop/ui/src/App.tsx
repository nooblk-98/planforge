import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, type PastRun, type Project, type Stage } from "./api";
import { RunView } from "./RunView";
import { Settings } from "./Settings";
import { UpdateNotice } from "./UpdateNotice";
import { apply, freshSteps, settle, type RunEvent, type Steps } from "./steps";
import type { Session } from "./session";

const folderName = (path: string) => path.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || path;

export function App() {
  const [projects, setProjects] = useState<Project[]>([]);
  const [stages, setStages] = useState<Stage[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [view, setView] = useState<"home" | "run" | "settings">("home");
  const [past, setPast] = useState<PastRun | null>(null);
  const [session, setSession] = useState<Session | null>(null);
  const [steps, setSteps] = useState<Steps>(freshSteps);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const tasks = useRef(0);

  const refresh = useCallback(async () => {
    const [nextProjects, nextStages] = await Promise.all([api.projects(), api.stages()]);
    setProjects(nextProjects);
    setStages(nextStages);
    setSelected((current) => current ?? nextProjects[0]?.path ?? null);
  }, []);

  useEffect(() => {
    refresh().catch((e) => setError(String(e)));
    const stop = listen<RunEvent>("run-event", ({ payload }) =>
      setSteps((current) => apply(current, payload, tasks.current)),
    );
    return () => void stop.then((unlisten) => unlisten());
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
      await refresh().catch(() => {});
    }
  };

  const startPlan = (project: Project, goal: string, test: string, setup: string) => {
    tasks.current = 0;
    setSteps(freshSteps());
    setSession({ path: project.path, goal });
    setPast(null);
    setView("run");
    void act(async () => {
      const plan = await api.plan(project.path, goal, test, setup);
      tasks.current = plan.tasks.length;
      setSession({ path: project.path, goal, plan });
    });
  };

  const addProject = async () => {
    const folder = await open({ directory: true, title: "Choose a git repository" });
    if (typeof folder !== "string") return;
    try {
      setSelected(await api.addProject(folder));
      setError("");
      setView("home");
      await refresh();
    } catch (e) {
      setError(String(e));
    }
  };

  const project = projects.find((p) => p.path === selected) ?? null;

  return (
    <div className="app">
      <aside className="sidebar">
        <div className="brand">
          <span className="mark">PF</span> PlanForge
        </div>
        <button
          className="nav"
          disabled={!project}
          onClick={() => {
            setView("home");
            setPast(null);
          }}
        >
          <span>＋</span> New run
        </button>
        <div className="section">
          Projects
          <button className="icon" title="Add a project" onClick={addProject}>
            ＋
          </button>
        </div>
        <div className="projects">
          {projects.map((p) => (
            <div key={p.path}>
              <button
                className={`row project ${p.path === selected ? "active" : ""}`}
                title={p.path}
                onClick={() => {
                  setSelected(p.path);
                  setPast(null);
                  setView("home");
                }}
              >
                {folderName(p.path)}
              </button>
              {p.path === selected && (
                <div className="runs">
                  {session?.path === p.path && (
                    <button className="row" onClick={() => (setPast(null), setView("run"))}>
                      <span className={`dot ${busy ? "running" : session.result ? "passed" : ""}`} />
                      {session.goal}
                    </button>
                  )}
                  {p.runs
                    .filter((run) => run.branch !== session?.result?.branch && run.outcome !== "running")
                    .map((run) => (
                      <button
                        key={run.branch}
                        className="row"
                        onClick={() => (setPast(run), setView("run"))}
                      >
                        <span className={`dot ${run.outcome}`} />
                        {run.goal}
                      </button>
                    ))}
                </div>
              )}
            </div>
          ))}
        </div>
        <button className="nav bottom" onClick={() => setView("settings")}>
          <span>⚙</span> Agents and skills
        </button>
        <UpdateNotice busy={busy} />
      </aside>

      <main>
        {view === "settings" ? (
          <Settings stages={stages} onStages={setStages} />
        ) : (
          <RunView
            project={project}
            stages={stages}
            session={view === "run" && !past ? session : null}
            past={view === "run" ? past : null}
            steps={steps}
            busy={busy}
            error={error}
            onSession={setSession}
            onAct={act}
            onPlan={startPlan}
            onAddProject={addProject}
            onRemoveProject={async (path) => {
              await api.removeProject(path);
              setSelected(null);
              await refresh();
            }}
            onSettings={() => setView("settings")}
          />
        )}
      </main>
    </div>
  );
}

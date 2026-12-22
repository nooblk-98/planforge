import { useEffect, useState } from "react";
import { api, CLI_NAMES, type PastRun, type Project, type Stage } from "./api";
import type { Session } from "./session";
import { STAGES, type Steps } from "./steps";

const TITLES = { plan: "Plan", work: "Work", review: "Review", publish: "Publish" };

const clock = (ms: number) => {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
};

type Props = {
  project: Project | null;
  stages: Stage[];
  session: Session | null;
  past: PastRun | null;
  steps: Steps;
  busy: boolean;
  error: string;
  onSession: (session: Session | null) => void;
  onAct: (work: () => Promise<void>) => Promise<void>;
  onPlan: (project: Project, goal: string, test: string, setup: string) => void;
  onAddProject: () => void;
  onRemoveProject: (path: string) => void;
  onSettings: () => void;
};

export function RunView(props: Props) {
  const { project, session, past, error } = props;
  if (!project) {
    return (
      <div className="empty">
        <h1>Claude plans. OpenCode writes.</h1>
        <p>Add a git repository to start your first run.</p>
        <button className="primary" onClick={props.onAddProject}>
          Add a project
        </button>
        {error && <p className="error">{error}</p>}
      </div>
    );
  }
  const title = past?.goal ?? session?.goal ?? "New run";
  return (
    <>
      <header>
        <h2>{title}</h2>
        <span className="path">{project.path}</span>
        {!session && !past && (
          <button className="ghost" onClick={() => props.onRemoveProject(project.path)}>
            Remove project
          </button>
        )}
      </header>
      <div className="content">
        <div className="timeline">
          {past ? <Past run={past} /> : session ? <Live {...props} session={session} /> : null}
          {!past && !session && (
            <div className="empty">
              <h1>What should we build?</h1>
              <p>You approve the plan before anything is written.</p>
            </div>
          )}
          {error && <p className="error">{error}</p>}
        </div>
      </div>
      <Composer {...props} project={project} />
    </>
  );
}

function Composer({ project, stages, busy, onPlan, onSettings }: Props & { project: Project }) {
  const [goal, setGoal] = useState("");
  const [test, setTest] = useState(project.test);
  const [setup, setSetup] = useState(project.setup);
  useEffect(() => {
    setTest(project.test);
    setSetup(project.setup);
  }, [project.path, project.test, project.setup]);

  const send = () => {
    if (busy || !goal.trim()) return;
    onPlan(project, goal.trim(), test, setup);
    setGoal("");
  };

  return (
    <div className="composer">
      <textarea
        value={goal}
        rows={2}
        placeholder="Describe a change. Enter to plan it, Shift+Enter for a new line."
        onChange={(e) => setGoal(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey) {
            e.preventDefault();
            send();
          }
        }}
      />
      <div className="commands">
        <label>
          Test <input value={test} onChange={(e) => setTest(e.target.value)} placeholder="cargo test" />
        </label>
        <label>
          Setup <input value={setup} onChange={(e) => setSetup(e.target.value)} placeholder="npm ci" />
        </label>
      </div>
      <div className="bar">
        {stages.map((s) => (
          <button key={s.stage} className="chip" onClick={onSettings} title={`${TITLES[s.stage]} agent`}>
            <b>{TITLES[s.stage]}</b> {s.model ?? CLI_NAMES[s.cli]}
            {s.skills.length > 0 && <em>{s.skills.length}</em>}
          </button>
        ))}
        <button className="send" disabled={busy || !goal.trim()} onClick={send} title="Plan">
          ↑
        </button>
      </div>
    </div>
  );
}

function StepList({ steps, stages }: { steps: Steps; stages: Stage[] }) {
  const [open, setOpen] = useState<string | null>(null);
  const [now, setNow] = useState(Date.now());
  const running = STAGES.some((name) => steps[name].state === "running");
  useEffect(() => {
    if (!running) return;
    const timer = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(timer);
  }, [running]);

  return (
    <div className="card steps">
      {STAGES.map((name) => {
        const step = steps[name];
        const agent = stages.find((s) => s.stage === name);
        const spent = step.spent + (step.state === "running" ? now - step.since : 0);
        const expanded = open === name || (open === null && step.state === "running");
        return (
          <div key={name} className={`step ${step.state}`}>
            <button onClick={() => setOpen(expanded ? "" : name)}>
              <span className="status">{step.state === "done" ? "✓" : step.state === "failed" ? "✕" : ""}</span>
              <b>{TITLES[name]}</b>
              <span className="model">
                {agent && CLI_NAMES[agent.cli]} · {agent?.model ?? "default"}
              </span>
              <span className="detail">{step.state === "done" ? "" : step.detail}</span>
              <span className="time">{step.state === "waiting" ? "" : clock(spent)}</span>
            </button>
            {expanded && step.log.length > 0 && (
              <pre>
                {step.log.join("\n")}
              </pre>
            )}
          </div>
        );
      })}
    </div>
  );
}

function Live({ session, steps, stages, busy, onSession, onAct }: Props & { session: Session }) {
  const { plan, result, draft, published } = session;
  const [saved, setSaved] = useState<string[]>([]);
  return (
    <>
      <div className="bubble">{session.goal}</div>
      <StepList steps={steps} stages={stages} />
      {plan && (
        <div className="card">
          <h3>Plan</h3>
          <p>{plan.summary}</p>
          <ol>
            {plan.tasks.map((task, i) => (
              <li key={i}>
                <b>{task.title}</b>
                <p>{task.instructions}</p>
                <ul>
                  {task.acceptance.map((item, j) => (
                    <li key={j}>{item}</li>
                  ))}
                </ul>
              </li>
            ))}
          </ol>
          {!session.approved && (
            <div className="actions">
              <button
                className="primary"
                disabled={busy}
                onClick={() => {
                  onSession({ ...session, approved: true });
                  void onAct(async () => {
                    const done = await api.execute();
                    onSession({ ...session, approved: true, result: done });
                  });
                }}
              >
                Approve and run
              </button>
              <button className="ghost" disabled={busy} onClick={() => onSession(null)}>
                Discard
              </button>
            </div>
          )}
        </div>
      )}
      {result && (
        <>
          <Diff diff={result.diff} />
          {result.lessons.map((lesson) => (
            <div className="card lesson" key={lesson}>
              <span>
                <b>Remember for this project?</b> {lesson}
              </span>
              <button
                className="ghost"
                disabled={saved.includes(lesson)}
                onClick={() =>
                  void onAct(async () => {
                    await api.rememberLesson(session.path, lesson);
                    setSaved([...saved, lesson]);
                  })
                }
              >
                {saved.includes(lesson) ? "Saved" : "Remember"}
              </button>
            </div>
          ))}
          <div className="card">
            <h3>Publish</h3>
            <p>
              The work is on <code>{result.branch}</code> in <code>{result.worktree}</code>. PlanForge never
              merges it.
            </p>
            {!result.canPublish && <p className="muted">This repository has no origin remote to publish to.</p>}
            {result.canPublish && !draft && (
              <div className="actions">
                <button
                  className="primary"
                  disabled={busy}
                  onClick={() =>
                    void onAct(async () => {
                      const next = await api.draft();
                      onSession({ ...session, draft: next });
                    })
                  }
                >
                  Write pull request
                </button>
              </div>
            )}
            {draft && (
              <>
                <input
                  className="field"
                  value={draft.title}
                  disabled={!!published}
                  onChange={(e) => onSession({ ...session, draft: { ...draft, title: e.target.value } })}
                />
                <textarea
                  className="field"
                  rows={6}
                  value={draft.body}
                  disabled={!!published}
                  onChange={(e) => onSession({ ...session, draft: { ...draft, body: e.target.value } })}
                />
                {!published && (
                  <div className="actions">
                    <button
                      className="primary"
                      disabled={busy}
                      onClick={() =>
                        void onAct(async () => {
                          const sent = await api.publish(draft);
                          onSession({ ...session, published: sent });
                        })
                      }
                    >
                      Push branch and open pull request
                    </button>
                  </div>
                )}
              </>
            )}
            {published?.url && <p>Pull request: {published.url}</p>}
            {published?.pushedOnly && (
              <p className="error">Pushed, but could not open the pull request: {published.pushedOnly}</p>
            )}
            <p className="muted">
              {(["claude", "opencode", "codex"] as const)
                .filter((cli) => result.usage[cli].calls > 0)
                .map((cli) => `${CLI_NAMES[cli]} ${result.usage[cli].calls} calls`)
                .join(", ")}
            </p>
          </div>
        </>
      )}
    </>
  );
}

function Diff({ diff }: { diff: string }) {
  const files = diff.split(/^(?=diff --git )/m).filter(Boolean);
  return (
    <div className="card diff">
      <h3>
        Changes <span className="muted">{files.length} files</span>
      </h3>
      {files.map((file, i) => {
        const lines = file.split("\n");
        const name = lines[0]?.split(" b/").pop() ?? "file";
        const body = lines.slice(lines.findIndex((l) => l.startsWith("@@"))).filter((l) => l !== "");
        const added = body.filter((l) => l.startsWith("+")).length;
        const removed = body.filter((l) => l.startsWith("-")).length;
        return (
          <details key={i} open={i === 0}>
            <summary>
              {name} <span className="add">+{added}</span> <span className="del">-{removed}</span>
            </summary>
            <pre>
              {body.slice(0, 600).map((line, j) => (
                <div key={j} className={line[0] === "+" ? "add" : line[0] === "-" ? "del" : line[0] === "@" ? "hunk" : ""}>
                  {line}
                </div>
              ))}
            </pre>
          </details>
        );
      })}
    </div>
  );
}

function Past({ run }: { run: PastRun }) {
  return (
    <>
      <div className="bubble">{run.goal}</div>
      <div className="card">
        <h3>
          <span className={`dot ${run.outcome}`} /> {run.outcome === "passed" ? "Passed" : "Failed"}
          {run.seconds !== undefined && <span className="muted"> in {clock(run.seconds * 1000)}</span>}
        </h3>
        <p>{run.plan.summary}</p>
        <ol>
          {run.plan.tasks.map((task, i) => (
            <li key={i}>
              <b>{task.title}</b>
              {run.tasks?.[i] && <span className="muted"> · {run.tasks[i].attempts} attempts</span>}
              {run.tasks?.[i]?.rejections.map((r, j) => (
                <p className="muted" key={j}>
                  Rejected: {r}
                </p>
              ))}
            </li>
          ))}
        </ol>
        {run.error && <p className="error">{run.error}</p>}
        <p className="muted">
          Branch <code>{run.branch}</code>
        </p>
      </div>
    </>
  );
}

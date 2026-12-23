import {
  Check,
  ChevronDown,
  Circle,
  CirclePause,
  CircleAlert,
  Code,
  FlaskConical,
  GitBranch,
  GitCommitHorizontal,
  GitPullRequest,
  Lightbulb,
  Play,
  RotateCw,
  ScanSearch,
  Sparkles,
  Wrench,
  X,
} from "lucide-react";
import { Fragment, useEffect, useRef, useState } from "react";
import { api, CLI_NAMES, type Approval, type PastRun, type Plan, type Stage, type StepAnswer, type Turn } from "./api";
import { Markdown } from "./Markdown";
import { isStop, type Session } from "./session";
import { STAGES, TITLES, type Line, type Steps } from "./steps";
import { Button, cn, CopyButton, Dot, Fold, Input, Spinner } from "./ui";
import { clock, folderName, modelName } from "./util";

export const CARD = "rounded-xl border bg-card p-4";

const ACTIVITY = [
  ["Coding", Code],
  ["Testing", FlaskConical],
  ["Reviewing", ScanSearch],
  ["Running the app", FlaskConical],
  ["Committed", GitCommitHorizontal],
  ["Rejected", CircleAlert],
  ["Warning", CircleAlert],
  ["Running the setup", Wrench],
] as const;

function Activity({ line }: { line: string }) {
  const [, Icon] = ACTIVITY.find(([start]) => line.startsWith(start)) ?? ["", Sparkles];
  const bad = line.startsWith("Rejected") || line.startsWith("Warning");
  return (
    <div className="flex items-start gap-2 py-0.5 text-xs text-muted-foreground">
      <Icon className={cn("mt-px size-3.5 shrink-0", bad && "text-warning")} />
      <span className="min-w-0 whitespace-pre-wrap">{line}</span>
    </div>
  );
}

export function StepList({ steps, stages, direct }: { steps: Steps; stages: Stage[]; direct: boolean }) {
  const [open, setOpen] = useState<string | null>(null);
  const [now, setNow] = useState(Date.now());
  const running = STAGES.some((name) => steps[name].state === "running");
  useEffect(() => {
    if (!running) return;
    const timer = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(timer);
  }, [running]);

  return (
    <div className="overflow-hidden rounded-xl border bg-card py-1">
      {STAGES.filter((name) => !direct || name === "plan" || name === "work").map((name) => {
        const step = steps[name];
        // A small change is made by the planner itself.
        const agent = stages.find((s) => s.stage === (direct ? "plan" : name));
        const spent = step.spent + (step.state === "running" ? now - step.since : 0);
        const expanded = open === name;
        const agentName = agent
          ? [CLI_NAMES[agent.cli], agent.model ? modelName(agent.model) : "default model", agent.effort].filter(Boolean).join(" · ")
          : "";
        return (
          <div key={name} className={`step ${step.state}`}>
            <button
              type="button"
              onClick={() => setOpen(expanded ? null : name)}
              className="flex w-full items-start gap-2.5 px-3 py-1.5 text-left hover:bg-accent"
            >
              <span className="mt-0.5 grid size-4 shrink-0 place-items-center">
                {step.state === "running" && <Spinner className="text-warning" />}
                {step.state === "asking" && <CirclePause className="size-4 text-warning" />}
                {step.state === "done" && <Check className="size-4 text-success" />}
                {step.state === "failed" && <X className="size-4 text-error" />}
                {step.state === "waiting" && <Circle className="size-3 text-muted-foreground/40" />}
              </span>
              <span className="min-w-0 flex-1">
                <span className="flex items-baseline gap-2">
                  <span className={cn("text-sm font-medium", step.state === "waiting" && "text-muted-foreground")}>
                    {TITLES[name]}
                  </span>
                  <span className="min-w-0 flex-1 truncate text-xs text-muted-foreground">
                    {step.state === "asking" ? "waiting for you" : step.state === "done" ? "" : step.detail}
                  </span>
                  <span className="text-xs text-muted-foreground tabular-nums">
                    {step.state === "waiting" ? "" : clock(spent)}
                  </span>
                </span>
                <span className="block truncate text-xs text-muted-foreground" title={agentName}>
                  {agentName}
                </span>
              </span>
              <ChevronDown
                className={cn("mt-1 size-3 shrink-0 text-muted-foreground", !expanded && "-rotate-90", !step.log.length && "invisible")}
              />
            </button>
            {expanded && step.log.length > 0 && (
              <div className="ml-5 max-h-60 overflow-y-auto border-l py-1 pl-4">
                {step.log.map((line, i) => (
                  <Activity key={i} line={line} />
                ))}
              </div>
            )}
          </div>
        );
      })}
      {direct && <p className="m-0 px-3 pt-1 pb-1.5 text-xs text-muted-foreground">A small change, so nothing reviews or tests it.</p>}
    </div>
  );
}

/** Everything the agents are doing, as it happens: files read, searches, commands and edits. */
function Feed({ lines, busy, waiting }: { lines: Line[]; busy: boolean; waiting?: boolean }) {
  const [open, setOpen] = useState<boolean | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const shown = open ?? busy;
  useEffect(() => {
    if (box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [lines, shown]);
  if (!lines.length && !busy) return null;
  return (
    <div className={cn("rounded-xl border", shown ? "bg-card" : "border-transparent")}>
      <button
        type="button"
        aria-expanded={shown}
        onClick={() => setOpen(!shown)}
        className={cn("flex h-9 items-center gap-2 rounded-xl px-3 text-left text-sm", shown ? "w-full" : "-ml-3 text-muted-foreground hover:bg-accent hover:text-foreground")}
      >
        {waiting ? (
          <CirclePause className="size-4 text-warning" />
        ) : busy ? (
          <Spinner className="text-primary" />
        ) : (
          <Check className="size-4 text-muted-foreground" />
        )}
        <span className="shrink-0 font-medium">{waiting ? "Waiting for you" : busy ? "Working" : "Activity"}</span>
        <span className={cn("min-w-0 truncate text-xs text-muted-foreground", shown && "flex-1")}>
          {shown ? "" : `${lines.length} ${lines.length === 1 ? "step" : "steps"}`}
        </span>
        <ChevronDown className={cn("size-3 text-muted-foreground", !shown && "-rotate-90")} />
      </button>
      {shown && (
        <div ref={box} className="max-h-80 overflow-y-auto border-t px-3 py-2 text-xs leading-5">
          {lines.map((line, i) =>
            line.text.startsWith("> ") ? (
              <pre key={i} className="m-0 mb-1 ml-14 border-l pl-2 font-mono text-[11px] whitespace-pre-wrap text-muted-foreground">
                {line.text.slice(2)}
              </pre>
            ) : (
              <div key={i} className="flex gap-2 break-all">
                <span className="w-12 shrink-0 text-muted-foreground/70">
                  {line.stage === lines[i - 1]?.stage ? "" : TITLES[line.stage]}
                </span>
                <span className="min-w-0 whitespace-pre-wrap">{line.text}</span>
              </div>
            ),
          )}
          {busy && !lines.length && <div className="text-muted-foreground">Starting the agent…</div>}
        </div>
      )}
    </div>
  );
}

function Asked({ text, files }: { text: string; files?: string[] }) {
  return (
    <div className="max-w-[80%] self-end rounded-2xl bg-message px-3.5 py-2 text-sm whitespace-pre-wrap">
      <Fold>{text}</Fold>
      {!!files?.length && (
        <div className="mt-1 text-xs text-muted-foreground">Attached: {files.map(folderName).join(", ")}</div>
      )}
    </div>
  );
}

function Answer({ text }: { text: string }) {
  return (
    <div className="flex items-start gap-1">
      <div className="min-w-0 flex-1 text-sm leading-relaxed">
        <Fold height={360}>
          <Markdown text={text} />
        </Fold>
      </div>
      <CopyButton text={text} title="Copy answer" />
    </div>
  );
}

function Tested({ tried }: { tried: { passed: boolean; ran: boolean; report: string } }) {
  return (
    <div className={cn(CARD, tried.passed ? "border-success/40" : "border-error/40")}>
      <h3 className="m-0 mb-1 flex items-center gap-2 text-sm font-semibold">
        <Dot tone={tried.passed ? "success" : "error"} />
        {tried.passed
          ? "Tested: the app was run and works"
          : tried.ran
            ? "Tested: the app did not pass"
            : "The test could not run"}
      </h3>
      <div className="text-sm text-muted-foreground">
        <Fold>
          <Markdown text={tried.report} />
        </Fold>
      </div>
    </div>
  );
}

/** Why a run ended early. It stays with its chat. */
function Failure({ error, busy, onContinue }: { error: string; busy: boolean; onContinue?: () => void }) {
  const go = onContinue && (
    <Button size="sm" disabled={busy} onClick={onContinue}>
      <RotateCw /> Continue
    </Button>
  );
  if (isStop(error))
    return (
      <div className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
        <span className="min-w-60 flex-1">
          You stopped this run. Nothing was added to your folder.{go && " It can go on from where it was."}
        </span>
        {go}
      </div>
    );
  return (
    <div className={cn(CARD, "border-error/40")}>
      <h3 className="m-0 mb-1 flex items-center gap-2 text-sm font-semibold">
        <Dot tone="error" /> Did not finish
      </h3>
      <div className="text-sm break-words whitespace-pre-wrap text-muted-foreground">
        <Fold>{error}</Fold>
      </div>
      {go && (
        <div className="mt-3 flex flex-wrap items-center gap-2">
          {go}
          <span className="text-xs text-muted-foreground">
            Finished tasks are kept. After a usage limit, you can choose another agent first.
          </span>
        </div>
      )}
    </div>
  );
}

/** A task the user is asked about: a yes, a stop, or what should be different. */
function Ready({ approval, onAnswer, onChanges }: Pick<LiveProps, "onAnswer" | "onChanges"> & { approval: Approval }) {
  const [wanted, setWanted] = useState<string | null>(null);
  return (
    <div className={cn(CARD, "border-warning/50")}>
      <h3 className="m-0 mb-1 text-sm font-semibold">
        Task {approval.task} is ready: {approval.title}
      </h3>
      <p className="mt-0 mb-3 text-sm text-muted-foreground">
        It passed its checks. Approve to commit it, or say what should be different.
      </p>
      <div className="flex flex-wrap gap-2">
        <Button variant="primary" onClick={() => onAnswer({ approve: true })}>
          Approve
        </Button>
        <Button onClick={onChanges}>See changes</Button>
        <Button onClick={() => setWanted(wanted === null ? "" : null)}>Ask for changes</Button>
        <Button variant="ghost" onClick={() => onAnswer({ approve: false })}>
          Stop run
        </Button>
      </div>
      {wanted !== null && (
        <form
          className="mt-2 flex gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            if (wanted.trim()) onAnswer({ approve: false, change: wanted.trim() });
          }}
        >
          <Input autoFocus value={wanted} placeholder="What should be different?" onChange={(e) => setWanted(e.target.value)} />
          <Button type="submit" variant="primary" disabled={!wanted.trim()}>
            Send
          </Button>
        </form>
      )}
    </div>
  );
}

/** What this message taught the project, so it need not be said again. */
function Learned({ path, items, onAct }: { path: string; items: string[]; onAct: LiveProps["onAct"] }) {
  const [gone, setGone] = useState<string[]>([]);
  return items.map((item) => (
    <p key={item} className="m-0 flex flex-wrap items-baseline gap-x-1.5 text-xs text-muted-foreground">
      <Lightbulb className="size-3.5 shrink-0 self-center text-warning" />
      {gone.includes(item) ? "Forgotten:" : "Saved as a requirement:"}
      <span className={cn("text-foreground", gone.includes(item) && "line-through")}>{item}</span>
      {!gone.includes(item) && (
        <button
          type="button"
          className="underline underline-offset-2"
          onClick={() =>
            void onAct(async () => {
              await api.forgetRequirement(path, item);
              setGone((all) => [...all, item]);
            })
          }
        >
          Forget
        </button>
      )}
    </p>
  ));
}

function History({ turns }: { turns: Turn[] }) {
  return turns.map((turn, i) => (
    <Fragment key={i}>
      <Asked text={turn.message} />
      <Answer text={turn.reply} />
    </Fragment>
  ));
}

function PlanCard({ plan, children }: { plan: Plan; children?: React.ReactNode }) {
  return (
    <div className={CARD}>
      <h3 className="m-0 mb-1 text-sm font-semibold">Plan</h3>
      <div className="mb-3 text-sm leading-relaxed">
        <Fold height={110}>
          <Markdown text={plan.summary} breaks={false} />
        </Fold>
      </div>
      {plan.tasks.map((task, i) => (
        <div key={i} className="mb-3 flex gap-3">
          <span className="grid size-5 shrink-0 place-items-center rounded-full bg-accent text-[11px] font-medium">{i + 1}</span>
          <div className="min-w-0">
            <div className="text-sm font-medium">{task.title}</div>
            <Fold height={120}>
              <Markdown text={task.instructions} className="my-1 text-sm leading-relaxed text-muted-foreground" />
              {task.acceptance.map((item, j) => (
                <div key={j} className="flex items-start gap-1.5 text-xs text-muted-foreground">
                  <Check className="mt-0.5 size-3 shrink-0" />
                  <Markdown text={item} breaks={false} />
                </div>
              ))}
            </Fold>
          </div>
        </div>
      ))}
      {children}
    </div>
  );
}

type LiveProps = {
  session: Session;
  feed: Line[];
  /** Something is at work, here or in another chat. */
  busy: boolean;
  /** It is this chat. */
  working: boolean;
  /** Branches already merged into the folder from this window. */
  applied: string[];
  /** The branch the folder is on. */
  current: string | null;
  onApply: (branch: string) => void;
  onCommit: () => void;
  /** Start the project and show it. */
  onRun: () => void;
  onSession: (session: Session | null) => void;
  /** The user approved the plan. */
  onExecute: () => void;
  onAct: (work: () => Promise<void>) => Promise<void>;
  onChanges: () => void;
  /** The right panel, which holds what to do with a finished run. */
  onShowPanel: () => void;
  onRevise: (feedback: string) => void;
  approval: Approval | null;
  onAnswer: (reply: StepAnswer) => void;
  /** Carries on a run that ended early. */
  onContinue: () => void;
};

export function Live({ session, feed, busy, working, applied, current, onApply, onCommit, onRun, onSession, onExecute, onAct, onChanges, onShowPanel, onRevise, approval, onAnswer, onContinue }: LiveProps) {
  const { plan, result } = session;
  const goOn = session.resumable ? onContinue : undefined;
  const [saved, setSaved] = useState<string[]>([]);
  const [feedback, setFeedback] = useState<string | null>(null);
  if (!session.goal) return <History turns={session.history} />;
  if (plan && !plan.tasks.length) {
    const branch = plan.pending;
    return (
      <>
        <History turns={session.history} />
        <Asked text={session.goal} files={session.files} />
        <Feed lines={feed} busy={working} />
        {plan.answer && <Answer text={plan.answer} />}
        <Learned path={session.path} items={plan.requirements} onAct={onAct} />
        {plan.action === "apply" &&
          (branch && !applied.includes(branch) ? (
            <Button variant="primary" className="self-start" disabled={busy} onClick={() => onApply(branch)}>
              Apply the changes to my folder
            </Button>
          ) : (
            <p className="m-0 text-sm text-muted-foreground">
              {branch ? "Already applied to your folder." : "There is no run waiting to be applied in this chat."}
            </p>
          ))}
        {plan.action === "run" && (
          <Button variant="primary" className="self-start" onClick={onRun}>
            <Play /> Run app
          </Button>
        )}
        {session.tried && <Tested tried={session.tried} />}
        {plan.action === "test" && !session.tried && (
          <Button
            variant="primary"
            className="self-start"
            disabled={busy}
            onClick={() => void onAct(async () => onSession({ ...session, tried: await api.testProject(session.chat, session.path) }))}
          >
            Run and test the project
          </Button>
        )}
        {plan.action === "commit" && (
          <Button variant="primary" className="self-start" disabled={busy} onClick={onCommit}>
            Commit the changes in my folder
          </Button>
        )}
        {session.failed && <Failure error={session.failed} busy={busy} />}
      </>
    );
  }
  // Planning a fix after testing belongs below the plan card, with the rest of the run.
  const worked = feed.findIndex((line) => line.stage !== "plan");
  const planned = worked < 0 ? feed.length : worked;
  return (
    <>
      <History turns={session.history} />
      <Asked text={session.goal} files={session.files} />
      {/* In the order it happened: reading, then the plan, then the work on it. */}
      <Feed lines={feed.slice(0, planned)} busy={working && !plan} />
      {!session.approved && session.failed && <Failure error={session.failed} busy={busy} />}
      {plan && (
        <PlanCard plan={plan}>
          {plan.direct && !session.approved && (
            <p className="mt-0 mb-2 text-xs text-muted-foreground">
              A small change: the planner makes it itself, without a separate review.
            </p>
          )}
          {!session.approved && (
            <div className="flex gap-2">
              <Button
                variant="primary"
                disabled={busy}
                onClick={onExecute}
              >
                Approve and run
              </Button>
              <Button disabled={busy} onClick={() => setFeedback(feedback === null ? "" : null)}>
                Change plan
              </Button>
              <Button variant="ghost" disabled={busy} onClick={() => onSession(null)}>
                Discard
              </Button>
            </div>
          )}
          {!session.approved && feedback !== null && (
            <form
              className="mt-2 flex gap-2"
              onSubmit={(e) => {
                e.preventDefault();
                if (busy || !feedback.trim()) return;
                setFeedback(null);
                onRevise(feedback.trim());
              }}
            >
              <Input autoFocus value={feedback} placeholder="What should be different?" onChange={(e) => setFeedback(e.target.value)} />
              <Button type="submit" variant="primary" disabled={busy || !feedback.trim()}>
                Plan again
              </Button>
            </form>
          )}
        </PlanCard>
      )}
      {plan && <Learned path={session.path} items={plan.requirements} onAct={onAct} />}
      {session.approved && (
        <Feed lines={feed.slice(planned)} busy={working && !result} waiting={!!approval} />
      )}
      {session.approved && session.failed && <Failure error={session.failed} busy={busy} onContinue={goOn} />}
      {approval && <Ready approval={approval} onAnswer={onAnswer} onChanges={onChanges} />}
      {result && (
        <>
          {result.tried && <Tested tried={result.tried} />}
          <div className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
            <span className="flex min-w-60 flex-1 items-start gap-1.5">
              {applied.includes(result.branch) ? (
                <Check className="mt-0.5 size-4 shrink-0 text-success" />
              ) : (
                <CirclePause className="mt-0.5 size-4 shrink-0 text-warning" />
              )}
              <span>
                {applied.includes(result.branch)
                  ? `Added to ${current ?? "your folder"}.`
                  : result.held
                    ? result.tried
                      ? `Not added to ${current ?? "your folder"}, because ${result.tried.ran ? "the test did not pass. Send a message to have it fixed, or add it anyway." : "the test could not run."}`
                      : `Not added to ${current ?? "your folder"}, because the work before it did not pass a test.`
                    : "Done, but not added to your folder yet."}
                {plan?.direct && " It was a small change, so it was not reviewed or tested."}
              </span>
            </span>
            <span className="flex gap-1.5">
              {!applied.includes(result.branch) && result.tried && !result.tried.ran && (
                <Button size="sm" disabled={busy} onClick={onContinue}>
                  <RotateCw /> Test again
                </Button>
              )}
              {!applied.includes(result.branch) && (
                <Button size="sm" disabled={busy} onClick={() => onApply(result.branch)}>
                  {result.held ? "Add it anyway" : "Add it"}
                </Button>
              )}
              <Button size="sm" onClick={onChanges}>
                See changes
              </Button>
              <Button variant="ghost" size="sm" title="Undo, commit, push or open a pull request" onClick={onShowPanel}>
                More
              </Button>
            </span>
          </div>
          {result.lessons.map((lesson) => (
            <div key={lesson} className={cn(CARD, "flex items-center gap-3 py-3")}>
              <Lightbulb className="size-4 shrink-0 text-warning" />
              <span className="flex-1 text-sm">
                <b className="font-medium">Remember for this project?</b> {lesson}
              </span>
              <Button
                size="sm"
                disabled={saved.includes(lesson)}
                onClick={() =>
                  void onAct(async () => {
                    await api.rememberLesson(session.path, lesson);
                    setSaved([...saved, lesson]);
                  })
                }
              >
                {saved.includes(lesson) ? "Saved" : "Remember"}
              </Button>
            </div>
          ))}
        </>
      )}
    </>
  );
}

type PublishProps = {
  session: Session;
  result: NonNullable<Session["result"]>;
  busy: boolean;
  applied: string[];
  /** The branch the folder is on, which is what gets pushed. */
  current: string | null;
  /** A folder without git, which has nothing to publish. */
  plain: boolean;
  onSession: (session: Session) => void;
  onAct: (work: () => Promise<void>) => Promise<void>;
};

/** Sends the work to GitHub. It lives in the right panel. */
export function Publish({ session, result, busy, applied, current, plain, onSession, onAct }: PublishProps) {
  const { draft, published } = session;
  const [url, setUrl] = useState("");
  const ready = result.canPublish && applied.includes(result.branch) && !!current;
  return (
    <div className={cn(CARD, "p-3")}>
      <h3 className="m-0 mb-2 flex items-center gap-2 text-sm font-semibold">
        <GitPullRequest className="size-4" /> Publish
      </h3>
      {current && (
        <p className="my-1 flex items-center gap-1.5 text-sm">
          <GitBranch className="size-3.5 text-muted-foreground" />
          <code className="min-w-0 truncate font-mono text-xs">{current}</code>
          <CopyButton text={current} title="Copy branch name" />
        </p>
      )}
      <div className="mt-2 flex flex-col gap-2">
        <Button
          disabled={busy || !ready || session.pushed || !!published}
          onClick={() =>
            void onAct(async () => {
              await api.push(session.path);
              onSession({ ...session, pushed: true });
            })
          }
        >
          <GitBranch /> {session.pushed ? "Pushed" : `Push ${current ?? "branch"}`}
        </Button>
        <Button
          disabled={busy || !ready || !!draft}
          onClick={() =>
            void onAct(async () => {
              const next = await api.draft(session.chat, session.path, result.branch);
              onSession({ ...session, draft: next });
            })
          }
        >
          <GitPullRequest /> Create pull request
        </Button>
      </div>
      {!result.canPublish &&
        (plain ? (
          <p className="mt-2 mb-0 text-xs leading-relaxed text-muted-foreground">
            This folder has no git repository, so there is nothing to push.
          </p>
        ) : (
          <form
            className="mt-3 flex flex-col gap-2 border-t pt-3"
            onSubmit={(e) => {
              e.preventDefault();
              void onAct(async () => {
                await api.addRemote(session.path, url);
                onSession({ ...session, result: { ...result, canPublish: true } });
              });
            }}
          >
            <p className="m-0 text-xs leading-relaxed text-muted-foreground">
              To push or open a pull request, add the address of your GitHub repository.
            </p>
            <Input value={url} placeholder="https://github.com/you/project.git" onChange={(e) => setUrl(e.target.value)} />
            <Button type="submit" disabled={busy || !url.trim()}>
              Add remote
            </Button>
          </form>
        ))}
      {draft && (
        <div className="mt-2 flex flex-col gap-2">
          <Input
            value={draft.title}
            disabled={!!published}
            onChange={(e) => onSession({ ...session, draft: { ...draft, title: e.target.value } })}
          />
          <textarea
            rows={6}
            value={draft.body}
            disabled={!!published}
            onChange={(e) => onSession({ ...session, draft: { ...draft, body: e.target.value } })}
            className="rounded-lg border border-input bg-popover p-2.5 text-sm outline-none focus:border-primary"
          />
          {!published && (
            <Button
              variant="primary"
              className="self-start"
              disabled={busy}
              onClick={() =>
                void onAct(async () => {
                  const sent = await api.publish(session.path, draft);
                  onSession({ ...session, published: sent });
                })
              }
            >
              Push and open pull request
            </Button>
          )}
        </div>
      )}
      {published && (
        <p className="mb-0 text-xs break-all text-muted-foreground">Pushed {published.branch}.</p>
      )}
      {published?.url && (
        <p className="my-2 flex items-center gap-1 text-sm">
          <span className="min-w-0 break-all">
            {published.updated ? "The open pull request has the new commits: " : "Pull request: "}
            {published.url}
          </span>
          <CopyButton text={published.url} title="Copy link" />
        </p>
      )}
      {published?.pushedOnly && (
        <p className="text-sm text-error">Pushed, but could not open the pull request: {published.pushedOnly}</p>
      )}
      <p className="mt-3 mb-0 border-t pt-2 text-xs text-muted-foreground">
        {(["claude", "opencode", "codex"] as const)
          .filter((cli) => result.usage[cli].calls > 0)
          .map((cli) => `${CLI_NAMES[cli]} ${result.usage[cli].calls} ${result.usage[cli].calls === 1 ? "call" : "calls"}`)
          .join(" · ")}
      </p>
    </div>
  );
}

/** A run from before chats were kept, or one that failed. */
export function Past({ run, busy, onChanges, onContinue }: { run: PastRun; busy: boolean; onChanges?: () => void; onContinue?: () => void }) {
  return (
    <>
      <div className="max-w-[80%] self-end rounded-2xl bg-message px-3.5 py-2 text-sm whitespace-pre-wrap">
        <Fold>{run.goal}</Fold>
      </div>
      <div className={cn(CARD, "flex items-center gap-2 py-3 text-sm")}>
        <Dot tone={run.outcome === "passed" ? "success" : "error"} />
        <b className="font-medium">{run.outcome === "passed" ? "Passed" : "Failed"}</b>
        {run.seconds !== undefined && <span className="text-muted-foreground">in {clock(run.seconds * 1000)}</span>}
        <span className="flex-1" />
        {onContinue && (
          <Button size="sm" disabled={busy} onClick={onContinue}>
            <RotateCw /> Continue
          </Button>
        )}
        {onChanges && (
          <Button size="sm" onClick={onChanges}>
            See changes
          </Button>
        )}
      </div>
      <PlanCard plan={run.plan}>
        {run.tasks?.flatMap((task) =>
          task.rejections.map((reason, i) => (
            <p key={task.title + i} className="my-1 text-xs text-muted-foreground">
              {task.title}: rejected, {reason}
            </p>
          )),
        )}
        {run.error && <p className="text-sm whitespace-pre-wrap text-error">{run.error}</p>}
      </PlanCard>
      {run.app_test && <Tested tried={run.app_test} />}
    </>
  );
}

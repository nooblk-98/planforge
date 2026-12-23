import { useEffect, useRef } from "react";
import { api } from "./api";
import { follows, isStop, type Queued, type Work } from "./session";
import { notifies } from "./util";

/** What Windows says when a chat stops working and the user is in another window. */
const NEWS = {
  approval: "A task is ready. It needs your approval.",
  plan: "The plan is ready. It needs your approval.",
  answer: "Answered.",
  added: "Done, and added to your folder.",
  waiting: "Done, but not added to your folder. Open it to decide.",
  failed: "The run did not finish.",
};

type Props = {
  work: Work;
  name: string;
  /** Its messages that wait for their turn. */
  waiting: Queued[];
  applied: string[];
  /** The runs that were offered to the folder already. */
  offered: Set<string>;
  onSave: () => void;
  onAdd: (branch: string) => void;
  onNext: () => void;
};

/** Looks after one open chat, also when another one is on screen. It shows nothing. */
export function Keeper({ work, name, waiting, applied, offered, onSave, onAdd, onNext }: Props) {
  const { session, busy, approval } = work;
  const { goal, plan, result, failed } = session;

  // Every message is kept with its chat.
  useEffect(() => {
    if (goal) onSave();
  }, [goal, plan, result, failed, session.branch]);

  // A finished run goes straight onto the branch that is checked out. Undo takes it back.
  // One that did not pass its test waits for the user.
  const adding = result && !result.held && !offered.has(result.branch);
  useEffect(() => {
    if (!result || !adding || busy) return;
    offered.add(result.branch);
    onAdd(result.branch);
  }, [result?.branch, busy]);

  const next = follows(work, waiting, applied);
  useEffect(() => {
    if (next) onNext();
  }, [next]);

  // Told by Windows when the chat needs the user or ends, if they are in another window.
  const news = ((): keyof typeof NEWS | null => {
    if (!goal) return null;
    if (approval) return "approval";
    if (busy || next || adding) return null;
    if (failed) return isStop(failed) ? null : "failed";
    if (result) return applied.includes(result.branch) ? "added" : "waiting";
    return !plan ? null : plan.tasks.length ? "plan" : "answer";
  })();
  const told = useRef("");
  useEffect(() => {
    if (!news) return;
    const key = [session.history.length, news, approval?.task, approval?.diff.length].join(" ");
    if (told.current === key) return;
    told.current = key;
    if (!document.hasFocus() && notifies()) void api.notify(name, NEWS[news]).catch(() => {});
  }, [news, approval, session.history]);

  return null;
}

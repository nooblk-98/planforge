import { ChevronDown, Gauge, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { CLIS } from "./agents";
import { api, CLI_NAMES, type Cli, type Limits, type Status } from "./api";
import { CARD } from "./Thread";
import { Button, cn, Spinner } from "./ui";

type Read = { limits?: Limits; error?: string };

// Kept while the app is open, so showing the panel again does not ask again.
let last: Partial<Record<Cli, Read>> = {};
// Folded until opened, and then left the way it was.
let wasOpen = false;

const when = (at: number | string | null) => {
  if (at === null) return "";
  const date = new Date(typeof at === "number" ? at * 1000 : at);
  if (Number.isNaN(date.getTime())) return "";
  const today = date.toDateString() === new Date().toDateString();
  return `resets ${date.toLocaleString([], today ? { timeStyle: "short" } : { weekday: "short", hour: "numeric", minute: "2-digit" })}`;
};

/** How much of each signed-in subscription is used, as its own CLI reports it. */
export function UsageCard({ statuses, busy }: { statuses: Partial<Record<Cli, Status>>; busy: boolean }) {
  const [reads, setReads] = useState(last);
  const [asking, setAsking] = useState(false);
  const [open, setOpen] = useState(wasOpen);
  const connected = CLIS.filter((cli) => statuses[cli]?.connected);
  const key = connected.join();

  const ask = useCallback(
    async (clis: Cli[]) => {
      setAsking(true);
      await Promise.all(
        clis.map(async (cli) => {
          const read: Read = await api.limits(cli).then(
            (limits) => ({ limits }),
            (e) => ({ error: String(e) }),
          );
          last = { ...last, [cli]: read };
          setReads(last);
        }),
      );
      setAsking(false);
    },
    [],
  );

  const allowGo = async (allowed: boolean) => {
    await api.setGoUsage(allowed);
    await ask(["opencode"]);
  };

  // Asked when a sign-in is first seen, and again after a run has used some.
  useEffect(() => {
    if (!busy) void ask(key ? (key.split(",") as Cli[]) : []);
  }, [key, busy, ask]);

  return (
    <div className={cn(CARD, "p-3")}>
      <h3 className="m-0 flex items-center gap-2 text-sm font-semibold">
        <button
          type="button"
          aria-expanded={open}
          className="flex flex-1 items-center gap-2 py-1 text-left"
          onClick={() => setOpen((wasOpen = !open))}
        >
          <Gauge className="size-4" /> <span className="flex-1">Usage</span>
          <ChevronDown className={cn("size-3.5 text-muted-foreground", !open && "-rotate-90")} />
        </button>
        {open && (
          <Button variant="muted" size="sm" title="Check again" disabled={asking} onClick={() => void ask(connected)}>
            {asking ? <Spinner /> : <RefreshCw />}
          </Button>
        )}
      </h3>
      {open && (
        <div className="mt-1">
      {!connected.length && <p className="my-0 text-xs text-muted-foreground">No subscription is connected.</p>}
      {connected.map((cli) => {
        const { limits, error } = reads[cli] ?? {};
        return (
          <div key={cli} className="border-t py-2 first:border-t-0">
            <div className="flex justify-between text-xs font-medium">
              <span>{CLI_NAMES[cli]}</span>
              {cli === "opencode" && !!limits?.windows.length && <span className="font-normal text-muted-foreground">Go</span>}
              {limits?.plan && <span className="font-normal text-muted-foreground capitalize">{limits.plan}</span>}
            </div>
            {limits?.windows.map((w) => (
              <div key={w.label} className="mt-1.5">
                <div className="flex justify-between gap-2 text-xs text-muted-foreground">
                  <span>
                    {w.label} · {Math.round(w.used_percent)}% used
                  </span>
                  <span>{when(w.resets_at)}</span>
                </div>
                <div className="mt-0.5 h-1.5 overflow-hidden rounded-full bg-accent">
                  <div
                    className={cn("h-full rounded-full", w.used_percent >= 90 ? "bg-error" : w.used_percent >= 70 ? "bg-warning" : "bg-primary")}
                    style={{ width: `${w.used_percent}%` }}
                  />
                </div>
              </div>
            ))}
            {!!limits?.spent.length && (
              <p className="my-1 text-xs text-muted-foreground">
                Last 30 days on this PC:{" "}
                {limits.spent.map(([name, value]) => `${name.toLowerCase()} ${value}`).join(", ")}.
              </p>
            )}
            {limits?.can_allow && (
              <div className="my-1">
                <Button size="sm" disabled={asking} onClick={() => void allowGo(true)}>
                  Show Go plan limits
                </Button>
                <p className="mt-1 mb-0 text-xs text-muted-foreground">
                  Reads your OpenCode Go key from OpenCode's file and sends it only to opencode.ai.
                </p>
              </div>
            )}
            {limits?.problem && <p className="my-1 text-xs break-words text-muted-foreground">{limits.problem}</p>}
            {cli === "opencode" && (!!limits?.windows.length || !!limits?.problem) && (
              <button type="button" className="text-xs text-muted-foreground underline underline-offset-2" onClick={() => void allowGo(false)}>
                Stop reading the Go key
              </button>
            )}
            {limits && !limits.windows.length && !limits.spent.length && !limits.can_allow && !limits.problem && (
              <p className="my-1 text-xs text-muted-foreground">It reports no plan limits for this sign-in.</p>
            )}
            {error && <p className="my-1 text-xs break-words text-muted-foreground">{error}</p>}
          </div>
        );
      })}
        </div>
      )}
    </div>
  );
}

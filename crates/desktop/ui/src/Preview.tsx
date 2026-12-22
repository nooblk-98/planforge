import { ExternalLink, Play, RotateCw, Square, X } from "lucide-react";
import { useEffect, useRef } from "react";
import { Button, Input, Spinner } from "./ui";

/** The project that was started from this window. */
export type App = {
  path: string;
  /** Run again with this; empty lets PlanForge work it out. */
  command: string;
  /** What actually ran. Null while starting, or when PlanForge serves the pages. */
  ran: string | null;
  url: string | null;
  log: string[];
  running: boolean;
  /** It is the run's own copy, not yet in the user's folder. */
  copy: boolean;
  error: string;
  /** Changes to load the page again. */
  reload: number;
};

type Props = {
  app: App;
  onCommand: (command: string) => void;
  onStart: () => void;
  onStop: () => void;
  onReload: () => void;
  onBrowser: (url: string) => void;
  onClose: () => void;
};

export function Preview({ app, ...on }: Props) {
  const log = useRef<HTMLPreElement>(null);
  useEffect(() => {
    if (log.current) log.current.scrollTop = log.current.scrollHeight;
  }, [app.log]);
  return (
    <aside className="flex w-[46%] min-w-96 shrink-0 flex-col border-l">
      <div className="flex h-13 shrink-0 items-center gap-1 border-b px-2">
        <span className="min-w-0 flex-1 truncate px-1 font-mono text-xs" title={app.url ?? ""}>
          {app.url ?? (app.running ? "Starting…" : "Not running")}
        </span>
        {app.url && (
          <>
            <Button variant="muted" size="icon" title="Reload the page" onClick={on.onReload}>
              <RotateCw />
            </Button>
            <Button variant="muted" size="icon" title="Open in browser" onClick={() => on.onBrowser(app.url!)}>
              <ExternalLink />
            </Button>
          </>
        )}
        {app.running ? (
          <Button variant="muted" size="icon" title="Stop the app" onClick={on.onStop}>
            <Square />
          </Button>
        ) : (
          <Button variant="muted" size="icon" title="Run the app" onClick={on.onStart}>
            <Play />
          </Button>
        )}
        <Button variant="muted" size="icon" title="Close preview" onClick={on.onClose}>
          <X />
        </Button>
      </div>
      <form
        className="flex items-center gap-2 border-b px-3 py-2"
        onSubmit={(e) => {
          e.preventDefault();
          on.onStart();
        }}
      >
        <Input
          value={app.command}
          placeholder={app.ran ?? "Run command (empty: PlanForge works it out)"}
          className="font-mono text-xs"
          onChange={(e) => on.onCommand(e.target.value)}
        />
        <Button type="submit" size="sm">
          {app.running ? "Restart" : "Run"}
        </Button>
      </form>
      {app.copy && (
        <p className="m-0 border-b px-3 py-1.5 text-xs text-warning">
          This is the new version from the run. It is not in your folder until you apply it.
        </p>
      )}
      {app.error && <p className="m-0 border-b px-3 py-2 text-sm whitespace-pre-wrap text-error">{app.error}</p>}
      <div className="grid min-h-0 flex-1 place-items-center">
        {app.url ? (
          <iframe
            key={`${app.url} ${app.reload}`}
            src={app.url}
            title="App preview"
            sandbox="allow-scripts allow-same-origin allow-forms allow-modals allow-popups"
            className="size-full border-0 bg-white"
          />
        ) : (
          app.running && (
            <p className="flex items-center gap-2 px-6 text-center text-sm text-muted-foreground">
              <Spinner /> Waiting for the app to give an address. An app with its own window opens by itself.
            </p>
          )
        )}
      </div>
      <pre ref={log} className="m-0 h-36 shrink-0 overflow-auto border-t px-3 py-2 font-mono text-[11px] leading-4 whitespace-pre-wrap text-muted-foreground">
        {app.log.join("\n")}
      </pre>
    </aside>
  );
}

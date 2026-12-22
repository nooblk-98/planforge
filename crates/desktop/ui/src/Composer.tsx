import { ArrowUp, Square, Terminal } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api, type Cli, type Project, type Stage, type Status } from "./api";
import { ModelPicker } from "./ModelPicker";
import { TITLES } from "./steps";
import { Button, cn } from "./ui";

type Props = {
  project: Project;
  stages: Stage[];
  statuses: Partial<Record<Cli, Status>>;
  busy: boolean;
  onStages: (stages: Stage[]) => void;
  onError: (error: string) => void;
  onPlan: (project: Project, goal: string, test: string, setup: string) => void;
};

export function Composer({ project, stages, statuses, busy, onStages, onError, onPlan }: Props) {
  const [goal, setGoal] = useState("");
  const [test, setTest] = useState(project.test);
  const [setup, setSetup] = useState(project.setup);
  const [commands, setCommands] = useState(false);
  const box = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    setTest(project.test);
    setSetup(project.setup);
    box.current?.focus();
  }, [project.path, project.test, project.setup]);

  const send = () => {
    if (busy || !goal.trim()) return;
    onPlan(project, goal.trim(), test, setup);
    setGoal("");
  };

  return (
    <div className="mx-auto w-full max-w-[48rem] px-4 pb-4">
      <div className="rounded-2xl border bg-card p-2.5 shadow-lg shadow-black/5 focus-within:border-input dark:shadow-black/60">
        <textarea
          ref={box}
          value={goal}
          rows={2}
          placeholder="Describe a change to plan"
          onChange={(e) => setGoal(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              send();
            }
          }}
          className="max-h-48 w-full resize-none bg-transparent px-1.5 py-1 text-sm leading-relaxed outline-none [field-sizing:content] placeholder:text-muted-foreground"
        />
        {commands && (
          <div className="mb-1.5 grid grid-cols-2 gap-2 border-t pt-2">
            {(
              [
                ["Test", test, setTest, "cargo test"],
                ["Setup", setup, setSetup, "npm ci"],
              ] as const
            ).map(([name, value, set, hint]) => (
              <label key={name} className="flex items-center gap-2 rounded-lg bg-muted px-2 text-xs text-muted-foreground">
                {name}
                <input
                  value={value}
                  placeholder={hint}
                  onChange={(e) => set(e.target.value)}
                  className="h-7 min-w-0 flex-1 bg-transparent font-mono text-foreground outline-none"
                />
              </label>
            ))}
          </div>
        )}
        <div className="flex flex-wrap items-center gap-0.5">
          {stages.map((stage) => (
            <ModelPicker
              key={stage.stage}
              stage={stage}
              label={TITLES[stage.stage]}
              statuses={statuses}
              onStages={onStages}
              onError={onError}
            />
          ))}
          <Button
            variant="muted"
            size="sm"
            title="Test and setup commands"
            className={cn(commands && "bg-accent")}
            onClick={() => setCommands(!commands)}
          >
            <Terminal />
            {test ? <span className="max-w-32 truncate font-mono font-normal">{test}</span> : "No test"}
          </Button>
          <span className="flex-1" />
          {busy ? (
            <Button variant="primary" size="icon" className="rounded-full" title="Stop" onClick={() => void api.stop()}>
              <Square className="fill-current" />
            </Button>
          ) : (
            <Button variant="primary" size="icon" className="rounded-full" title="Plan" disabled={!goal.trim()} onClick={send}>
              <ArrowUp />
            </Button>
          )}
        </div>
      </div>
    </div>
  );
}

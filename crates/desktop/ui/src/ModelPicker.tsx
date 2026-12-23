import { Popover } from "@base-ui/react/popover";
import { Check, ChevronDown, RefreshCw, Search } from "lucide-react";
import { useState } from "react";
import { useModels } from "./agents";
import { api, CLI_NAMES, type Cli, type Stage, type Status } from "./api";
import { Button, cn, Dot, Spinner } from "./ui";
import { modelName } from "./util";

type Props = {
  stage: Stage;
  statuses: Partial<Record<Cli, Status>>;
  onStages: (stages: Stage[]) => void;
  onError: (error: string) => void;
  label?: string;
  variant?: "muted" | "outline";
};

/** Picks a stage's agent and model, from the list each installed CLI reports. */
export function ModelPicker({ stage, statuses, onStages, onError, label, variant = "muted" }: Props) {
  const [open, setOpen] = useState(false);
  const [cli, setCli] = useState<Cli>(stage.cli);
  const [query, setQuery] = useState("");
  const { models, error, reload } = useModels(cli, open);

  const choose = async (model: string | null) => {
    setOpen(false);
    try {
      let next: Stage[] | undefined;
      if (cli !== stage.cli) next = await api.setCli(stage.stage, cli);
      next = await api.setModel(stage.stage, model);
      onStages(next);
      onError("");
    } catch (e) {
      onError(String(e));
    }
  };

  const think = async (effort: string | null) => {
    try {
      onStages(await api.setEffort(stage.stage, effort));
      onError("");
    } catch (e) {
      onError(String(e));
    }
  };

  // The chosen model's levels, or for any other name those every model has.
  const efforts =
    models?.find((m) => m.id === stage.model)?.efforts ??
    (models ?? []).map((m) => m.efforts).reduce((all, one) => all.filter((e) => one.includes(e)), models?.[0]?.efforts ?? []);

  const needle = query.trim().toLowerCase();
  const shown = (models ?? []).filter((m) => `${m.id} ${m.name} ${m.detail}`.toLowerCase().includes(needle));
  const selected = cli === stage.cli ? stage.model : undefined;

  const row = (id: string | null, name: string, detail: string) => (
    <button
      key={id ?? ""}
      type="button"
      onClick={() => void choose(id)}
      className="flex w-full items-center gap-2 rounded-md px-2.5 py-1.5 text-left hover:bg-accent"
    >
      <span className="min-w-0 flex-1">
        <span className="block truncate text-sm font-medium">{name}</span>
        {detail && <span className="block truncate text-xs text-muted-foreground">{detail}</span>}
      </span>
      {selected === id && <Check className="size-4 shrink-0 text-primary" />}
    </button>
  );

  return (
    <Popover.Root
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (next) {
          setCli(stage.cli);
          setQuery("");
        }
      }}
    >
      <Popover.Trigger
        render={
          <Button variant={variant} size="sm" className="max-w-72 gap-1.5" title={stage.model ?? undefined}>
            {label && <span className="text-foreground">{label}</span>}
            <span className="truncate font-normal">
              {stage.model ? modelName(stage.model) : (label === CLI_NAMES[stage.cli] ? "default model" : CLI_NAMES[stage.cli])}
            </span>
            {stage.effort && <span className="font-normal text-muted-foreground">{stage.effort}</span>}
            {stage.skills.length > 0 && label && (
              <span className="rounded-full bg-accent px-1.5 text-[10px]">{stage.skills.length}</span>
            )}
            <ChevronDown className="size-3! text-muted-foreground" />
          </Button>
        }
      />
      <Popover.Portal>
        <Popover.Positioner sideOffset={6} align="start" className="z-50">
          <Popover.Popup className="flex h-96 w-[28rem] overflow-hidden rounded-xl border bg-popover shadow-xl outline-none pop">
            <div className="flex w-28 shrink-0 flex-col gap-0.5 border-r bg-muted p-1.5">
              {stage.choices.map((c) => (
                <button
                  key={c}
                  type="button"
                  onClick={() => setCli(c)}
                  className={cn(
                    "flex items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs font-medium",
                    c === cli ? "bg-popover shadow-xs" : "text-muted-foreground",
                  )}
                >
                  <Dot tone={statuses[c] ? (statuses[c].connected ? "success" : "error") : "idle"} />
                  {CLI_NAMES[c]}
                </button>
              ))}
            </div>
            <div className="flex min-w-0 flex-1 flex-col">
              <div className="flex items-center gap-2 border-b px-2.5">
                <Search className="size-3.5 text-muted-foreground" />
                <input
                  autoFocus
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder="Search models"
                  className="h-9 min-w-0 flex-1 bg-transparent text-sm outline-none"
                />
                <Button variant="muted" size="sm" title="Ask again" onClick={reload}>
                  <RefreshCw />
                </Button>
              </div>
              <div className="flex-1 overflow-y-auto p-1.5">
                {!needle && row(null, "Default", `Whatever ${CLI_NAMES[cli]} uses on its own`)}
                {shown.map((m) => row(m.id, m.name, m.detail))}
                {!models && !error && (
                  <p className="flex items-center gap-2 px-2.5 text-xs text-muted-foreground">
                    <Spinner /> Asking {CLI_NAMES[cli]} for its models
                  </p>
                )}
                {error && <p className="px-2.5 text-xs text-error">{error}</p>}
                {needle && !shown.some((m) => m.id === query.trim()) &&
                  row(query.trim(), `Use “${query.trim()}”`, "A model name that is not in the list")}
              </div>
              {cli === stage.cli && models && (
                <div className="border-t px-2.5 py-2">
                  <p className="m-0 mb-1 text-xs font-medium text-muted-foreground">Thinking</p>
                  {efforts.length || stage.effort ? (
                    <div className="flex flex-wrap gap-1">
                      {[null, ...efforts].map((level) => (
                        <button
                          key={level ?? ""}
                          type="button"
                          aria-pressed={stage.effort === level}
                          onClick={() => void think(level)}
                          className={cn(
                            "h-6 rounded-md border px-2 text-xs",
                            stage.effort === level ? "border-primary bg-primary text-white" : "hover:bg-accent",
                          )}
                        >
                          {level ?? "default"}
                        </button>
                      ))}
                    </div>
                  ) : (
                    <p className="m-0 text-xs text-muted-foreground">
                      {stage.model ? "This model has no thinking levels." : "Pick a model to choose its thinking level."}
                    </p>
                  )}
                </div>
              )}
            </div>
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}

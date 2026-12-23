import { Popover } from "@base-ui/react/popover";
import { Check, ChevronDown, ChevronRight, SlidersHorizontal, Trash2 } from "lucide-react";
import { Fragment, useEffect, useState } from "react";
import { api, type Presets, type Stage, type Status, type Cli, CLI_NAMES } from "./api";
import { ModelPicker } from "./ModelPicker";
import { TITLES } from "./steps";
import { Button, cn, Input } from "./ui";
import { modelName } from "./util";

type Props = {
  stages: Stage[];
  statuses: Partial<Record<Cli, Status>>;
  onStages: (stages: Stage[]) => void;
  onError: (error: string) => void;
  onSkills: () => void;
};

const POPUP = "rounded-xl border bg-popover shadow-xl outline-none pop";

const summary = (stage: Stage) =>
  [CLI_NAMES[stage.cli], stage.model ? modelName(stage.model) : "default model", stage.effort].filter(Boolean).join(" · ");

// Kept while the app is open, so another chat does not flash an empty name.
let known: Presets = { saved: [], builtIn: [], active: null };

/** The composer's stage choices: a preset, the pipeline, and each stage's settings behind Edit. */
export function PresetBar({ stages, statuses, onStages, onError, onSkills }: Props) {
  const [presets, setPresets] = useState<Presets>(known);
  const [deleting, setDeleting] = useState<string | null>(null);
  const [choosing, setChoosing] = useState(false);
  const [editing, setEditing] = useState(false);
  const [name, setName] = useState("");

  // Any change to a stage can change which preset matches.
  useEffect(() => {
    api.presets().then(setPresets, (e) => onError(String(e)));
  }, [stages]);
  useEffect(() => void (known = presets), [presets]);

  const run = async (work: () => Promise<void>) => {
    try {
      await work();
      onError("");
    } catch (e) {
      onError(String(e));
    }
  };

  const row = (preset: string, saved: boolean) => (
    <div key={preset} className="flex items-center rounded-md hover:bg-accent">
      <button
        type="button"
        className="flex h-8 min-w-0 flex-1 items-center gap-2 px-2 text-left text-sm"
        onClick={() => {
          setChoosing(false);
          void run(async () => onStages(await api.applyPreset(preset)));
        }}
      >
        <span className="min-w-0 flex-1 truncate">{preset}</span>
        {presets.active === preset && <Check className="size-4 text-primary" />}
      </button>
      {saved && (
        <button
          type="button"
          title={`Delete ${preset}`}
          className={cn("grid h-8 min-w-8 place-items-center px-1.5 text-xs font-medium", deleting === preset ? "text-error" : "text-muted-foreground hover:text-error")}
          onBlur={() => setDeleting(null)}
          onClick={() => {
            if (deleting !== preset) return setDeleting(preset);
            setDeleting(null);
            void run(async () => setPresets(await api.deletePreset(preset)));
          }}
        >
          {deleting === preset ? "Delete?" : <Trash2 className="size-3.5" />}
        </button>
      )}
    </div>
  );

  return (
    <div className="flex min-w-0 flex-1 items-center gap-1">
      <Popover.Root open={choosing} onOpenChange={setChoosing}>
        <Popover.Trigger render={<Button variant="muted" size="sm" title="Which agents and models do the work" />}>
          <SlidersHorizontal />
          <span className="max-w-32 truncate">{presets.active ?? "Custom"}</span>
          <ChevronDown className="size-3!" />
        </Popover.Trigger>
        <Popover.Portal>
          <Popover.Positioner side="top" align="start" sideOffset={6} className="z-40">
            <Popover.Popup className={cn(POPUP, "w-64 p-1")}>
              {presets.saved.map((p) => row(p, true))}
              {presets.saved.length > 0 && <div className="my-1 border-t" />}
              {presets.builtIn.map((p) => row(p, false))}
              <form
                className="mt-1 flex gap-1 border-t p-1 pt-2"
                onSubmit={(e) => {
                  e.preventDefault();
                  if (!name.trim()) return;
                  void run(async () => {
                    setPresets(await api.savePreset(name));
                    setName("");
                  });
                }}
              >
                <Input value={name} placeholder="Save current as…" onChange={(e) => setName(e.target.value)} />
                <Button type="submit" size="sm" className="h-8" disabled={!name.trim()}>
                  Save
                </Button>
              </form>
              <p className="m-0 px-2 py-1 text-xs text-muted-foreground">
                Built-in presets keep the agent you chose for each step. OpenCode steps keep their model.
              </p>
            </Popover.Popup>
          </Popover.Positioner>
        </Popover.Portal>
      </Popover.Root>

      <Popover.Root open={editing} onOpenChange={setEditing}>
        <div className="hidden min-w-0 items-center text-xs text-muted-foreground @xl:flex">
          {stages.map((stage, i) => (
            <Fragment key={stage.stage}>
              {i > 0 && <ChevronRight className="size-3 shrink-0 opacity-40" />}
              <button
                type="button"
                title={summary(stage)}
                className="rounded px-1 py-1 hover:bg-accent hover:text-foreground"
                onClick={() => setEditing(true)}
              >
                {TITLES[stage.stage]}
              </button>
            </Fragment>
          ))}
        </div>
        <Popover.Trigger render={<Button variant="muted" size="sm" title="Choose each step's agent and model" />}>Edit</Popover.Trigger>
        <Popover.Portal>
          <Popover.Positioner side="top" align="end" sideOffset={6} className="z-40">
            <Popover.Popup className={cn(POPUP, "max-h-[70vh] w-[27rem] overflow-y-auto p-2")}>
              {stages.map((stage) => (
                <div key={stage.stage} className="border-b py-1.5 last:border-b-0">
                  <div className="flex items-center gap-2">
                    <span className="w-16 text-sm font-medium">{TITLES[stage.stage]}</span>
                    <ModelPicker
                      stage={stage}
                      variant="outline"
                      statuses={statuses}
                      onStages={onStages}
                      onError={onError}
                      label={CLI_NAMES[stage.cli]}
                    />
                  </div>
                  {stage.skills.length > 0 && (
                    <p className="m-0 mt-0.5 truncate pl-18 text-xs text-muted-foreground">Skills: {stage.skills.join(", ")}</p>
                  )}
                </div>
              ))}
              <div className="flex items-center justify-between px-1 pt-1.5 text-xs text-muted-foreground">
                <span>Model and thinking open from each row.</span>
                <Button
                  variant="muted"
                  size="sm"
                  onClick={() => {
                    setEditing(false);
                    onSkills();
                  }}
                >
                  Manage skills
                </Button>
              </div>
            </Popover.Popup>
          </Popover.Positioner>
        </Popover.Portal>
      </Popover.Root>
    </div>
  );
}

import { Popover } from "@base-ui/react/popover";
import { ArrowRight, Check, ChevronDown, Trash2 } from "lucide-react";
import { Fragment, useEffect, useState } from "react";
import { api, type Presets, type Stage, type Status, type Cli, CLI_NAMES } from "./api";
import { ModelPicker } from "./ModelPicker";
import { TITLES } from "./steps";
import { Button, cn, Input } from "./ui";

type Props = {
  stages: Stage[];
  statuses: Partial<Record<Cli, Status>>;
  onStages: (stages: Stage[]) => void;
  onError: (error: string) => void;
  onSkills: () => void;
};

const POPUP = "rounded-xl border bg-popover shadow-xl outline-none";

const summary = (stage: Stage) =>
  [CLI_NAMES[stage.cli], stage.model ?? "default model", stage.effort].filter(Boolean).join(" · ");

/** The composer's stage choices: a preset, the pipeline, and each stage's settings behind Edit. */
export function PresetBar({ stages, statuses, onStages, onError, onSkills }: Props) {
  const [presets, setPresets] = useState<Presets>({ saved: [], builtIn: [], active: null });
  const [choosing, setChoosing] = useState(false);
  const [editing, setEditing] = useState(false);
  const [name, setName] = useState("");

  // Any change to a stage can change which preset matches.
  useEffect(() => {
    api.presets().then(setPresets, (e) => onError(String(e)));
  }, [stages]);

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
          className="grid size-8 place-items-center text-muted-foreground hover:text-error"
          onClick={() => void run(async () => setPresets(await api.deletePreset(preset)))}
        >
          <Trash2 className="size-3.5" />
        </button>
      )}
    </div>
  );

  return (
    <div className="flex min-w-0 flex-1 flex-wrap items-center gap-1">
      <Popover.Root open={choosing} onOpenChange={setChoosing}>
        <Popover.Trigger render={<Button size="sm" className="rounded-full" />}>
          <span>Preset:</span>
          <span className="max-w-32 truncate font-normal">{presets.active ?? "Custom"}</span>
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
        <div className="flex min-w-0 flex-wrap items-center text-xs text-muted-foreground">
          {stages.map((stage, i) => (
            <Fragment key={stage.stage}>
              {i > 0 && <ArrowRight className="size-3 shrink-0 opacity-50" />}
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
        <Popover.Trigger render={<Button size="sm" className="rounded-full" />}>Edit</Popover.Trigger>
        <Popover.Portal>
          <Popover.Positioner side="top" align="end" sideOffset={6} className="z-40">
            <Popover.Popup className={cn(POPUP, "max-h-[70vh] w-[26rem] overflow-y-auto p-2")}>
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
                  <p className="m-0 mt-0.5 truncate pl-18 text-xs text-muted-foreground">
                    {stage.skills.length ? `Skills: ${stage.skills.join(", ")}` : "No skills installed"}
                  </p>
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

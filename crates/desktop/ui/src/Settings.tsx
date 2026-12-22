import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { api, CLI_NAMES, type Check, type Cli, type Stage, type StageName } from "./api";
import { STAGES } from "./steps";

const ABOUT: Record<StageName, string> = {
  plan: "Reads the code and splits your goal into tasks.",
  work: "Writes the code, one task at a time.",
  review: "Checks each diff and suggests lessons.",
  publish: "Writes the pull request.",
};
const CLIS: Cli[] = ["claude", "opencode", "codex"];

type Props = { stages: Stage[]; onStages: (stages: Stage[]) => void };

export function Settings({ stages, onStages }: Props) {
  const [checks, setChecks] = useState<Record<Cli, Check> | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    api.doctor().then(setChecks, (e) => setError(String(e)));
  }, []);

  const change = (work: Promise<Stage[]>) =>
    work.then(
      (next) => (onStages(next), setError("")),
      (e) => setError(String(e)),
    );

  return (
    <>
      <header>
        <h2>Agents and skills</h2>
      </header>
      <div className="content">
        <div className="timeline">
          {checks && (
            <div className="card checks">
              {CLIS.map((name) => (
                <span key={name}>
                  <span className={`dot ${checks[name].ok ? "passed" : "failed"}`} />
                  <b>{CLI_NAMES[name]}</b> {checks[name].text}
                </span>
              ))}
            </div>
          )}
          {error && <p className="error">{error}</p>}
          {stages.map((s) => (
            <StageCard key={s.stage} stage={s} change={change} />
          ))}
          <p className="muted">
            Every agent uses all the skills installed for its stage, plus those you installed in Claude Code or
            OpenCode yourself. Read a skill before you install it: a work skill can make the work agent run commands.
          </p>
        </div>
      </div>
    </>
  );
}

type CardProps = { stage: Stage; change: (work: Promise<Stage[]>) => Promise<void> };

function StageCard({ stage, change }: CardProps) {
  const [models, setModels] = useState<string[]>([]);
  useEffect(() => {
    setModels([]);
    // A CLI that is not installed just has no suggestions.
    api.models(stage.cli).then(setModels, () => {});
  }, [stage.cli]);
  const [model, setModel] = useState(stage.model ?? "");
  const [source, setSource] = useState("");
  useEffect(() => setModel(stage.model ?? ""), [stage.model]);
  const list = `models-${stage.stage}`;
  const install = async (targets: StageName[], from: string) => {
    if (!from.trim()) return;
    await change(api.addSkill(targets, from));
    setSource("");
  };

  return (
    <div className="card stage">
      <h3>
        {stage.stage[0].toUpperCase() + stage.stage.slice(1)}
      </h3>
      <p className="muted">{ABOUT[stage.stage]}</p>
      <label>
        Agent
        <select
          className="field"
          value={stage.cli}
          onChange={(e) => change(api.setCli(stage.stage, e.target.value as Cli))}
        >
          {stage.choices.map((cli) => (
            <option key={cli} value={cli}>
              {CLI_NAMES[cli]}
            </option>
          ))}
        </select>
      </label>
      <label>
        Model
        <input
          className="field"
          list={list}
          value={model}
          placeholder={stage.cli === "opencode" ? "default (provider/model)" : "default"}
          onChange={(e) => setModel(e.target.value)}
          onBlur={() => model !== (stage.model ?? "") && change(api.setModel(stage.stage, model || null))}
          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
        />
        <datalist id={list}>
          {models.map((m) => (
            <option key={m} value={m} />
          ))}
        </datalist>
      </label>
      <div className="skills">
        {stage.skills.length === 0 && <span className="muted">No skills installed for this stage.</span>}
        {stage.skills.map((name) => (
          <span className="chip" key={name}>
            {name}
            <button title="Remove" onClick={() => change(api.removeSkill(stage.stage, name))}>
              ✕
            </button>
          </span>
        ))}
      </div>
      <div className="install">
        <input
          className="field"
          value={source}
          placeholder="Folder or git URL of a skill"
          onChange={(e) => setSource(e.target.value)}
        />
        <button
          className="ghost"
          onClick={async () => {
            const folder = await open({ directory: true, title: "Choose a skill folder" });
            if (typeof folder === "string") setSource(folder);
          }}
        >
          Browse
        </button>
        <button className="ghost" onClick={() => install([stage.stage], source)}>
          Install
        </button>
        <button className="ghost" onClick={() => install(STAGES, source)}>
          Install for all
        </button>
      </div>
    </div>
  );
}

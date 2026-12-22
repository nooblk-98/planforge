// What the installed CLIs report: who is signed in, and which models they offer.
import { useCallback, useEffect, useState } from "react";
import { api, type Cli, type Model, type Status } from "./api";

export const CLIS: Cli[] = ["claude", "opencode", "codex"];

/** Each CLI answers on its own, so a slow one does not hold up the others. */
export function useStatuses() {
  const [statuses, setStatuses] = useState<Partial<Record<Cli, Status>>>({});
  const refresh = useCallback(() => {
    setStatuses({});
    for (const cli of CLIS) {
      api.status(cli).then(
        (status) => setStatuses((all) => ({ ...all, [cli]: status })),
        () => {},
      );
    }
  }, []);
  useEffect(refresh, [refresh]);
  return { statuses, refresh };
}

const cache = new Map<Cli, Promise<Model[]>>();

/** Asked once per start of the app; `reload` asks again. */
export function useModels(cli: Cli, wanted: boolean) {
  const [state, setState] = useState<{ cli?: Cli; models?: Model[]; error?: string }>({});
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    if (!wanted) return;
    let current = true;
    let request = cache.get(cli);
    if (!request) {
      request = api.models(cli);
      cache.set(cli, request);
      request.catch(() => cache.delete(cli));
    }
    setState({});
    request.then(
      (models) => current && setState({ cli, models }),
      (error) => current && setState({ cli, error: String(error) }),
    );
    return () => void (current = false);
  }, [cli, wanted, attempt]);
  const reload = () => {
    cache.delete(cli);
    setAttempt((n) => n + 1);
  };
  const fresh = state.cli === cli ? state : {};
  return { models: fresh.models, error: fresh.error, reload };
}

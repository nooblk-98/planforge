import { useCallback, useEffect, useState } from "react";
import { api, type Update } from "./api";

const EVERY = 6 * 60 * 60 * 1000;

/** Looks for a newer release at start and every six hours. */
export function useUpdate() {
  const [version, setVersion] = useState("");
  const [update, setUpdate] = useState<Update | null>(null);
  const [status, setStatus] = useState("");
  const [installing, setInstalling] = useState(false);

  const check = useCallback(async (asked: boolean) => {
    if (asked) setStatus("Checking…");
    try {
      const found = await api.checkUpdate();
      setUpdate(found);
      if (asked) setStatus(found ? "" : "You have the latest version.");
    } catch (e) {
      // Being offline is not worth a message unless the user asked.
      if (asked) setStatus(String(e));
    }
  }, []);

  useEffect(() => {
    api.version().then(setVersion, () => {});
    void check(false);
    const timer = setInterval(() => void check(false), EVERY);
    return () => clearInterval(timer);
  }, [check]);

  const install = async () => {
    setInstalling(true);
    setStatus("Downloading the update…");
    try {
      await api.updateNow();
    } catch (e) {
      setStatus(String(e));
      setInstalling(false);
    }
  };

  return { version, update, status, installing, check, install };
}

export type Updater = ReturnType<typeof useUpdate>;

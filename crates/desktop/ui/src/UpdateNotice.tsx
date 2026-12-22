import { useCallback, useEffect, useState } from "react";
import { api, type Update } from "./api";

const EVERY = 6 * 60 * 60 * 1000;

/** The version in the sidebar, and a notice with the changelog when a newer one exists. */
export function UpdateNotice({ busy }: { busy: boolean }) {
  const [version, setVersion] = useState("");
  const [update, setUpdate] = useState<Update | null>(null);
  const [open, setOpen] = useState(false);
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

  return (
    <>
      <div className="version">
        <span>v{version}</span>
        {update ? (
          <button className="primary" onClick={() => setOpen(true)}>
            Update to v{update.version}
          </button>
        ) : (
          <button onClick={() => void check(true)}>Check for updates</button>
        )}
      </div>
      {!open && status && <div className="version">{status}</div>}
      {open && update && (
        <div className="overlay">
          <div className="card dialog">
            <h3>PlanForge v{update.version} is available</h3>
            <pre>{update.changelog}</pre>
            {status && <p className="muted">{status}</p>}
            <div className="actions">
              <button className="primary" disabled={busy || installing} onClick={install}>
                Update now
              </button>
              <button className="ghost" disabled={installing} onClick={() => setOpen(false)}>
                Later
              </button>
              {busy && <span className="muted">Wait for the current step to finish.</span>}
            </div>
          </div>
        </div>
      )}
    </>
  );
}

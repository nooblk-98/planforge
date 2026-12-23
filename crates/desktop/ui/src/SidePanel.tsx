import { X } from "lucide-react";
import { useState, type ReactNode } from "react";
import { Button, cn } from "./ui";

export type Side = "run" | "changes" | "preview";

type Props = {
  side: Side;
  tabs: { id: Side; label: ReactNode }[];
  /** The window has no room for it beside the chat, so it lies over it. */
  over: boolean;
  onSide: (side: Side) => void;
  onClose: () => void;
  children: ReactNode;
};

/** The right side of the window: the run, its changes and the app's preview, one at a time. */
export function SidePanel({ side, tabs, over, onSide, onClose, children }: Props) {
  const [wide, setWide] = useState(() => Number(localStorage.getItem("side-width")) || 560);
  const fixed = side === "run";
  const resize = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
    const next = Math.round(Math.min(Math.max(window.innerWidth - e.clientX, 360), window.innerWidth * 0.65));
    setWide(next);
    localStorage.setItem("side-width", String(next));
  };
  return (
    <>
      {over && <div className="absolute inset-0 z-20 bg-black/30" onClick={onClose} />}
      <aside
        className={cn(
          "flex min-h-0 shrink-0 flex-col border-l bg-background",
          over ? "slide absolute inset-y-0 right-0 z-30 max-w-[85vw] shadow-2xl" : "relative max-w-[60vw]",
        )}
        style={{ width: fixed ? 328 : wide }}
      >
        {!fixed && (
          <div
            className="absolute inset-y-0 -left-1 z-20 w-2 cursor-col-resize hover:bg-primary/40"
            onPointerDown={(e) => e.currentTarget.setPointerCapture(e.pointerId)}
            onPointerMove={resize}
          />
        )}
        <div role="tablist" className="flex h-13 shrink-0 items-center gap-1 border-b px-2.5">
          {tabs.map((tab) => (
            <button
              key={tab.id}
              type="button"
              role="tab"
              aria-selected={side === tab.id}
              onClick={() => onSide(tab.id)}
              className={cn(
                "flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-sm font-medium",
                side === tab.id ? "bg-accent" : "text-muted-foreground hover:bg-accent/60 hover:text-foreground",
              )}
            >
              {tab.label}
            </button>
          ))}
          <span className="flex-1" />
          <Button variant="muted" size="icon" title="Hide this panel (Ctrl J)" onClick={onClose}>
            <X />
          </Button>
        </div>
        {children}
      </aside>
    </>
  );
}

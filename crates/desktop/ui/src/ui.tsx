// The few controls the app needs, styled like T3 Code's.
import { Dialog as Base } from "@base-ui/react/dialog";
import { Tooltip } from "@base-ui/react/tooltip";
import { Check, ChevronDown, Copy, LoaderCircle } from "lucide-react";
import { useLayoutEffect, useRef, useState, type ButtonHTMLAttributes, type InputHTMLAttributes, type ReactNode } from "react";

export const cn = (...parts: (string | false | null | undefined)[]) => parts.filter(Boolean).join(" ");

const VARIANTS = {
  primary: "bg-primary border-primary text-white shadow-xs hover:opacity-90",
  outline: "border-input bg-popover shadow-xs hover:bg-accent",
  ghost: "border-transparent hover:bg-accent",
  muted: "border-transparent text-muted-foreground hover:bg-accent hover:text-foreground",
  danger: "bg-red-600 border-red-600 text-white shadow-xs hover:opacity-90",
};

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: keyof typeof VARIANTS;
  size?: "sm" | "md" | "icon";
};

/** The app's mark. The same drawing makes the window, installer and taskbar icons. */
export const Logo = ({ className }: { className?: string }) => (
  <img src="/icon.svg" alt="" draggable={false} className={cn("shrink-0 select-none", className)} />
);

/** Keys drawn as keys: "Ctrl B" is two of them. */
export const Keys = ({ keys, className }: { keys: string; className?: string }) => (
  <span className={cn("inline-flex gap-0.5", className)}>
    {keys.split(" ").map((key) => (
      <kbd key={key} className="min-w-4.5 rounded border bg-muted px-1 text-center font-sans text-[10px] leading-4 text-muted-foreground">
        {key}
      </kbd>
    ))}
  </span>
);

/** A button that is only an icon says what it does when pointed at. "(Ctrl B)" at the end is its shortcut. */
export function Button({ title, ...props }: ButtonProps) {
  if (props.size !== "icon" || !title) return <Plain title={title} {...props} />;
  const [, text, keys] = /^(.*?)(?: \((Ctrl .+)\))?$/.exec(title)!;
  return (
    <Tooltip.Root>
      <Tooltip.Trigger render={<Plain aria-label={text} {...props} />} />
      <Tooltip.Portal>
        <Tooltip.Positioner sideOffset={6} className="z-60">
          <Tooltip.Popup className="flex items-center gap-2 rounded-md border bg-popover px-2 py-1 text-xs shadow-lg pop">
            {text}
            {keys && <Keys keys={keys} />}
          </Tooltip.Popup>
        </Tooltip.Positioner>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}

function Plain({ variant = "outline", size = "md", className, ...props }: ButtonProps) {
  return (
    <button
      type="button"
      className={cn(
        "inline-flex shrink-0 items-center justify-center gap-1.5 rounded-lg border font-medium whitespace-nowrap transition active:scale-[0.97] disabled:pointer-events-none disabled:opacity-50 [&_svg]:size-4 [&_svg]:shrink-0",
        size === "sm" && "h-7 px-2 text-xs",
        size === "md" && "h-8 px-3 text-sm",
        size === "icon" && "size-8",
        VARIANTS[variant],
        className,
      )}
      {...props}
    />
  );
}

export function Input({ className, ...props }: InputHTMLAttributes<HTMLInputElement>) {
  return (
    <input
      className={cn(
        "h-8 w-full min-w-0 rounded-lg border border-input bg-popover px-2.5 text-sm outline-none placeholder:text-muted-foreground/70 focus:border-primary",
        className,
      )}
      {...props}
    />
  );
}

export function Segmented<T extends string>(props: {
  value: T;
  options: { value: T; label: ReactNode }[];
  onChange: (value: T) => void;
}) {
  return (
    <div className="inline-flex gap-0.5 rounded-lg border bg-muted p-0.5">
      {props.options.map((o) => (
        <button
          key={o.value}
          type="button"
          aria-pressed={props.value === o.value}
          onClick={() => props.onChange(o.value)}
          className={cn(
            "flex h-6 items-center gap-1.5 rounded-md px-2.5 text-xs font-medium [&_svg]:size-3.5",
            props.value === o.value ? "bg-popover shadow-xs dark:bg-white/10" : "text-muted-foreground hover:text-foreground",
          )}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

export const Spinner = ({ className }: { className?: string }) => (
  <LoaderCircle className={cn("size-4 animate-spin", className)} />
);

export const Dot = ({ tone }: { tone: "success" | "error" | "warning" | "running" | "idle" }) => (
  <span
    className={cn(
      "inline-block size-1.5 shrink-0 rounded-full",
      tone === "success" && "bg-success",
      tone === "error" && "bg-error",
      tone === "warning" && "bg-warning",
      tone === "running" && "animate-pulse bg-primary",
      tone === "idle" && "bg-muted-foreground/50",
    )}
  />
);

const TONES = {
  success: "bg-success/10 text-emerald-700 dark:text-emerald-400",
  error: "bg-error/10 text-red-700 dark:text-red-400",
  warning: "bg-warning/15 text-amber-700 dark:text-amber-400",
  running: "bg-primary/10 text-primary dark:text-blue-400",
  idle: "bg-accent text-muted-foreground",
};
export type Tone = keyof typeof TONES;

/** A word or two on how something stands. */
export const Badge = ({ tone, children }: { tone: Tone; children: ReactNode }) => (
  <span className={cn("inline-flex h-6 shrink-0 items-center gap-1.5 rounded-full px-2.5 text-xs font-medium whitespace-nowrap", TONES[tone])}>
    {tone === "running" ? <Spinner className="size-3" /> : <Dot tone={tone} />}
    {children}
  </span>
);

export function Dialog(props: {
  open: boolean;
  onClose: () => void;
  title: string;
  children: ReactNode;
  className?: string;
}) {
  return (
    <Base.Root open={props.open} onOpenChange={(open) => !open && props.onClose()}>
      <Base.Portal>
        <Base.Backdrop className="fixed inset-0 z-40 bg-black/40 backdrop-blur-xs fade" />
        <Base.Popup
          className={cn(
            "fixed top-[14vh] left-1/2 z-50 w-[min(34rem,calc(100vw-2rem))] -translate-x-1/2 rounded-2xl border bg-popover p-5 shadow-2xl outline-none pop",
            props.className,
          )}
        >
          <Base.Title className="m-0 mb-2 text-base font-semibold">{props.title}</Base.Title>
          {props.children}
        </Base.Popup>
      </Base.Portal>
    </Base.Root>
  );
}

/** Long content starts cut to `height` pixels, with a button to see all of it. */
export function Fold({ height = 120, children }: { height?: number; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  const [long, setLong] = useState(false);
  const content = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const element = content.current!;
    // Content only a little taller than the limit is not worth a button.
    const measure = () => setLong(element.scrollHeight > height + 40);
    const watcher = new ResizeObserver(measure);
    watcher.observe(element);
    measure();
    return () => watcher.disconnect();
  }, [height]);
  const cut = long && !open;
  return (
    <div>
      <div
        style={
          cut
            ? { maxHeight: height, overflow: "hidden", maskImage: "linear-gradient(black 60%, transparent)" }
            : undefined
        }
      >
        <div ref={content}>{children}</div>
      </div>
      {long && (
        <button
          type="button"
          onClick={() => setOpen(!open)}
          className="mt-1 flex items-center gap-1 text-xs font-medium text-primary hover:underline"
        >
          <ChevronDown className={cn("size-3", open && "rotate-180")} />
          {open ? "Show less" : "Show more"}
        </button>
      )}
    </div>
  );
}

export function CopyButton({ text, title }: { text: string; title: string }) {
  const [done, setDone] = useState(false);
  return (
    <Button
      variant="muted"
      size="icon"
      title={title}
      className="size-6 [&_svg]:size-3.5"
      onClick={() =>
        void navigator.clipboard.writeText(text).then(() => {
          setDone(true);
          setTimeout(() => setDone(false), 1500);
        })
      }
    >
      {done ? <Check /> : <Copy />}
    </Button>
  );
}

import { ContextMenu } from "@base-ui/react/context-menu";
import type { ReactNode } from "react";
import { cn } from "./ui";

export type Action = { label: string; icon: ReactNode; danger?: boolean; run: () => void };

/** A row with its own right-click menu. */
export function RowMenu({ actions, children }: { actions: Action[]; children: ReactNode }) {
  return (
    <ContextMenu.Root>
      <ContextMenu.Trigger>{children}</ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenu.Positioner className="z-40">
          <ContextMenu.Popup className="min-w-48 rounded-xl border bg-popover p-1 shadow-xl outline-none pop">
            {actions.map((action) => (
              <ContextMenu.Item
                key={action.label}
                onClick={action.run}
                className={cn(
                  "flex h-8 cursor-default items-center gap-2 rounded-md px-2 text-sm outline-none data-[highlighted]:bg-accent [&_svg]:size-4",
                  action.danger ? "text-error" : "[&_svg]:text-muted-foreground",
                )}
              >
                {action.icon}
                {action.label}
              </ContextMenu.Item>
            ))}
          </ContextMenu.Popup>
        </ContextMenu.Positioner>
      </ContextMenu.Portal>
    </ContextMenu.Root>
  );
}

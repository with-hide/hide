import type { ReactNode } from "react";
import { cn } from "../../lib/utils";

/** What unfolds in place under what opened it, and folds again: its height moves, and folded nothing of it is pressed or read out. Opened, it takes the cursor at once. */
export function Unfold({ open, children }: { open: boolean; children: ReactNode }) {
  return (
    <div className={cn("grid duration-[calc(var(--motion-list-move)*1s)] ease-glide motion-reduce:transition-none", open ? "visible grid-rows-[1fr] transition-[grid-template-rows]" : "invisible grid-rows-[0fr] transition-[grid-template-rows,visibility]")} aria-hidden={!open || undefined} inert={!open}>
      <div className="min-h-0 min-w-0 overflow-hidden">{children}</div>
    </div>
  );
}

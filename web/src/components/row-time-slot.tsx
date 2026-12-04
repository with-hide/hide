import { EllipsisIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import { cn } from "../lib/utils";
import { Elapsed } from "./elapsed";
import { EntryDropdown, type MenuEntry } from "./entry-menu";
import { Button } from "./ui/button";

/**
 * A 태스크 row's buttons take the time's place in the line under the pointer
 * or focus, and while their menu is open: at rest the row keeps only its
 * time's width, and on hover the title gives way, so the buttons never cover
 * the PR mark or mission chip the pointer is heading for. An input with no
 * hover always shows the buttons. The row around it is `group/task`.
 */
const revealed = (open: boolean) => (open ? "flex" : "hidden group-hover/task:flex group-focus-within/task:flex hoverless:flex");
const resting = (open: boolean) => (open ? "hidden" : "group-hover/task:hidden group-focus-within/task:hidden hoverless:hidden");

/**
 * The time a 태스크 row shows and, in its place under the pointer or focus,
 * the row's buttons (`before`) and `⋯`, which opens the row's own menu, the
 * one its right-click opens (PRD session-archive B15, B18): every row of the
 * list, a session's, an archived one's and a Hide Bot thread's 내 차례 line,
 * draws this one slot (operator 2026-12-04).
 */
export function RowTimeSlot<Id extends string>({ since, label, title, items, onSelect, before, elapsed, menu, more }: {
  since: number | null | undefined;
  /** The menu's name, which `⋯` is read as. */
  label: string;
  title: string;
  items: MenuEntry<Id>[] | (() => MenuEntry<Id>[]);
  onSelect: (id: Id) => void;
  before?: ReactNode;
  /** The test marks of the time, the menu and `⋯`. */
  elapsed?: Record<`data-${string}`, string>;
  menu?: Record<`data-${string}`, string>;
  more?: Record<`data-${string}`, string>;
}) {
  const [open, setOpen] = useState(false);
  return (
    <span className="pointer-events-auto relative flex shrink-0 items-center" onClick={(event) => event.stopPropagation()}>
      <Elapsed since={since} {...elapsed} className={cn("text-micro text-muted-foreground tabular-nums", resting(open))} />
      <span data-row-actions="" className={cn("items-center gap-xxs", revealed(open))}>
        {before}
        <EntryDropdown label={label} title={title} items={items} onSelect={onSelect} onOpenChange={setOpen} {...menu}
          trigger={
            <Button variant="row-action" size="icon-xs" aria-label={label} {...more}>
              <EllipsisIcon />
            </Button>
          } />
      </span>
    </span>
  );
}

import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { cn } from "../../lib/utils";
import { CommandList } from "../ui/command";

/**
 * The look every menu of Desk's composer shares (feedback 1 frame P 가): a
 * floating surface with a wide radius over the menus' own hairline ring and
 * shadow (`menu-styles.ts`, one step up inside a modal by `useFloatingSurface`),
 * group names small and bold in the muted color, rows with room around
 * them, and the highlighted row a rounded fill as wide as the panel.
 *
 * `DESK_MENU_PANEL` is the `/` and `@` panel's popover, as wide as the box
 * it stands on; `DESK_MENU_DROPDOWN` is a dropdown under the box (the
 * permission, agent, model and effort menus), whose rows are the dropdown's
 * own and take the same height and fill.
 */
export const DESK_MENU_PANEL = "w-(--radix-popover-trigger-width) rounded-xl p-none";

export const DESK_MENU_DROPDOWN =
  "rounded-xl p-xs [&_[role^=menuitem]]:rounded-md [&_[role^=menuitem]]:py-sm [&_[role^=menuitem][data-highlighted]]:bg-secondary! [&_[role^=menuitem][data-highlighted]]:text-foreground! [&_[role=menuitemradio][data-state=checked]]:bg-secondary [&_[role=menuitemradio]>span:first-child_.lucide-circle]:size-(--size-status-mark) [&_[role=menuitemradio]>span:first-child_.lucide-circle]:text-foreground";

/** A dropdown's group name in the panel's look: small, bold and muted. */
export const DESK_MENU_HEADING = "text-micro font-semibold text-muted-foreground";

/** The gap between the box and a menu over it, `--spacing-sm` as the number the popover takes. */
export const DESK_MENU_GAP = 8;

/** The panel's group names and rows inside `Command`. */
const ROWS =
  "px-xs pt-md pb-xs [&_[cmdk-group-heading]]:px-sm [&_[cmdk-group-heading]]:pt-none [&_[cmdk-group-heading]]:pb-xs [&_[cmdk-group-heading]]:text-micro [&_[cmdk-group-heading]]:font-semibold [&_[cmdk-group-heading]]:text-muted-foreground [&_[data-slot=command-item]]:rounded-md [&_[data-slot=command-item]]:px-sm [&_[data-slot=command-item]]:py-sm [&_[data-slot=command-item][data-selected=true]]:bg-secondary [&_[data-slot=command-item][data-selected=true]]:text-foreground";

/** Five two-line rows: a longer list scrolls inside, so the panel never covers the screen above the box. */
const FIVE_ROWS = "max-h-[calc((var(--text-body)*1.5*2+var(--spacing-sm)*2)*5+var(--spacing-md))]";

/**
 * The `@` panel's height (operator 2026-12-21): sixteen one-line rows, so three bots, sessions, threads and projects
 * stand under their four titles on first open without a scroll; never taller than the room above the box.
 */
export const MENTION_ROWS = "max-h-[min(calc((var(--text-body)*1.5+var(--spacing-sm)*2)*16+var(--spacing-md)),var(--radix-popover-content-available-height))]";

/** The ids of the open panel's list and of its highlighted row, which the box carries (`DeskComposer`). */
export type DeskMenuIds = { list: string; option: string | null };

/**
 * The panel's list: its rows within five rows' height, and while more rows
 * wait below, the last one fades out.
 *
 * The composer moves the highlight from the box, past cmdk's own keys, so
 * the list brings the highlighted row (`active`) into view itself each time
 * it changes, for the `/` and `@` menus alike (operator 2026-12-07).
 *
 * `onIds` tells the box which list it is and which row is highlighted
 * (`active`, a row's value), after each draw (review round 1, C5): the box
 * carries them as `aria-controls` and `aria-activedescendant`, so a screen
 * reader reads each row the arrows reach, a title's `모두 보기` too, while the keyboard
 * stays in the box. cmdk names its list and rows itself, so their ids are
 * read from what it drew.
 */
export function DeskMenuList({ className, active, onIds, children, ...data }: { className?: string; active?: string; onIds?: (ids: DeskMenuIds | null) => void; children: ReactNode } & Record<`data-${string}`, string>) {
  const [more, setMore] = useState(true);
  const list = useRef<HTMLDivElement | null>(null);
  const shown = useRef<string | undefined>(undefined);
  useLayoutEffect(() => {
    const drawn = list.current;
    if (!drawn) return;
    const option = active ? Array.from(drawn.querySelectorAll<HTMLElement>("[cmdk-item]")).find((row) => row.getAttribute("data-value") === active) : undefined;
    if (shown.current !== active) {
      shown.current = active;
      option?.scrollIntoView?.({ block: "nearest" });
    }
    onIds?.({ list: drawn.id, option: option?.id ?? null });
  });
  useLayoutEffect(() => () => onIds?.(null), [onIds]);
  return (
    <CommandList
      className={cn(ROWS, FIVE_ROWS, more && "mask-b-from-80%", className)}
      onScroll={(event) => {
        const list = event.currentTarget;
        setMore(list.scrollHeight - list.scrollTop - list.clientHeight > 1);
      }}
      ref={(drawn) => {
        list.current = drawn;
        if (drawn) setMore(drawn.scrollHeight - drawn.scrollTop - drawn.clientHeight > 1);
      }}
      {...data}
    >
      {children}
    </CommandList>
  );
}

/** One line in the panel in place of its rows, under the group's name: nothing matches, or the list is on its way. */
export function DeskMenuLine({ heading, children, ...data }: { heading: string; children: ReactNode } & Record<`data-${string}`, string>) {
  return (
    <div className="flex flex-col px-xs pt-md pb-xs" {...data}>
      <span className="px-sm pb-xs text-micro font-semibold text-muted-foreground">{heading}</span>
      <span className="flex items-center gap-xs px-sm py-sm text-body text-muted-foreground">{children}</span>
    </div>
  );
}

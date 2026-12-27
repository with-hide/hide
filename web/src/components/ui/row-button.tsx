import type { ComponentProps } from "react";
import { cn } from "../../lib/utils";
import { PRESS_FADE, PRESS_ROW } from "./press";

// The ring is drawn inside: a row meets the edges of a scrolling list, which
// would clip a ring drawn outside it.
// A selected row already reads by its fill, so its focus ring steps back to a quieter line.
// A finger lights the row whoever draws its hover (`press.ts`).
const row = `${PRESS_FADE} ${PRESS_ROW} rounded-xs outline-none transition-colors focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring data-[selected=true]:focus-visible:ring-ring/40 aria-[current=true]:focus-visible:ring-ring/40 disabled:pointer-events-none disabled:opacity-(--opacity-disabled)`;

/**
 * A whole row that is one action (open, pick, expand): it spans its line,
 * reads left to right and lights on hover. Its content is laid out by the
 * caller; a row with its own buttons inside uses RowOverlayButton instead,
 * since a button cannot hold another.
 */
function RowButton({ className, type = "button", ...props }: ComponentProps<"button">) {
  return <button data-slot="row-button" type={type} className={cn("flex w-full min-w-0 items-center gap-xs px-xs py-xs text-left hover:bg-accent", row, className)} {...props} />;
}

/**
 * The button of a row whose content keeps controls of its own: it lies behind
 * the content and fills the row, so a press anywhere else is the row's. Put it
 * first in a `relative` container and give the content `pointer-events-none
 * relative`, with `pointer-events-auto` on each control inside; it has no
 * text, so `aria-label` names the row's action. `hover={false}` leaves the
 * hover and selected fills to a container that already draws them; `reach="touch"` lets a low row's press reach a
 * finger's height (`REACH`).
 */
function RowOverlayButton({ className, type = "button", hover = true, reach = "row", ...props }: ComponentProps<"button"> & { "aria-label": string; hover?: boolean; reach?: "row" | "touch" }) {
  return <button data-slot="row-overlay-button" type={type} className={cn("absolute", REACH[reach], hover && "hover:bg-accent", row, className)} {...props} />;
}

/**
 * Words over a RowOverlayButton's content that take the pointer back (for a hover title of their own) and press as
 * the row does: with `onClick` they take the pointer and show the row's hand, which a span, being no button, would
 * not get from the shell's button rule (`index.css`), so every such span reads as the row it opens; with none they
 * stay the content's, letting the press through to the row.
 */
function RowOverlayPress({ className, onClick, ...props }: ComponentProps<"span">) {
  return <span data-slot="row-overlay-press" className={cn(onClick && "pointer-events-auto cursor-pointer", className)} onClick={onClick} {...props} />;
}

/**
 * How far an overlay reaches: the row, or on a touch screen at least `--size-touch-target` high, reaching evenly above
 * and below a row lower than that (a one-line step of a conversation's rail), so the row keeps its own height.
 */
const REACH = {
  row: "inset-0",
  touch: "inset-x-0 inset-y-[min(var(--spacing-none),calc((100%_-_var(--size-touch-target))_/_2))]",
} as const;

export { RowButton, RowOverlayButton, RowOverlayPress };

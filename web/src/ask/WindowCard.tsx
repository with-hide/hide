// The one card a small window of the desktop host draws in its see-through
// system window (Doop 리디자인 ②, ③): the small ask window and the screen
// mini. Windows 11's smaller corners and darker edge on Windows, and one
// shadow in both themes, in the room the host keeps around it.

import { useEffect, useRef, type ReactNode, type RefObject } from "react";
import { CARD_SHADOW, type AskTail, type CardBox } from "../hostAsk";
import { cn } from "../lib/utils";
import { layoutBox } from "./layoutBox";

/**
 * Tells the host where the card stands, each time it changes, and while a press that began on it is held: the host lets the
 * mouse through to what lies under the window everywhere else, and leaves a selection dragged out of the card to the card.
 */
function useCardBox(card: RefObject<HTMLDivElement | null>, onCard?: (box: CardBox) => void): void {
  const tell = useRef(onCard);
  tell.current = onCard;
  useEffect(() => {
    const element = card.current;
    if (!element) return undefined;
    let held = false;
    const say = () => tell.current?.({ ...layoutBox(element), held });
    const pressed = () => {
      held = true;
      say();
    };
    const released = () => {
      if (!held) return;
      held = false;
      say();
    };
    const resized = new ResizeObserver(say);
    resized.observe(element);
    element.addEventListener("pointerdown", pressed);
    window.addEventListener("pointerup", released);
    window.addEventListener("pointercancel", released);
    // A window that hid under a press never hears it let go.
    document.addEventListener("visibilitychange", released);
    say();
    return () => {
      resized.disconnect();
      element.removeEventListener("pointerdown", pressed);
      window.removeEventListener("pointerup", released);
      window.removeEventListener("pointercancel", released);
      document.removeEventListener("visibilitychange", released);
    };
  }, [card]);
}

/** The tail's side, and how far in from the card's corners it may stand, so it stays on the straight of the edge. */
const TAIL = "absolute size-[calc(var(--spacing-sm)+var(--spacing-xxs))] rotate-45 bg-popover";

export function WindowCard({ platform, className, cardRef, cardClass, edge: lit, tail = null, maxHeight, onCard, children }: {
  platform: string;
  /** The card with its shadow's room. */
  className?: string;
  cardRef?: RefObject<HTMLDivElement | null>;
  /** What stands inside the card's edge. */
  cardClass: string;
  /** The edge's colour in place of the system's own (the small window's lime while it picks). */
  edge?: string;
  /** A tail on the card's bottom or top edge, pointing at the desk Hide the card unfolded from. */
  tail?: AskTail | null;
  maxHeight?: number;
  /** Where the card stands (`HideAskBridge.card`, `HideMiniBridge.card`). */
  onCard?: (box: CardBox) => void;
  children: ReactNode;
}) {
  const corners = platform === "win32" ? "rounded-md" : "rounded-lg";
  const { top, side, bottom } = CARD_SHADOW;
  const edge = useRef<HTMLDivElement>(null);
  useCardBox(edge, onCard);
  return (
    <div className={className} style={{ paddingTop: top, paddingInline: side, paddingBottom: bottom }}>
      <div ref={cardRef} className="relative isolate flex flex-col" style={{ maxHeight }} data-window-card="true">
        {/* Light's values in both themes (`window-card-shadow`); its own hairline stays under the card's edge. */}
        <span aria-hidden="true" className={cn("light absolute inset-(--size-hairline) -z-10 window-card-shadow", corners)} />
        {tail ? (
          <span
            aria-hidden="true"
            className={cn(TAIL, tail.side === "down" ? "-bottom-[calc((var(--spacing-sm)+var(--spacing-xxs))/2)] border-r border-b" : "-top-[calc((var(--spacing-sm)+var(--spacing-xxs))/2)] border-t border-l", lit ?? (platform === "win32" ? "border-input" : "border-border"))}
            style={{ left: `clamp(var(--spacing-lg), calc(${Math.round(tail.x)}px - (var(--spacing-sm) + var(--spacing-xxs)) / 2), calc(100% - var(--spacing-xl)))` }}
            data-window-tail={tail.side}
          />
        ) : null}
        <div ref={edge} className={cn("flex min-h-0 border bg-popover text-popover-foreground", corners, lit ?? (platform === "win32" ? "border-input" : "border-border"), cardClass)}>{children}</div>
      </div>
    </div>
  );
}

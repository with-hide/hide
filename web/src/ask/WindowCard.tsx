// The one card a small window of the desktop host draws in its see-through
// system window (Doop 리디자인 ②, ③): the small ask window and the screen
// mini. Windows 11's smaller corners and darker edge on Windows, and one
// shadow in both themes, in the room the host keeps around it.

import { useEffect, useRef, type ReactNode, type RefObject } from "react";
import { CARD_SHADOW, type AskEdge, type AskTail, type CardBox } from "../hostAsk";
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

/** Where each edge the card is sized by is grabbed, inside the card so its window takes the press, and the pointer it shows. */
const GRAB: Record<AskEdge, string> = {
  left: "inset-y-(--spacing-md) left-0 w-(--spacing-xs) cursor-ew-resize",
  top: "inset-x-(--spacing-md) top-0 h-(--spacing-xs) cursor-ns-resize",
  bottom: "inset-x-(--spacing-md) bottom-0 h-(--spacing-xs) cursor-ns-resize",
  "top-left": "top-0 left-0 size-(--spacing-md) cursor-nwse-resize",
  "bottom-left": "bottom-0 left-0 size-(--spacing-md) cursor-nesw-resize",
};

/** One edge the card is sized by: a press on it tells the host, which sizes the window with the pointer until it is let go. */
function Grab({ edge, onResize }: { edge: AskEdge; onResize: (phase: "start" | "end", edge: AskEdge) => void }) {
  const held = useRef(false);
  const end = () => {
    if (!held.current) return;
    held.current = false;
    onResize("end", edge);
  };
  return (
    <span
      aria-hidden="true"
      className={cn("absolute z-10", GRAB[edge])}
      data-window-grab={edge}
      // The caret stays in the box while the card is sized.
      onMouseDown={(event) => event.preventDefault()}
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        event.currentTarget.setPointerCapture?.(event.pointerId);
        held.current = true;
        onResize("start", edge);
      }}
      onPointerUp={end}
      onLostPointerCapture={end}
    />
  );
}

export function WindowCard({ platform, className, cardRef, cardClass, edge: lit, tail = null, height = null, grabs = null, maxHeight, onCard, children }: {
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
  /** The height the operator chose, which the card stands at whatever it holds; null to follow what it holds. */
  height?: number | null;
  /** The edges the card is sized by, and what a press on one does. */
  grabs?: { edges: readonly AskEdge[]; onResize: (phase: "start" | "end", edge: AskEdge) => void } | null;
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
      <div ref={cardRef} className="relative isolate flex flex-col" style={height === null ? { maxHeight } : { height }} data-window-card="true">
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
        <div ref={edge} className={cn("flex min-h-0 border bg-popover text-popover-foreground", height !== null && "flex-1", corners, lit ?? (platform === "win32" ? "border-input" : "border-border"), cardClass)}>{children}</div>
        {grabs?.edges.map((one) => <Grab key={one} edge={one} onResize={grabs.onResize} />)}
      </div>
    </div>
  );
}

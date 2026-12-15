// The one card a small window of the desktop host draws in its see-through
// system window (Doop 리디자인 ②, ③): the small ask window and the screen
// mini. Windows 11's smaller corners and darker edge on Windows, and one
// shadow in both themes, in the room the host keeps around it.

import { useEffect, useRef, type ReactNode, type RefObject } from "react";
import { CARD_SHADOW } from "../hostAsk";
import { cn } from "../lib/utils";

/**
 * Tells the host when the pointer comes over `card` and when it leaves, so a click beside the card reaches what lies under
 * the window there. While a button is held nothing changes hands: a selection dragged out of the card stays the card's, and
 * a drag that began under the window stays that window's, until it is let go. The host decides by itself when it shows or
 * moves the window.
 */
function usePointerOver(card: RefObject<HTMLDivElement | null>, onPointer?: (over: boolean) => void): void {
  const tell = useRef(onPointer);
  tell.current = onPointer;
  useEffect(() => {
    const element = card.current;
    if (!element) return undefined;
    // What the host was told, and where the window stood then: the host decides for itself when it moves the window.
    let told: string | null = null;
    let at: { x: number; y: number } | null = null;
    let held = false;
    const look = () => {
      if (held) return;
      const box = element.getBoundingClientRect();
      const over = at !== null && at.x >= box.left && at.x < box.right && at.y >= box.top && at.y < box.bottom;
      const now = `${over}:${window.screenX}:${window.screenY}`;
      if (now === told) return;
      told = now;
      tell.current?.(over);
    };
    const moved = (event: MouseEvent) => {
      at = { x: event.clientX, y: event.clientY };
      held = event.buttons !== 0;
      look();
    };
    const cancelled = () => {
      held = false;
      look();
    };
    const left = () => {
      at = null;
      look();
    };
    const shown = () => {
      told = null;
      at = null;
      held = false;
    };
    // The card grows and shrinks under a pointer that stands still.
    const resized = new ResizeObserver(() => {
      if (at !== null) look();
    });
    window.addEventListener("mousemove", moved);
    window.addEventListener("mouseup", moved);
    window.addEventListener("pointercancel", cancelled);
    document.documentElement.addEventListener("mouseleave", left);
    document.addEventListener("visibilitychange", shown);
    resized.observe(element);
    return () => {
      window.removeEventListener("mousemove", moved);
      window.removeEventListener("mouseup", moved);
      window.removeEventListener("pointercancel", cancelled);
      document.documentElement.removeEventListener("mouseleave", left);
      document.removeEventListener("visibilitychange", shown);
      resized.disconnect();
    };
  }, [card]);
}

export function WindowCard({ platform, className, cardRef, cardClass, maxHeight, onPointer, children }: {
  platform: string;
  /** The card with its shadow's room. */
  className?: string;
  cardRef?: RefObject<HTMLDivElement | null>;
  /** What stands inside the card's edge. */
  cardClass: string;
  maxHeight?: number;
  /** The pointer came over the card, or left it (`HideAskBridge.pointer`, `HideMiniBridge.pointer`). */
  onPointer?: (over: boolean) => void;
  children: ReactNode;
}) {
  const corners = platform === "win32" ? "rounded-md" : "rounded-lg";
  const { top, side, bottom } = CARD_SHADOW;
  const edge = useRef<HTMLDivElement>(null);
  usePointerOver(edge, onPointer);
  return (
    <div className={className} style={{ paddingTop: top, paddingInline: side, paddingBottom: bottom }}>
      <div ref={cardRef} className="relative isolate flex flex-col" style={{ maxHeight }} data-window-card="true">
        {/* Light's values in both themes (`window-card-shadow`); its own hairline stays under the card's edge. */}
        <span aria-hidden="true" className={cn("light absolute inset-(--size-hairline) -z-10 window-card-shadow", corners)} />
        <div ref={edge} className={cn("flex min-h-0 border bg-popover text-popover-foreground", corners, platform === "win32" ? "border-input" : "border-border", cardClass)}>{children}</div>
      </div>
    </div>
  );
}

// The one card a small window of the desktop host draws in its see-through
// system window (Doop 리디자인 ②, ③): the small ask window and the screen
// mini. Windows 11's smaller corners and darker edge on Windows, and one
// shadow in both themes, in the room the host keeps around it.

import type { ReactNode, RefObject } from "react";
import { CARD_SHADOW } from "../hostAsk";
import { cn } from "../lib/utils";

export function WindowCard({ platform, className, cardRef, cardClass, maxHeight, children }: {
  platform: string;
  /** The card with its shadow's room. */
  className?: string;
  cardRef?: RefObject<HTMLDivElement | null>;
  /** What stands inside the card's edge. */
  cardClass: string;
  maxHeight?: number;
  children: ReactNode;
}) {
  const corners = platform === "win32" ? "rounded-md" : "rounded-lg";
  const { top, side, bottom } = CARD_SHADOW;
  return (
    <div className={className} style={{ paddingTop: top, paddingInline: side, paddingBottom: bottom }}>
      <div ref={cardRef} className="relative isolate flex flex-col" style={{ maxHeight }} data-window-card="true">
        {/* Light's values in both themes (`window-card-shadow`); its own hairline stays under the card's edge. */}
        <span aria-hidden="true" className={cn("light absolute inset-(--size-hairline) -z-10 window-card-shadow", corners)} />
        <div className={cn("flex min-h-0 border bg-popover text-popover-foreground", corners, platform === "win32" ? "border-input" : "border-border", cardClass)}>{children}</div>
      </div>
    </div>
  );
}

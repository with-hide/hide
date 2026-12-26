// How a conversation, what stands over its box and the box share a phone's height, a session's and a bot's alike. What stands over the
// box is one line each (`useOverBoxFold`), with or without the keyboard, which a press opens and going back to the words folds again.
// Short of room all the same, opened by a press or with a long answer written, what stands over the box gives way first, down to one
// line and scrolling inside, and the conversation only after it. The box gives nothing.

import type { PointerEvent, ReactNode, Ref } from "react";
import { cn } from "../lib/utils";
import { foldOverBox } from "./viewport";

/** The conversation's share: all that is left, and before it gives any up, 30% of what the keyboard leaves of the screen. */
export const TALK_SHARE = "min-h-0 grow shrink basis-[calc(var(--phone-viewport-height,100vh)*0.3)]";

/** Marks the box a conversation, or a terminal's lines, scrolls in: with its words at their end it goes up and down on the apps' keyboard as the box under it does (`appKeyboard.ts`). */
export const TALK = { "data-phone-talk": "" };

/** Where what stands over the box goes, between the conversation and the box; no room at all while it holds nothing. */
export function OverBox({ place, children }: { place?: Ref<HTMLDivElement>; children?: ReactNode }) {
  return <div ref={place} className="peer flex min-h-[calc(var(--size-touch-target)+var(--spacing-md)+var(--spacing-xxs))] shrink-[1000] flex-col border-t border-border bg-background px-lg pt-sm empty:hidden" data-phone-over-box="">{children}</div>;
}

/** The box itself, under one line with what stands over it. */
export function BoxFoot({ className, children, ...data }: { className?: string; children: ReactNode } & Record<`data-${string}`, string>) {
  // A finger on the field is the person going back to the words, so what was opened over it gives its room up again. Heard as it comes
  // down: iOS tells no click where it opens its paste menu.
  const back = (event: PointerEvent) => { if (event.target instanceof Element && event.target.matches("textarea, input")) foldOverBox(); };
  return <footer onPointerDown={back} data-phone-box="" className={cn("phone-safe-bottom shrink-0 border-t border-border bg-background px-lg pt-sm peer-[:not(:empty)]:border-t-0 peer-[:not(:empty)]:pt-none", className)} {...data}>{children}</footer>;
}

// A piece of the agent's words in a conversation (mockup v3 sections 0, 2): always shown, led by ●, as a terminal
// leads each piece of an agent's answer. The words themselves are the screen's to draw (Markdown on the desktop, the
// phone's own renderer), so this part holds only the mark and its place.

import type { ReactNode } from "react";
import { cn } from "../../lib/utils";
import { LeadMark } from "./lead-mark";

/**
 * The agent's words, led by a ● at their first line's letters' centre (`LeadMark`), whatever follows; `className` sets
 * another text size with its line height (the phone's).
 */
export function AgentText({ children, className, ...data }: { children: ReactNode; className?: string } & Record<`data-${string}`, string | undefined>) {
  return (
    <div className={cn("flex min-w-0 items-baseline gap-sm text-subhead leading-[calc(var(--text-subhead)+var(--spacing-md))]", className)} data-conversation-text="true" {...data}>
      <LeadMark><span className="size-(--size-status-mark) rounded-full bg-foreground" /></LeadMark>
      <div className="min-w-0 flex-1">{children}</div>
    </div>
  );
}

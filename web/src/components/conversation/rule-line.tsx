// A caption on a hairline between the rows of a list or a conversation (Doop page `가독성 (Slack처럼) 12-03`,
// FeedDivider and EndLine): a fact that is no message, so it reads as a divider. A bot room's day caption, a
// thread's `답글 N` under its first post, the line where the model changed and Hide's line for a
// session's end all draw through it; the caller sets the room around it (its padding).

import type { ReactNode } from "react";
import { cn } from "../../lib/utils";

/**
 * `start` puts the caption first and the rule after it to the edge (a day, `답글 N`); `center` stands it
 * between two rules (a model change, a session's end). `muted` is a day's or an event's words, `count` the replies'
 * heading one step larger and stronger.
 */
export function RuleLine({ align, tone = "muted", className, children, ...data }: { align: "start" | "center"; tone?: "muted" | "count"; className?: string; children: ReactNode } & Record<`data-${string}`, string | undefined>) {
  const rule = <span aria-hidden="true" className="h-(--size-hairline) min-w-(--size-icon) flex-1 bg-border" />;
  return (
    <div
      className={cn(
        "flex min-w-0 items-center gap-sm",
        tone === "count" ? "text-caption font-semibold text-subtle-foreground" : "text-micro font-medium text-muted-foreground",
        className,
      )}
      {...data}
    >
      {align === "center" ? rule : null}
      <span className="flex min-w-0 shrink items-center gap-xxs overflow-hidden whitespace-nowrap">{children}</span>
      {rule}
    </div>
  );
}

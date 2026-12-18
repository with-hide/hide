import type { ReactNode } from "react";
import { cn } from "../../lib/utils";

/**
 * The list column's head, in the tab strip's height beside it (operator decision 2026-12-12, mission-152, Hide Bot
 * thread 105): what leads (a session's mark, or the tree's open folder), whose list it is or the tree's project, and at
 * its right end the file tree's button (`files`, `FilesButton` with `back`): a folder while the column lists, which
 * turns the same column into the file tree, and a list icon while it holds the tree, which turns it back. `compact`, on
 * the folded rail, draws that button alone in the head's place, centred as the rail's lines are, so pressing it unfolds
 * the column on the tree. A Workspace's desk and a Hide Bot thread draw the same head.
 */
export function ListHead({ lead = null, mark = null, name, label, files, compact = false, ...data }: {
  /** What leads the row before the mark: `‹ 개요` while the column stands in 개요's place (operator decision 2026-12-18). */
  lead?: ReactNode;
  mark?: ReactNode;
  /** The name as words, or a menu's trigger where the tree's project picks another (a thread of several projects). */
  name: ReactNode;
  /** The name for a reader where `name` is no plain text, and the hover's full words. */
  label: string;
  /** The tree's button; null where the column has no tree to show. */
  files: ReactNode;
  compact?: boolean;
} & { [mark: `data-${string}`]: string | undefined }) {
  if (compact) {
    return (
      <div className="flex h-(--size-tab-strip) shrink-0 items-center justify-center border-b border-border" data-list-head="compact" {...data}>
        <span className="sr-only">{label}</span>
        {files}
      </div>
    );
  }
  return (
    <div className={cn("flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border text-caption font-medium text-foreground", lead ? "pl-xxs" : "pl-md", files ? "pr-xs" : "pr-md")} data-list-head="full" {...data}>
      {lead}
      {mark ? <span className="flex shrink-0">{mark}</span> : null}
      <span className="flex min-w-0 flex-1" title={label}>
        {typeof name === "string" ? <span className="min-w-0 truncate">{name}</span> : name}
      </span>
      {files}
    </div>
  );
}

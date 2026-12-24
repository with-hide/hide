import { PanelLeftCloseIcon, PanelLeftOpenIcon } from "lucide-react";
import type { ReactNode } from "react";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { Button } from "../ui/button";
import { Hint } from "../ui/tooltip";

/**
 * The list column's head, in the tab strip's height beside it (operator decision 2026-12-12, mission-152, Hide Bot
 * thread 105): what leads (a session's mark, or the tree's open folder), whose list it is or the tree's project, and at
 * its right end the file tree's button (`files`, `FilesButton` with `back`): a folder while the column lists, which
 * turns the same column into the file tree, and a list icon while it holds the tree, which turns it back; then the
 * column's own fold (`fold`, `ListFoldButton`), which folds it to its rail (operator, 2026-12-19). `compact`, on the
 * folded rail, draws the fold's unfold in the head's place and the tree's button under it, both centred as the rail's
 * lines are, so the unfold stands where the fold stood and pressing the folder unfolds the column on the tree. A
 * Workspace's desk and a Hide Bot thread draw the same head.
 */
export function ListHead({ mark = null, name, label, files, fold = null, compact = false, ...data }: {
  mark?: ReactNode;
  /** The name as words, or a menu's trigger where the tree's project picks another (a thread of several projects). */
  name: ReactNode;
  /** The name for a reader where `name` is no plain text, and the hover's full words. */
  label: string;
  /** The tree's button; null where the column has no tree to show. */
  files: ReactNode;
  /** The column's fold, or on the rail its unfold; null where the column has no rail to fold to. */
  fold?: ReactNode;
  compact?: boolean;
} & { [mark: `data-${string}`]: string | undefined }) {
  if (compact) {
    return (
      <>
        <div className="flex h-(--size-tab-strip) shrink-0 items-center justify-center border-b border-border" data-list-head="compact" {...data}>
          <span className="sr-only">{label}</span>
          {fold ?? files}
        </div>
        {fold && files ? <div className="flex shrink-0 justify-center pt-sm" data-list-head-files="true">{files}</div> : null}
      </>
    );
  }
  return (
    <div className={cn("flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border pl-md text-caption font-medium text-foreground", files || fold ? "pr-xs" : "pr-md")} data-list-head="full" {...data}>
      {mark ? <span className="flex shrink-0">{mark}</span> : null}
      <span className="flex min-w-0 flex-1" title={label}>
        {typeof name === "string" ? <span className="min-w-0 truncate">{name}</span> : name}
      </span>
      {files}
      {fold}
    </div>
  );
}

/**
 * The list column's fold at its head's right end (operator, 2026-12-19): `PanelLeftClose` folds the column to its
 * rail, a tree's head taking the tree away with it; on the rail, `PanelLeftOpen` in the head's place unfolds it. The
 * folder beside it only turns the column between the list and the tree, so this is the one press that puts the column
 * away; dragging the edge past the floor still folds it too.
 */
export function ListFoldButton({ folded, onClick }: { folded: boolean; onClick: () => void }) {
  const { t } = useInterfaceTranslation();
  const label = folded ? t("panes.lane.unfoldList") : t("panes.lane.foldList");
  return (
    <Hint label={label}>
      <Button variant="ghost" size="icon-sm" aria-label={label} className="shrink-0 text-muted-foreground" data-list-fold={folded ? "unfold" : "fold"} onClick={onClick}>
        {folded ? <PanelLeftOpenIcon /> : <PanelLeftCloseIcon />}
      </Button>
    </Hint>
  );
}

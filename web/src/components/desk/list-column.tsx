import { useEffect, useRef, useState, type ReactNode } from "react";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { draggedListColumn, listColumnToSend, resetListColumn, storedListColumn, type ListColumn, type ListColumnBounds, type ListColumnChange } from "../../listColumn";
import { draggedSidebarWidth } from "../../sidebarWidth";
import type { DeskLane } from "../../snapshot";
import { tokenPx } from "../../tokenPx";
import { ColumnEdge } from "../column-edge";

/** What the desk beside the column keeps for ⌘↵ to open beside: two View areas and the divider between (`roomToSplit`). */
const SECOND_AREA = () => 2 * tokenPx("--size-workspace-area-min") + tokenPx("--size-resize-handle");
const TREE_FIRST = "max(var(--size-list-min), min(var(--size-tree-ideal), calc(100% - 2 * var(--size-workspace-area-min) - var(--size-resize-handle))))";

/**
 * The column at a thread's left edge (operator decision 2026-12-10, thread80 mockup ②, ③): the thread's list, or the
 * project's file tree while `파일` holds the column, at the width the core keeps (`listColumn.ts`), its right edge
 * dragging that width as the sidebar's does (`ColumnEdge`): the column's box takes the pointer's width as it moves, so
 * what the left shows beside it follows live, and the core stores the width once, on release (operator decision
 * 2026-12-12, mission-148, Hide Bot thread 105); a double-click returns it to its first width (`first`): the floor
 * (`--size-list-min`, narrower than a file tree's own floor, operator 2026-12-11), or for the bot room's 파일 tab a file
 * tree's ideal width. Past the floor the list folds to its rail (`rail`) as the
 * pointer passes the snap point, and the rail's edge dragged out unfolds it the same way, or double-clicked unfolds it
 * to its width. The tree has no rail: while it holds the column the edge stops at the floor, and a folded list's column
 * shows the tree at its width. The column never takes more than half the left, so what the left shows keeps the rest.
 */
export function DeskListColumn({ tool, first = "floor", lane, rail, onChange, children }: {
  /** What the column holds: the thread's list, which folds to `rail`, or the file tree. */
  tool: "list" | "explorer";
  /**
   * Its first width, while the core keeps none and on a double-click: the floor, or for the bot room's 파일 tab a file
   * tree's ideal width (`--size-tree-ideal`), whose one tree keeps a file a level or two in whole (operator, 2026-12-18,
   * mission-168), given way down to the floor where the desk beside it would keep no room for a second View area
   * (⌘↵ opens beside, `roomToSplit`).
   */
  first?: "floor" | "tree";
  lane: DeskLane;
  rail: ReactNode;
  onChange: (change: ListColumnChange) => void;
  children: ReactNode;
}) {
  const { t } = useInterfaceTranslation();
  const box = useRef<HTMLDivElement>(null);
  // The bounds and the width are the tokens' as the window draws them, read when a gesture asks for them; at rest
  // the column is drawn from the lane and the tokens alone.
  const bounds = (): ListColumnBounds => ({
    min: tokenPx("--size-list-min"),
    max: tokenPx("--size-sidebar-max"),
    rail: tokenPx("--size-list-rail"),
  });
  // The list starts at its floor, the narrowest it stands, so what it lists beside takes the most width (operator, 2026-12-11).
  const firstWidth = () => {
    const floor = tokenPx("--size-list-min");
    if (first !== "tree") return floor;
    const whole = box.current?.parentElement?.getBoundingClientRect().width ?? Number.POSITIVE_INFINITY;
    return Math.max(floor, Math.min(tokenPx("--size-tree-ideal"), whole - SECOND_AREA()));
  };
  const stored = () => storedListColumn(lane, firstWidth(), bounds());
  // Where the box stands while a drag moves it, and after the release until the core carries what it landed, so the
  // column never draws the old width in between.
  const [live, setLive] = useState<ListColumn | null>(null);
  const dragging = useRef(false);
  useEffect(() => {
    if (!dragging.current) setLive(null);
  }, [lane.list_width, lane.list_folded]);
  const land = (landed: ListColumn) => {
    const send = listColumnToSend(stored(), landed);
    if (send === null) setLive(null);
    else onChange(send);
  };
  const rests = tool === "list" && lane.list_folded === true;
  const folded = live === null ? rests : tool === "list" && live.folded;
  return (
    <div
      ref={box}
      className={cn("relative flex shrink-0", !folded && "min-w-(--size-list-min) max-w-[min(var(--size-sidebar-max),50%)]")}
      style={{ width: folded ? "var(--size-list-rail)" : live !== null ? live.width : (lane.list_width ?? (first === "tree" ? TREE_FIRST : "var(--size-list-min)")) }}
      data-desk-tool-column={tool}
      data-desk-list-column={folded ? "rail" : "list"}
    >
      <div className="absolute inset-y-0 left-0 flex w-full min-w-0 flex-col border-r border-border bg-sidebar">{folded ? rail : children}</div>
      <ColumnEdge
        label={t("desk.room.listWidth")}
        data-desk-list-edge="true"
        onBegin={() => {
          // The start is what the operator sees: the column as drawn, at most half the left; the bounds stop there too.
          const left = box.current!.parentElement!.getBoundingClientRect().width;
          const limits = bounds();
          const within = { ...limits, max: Math.max(limits.min, Math.min(limits.max, Math.floor(left / 2))) };
          const now = stored();
          const start = rests ? now : { width: Math.round(box.current!.getBoundingClientRect().width), folded: now.folded };
          const at = (travel: number): ListColumn => (tool === "list" ? draggedListColumn(start, travel, within) : { width: draggedSidebarWidth(start.width, travel, within), folded: start.folded });
          dragging.current = true;
          return {
            move: (travel) => setLive(at(travel)),
            // A press that did not move changes nothing, even where the left's half drew the column under its width.
            land: (travel) => {
              dragging.current = false;
              const landed = at(travel);
              if (travel === 0 || (landed.width === start.width && landed.folded === start.folded)) setLive(null);
              else land(landed);
            },
            cancel: () => {
              dragging.current = false;
              setLive(null);
            },
          };
        }}
        onReset={() => {
          const now = stored();
          land(tool === "list" ? resetListColumn(now, tokenPx("--size-list-min")) : { width: firstWidth(), folded: now.folded });
        }}
      />
    </div>
  );
}

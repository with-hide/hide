import { useEffect, useRef, useState, type ReactNode } from "react";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { draggedListColumn, listColumnToSend, resetListColumn, storedListColumn, type ListColumn, type ListColumnBounds, type ListColumnChange } from "../../listColumn";
import { draggedSidebarWidth } from "../../sidebarWidth";
import type { DeskLane } from "../../snapshot";
import { tokenPx } from "../../tokenPx";
import { ColumnEdge } from "../column-edge";

/**
 * The column at a thread's left edge (operator decision 2026-12-10, thread80 mockup ②, ③): the thread's list, or the
 * project's file tree while `파일` holds the column, at the width the core keeps (`listColumn.ts`), its right edge
 * dragging that width as the sidebar's does (`ColumnEdge`): the column's box takes the pointer's width as it moves, so
 * what the left shows beside it follows live, and the core stores the width once, on release (operator decision
 * 2026-12-12, mission-148, Hide Bot thread 105); a double-click returns it to its first width (`first`): the floor
 * (`--size-list-min`, narrower than a file tree's own floor, operator 2026-12-11), or for the bot room's 파일 tab a file
 * tree's ideal width. Past the floor the list folds to its rail (`rail`) as the
 * pointer passes the snap point, and the rail's edge dragged out unfolds it the same way, or double-clicked unfolds it
 * to its width. The bot room's 파일 explorer folds to its rail the same way (operator 2026-12-20); a thread's tree has
 * no rail: while it holds the column the edge stops at the floor, and a folded list's column shows the tree at its width. The column never takes more than half the left, so what the left shows keeps the rest.
 */
export function DeskListColumn({ tool, first = "floor", lane, rail, onChange, children }: {
  /** What the column holds: the thread's list or a file tree; either folds to `rail` when it is given one. */
  tool: "list" | "explorer";
  /**
   * Its first width, while the core keeps none and on a double-click: the floor, or a file tree's ideal width
   * (`--size-tree-ideal`) for the bot room's 파일 tab, whose one tree keeps a file a level or two in whole (operator,
   * 2026-12-18, mission-168).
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
  const start = first === "tree" ? "--size-tree-ideal" : "--size-list-min";
  const stored = () => storedListColumn(lane, tokenPx(start), bounds());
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
  // A column folds when it has a rail to fold to: a thread's list, and the bot room's 파일 explorer (operator
  // 2026-12-20); a thread's tree has none and keeps its width.
  const folds = rail !== null;
  const rests = folds && lane.list_folded === true;
  const folded = live === null ? rests : folds && live.folded;
  return (
    <div
      ref={box}
      className={cn("relative flex shrink-0", !folded && "min-w-(--size-list-min) max-w-[min(var(--size-sidebar-max),50%)]")}
      style={{ width: folded ? "var(--size-list-rail)" : live !== null ? live.width : (lane.list_width ?? `var(${start})`) }}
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
          const at = (travel: number): ListColumn => (folds ? draggedListColumn(start, travel, within) : { width: draggedSidebarWidth(start.width, travel, within), folded: start.folded });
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
          land(folds ? resetListColumn(now, tokenPx(start)) : { width: tokenPx(start), folded: now.folded });
        }}
      />
    </div>
  );
}

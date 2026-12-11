import { useRef, type ReactNode } from "react";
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
 * dragging that width as the sidebar's does (`ColumnEdge`): a guide follows the pointer and the column takes the width
 * once, on release (operator decision 2026-12-12, mission-148 option 1), and a double-click returns it to its first
 * width, the floor (`--size-list-min`, narrower than a file tree's own floor, operator 2026-12-11). Past the floor the
 * guide stands at the rail's edge and the release folds the list to its rail (`rail`); the rail's edge dragged out shows
 * the guide at the width it unfolds to, and double-clicked unfolds it there. The tree has no rail: while it holds the
 * column the edge stops at the floor, and a folded list's column shows the tree at its width. The column never takes
 * more than half the left, so what the left shows keeps the rest.
 */
export function DeskListColumn({ tool, lane, rail, onChange, children }: {
  /** What the column holds: the thread's list, which folds to `rail`, or the file tree. */
  tool: "list" | "explorer";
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
  const stored = () => storedListColumn(lane, tokenPx("--size-list-min"), bounds());
  const land = (landed: ListColumn) => {
    const send = listColumnToSend(stored(), landed);
    if (send !== null) onChange(send);
  };
  const folded = tool === "list" && lane.list_folded === true;
  return (
    <div
      ref={box}
      className={cn("relative flex shrink-0", !folded && "min-w-(--size-list-min) max-w-[min(var(--size-sidebar-max),50%)]")}
      style={{ width: folded ? "var(--size-list-rail)" : (lane.list_width ?? "var(--size-list-min)") }}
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
          const start = folded ? now : { width: Math.round(box.current!.getBoundingClientRect().width), folded: now.folded };
          const at = (travel: number): ListColumn => (tool === "list" ? draggedListColumn(start, travel, within) : { width: draggedSidebarWidth(start.width, travel, within), folded: start.folded });
          return {
            // The guide stands where the edge would: the rail's while the release would fold, else the width it lands.
            guide: (travel) => {
              const landed = at(travel);
              return tool === "list" && landed.folded ? limits.rail : landed.width;
            },
            // A press that did not move changes nothing, even where the left's half drew the column under its width.
            land: (travel) => {
              const landed = at(travel);
              if (travel !== 0 && (landed.width !== start.width || landed.folded !== start.folded)) land(landed);
            },
          };
        }}
        onReset={() => {
          const now = stored();
          land(tool === "list" ? resetListColumn(now, tokenPx("--size-list-min")) : { width: tokenPx("--size-list-min"), folded: now.folded });
        }}
      />
    </div>
  );
}

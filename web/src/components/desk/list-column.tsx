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
 * dragging that width as the sidebar's does (`ColumnEdge`): the column alone follows the pointer over what the left
 * shows, which takes the width once, on release, and a double-click returns it to its first width, the floor
 * (`--size-list-min`, narrower than a file tree's own floor, operator 2026-12-11). Past the floor the list folds to its rail (`rail`), and the rail's edge dragged out or
 * double-clicked unfolds it to its width. The
 * tree has no rail: while it holds the column the edge stops at the floor, and a folded list's column shows the tree at
 * its width. The column never takes more than half the left, so what the left shows keeps the rest.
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
    rail: tokenPx("--size-rail"),
  });
  // The list starts at its floor, the narrowest it stands, so what it lists beside takes the most width (operator, 2026-12-11).
  const stored = () => storedListColumn(lane, tokenPx("--size-list-min"), bounds());
  const [preview, setPreview] = useState<ListColumn | null>(null);
  const drag = useRef<{ start: ListColumn; landed: ListColumn; bounds: ListColumnBounds } | null>(null);
  // The preview stands until the core carries what it landed, so the column never draws the old width in between.
  useEffect(() => {
    if (drag.current === null) setPreview(null);
  }, [lane.list_width, lane.list_folded]);
  const land = (landed: ListColumn) => {
    const send = listColumnToSend(stored(), landed);
    if (send === null) setPreview(null);
    else onChange(send);
  };
  const rests = tool === "list" && lane.list_folded === true;
  const folded = preview === null ? rests : tool === "list" && preview.folded;
  return (
    <div
      ref={box}
      className={cn("relative flex shrink-0", !rests && "min-w-(--size-list-min) max-w-[min(var(--size-sidebar-max),50%)]")}
      style={{ width: rests ? "var(--size-rail)" : (lane.list_width ?? "var(--size-list-min)") }}
      data-desk-tool-column={tool}
      data-desk-list-column={folded ? "rail" : "list"}
    >
      <div
        className={cn("absolute inset-y-0 left-0 flex min-w-0 flex-col border-r border-border bg-sidebar", preview === null ? "w-full" : "z-20")}
        style={preview === null ? undefined : { width: folded ? "var(--size-rail)" : preview.width }}
        data-desk-list-drawn={preview === null ? "rest" : "preview"}
      >
        {folded ? rail : children}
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
            drag.current = { start, landed: start, bounds: within };
            setPreview(start);
          }}
          onMove={(travel) => {
            const current = drag.current;
            if (!current) return;
            current.landed = tool === "list" ? draggedListColumn(current.start, travel, current.bounds) : { width: draggedSidebarWidth(current.start.width, travel, current.bounds), folded: current.start.folded };
            setPreview(current.landed);
          }}
          onLand={() => {
            const current = drag.current;
            drag.current = null;
            if (!current) return;
            // A press that did not move changes nothing, even where the left's half drew the column under its width.
            if (current.landed === current.start) setPreview(null);
            else land(current.landed);
          }}
          onCancel={() => {
            drag.current = null;
            setPreview(null);
          }}
          onReset={() => {
            const now = stored();
            land(tool === "list" ? resetListColumn(now, tokenPx("--size-list-min")) : { width: tokenPx("--size-list-min"), folded: now.folded });
          }}
        />
      </div>
    </div>
  );
}

// A Hide Bot thread's list column at the left's edge (operator decision 2026-12-10, thread80 mockup ②, ③): its edge
// drags its width by the sidebar's rule (`sidebarWidth.ts`), and past its floor it folds to an icon rail. The core
// keeps the width and the fold (`desk.lane.list_width`, `list_folded`); folding keeps the width, which the column
// unfolds back to. Nothing folds it but the operator: opening a session leaves it as it is.

import { draggedSidebarWidth } from "./sidebarWidth";

/** Where the column stands: its width, kept while it is folded to its rail. */
export type ListColumn = { width: number; folded: boolean };

/** `min` and `max` bound the width (`--size-list-min`, `--size-sidebar-max`), `rail` is the folded column's (`--size-list-rail`). */
export type ListColumnBounds = { min: number; max: number; rail: number };

/** What one gesture sends to the core, as one `desk_lane` event. */
export type ListColumnChange = { list_width?: number; list_folded?: boolean };

/** The column the core's lane draws: its width within the bounds, the first one (`ideal`) until dragged. */
export function storedListColumn(lane: { list_width?: number | null; list_folded?: boolean }, ideal: number, bounds: ListColumnBounds): ListColumn {
  return { width: Math.min(bounds.max, Math.max(bounds.min, lane.list_width ?? ideal)), folded: lane.list_folded === true };
}

/**
 * Where the column stands for a pointer that moved `travel` CSS pixels from a drag begun at `start`. Unfolded, the edge
 * follows the pointer between the bounds, as the sidebar's does, and stops at the floor until the pointer is past
 * halfway from it to the rail, where the column snaps to the rail. Folded, the pointer past that same point unfolds it
 * back to its width, or wider when the pointer is past that.
 */
export function draggedListColumn(start: ListColumn, travel: number, bounds: ListColumnBounds): ListColumn {
  const at = (start.folded ? bounds.rail : start.width) + travel;
  if (at < (bounds.min + bounds.rail) / 2) return { width: start.width, folded: true };
  const width = draggedSidebarWidth(0, at, bounds);
  return { width: start.folded ? Math.min(bounds.max, Math.max(start.width, width)) : width, folded: false };
}

/** A double-click on the edge: a folded column unfolds to its width; an unfolded one returns to the first width, as the sidebar's does. */
export function resetListColumn(stored: ListColumn, ideal: number): ListColumn {
  return stored.folded ? { width: stored.width, folded: false } : { width: ideal, folded: false };
}

/** The event a gesture sends, or null when it lands where it began and there is nothing to store. */
export function listColumnToSend(stored: ListColumn, landed: ListColumn): ListColumnChange | null {
  const change: ListColumnChange = {};
  if (landed.width !== stored.width) change.list_width = landed.width;
  if (landed.folded !== stored.folded) change.list_folded = landed.folded;
  return Object.keys(change).length > 0 ? change : null;
}

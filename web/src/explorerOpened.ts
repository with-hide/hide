// Which files a file tree lists that already stand as tabs in the viewer beside it (operator decision 2026-12-12,
// mission-152): the tree marks each `열림`, and a press goes to its tab rather than opening another. A file is matched
// to a tab by its machine, its checkout and its path, never by the tab's View id alone, which is a desk's own and
// repeats on another desk (`d2` on two desks, `docs/ui-behavior/views.md`).

import { layoutDisplays } from "./threadList";
import type { ViewDisplaySnapshot, ViewLayoutSnapshot } from "./snapshot";

/** A desk whose tabs a tree reads: the machine and checkout it belongs to, a tab's own `origin` overriding them (Desk's desk). */
export type OpenedDesk = { device_id: string; path: string; layout?: ViewLayoutSnapshot | null };

/** The tree's checkout: its machine and its root. */
export type TreePlace = { device: string; root: string };

/**
 * Each file of `place` the desk shows as a file tab, by its path, to the id of the first tab showing it, in the areas'
 * order. A diff, a page or a card is no file tab; a file of another machine or checkout is left out, so the same path
 * under another checkout, or on another machine, is never read as open here.
 */
export function openedFiles(desk: OpenedDesk | null, place: TreePlace | null): ReadonlyMap<string, string> {
  const opened = new Map<string, string>();
  if (!desk?.layout || !place) return opened;
  for (const display of layoutDisplays<ViewDisplaySnapshot>(desk.layout.root)) {
    if (display.kind !== "file" || display.path === "") continue;
    const device = display.origin?.device_id ?? desk.device_id;
    const root = display.origin?.path ?? desk.path;
    if (device !== place.device || root !== place.root || opened.has(display.path)) continue;
    opened.set(display.path, display.id);
  }
  return opened;
}

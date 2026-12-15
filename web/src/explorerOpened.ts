// Which files a file tree lists that already stand as tabs in the viewer beside it (operator decision 2026-12-12,
// mission-152): the tree marks each `열림`; a press opens it as any row does, and the core brings forward the tab of it
// used last rather than opening another (S7 B3). A file is matched by its machine, its checkout and its path, never by
// a tab's View id, which is a desk's own and repeats on another desk (`d2` on two desks).

import { filePageOf } from "./address";
import { layoutDisplays } from "./threadList";
import type { ViewDisplaySnapshot, ViewLayoutSnapshot } from "./snapshot";

/** A desk whose tabs a tree reads: the machine and checkout it belongs to, a tab's own `origin` overriding them (Desk's desk). */
export type OpenedDesk = { device_id: string; path: string; layout?: ViewLayoutSnapshot | null };

/** The tree's checkout: its machine and its root. */
export type TreePlace = { device: string; root: string };

/**
 * The paths of `place`'s files the desk shows as tabs: a file tab, and an HTML file the View shows as its page (the
 * normal open of an HTML file, `view_layout::file_of_page`). A diff, a web page or a card is no file; a file of another
 * machine or checkout is left out, so the same path under another checkout, or on another machine, is never read as
 * open here.
 */
export function openedFiles(desk: OpenedDesk | null, place: TreePlace | null): ReadonlySet<string> {
  const opened = new Set<string>();
  if (!desk?.layout || !place) return opened;
  for (const display of layoutDisplays<ViewDisplaySnapshot>(desk.layout.root)) {
    const path = display.kind === "file" ? display.path : display.kind === "browser" && display.url ? filePageOf(display.url) : null;
    if (!path) continue;
    const device = display.origin?.device_id ?? desk.device_id;
    const root = display.origin?.path ?? desk.path;
    if (device === place.device && root === place.root) opened.add(path);
  }
  return opened;
}

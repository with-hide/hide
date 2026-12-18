// Where the operator put the desk Hide (Ask with a hotkey), which the small
// window unfolds beside: the place they dragged it to, or the small window
// with it, is where it sits next time, kept in `ask-window.json` in the profile
// with the displays it was put on. Displays that differ from those (one added,
// removed, moved or scaled) put it back at the bottom right of the screen.

import path from "node:path";
import type { Rectangle } from "electron";
import { readJsonFile, writeJsonFile } from "../jsonFile";

export type Place = { x: number; y: number };

/** The screen edge the desk Hide was put against, where it half hides (`deskHide.ts`). */
export type Dock = "left" | "right";

/** Where the desk Hide sits: its body's top left, and the edge it hides half behind, if any. */
export type HidePlace = Place & { dock?: Dock };

/** The small window's card size the operator chose by its edges. */
export type ChosenSize = { width: number; height: number };

type Stored = {
  displays: string;
  hide: HidePlace | null;
  /** The small window's card size, kept with Hide's place on the same displays. */
  size?: ChosenSize | null;
  /** Whether the desk Hide sits on the screen at all (the tray's `화면 위에 Hide 보이기`), whatever the displays. */
  desk?: boolean;
};

const isSize = (value: unknown): value is ChosenSize =>
  typeof value === "object" && value !== null && [(value as ChosenSize).width, (value as ChosenSize).height].every((n) => typeof n === "number" && Number.isFinite(n) && n > 0);

/** A display as a place depends on it: where it stands and its scale. */
export type PlaceDisplay = { bounds: Rectangle; scaleFactor: number };

export function placesFile(userData: string): string {
  return path.join(userData, "ask-window.json");
}

/** The displays as one key, whatever order the system lists them in. */
export function displaysKey(displays: readonly PlaceDisplay[]): string {
  return displays
    .map(({ bounds: { x, y, width, height }, scaleFactor }) => `${x},${y},${width},${height}@${scaleFactor}`)
    .sort()
    .join(";");
}

const isPlace = (value: unknown): value is Place =>
  typeof value === "object" && value !== null && [(value as Place).x, (value as Place).y].every((n) => typeof n === "number" && Number.isFinite(n));

/** What a file holds, or nothing kept for one that is missing, unreadable or of another shape. */
export function readPlaces(value: unknown): Stored | null {
  if (typeof value !== "object" || value === null) return null;
  const { displays, hide, desk, size } = value as Record<string, unknown>;
  if (typeof displays !== "string") return null;
  const dock = isPlace(hide) && ((hide as HidePlace).dock === "left" || (hide as HidePlace).dock === "right") ? (hide as HidePlace).dock : undefined;
  return { displays, hide: isPlace(hide) ? { x: hide.x, y: hide.y, ...(dock ? { dock } : {}) } : null, ...(isSize(size) ? { size: { width: size.width, height: size.height } } : {}), ...(typeof desk === "boolean" ? { desk } : {}) };
}

const overlap = (a: Rectangle, b: Rectangle) =>
  Math.max(0, Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x)) * Math.max(0, Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y));

/**
 * `box` moved the least it takes to stand wholly inside one work area: the one it covers most, or the nearest to its
 * middle when it covers none. A box larger than the work area keeps its top left inside it.
 */
/** The work area `box` belongs to: the one it covers most, or the nearest to its middle when it covers none. */
export function workAreaOf(box: Rectangle, workAreas: readonly Rectangle[]): Rectangle | null {
  if (workAreas.length === 0) return null;
  const middle = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  const distance = (area: Rectangle) => Math.hypot(Math.max(area.x - middle.x, 0, middle.x - (area.x + area.width)), Math.max(area.y - middle.y, 0, middle.y - (area.y + area.height)));
  return workAreas.reduce((best, one) => {
    const [a, b] = [overlap(box, one), overlap(box, best)];
    return a > b || (a === b && distance(one) < distance(best)) ? one : best;
  });
}

export function onScreen(box: Rectangle, workAreas: readonly Rectangle[]): Rectangle {
  const area = workAreaOf(box, workAreas);
  if (!area) return box;
  const within = (value: number, least: number, most: number) => Math.round(Math.min(Math.max(value, least), Math.max(least, most)));
  return { ...box, x: within(box.x, area.x, area.x + area.width - box.width), y: within(box.y, area.y, area.y + area.height - box.height) };
}

type Log = { event(name: string, fields: Record<string, string | number | boolean>): void };

/** The place kept, answered only while the displays are the ones it was put on. */
export class AskPlaces {
  private stored: Stored | null;

  constructor(private readonly file: string, private readonly log: Log) {
    const read = readJsonFile(file);
    this.stored = readPlaces(read);
    if (read !== null && this.stored === null) log.event("ask.places_unreadable", {});
  }

  /** Where Hide's body was put, while the displays are the same; null for the bottom right. */
  of(displays: readonly PlaceDisplay[]): HidePlace | null {
    return this.stored?.displays === displaysKey(displays) ? this.stored.hide : null;
  }

  /** Hide was put at `place`, against `dock` or no edge: it sits there from now on, on these displays. */
  keep(place: Place, displays: readonly PlaceDisplay[], dock: Dock | null = null): void {
    const key = displaysKey(displays);
    const size = this.stored?.displays === key && this.stored.size ? { size: this.stored.size } : {};
    this.write({ ...this.shown(), ...size, displays: key, hide: { x: Math.round(place.x), y: Math.round(place.y), ...(dock ? { dock } : {}) } });
  }

  /** The small window's card size the operator chose, while the displays are the same; null while its height follows what it holds. */
  sizeOf(displays: readonly PlaceDisplay[]): ChosenSize | null {
    return this.stored?.displays === displaysKey(displays) ? (this.stored.size ?? null) : null;
  }

  /** The operator sized the small window's card: it stands at that size from now on, on these displays. */
  keepSize(size: ChosenSize, displays: readonly PlaceDisplay[]): void {
    const key = displaysKey(displays);
    const hide = this.stored?.displays === key ? this.stored.hide : null;
    this.write({ ...this.shown(), displays: key, hide, size: { width: Math.round(size.width), height: Math.round(size.height) } });
  }

  /** The displays changed: Hide goes back to the bottom right, and the small window follows what it holds again. */
  forget(): void {
    if (this.stored?.hide || this.stored?.size) this.write({ ...this.shown(), displays: this.stored.displays, hide: null });
  }

  /** Whether the desk Hide sits on the screen: yes until the operator turns it off in the tray's menu. */
  deskShown(): boolean {
    return this.stored?.desk ?? true;
  }

  setDeskShown(on: boolean): void {
    this.write({ displays: this.stored?.displays ?? "", hide: this.stored?.hide ?? null, desk: on });
  }

  private shown(): { desk?: boolean } {
    return this.stored?.desk === undefined ? {} : { desk: this.stored.desk };
  }

  /** Held in memory at once; a file that cannot be written keeps the place until the app closes, with a log line. */
  private write(next: Stored): void {
    this.stored = next;
    try {
      writeJsonFile(this.file, next);
    } catch (error) {
      this.log.event("ask.places_store_failed", { code: (error as NodeJS.ErrnoException).code ?? "other" });
    }
  }
}

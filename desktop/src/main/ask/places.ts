// Where the operator put the small window and its pill (Ask with a hotkey): a
// place they dragged one to is where it opens next time, kept in
// `ask-window.json` in the profile with the displays it was put on. Displays
// that differ from those (one added, removed, moved or scaled) make every
// place the old rule's again: the small window beside its pick, the pill at
// the bottom right of the screen.

import path from "node:path";
import type { Rectangle } from "electron";
import { readJsonFile, writeJsonFile } from "../jsonFile";

export type Place = { x: number; y: number };

/** Which window a place is of. */
export type Placed = "card" | "pill";

type Stored = { displays: string; card: Place | null; pill: Place | null };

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
  const { displays, card, pill } = value as Record<string, unknown>;
  if (typeof displays !== "string") return null;
  return { displays, card: isPlace(card) ? card : null, pill: isPlace(pill) ? pill : null };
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

/** The places kept, each answered only while the displays are the ones it was put on. */
export class AskPlaces {
  private stored: Stored | null;

  constructor(private readonly file: string, private readonly log: Log) {
    const read = readJsonFile(file);
    this.stored = readPlaces(read);
    if (read !== null && this.stored === null) log.event("ask.places_unreadable", {});
  }

  /** Where `which` was put, while the displays are the same; null for the old rule. */
  of(which: Placed, displays: readonly PlaceDisplay[]): Place | null {
    return this.stored?.displays === displaysKey(displays) ? this.stored[which] : null;
  }

  /** `which` was dragged to `place`: it opens there from now on, on these displays. */
  keep(which: Placed, place: Place, displays: readonly PlaceDisplay[]): void {
    const key = displaysKey(displays);
    const before = this.stored?.displays === key ? this.stored : { displays: key, card: null, pill: null };
    this.write({ ...before, [which]: { x: Math.round(place.x), y: Math.round(place.y) } });
  }

  /** The displays changed: every place goes back to the old rule. */
  forget(): void {
    if (this.stored && (this.stored.card || this.stored.pill)) this.write({ displays: this.stored.displays, card: null, pill: null });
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

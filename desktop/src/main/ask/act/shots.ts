// The pictures `hide app screenshot` takes of a window, for an agent to look
// at and point in (`hide app click --xy`): one file each, which the agent
// opens itself. A picture is good for a point only while it is the latest of
// its window for the same conversation and turn, and while the window stands
// where it stood and is as large: a point is then mapped back to the screen
// by the picture's own place and scale, nothing else. Each conversation keeps
// the latest of each window it looked at in its turn under way, its earlier
// turns' going as a later one begins; `MAX_SHOTS` in all, oldest dropped
// first, a file whose removal failed counted until it goes (principle 15);
// the folder is emptied when the host starts, when Ask with a hotkey is
// turned off and when the app quits. With each picture go what a press at a
// place is held to (`held.ts`): its pixels, packed without loss, and the way
// it was taken; `MAX_SHOT_PIXEL_BYTES` of them in all, oldest dropped first.

import fs from "node:fs";
import path from "node:path";
import type { AdRect } from "../agentDesktop";
import type { PhysicalPoint } from "./contract";
import { packPixels, type KeptPixels } from "./held";

/** Pictures kept at once, across conversations. */
export const MAX_SHOTS = 16;
/**
 * The packed pixels of every picture kept, at most: a window's picture packs
 * to well under 1 MB (mostly flat colour), a photo's to a few MB; past this
 * the oldest pictures go, and a picture larger alone is kept with none other.
 */
export const MAX_SHOT_PIXEL_BYTES = 64 * 1024 * 1024;
/**
 * How long a picture is kept: a conversation that ends, or is deleted,
 * starts no next turn, and its last pictures go at this age. A point is
 * seldom made in a picture older than this; one that goes asks for a new one.
 */
export const SHOT_LIFE_MS = 30 * 60_000;

/** One picture as the capture gave it: JPEG bytes, its size, the part of the screen it shows in the act's unit (`AskImage.area`), and its pixels as taken, before the JPEG, four bytes each (`held.ts`). */
export type Picture = { jpeg: Buffer; width: number; height: number; area: AdRect; bitmap: Buffer };

/** How a picture was taken, so the one a press compares it with is taken the same way: the reader's picture of the window, or the host's own capture (`take`: the system's capture of the window on macOS, the app's capture of every window elsewhere). */
export type ShotWay = "reader" | "app";

/** A kept picture: whose and of what it is, where it is, and where on the screen it shows. */
export type Shot = Omit<Picture, "bitmap"> & KeptPixels & {
  id: string;
  /** When it was kept, on the store's clock. */
  at: number;
  path: string;
  conversationId: string;
  turn: number | undefined;
  window: { id: string; pid: number; bounds: AdRect };
  way: ShotWay;
};

/** Why a picture is not one a point may go by. */
export type ShotRefusal = "unknown" | "other_window" | "earlier_turn" | "moved" | "outside";

const sameRect = (a: AdRect, b: AdRect): boolean => a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height;

/**
 * Where `xy`, in `shot`'s pixels from its top left, is on the screen, in
 * the act's unit: whole units, inside the part the picture shows; null
 * when it is outside the picture.
 */
export function pointOnScreen(shot: Pick<Shot, "width" | "height" | "area">, xy: { x: number; y: number }, unit: "point" | "pixel"): PhysicalPoint | null {
  if (!(xy.x >= 0 && xy.x < shot.width && xy.y >= 0 && xy.y < shot.height)) return null;
  const { area } = shot;
  // The unit the pixel's middle falls in: a pixel on a boundary between two parts belongs to the one it shows.
  const x = Math.min(area.x + area.width - 1, Math.floor(area.x + ((Math.floor(xy.x) + 0.5) * area.width) / shot.width));
  const y = Math.min(area.y + area.height - 1, Math.floor(area.y + ((Math.floor(xy.y) + 0.5) * area.height) / shot.height));
  return { x, y, unit };
}

export class Shots {
  private seq = 0;
  private kept: Shot[] = [];
  /** Files of pictures let go whose removal failed: still this store's, counted in its cap and removed again at the next keep. */
  private left: string[] = [];

  private timer: ReturnType<typeof setTimeout> | null = null;

  constructor(
    private readonly dir: string,
    private readonly now: () => number = Date.now,
    private readonly pixelBytes = MAX_SHOT_PIXEL_BYTES,
  ) {
    this.clear();
  }

  /**
   * Keeps `picture` of `window` as the latest of that window for the
   * conversation, in place of the one before; the conversation's pictures of
   * earlier turns go too, and past `MAX_SHOTS` the oldest. Throws, keeping
   * nothing, when files it could not remove fill the cap.
   */
  keep(picture: Picture, conversationId: string, turn: number | undefined, window: Shot["window"], way: ShotWay): Shot {
    this.sweep();
    this.expire();
    this.drop(this.kept.filter((one) => one.conversationId === conversationId && (one.turn !== turn || (one.window.id === window.id && one.window.pid === window.pid))));
    const packed = packPixels(picture.bitmap);
    const bytes = () => this.kept.reduce((sum, one) => sum + one.packed.length, packed.length);
    while (this.kept.length > 0 && (this.kept.length + this.left.length >= MAX_SHOTS || bytes() > this.pixelBytes)) this.drop([this.kept[0]!]);
    if (this.left.length >= MAX_SHOTS) throw new Error("shots_full");
    this.seq += 1;
    const id = `shot-${Date.now().toString(36)}-${this.seq}`;
    const file = path.join(this.dir, `${id}.jpg`);
    fs.mkdirSync(this.dir, { recursive: true, mode: 0o700 });
    try {
      fs.writeFileSync(file, picture.jpeg, { mode: 0o600 });
    } catch (error) {
      this.drop([], [file]);
      throw error;
    }
    const shot: Shot = { jpeg: picture.jpeg, width: picture.width, height: picture.height, area: picture.area, packed, id, at: this.now(), path: file, conversationId, turn, window: { id: window.id, pid: window.pid, bounds: { ...window.bounds } }, way };
    this.kept.push(shot);
    this.arm();
    return shot;
  }

  /** The picture `id`, whoever's it is: a screen step allowed later is held to the picture its click was pointed in. */
  get(id: string): Shot | undefined {
    this.expire();
    return this.kept.find((one) => one.id === id);
  }

  /** The conversation's picture `id`, whatever window or turn it is of. */
  find(id: string, conversationId: string): Shot | undefined {
    this.expire();
    return this.kept.find((one) => one.id === id && one.conversationId === conversationId);
  }

  /**
   * The picture `id` when a point may go by it for the conversation's turn
   * and the window as it stands now (`now`, its id, process and frame).
   */
  usable(id: string, conversationId: string, turn: number | undefined, now: Shot["window"]): Shot | ShotRefusal {
    const shot = this.find(id, conversationId);
    if (!shot) return "unknown";
    if (shot.window.id !== now.id || shot.window.pid !== now.pid) return "other_window";
    if (shot.turn !== turn) return "earlier_turn";
    if (!sameRect(shot.window.bounds, now.bounds)) return "moved";
    return shot;
  }

  /** A conversation's turn `turn` began: its pictures of earlier turns, which no point may go by now, go. */
  turnBegan(conversationId: string, turn: number): void {
    this.drop(this.kept.filter((one) => one.conversationId === conversationId && one.turn !== undefined && one.turn < turn));
  }

  /** A conversation ended or was deleted: its pictures go at once. */
  forget(conversationId: string): void {
    this.drop(this.kept.filter((one) => one.conversationId === conversationId));
  }

  /** Every picture goes, its file too; a file that could not be removed stays counted (`left`) and is removed again at the next keep. */
  clear(): void {
    const files = [...this.kept.map((one) => one.path), ...this.left];
    this.kept = [];
    this.left = [];
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    try {
      fs.rmSync(this.dir, { recursive: true, force: true });
    } catch {
      // What is left of the folder is what failed: each file is tried again, and what still fails is counted.
      let present: string[] = files;
      try {
        present = fs.readdirSync(this.dir).map((name) => path.join(this.dir, name));
      } catch {
        // Unreadable: the files known are what may be left.
      }
      this.drop([], present);
    }
  }

  /** Lets `shots` go, and their files with `files`; a file not removed stays counted (`left`). */
  private drop(shots: readonly Shot[], files: readonly string[] = []): void {
    this.kept = this.kept.filter((one) => !shots.includes(one));
    for (const file of [...shots.map((one) => one.path), ...files]) {
      try {
        fs.rmSync(file, { force: true });
      } catch {
        this.left.push(file);
      }
    }
  }

  /** Lets the pictures past `SHOT_LIFE_MS` go, and the files whose removal failed before go again. */
  private expire(): void {
    const old = this.now() - SHOT_LIFE_MS;
    this.drop(this.kept.filter((one) => one.at <= old));
  }

  /** One timer, unreferenced, for the oldest picture's end, so a conversation that never acts again still lets its pictures go. */
  private arm(): void {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    const first = this.kept[0];
    if (!first) return;
    this.timer = setTimeout(() => {
      this.timer = null;
      this.sweep();
      this.expire();
      this.arm();
    }, Math.max(0, first.at + SHOT_LIFE_MS - this.now()) + 1_000);
    this.timer.unref?.();
  }

  /** Removes again the files whose removal failed before. */
  private sweep(): void {
    const left = this.left;
    this.left = [];
    this.drop([], left);
  }
}

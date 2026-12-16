// The pictures `hide app screenshot` takes of a window, for an agent to look
// at and point in (`hide app click --xy`): one file each, which the agent
// opens itself. A picture is good for a point only while it is the latest of
// its window for the same conversation and turn, and while the window stands
// where it stood and is as large: a point is then mapped back to the screen
// by the picture's own place and scale, nothing else. Each conversation keeps
// the latest of each window it looked at, `MAX_SHOTS` in all, oldest dropped
// first (principle 15); the folder is emptied when the host starts, when
// Ask with a hotkey is turned off and when the app quits.

import fs from "node:fs";
import path from "node:path";
import type { AdRect } from "../agentDesktop";
import type { PhysicalPoint } from "./contract";

/** Pictures kept at once, across conversations. */
export const MAX_SHOTS = 16;

/** One picture as the capture gave it: JPEG bytes, its size, and the part of the screen it shows in the act's unit (`AskImage.area`). */
export type Picture = { jpeg: Buffer; width: number; height: number; area: AdRect };

/** A kept picture: whose and of what it is, where it is, and where on the screen it shows. */
export type Shot = Picture & {
  id: string;
  path: string;
  conversationId: string;
  turn: number | undefined;
  window: { id: string; pid: number; bounds: AdRect };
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
  const x = Math.min(area.x + area.width - 1, Math.max(area.x, Math.round(area.x + ((xy.x + 0.5) * area.width) / shot.width)));
  const y = Math.min(area.y + area.height - 1, Math.max(area.y, Math.round(area.y + ((xy.y + 0.5) * area.height) / shot.height)));
  return { x, y, unit };
}

export class Shots {
  private seq = 0;
  private kept: Shot[] = [];

  constructor(private readonly dir: string) {
    this.clear();
  }

  /** Keeps `picture` of `window` as the latest of that window for the conversation, in place of the one before. */
  keep(picture: Picture, conversationId: string, turn: number | undefined, window: Shot["window"]): Shot {
    this.seq += 1;
    const id = `shot-${Date.now().toString(36)}-${this.seq}`;
    const file = path.join(this.dir, `${id}.jpg`);
    fs.mkdirSync(this.dir, { recursive: true, mode: 0o700 });
    fs.writeFileSync(file, picture.jpeg, { mode: 0o600 });
    const shot: Shot = { ...picture, id, path: file, conversationId, turn, window: { id: window.id, pid: window.pid, bounds: { ...window.bounds } } };
    const replaced = this.kept.filter((one) => one.conversationId === conversationId && one.window.id === window.id && one.window.pid === window.pid);
    this.kept = [...this.kept.filter((one) => !replaced.includes(one)), shot];
    const over = this.kept.length - MAX_SHOTS;
    const dropped = [...replaced, ...(over > 0 ? this.kept.splice(0, over) : [])];
    for (const one of dropped) this.remove(one);
    return shot;
  }

  /**
   * The picture `id` when a point may go by it for the conversation's turn
   * and the window as it stands now (`now`, its id, process and frame).
   */
  usable(id: string, conversationId: string, turn: number | undefined, now: Shot["window"]): Shot | ShotRefusal {
    const shot = this.kept.find((one) => one.id === id && one.conversationId === conversationId);
    if (!shot) return "unknown";
    if (shot.window.id !== now.id || shot.window.pid !== now.pid) return "other_window";
    if (shot.turn !== turn) return "earlier_turn";
    if (!sameRect(shot.window.bounds, now.bounds)) return "moved";
    return shot;
  }

  /** Every picture goes, its file too. */
  clear(): void {
    this.kept = [];
    try {
      fs.rmSync(this.dir, { recursive: true, force: true });
    } catch {
      // A file the system holds open goes at the next start.
    }
  }

  private remove(shot: Shot): void {
    fs.rmSync(shot.path, { force: true });
  }
}

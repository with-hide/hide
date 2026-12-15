// Where Hide presses in the background, shown for a moment: a small arrow
// drawn at the point, only while the press runs, only over a target that is
// really in sight (its window the first on the screen at that point), never
// over another window. Its window takes no mouse and no keyboard, is kept out
// of captures, and is gone before the press's result is read. An off switch
// in the app menu turns it off (`ask-act.json` in the profile), and the
// system's reduced motion keeps it still.

import path from "node:path";
import type { AdRect, AdWindow } from "../agentDesktop";
import { readJsonFile, writeJsonFile } from "../../jsonFile";
import { holds } from "../rect";
import type { PhysicalPoint } from "./contract";

/** What the act host asks of the arrow (`ActHostDeps.marker`). */
export type PressMarker = {
  /** Whether the operator left it on. */
  readonly on: boolean;
  show(point: PhysicalPoint): void;
  hide(): void;
};

/**
 * Whether the arrow may be drawn at `point` for `target`: the windows are in
 * their order on the screen, front first, and none before the target that
 * shows stands at the point (one whose place is not known may); the point is
 * inside the target's frame and on a display.
 */
export function inSight(windows: readonly AdWindow[], ordered: boolean, target: { id: string; pid: number }, point: PhysicalPoint, displays: readonly AdRect[]): boolean {
  if (!ordered) return false;
  const at = windows.findIndex((window) => window.id === target.id && window.pid === target.pid);
  const window = windows[at];
  if (!window?.bounds || !holds(window.bounds, point) || window.minimized === true || window.visible === false) return false;
  if (!displays.some((display) => holds(display, point))) return false;
  return !windows.slice(0, at).some((other) => other.minimized !== true && other.visible !== false && (!other.bounds || holds(other.bounds, point)));
}

export function arrowFile(userData: string): string {
  return path.join(userData, "ask-act.json");
}

/** The stored choice: on unless the file says off. */
export function readArrow(value: unknown): boolean {
  return !(typeof value === "object" && value !== null && (value as { arrow?: unknown }).arrow === false);
}

/** The arrow's page: an arrow whose tip is the window's top left corner, which grows in unless the system asks for less motion. */
export const ARROW_PAGE = `<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'"><style>
html,body{margin:0;background:transparent;overflow:hidden}
svg{display:block;transform-origin:2px 2px;animation:in 160ms ease-out}
@keyframes in{from{transform:scale(.4);opacity:0}to{transform:scale(1);opacity:1}}
@media (prefers-reduced-motion: reduce){svg{animation:none}}
</style></head><body><svg width="28" height="28" viewBox="0 0 28 28" aria-hidden="true"><path d="M2 2 L2 22 L8 16 L12 26 L16 24 L12 14 L21 14 Z" fill="#111" stroke="#fff" stroke-width="2" stroke-linejoin="round"/></svg></body></html>`;

type ArrowWindow = {
  setPosition(x: number, y: number): void;
  showInactive(): void;
  hide(): void;
  destroy(): void;
  isDestroyed(): boolean;
};

/** The arrow and its switch; the window is made at the first press and reused. */
export class PressArrow implements PressMarker {
  private window: ArrowWindow | null = null;
  private enabled: boolean;

  constructor(
    private readonly file: string,
    private readonly make: () => ArrowWindow,
    /** A point in agent-desktop's unit, where Electron draws it. */
    private readonly toDip: (point: { x: number; y: number }) => { x: number; y: number },
  ) {
    this.enabled = readArrow(readJsonFile(file));
  }

  get on(): boolean {
    return this.enabled;
  }

  /** The app menu's switch: kept in the profile; turned off, a shown arrow goes at once. */
  set(on: boolean): void {
    this.enabled = on;
    writeJsonFile(this.file, { arrow: on });
    if (!on) this.hide();
  }

  show(point: PhysicalPoint): void {
    if (!this.enabled) return;
    if (!this.window || this.window.isDestroyed()) this.window = this.make();
    const at = this.toDip(point);
    // The tip, two pixels in from the corner, is the point.
    this.window.setPosition(Math.round(at.x) - 2, Math.round(at.y) - 2);
    this.window.showInactive();
  }

  hide(): void {
    if (this.window && !this.window.isDestroyed()) this.window.hide();
  }

  /** Whether `window` is the arrow's, which waits hidden between presses and never keeps the app open (`resident.ts`). */
  owns(window: unknown): boolean {
    return window === this.window;
  }

  stop(): void {
    if (this.window && !this.window.isDestroyed()) this.window.destroy();
    this.window = null;
  }
}

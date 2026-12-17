// The pill the small window folds into (Ask with a hotkey, its `–`): Hide's
// face, a dot and words for what its conversation does (`pillState`), and its
// `×`; the bottom right of the screen the small window was on until the
// operator drags it elsewhere, where it then stands (`places.ts`). It stays
// until its `×` is pressed, whatever the conversation does; a press that does
// not move it brings the small window back. It shows without the keyboard (a
// panel shown inactive on macOS, a window that cannot be focused on Windows),
// and its page is a static one of the host's own (`desktop/static/pill.*`).

import path from "node:path";
import { BrowserWindow, ipcMain, nativeTheme, screen, type IpcMainEvent, type Rectangle } from "electron";
import type { TFunction } from "i18next";
import { PILL_CARD_CHANNEL, PILL_CLOSE_CHANNEL, PILL_PRESS_CHANNEL, PILL_STATE_CHANNEL } from "../../channel";
import { readCardBox, type AskActivity } from "../../../../web/src/hostAsk";
import { loadFailureFields, type LogFields } from "../log";
import { staticFile } from "../statusPage";
import { cardOf, windowOf } from "./askWindow";
import { CardPointer } from "./cardPointer";
import { follow, type Held } from "./follow";
import { onScreen, type AskPlaces, type Place } from "./places";
import { holds } from "./rect";
import type { KeepBehind } from "../keepBehind";

/** The pill's room in its window (the pill stands at its right, as wide as its words) and its gap from the work area's corner, in DIPs. */
export const PILL = { width: 264, height: 36, margin: 12 } as const;

/**
 * What the pill says: the conversation asks with a card of its own (`asking`), else a turn runs (`working`), else an
 * answer waits unread (`answered`), else nothing (`idle`: the face and `×` alone).
 */
export type PillState = "asking" | "working" | "answered" | "idle";

/** The one thing the pill says for what the conversation does: what waits on the operator first. */
export function pillState(activity: AskActivity): PillState {
  if (activity.asking !== null) return "asking";
  if (activity.working) return "working";
  return activity.unread ? "answered" : "idle";
}

/** The pill's system window: where it was put, kept on the screen, else the bottom right of `workArea`; the room for its shadow may reach past it. */
export function pillBounds(kept: Place | null, workArea: Rectangle, workAreas: readonly Rectangle[]): Rectangle {
  const size = { width: PILL.width, height: PILL.height };
  const card = kept
    ? onScreen({ ...kept, ...size }, workAreas)
    : { x: workArea.x + workArea.width - PILL.width - PILL.margin, y: workArea.y + workArea.height - PILL.height - PILL.margin, ...size };
  return windowOf(card);
}

type Log = { event(name: string, fields: LogFields): void };

export type AskPillDeps = {
  distDir: string;
  places: AskPlaces;
  log: Log;
  t: () => TFunction<"translation">;
  /** The pill was pressed: the small window comes back. */
  back: () => void;
  /** The pill's `×` was pressed: it goes, and the small window stays closed. */
  close: () => void;
  /** On macOS a press on the pill never brings Hide in front (`keepBehind.ts`). */
  keepBehind: KeepBehind;
};

const displays = () => screen.getAllDisplays().map(({ bounds, scaleFactor }) => ({ bounds, scaleFactor }));

export class AskPill {
  private window: BrowserWindow | null = null;
  private pointer: CardPointer | null = null;
  private state: PillState | null = null;
  private held: Held | null = null;
  /** A screen question or the screen in use stands in its place (`cover`): it keeps what it says, unseen, until that ends. */
  private covered = false;

  constructor(private readonly deps: AskPillDeps) {
    ipcMain.on(PILL_CARD_CHANNEL, (event, value: unknown) => {
      const card = readCardBox(value);
      if (this.fromPill(event) && card) this.pointer?.card(card);
    });
    ipcMain.on(PILL_PRESS_CHANNEL, (event, phase: unknown) => {
      if (!this.fromPill(event)) return;
      if (phase === "start") this.press();
      else if (phase === "end") this.release();
    });
    ipcMain.on(PILL_CLOSE_CHANNEL, (event) => {
      if (!this.fromPill(event) || this.state === null) return;
      this.deps.close();
    });
  }

  /** What it says now; null while it does not show. */
  get showing(): PillState | null {
    return this.state;
  }

  /** Whether the pill shows over `point`, its shadow's room included. */
  under(point: { x: number; y: number }): boolean {
    const window = this.window;
    return this.state !== null && window !== null && !window.isDestroyed() && holds(window.getBounds(), point);
  }

  /** Where the pill's card stands while it is out, shown or covered; null while it is not. */
  spot(): Rectangle | null {
    const window = this.window;
    return this.state !== null && window !== null && !window.isDestroyed() ? cardOf(window.getBounds()) : null;
  }

  /**
   * A screen question or the screen in use unfolds in the pill's place (`true`), and the pill goes meanwhile; it folds back
   * into the pill once that ends (`false`), saying what it said, or what it says by then.
   */
  cover(covered: boolean): void {
    if (this.covered === covered) return;
    this.covered = covered;
    const window = this.window;
    if (this.state === null || !window || window.isDestroyed()) return;
    if (covered) {
      this.held?.cancel();
      this.held = null;
      window.hide();
      this.pointer?.rest();
    } else {
      this.pointer?.follow();
      window.showInactive();
    }
  }

  /** Whether `window` is the pill's: it never keeps the app open (`index.ts`). */
  owns(window: BrowserWindow): boolean {
    return window === this.window;
  }

  /** The small window folded: the pill shows what its conversation does, at its place or `workArea`'s bottom right. */
  show(state: PillState, workArea: Rectangle): void {
    const window = this.ready();
    if (!window) return;
    if (this.state === null) window.setBounds(pillBounds(this.deps.places.of("pill", displays()), workArea, screen.getAllDisplays().map((one) => one.workArea)));
    this.draw(state);
    // The mini's level: shown this way at `floating`, Windows left it without the topmost style, under Hide's own
    // window, where no press reached it (measured 2026-12-16).
    window.setAlwaysOnTop(true, "screen-saver");
    if (this.covered) return;
    this.pointer?.follow();
    window.showInactive();
  }

  /** What the conversation does changed: the pill shown says so; nothing when it does not show. */
  says(state: PillState): void {
    if (this.state !== null && this.state !== state) this.draw(state);
  }

  hide(): void {
    this.held?.cancel();
    this.held = null;
    this.state = null;
    this.covered = false;
    const window = this.window;
    if (!window || window.isDestroyed()) return;
    window.webContents.send(PILL_STATE_CHANNEL, null);
    window.hide();
    this.pointer?.rest();
  }

  /** The switch went off, or the app quits. */
  destroy(): void {
    this.hide();
    const window = this.window;
    this.window = null;
    if (window && !window.isDestroyed()) window.destroy();
  }

  private draw(state: PillState): void {
    this.state = state;
    const t = this.deps.t();
    this.window?.webContents.send(PILL_STATE_CHANNEL, { dark: nativeTheme.shouldUseDarkColors, platform: process.platform, state, words: state === "idle" ? "" : t(`native.pill.${state}`), close: t("native.pill.close") });
  }

  private press(): void {
    const window = this.window;
    if (!window || window.isDestroyed() || this.held) return;
    // The pill is kept whole on a screen; its shadow's room may reach past it.
    this.held = follow({
      from: window.getBounds(),
      cursor: () => screen.getCursorScreenPoint(),
      keep: (bounds) => windowOf(onScreen(cardOf(bounds), screen.getAllDisplays().map((one) => one.workArea))),
      place: (bounds) => window.setBounds(bounds),
    });
  }

  private release(): void {
    const held = this.held;
    this.held = null;
    if (!held) return;
    const { moved, bounds } = held.end();
    if (!moved) return this.deps.back();
    const card = cardOf(bounds);
    this.deps.places.keep("pill", { x: card.x, y: card.y }, displays());
  }

  /** The window, made at the first pill and kept; null when it cannot be made, which the log says. */
  private ready(): BrowserWindow | null {
    if (this.window && !this.window.isDestroyed()) return this.window;
    let window: BrowserWindow;
    try {
      window = new BrowserWindow({
        ...windowOf({ x: 0, y: 0, width: PILL.width, height: PILL.height }),
        show: false,
        frame: false,
        transparent: true,
        hasShadow: false,
        enableLargerThanScreen: true,
        resizable: false,
        movable: false,
        minimizable: false,
        maximizable: false,
        fullscreenable: false,
        skipTaskbar: true,
        // Shown without the keyboard, which stays where the operator was typing, a press on it included: on Windows a
        // window that cannot be focused is never activated by a press, and on macOS it never brings Hide in front (`keepBehind.ts`).
        focusable: false,
        acceptFirstMouse: true,
        ...(process.platform === "darwin" ? { type: "panel" as const } : {}),
        webPreferences: { preload: path.join(this.deps.distDir, "pill-preload.js"), sandbox: true, contextIsolation: true, nodeIntegration: false, spellcheck: false },
      });
    } catch (error) {
      this.deps.log.event("ask.pill_failed", { code: error instanceof Error ? error.name : "other" });
      return null;
    }
    this.deps.keepBehind(window);
    // A pick's capture never shows it.
    window.setContentProtection(true);
    if (process.platform === "darwin") window.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true, skipTransformProcessType: true });
    window.webContents.setWindowOpenHandler(() => ({ action: "deny" }));
    window.webContents.on("will-navigate", (event) => event.preventDefault());
    window.webContents.on("render-process-gone", () => {
      this.deps.log.event("ask.pill_gone", {});
      // Not kept: the next pill makes the window again.
      if (this.window === window) this.destroy();
    });
    const state = () => this.state && this.draw(this.state);
    // What it says is sent again once its page is there to hear it.
    window.loadFile(staticFile(this.deps.distDir, "pill.html")).then(state, (error: unknown) => {
      this.deps.log.event("ask.pill_load_failed", loadFailureFields(error));
      if (this.window === window) this.destroy();
    });
    this.window = window;
    this.pointer = new CardPointer(window, () => screen.getCursorScreenPoint());
    return window;
  }

  private fromPill(event: IpcMainEvent): boolean {
    return this.window !== null && !this.window.isDestroyed() && event.sender === this.window.webContents && event.senderFrame?.parent === null;
  }
}

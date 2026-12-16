// The pill a hidden small window leaves while its conversation works (Ask with
// a hotkey): Hide's face, a dot while the work goes on, and its
// words; the bottom right of the screen the small window was on until the
// operator drags it elsewhere, where it then stands (`places.ts`). A press that
// does not move it brings the small window back. Once the work ends it says so
// and goes `PILL_DONE_MS` later. Its window never takes the keyboard (a
// non-activating panel on macOS, a window that cannot be focused on Windows),
// and its page is a static one of the host's own (`desktop/static/pill.*`).

import path from "node:path";
import { BrowserWindow, ipcMain, nativeTheme, screen, type IpcMainEvent, type Rectangle } from "electron";
import type { TFunction } from "i18next";
import { PILL_CARD_CHANNEL, PILL_PRESS_CHANNEL, PILL_STATE_CHANNEL } from "../../channel";
import { readCardBox } from "../../../../web/src/hostAsk";
import { loadFailureFields, type LogFields } from "../log";
import { staticFile } from "../statusPage";
import { cardOf, windowOf } from "./askWindow";
import { CardPointer } from "./cardPointer";
import { follow, type Held } from "./follow";
import { onScreen, type AskPlaces, type Place } from "./places";

/** The pill's room in its window (the pill stands at its right) and its gap from the work area's corner, in DIPs. */
export const PILL = { width: 168, height: 36, margin: 12 } as const;
/** How long `끝났어요` stays. */
export const PILL_DONE_MS = 3_000;

/** What the pill says: the work goes on, or it ended. */
export type PillState = "working" | "done";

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
};

const displays = () => screen.getAllDisplays().map(({ bounds, scaleFactor }) => ({ bounds, scaleFactor }));

export class AskPill {
  private window: BrowserWindow | null = null;
  private pointer: CardPointer | null = null;
  private state: PillState | null = null;
  private gone: NodeJS.Timeout | undefined;
  private held: Held | null = null;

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
  }

  /** What it says now; null while it does not show. */
  get showing(): PillState | null {
    return this.state;
  }

  /** Whether `window` is the pill's: it never keeps the app open (`index.ts`). */
  owns(window: BrowserWindow): boolean {
    return window === this.window;
  }

  /** The work goes on while the small window is hidden: the pill shows, at its place or `workArea`'s bottom right. */
  working(workArea: Rectangle): void {
    const window = this.ready();
    if (!window) return;
    clearTimeout(this.gone);
    if (this.state === null) window.setBounds(pillBounds(this.deps.places.of("pill", displays()), workArea, screen.getAllDisplays().map((one) => one.workArea)));
    this.draw("working");
    // The mini's level: shown this way at `floating`, Windows left it without the topmost style, under Hide's own
    // window, where no press reached it (measured 2026-12-16).
    window.setAlwaysOnTop(true, "screen-saver");
    this.pointer?.follow();
    window.showInactive();
  }

  /** The work ended: the pill says so and goes a moment later; nothing when it does not show. */
  done(): void {
    if (this.state !== "working") return;
    this.draw("done");
    this.gone = setTimeout(() => this.hide(), PILL_DONE_MS);
  }

  hide(): void {
    clearTimeout(this.gone);
    this.held?.cancel();
    this.held = null;
    this.state = null;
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
    this.window?.webContents.send(PILL_STATE_CHANNEL, { dark: nativeTheme.shouldUseDarkColors, platform: process.platform, working: state === "working", words: t(`native.pill.${state}`) });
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
        // Never the key window: the keyboard stays where the operator was typing.
        focusable: false,
        acceptFirstMouse: true,
        ...(process.platform === "darwin" ? { type: "panel" as const } : {}),
        webPreferences: { preload: path.join(this.deps.distDir, "pill-preload.js"), sandbox: true, contextIsolation: true, nodeIntegration: false, spellcheck: false },
      });
    } catch (error) {
      this.deps.log.event("ask.pill_failed", { code: error instanceof Error ? error.name : "other" });
      return null;
    }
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

// The desk Hide (Ask with a hotkey; Doop page `Hide & Peek 책상 위 Hide · 시나리오 (12-17)`): Hide's owl, sitting on the
// screen while Hide & Peek is on, the one thing of it that floats. Its pose says what the hotkey conversation does
// (`deskPose`), a bubble over it says it in one line, the small window unfolds beside it and folds back into it, and
// the screen mini's cards pop out over it. A press that does not move it unfolds or folds the small window; a drag puts
// it elsewhere, which is kept (`places.ts`). It shows without the keyboard (a panel shown inactive on macOS, a window
// that cannot be focused on Windows), never brings Hide in front (`keepBehind.ts`), takes the mouse only over its body
// and its bubble (`CardPointer`), and its page is a static one of the host's own (`desktop/static/desk-hide.*`).

import path from "node:path";
import { BrowserWindow, ipcMain, nativeTheme, screen, type IpcMainEvent, type Rectangle } from "electron";
import type { TFunction } from "i18next";
import { DESK_HIDE_BUBBLE_CHANNEL, DESK_HIDE_CARD_CHANNEL, DESK_HIDE_PRESS_CHANNEL, DESK_HIDE_STATE_CHANNEL } from "../../channel";
import { readCardBox, type AskActivity } from "../../../../web/src/hostAsk";
import { loadFailureFields, type LogFields } from "../log";
import { staticFile } from "../statusPage";
import { CardPointer } from "./cardPointer";
import { follow, type Held } from "./follow";
import { onScreen, type AskPlaces, type Place } from "./places";
import type { KeepBehind } from "../keepBehind";

/**
 * The owl's body and the room its window keeps around it, in DIPs: the body stands at the window's bottom right, `pad`
 * in (its badge and its hop reach into that), and the bubble and its badge take the room above and to its left.
 */
export const DESK_HIDE = { body: 56, width: 320, height: 132, pad: 12, margin: 24 } as const;

/** What the desk Hide shows by its pose (Doop `책상 위 Hide · 모습 7개`); `dozing` belongs to a later round. */
export type DeskPose = "rest" | "picking" | "working" | "asking" | "using" | "done";

/** What the screen mini shows now, which the desk Hide's pose follows. */
export type DeskScreen = "idle" | "asking" | "using" | "done";

/**
 * The one pose for what goes on, the most pressing first: the operator picking, then Hide on the real mouse, then a
 * question that waits on them (a screen one or the conversation's own), then work under way, then an answer not read yet.
 */
export function deskPose(activity: AskActivity, picking: boolean, shown: DeskScreen): DeskPose {
  if (picking) return "picking";
  if (shown === "using") return "using";
  if (shown === "asking" || activity.asking !== null) return "asking";
  if (activity.working) return "working";
  return activity.unread ? "done" : "rest";
}

/** The owl's body where it was put, kept whole on the screen, else 24 DIPs in from the bottom right of `workArea`. */
export function deskBody(kept: Place | null, workArea: Rectangle, workAreas: readonly Rectangle[]): Rectangle {
  const size = { width: DESK_HIDE.body, height: DESK_HIDE.body };
  if (kept) return onScreen({ ...kept, ...size }, workAreas);
  return { x: workArea.x + workArea.width - DESK_HIDE.body - DESK_HIDE.margin, y: workArea.y + workArea.height - DESK_HIDE.body - DESK_HIDE.margin, ...size };
}

/** The window around a body, and the body inside a window. */
export function deskWindowOf(body: Rectangle): Rectangle {
  return { x: body.x + body.width + DESK_HIDE.pad - DESK_HIDE.width, y: body.y + body.height + DESK_HIDE.pad - DESK_HIDE.height, width: DESK_HIDE.width, height: DESK_HIDE.height };
}
export function deskBodyOf(window: Rectangle): Rectangle {
  return { x: window.x + window.width - DESK_HIDE.pad - DESK_HIDE.body, y: window.y + window.height - DESK_HIDE.pad - DESK_HIDE.body, width: DESK_HIDE.body, height: DESK_HIDE.body };
}

/** How long a finished answer's bubble stays before only the check on Hide says it (Doop ⑥: 잠시 뒤 접히고 점만 남아요). */
export const DONE_BUBBLE_MS = 6_000;
/** How often the eyes look again for the pointer while the operator picks. */
const LOOK_MS = 50;

type Log = { event(name: string, fields: LogFields): void };

export type DeskHideDeps = {
  distDir: string;
  places: AskPlaces;
  log: Log;
  t: () => TFunction<"translation">;
  /** Hide was pressed (or its bubble's action): the small window unfolds, or folds when it is out. */
  toggle: () => void;
  /** Hide moved, by a drag or with the small window: what stands beside it follows. */
  moved: () => void;
  /** On macOS a press on Hide never brings Hide's app in front (`keepBehind.ts`). */
  keepBehind: KeepBehind;
};

const displays = () => screen.getAllDisplays().map(({ bounds, scaleFactor }) => ({ bounds, scaleFactor }));
const workAreas = () => screen.getAllDisplays().map((one) => one.workArea);

export class DeskHide {
  private window: BrowserWindow | null = null;
  private pointer: CardPointer | null = null;
  private held: Held | null = null;
  private shown = false;
  private activity: AskActivity = { working: false, doing: null, asking: null, unread: false };
  private picking = false;
  private screenShown: DeskScreen = "idle";
  /** A card of the mini stands over Hide: the bubble gives it the room. */
  private carded = false;
  /** The finished answer's bubble has had its time: the check alone says it now. */
  private doneQuiet = false;
  private doneTimer: NodeJS.Timeout | undefined;
  private looking: NodeJS.Timeout | undefined;
  private told = "";

  constructor(private readonly deps: DeskHideDeps) {
    ipcMain.on(DESK_HIDE_CARD_CHANNEL, (event, value: unknown) => {
      const card = readCardBox(value);
      if (this.fromPage(event) && card) this.pointer?.card(card);
    });
    ipcMain.on(DESK_HIDE_PRESS_CHANNEL, (event, phase: unknown) => {
      if (!this.fromPage(event)) return;
      if (phase === "start") this.press();
      else if (phase === "end") this.release();
    });
    ipcMain.on(DESK_HIDE_BUBBLE_CHANNEL, (event) => {
      if (this.fromPage(event)) this.deps.toggle();
    });
  }

  /** Where the owl's body stands while it shows; null while it does not. */
  body(): Rectangle | null {
    const window = this.window;
    return this.shown && window && !window.isDestroyed() ? deskBodyOf(window.getBounds()) : null;
  }

  /** Whether `window` is the desk Hide's: it never keeps the app open (`index.ts`), and a pick never takes it. */
  owns(window: BrowserWindow): boolean {
    return window === this.window;
  }

  /** Hide & Peek is on: Hide sits where it was put, or the primary work area's bottom right. */
  show(): void {
    const window = this.ready();
    if (!window) return;
    if (!this.shown) {
      const primary = screen.getPrimaryDisplay().workArea;
      window.setBounds(deskWindowOf(deskBody(this.deps.places.of(displays()), primary, workAreas())));
    }
    this.shown = true;
    this.draw();
    // The mini's level: shown this way at `floating`, Windows left it without the topmost style, under Hide's own
    // window, where no press reached it (measured 2026-12-16).
    window.setAlwaysOnTop(true, "screen-saver");
    this.pointer?.follow();
    window.showInactive();
  }

  /** Puts Hide's body at `body` (the small window held and moved with it), keeping it whole on the screen. */
  moveTo(body: Rectangle): void {
    const window = this.window;
    if (!this.shown || !window || window.isDestroyed()) return;
    window.setBounds(deskWindowOf(onScreen(body, workAreas())));
  }

  /** Where Hide stands now is kept for the next start. */
  keep(): void {
    const body = this.body();
    if (body) this.deps.places.keep({ x: body.x, y: body.y }, displays());
  }

  /** What the conversation does changed. */
  follow(activity: AskActivity): void {
    if (activity.unread && !this.activity.unread) this.restartDone();
    this.activity = activity;
    this.draw();
  }

  /** Picking came on or went off: the eyes follow the pointer meanwhile. */
  picks(picking: boolean): void {
    if (this.picking === picking) return;
    this.picking = picking;
    clearInterval(this.looking);
    this.looking = picking ? setInterval(() => this.look(), LOOK_MS) : undefined;
    this.draw();
  }

  /** What the screen mini shows, and whether its card stands over Hide. */
  screen(shown: DeskScreen, carded: boolean): void {
    this.screenShown = shown;
    this.carded = carded;
    this.draw();
  }

  hide(): void {
    this.held?.cancel();
    this.held = null;
    this.shown = false;
    this.picks(false);
    clearTimeout(this.doneTimer);
    const window = this.window;
    if (!window || window.isDestroyed()) return;
    window.webContents.send(DESK_HIDE_STATE_CHANNEL, null);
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

  private restartDone(): void {
    this.doneQuiet = false;
    clearTimeout(this.doneTimer);
    this.doneTimer = setTimeout(() => {
      this.doneQuiet = true;
      this.draw();
    }, DONE_BUBBLE_MS);
  }

  private draw(): void {
    if (!this.shown || !this.window || this.window.isDestroyed()) return;
    const pose = deskPose(this.activity, this.picking, this.screenShown);
    const t = this.deps.t();
    // One line over Hide while it works, a question of the conversation's own or a finished answer, until a card of the
    // mini stands there instead; a screen question and the screen in use are the mini's cards.
    const bubble =
      this.carded || this.held ? null
      : pose === "working" ? { text: this.activity.doing ?? t("native.deskHide.working"), action: null }
      : pose === "asking" && this.screenShown !== "asking" ? { text: t("native.deskHide.asking"), action: t("native.deskHide.see") }
      : pose === "done" && !this.doneQuiet ? { text: t("native.deskHide.done"), action: t("native.deskHide.see") }
      : null;
    const state = { dark: nativeTheme.shouldUseDarkColors, platform: process.platform, pose, bubble, label: t("native.deskHide.label") };
    const said = JSON.stringify(state);
    if (said === this.told) return;
    this.told = said;
    this.window.webContents.send(DESK_HIDE_STATE_CHANNEL, state);
  }

  /** The eyes look toward the pointer: a direction from the body's middle and how near it is, at most 1. */
  private look(): void {
    const body = this.body();
    if (!body || !this.window) return;
    const at = screen.getCursorScreenPoint();
    const dx = at.x - (body.x + body.width / 2);
    const dy = at.y - (body.y + body.height / 2);
    const far = Math.hypot(dx, dy) || 1;
    const reach = Math.min(far / 240, 1);
    this.window.webContents.send(DESK_HIDE_STATE_CHANNEL, { look: { x: (dx / far) * reach, y: (dy / far) * reach } });
  }

  private press(): void {
    const window = this.window;
    if (!window || window.isDestroyed() || this.held) return;
    // The body is kept whole on a screen; the room around it may reach past it.
    this.held = follow({
      from: window.getBounds(),
      cursor: () => screen.getCursorScreenPoint(),
      keep: (bounds) => deskWindowOf(onScreen(deskBodyOf(bounds), workAreas())),
      place: (bounds) => {
        window.setBounds(bounds);
        this.deps.moved();
      },
    });
    this.draw();
  }

  private release(): void {
    const held = this.held;
    this.held = null;
    if (!held) return;
    const { moved } = held.end();
    this.draw();
    if (!moved) return this.deps.toggle();
    this.keep();
    this.deps.log.event("ask.desk_hide_moved", {});
  }

  /** The window, made at the first show and kept; null when it cannot be made, which the log says. */
  private ready(): BrowserWindow | null {
    if (this.window && !this.window.isDestroyed()) return this.window;
    let window: BrowserWindow;
    try {
      window = new BrowserWindow({
        x: 0,
        y: 0,
        width: DESK_HIDE.width,
        height: DESK_HIDE.height,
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
        webPreferences: { preload: path.join(this.deps.distDir, "desk-hide-preload.js"), sandbox: true, contextIsolation: true, nodeIntegration: false, spellcheck: false },
      });
    } catch (error) {
      this.deps.log.event("ask.desk_hide_failed", { code: error instanceof Error ? error.name : "other" });
      return null;
    }
    this.deps.keepBehind(window);
    // A pick's capture never shows it.
    window.setContentProtection(true);
    if (process.platform === "darwin") window.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true, skipTransformProcessType: true });
    window.webContents.setWindowOpenHandler(() => ({ action: "deny" }));
    window.webContents.on("will-navigate", (event) => event.preventDefault());
    window.webContents.on("render-process-gone", () => {
      this.deps.log.event("ask.desk_hide_gone", {});
      // Not kept: the next show makes the window again.
      if (this.window === window) this.destroy();
    });
    // What it shows is sent again once its page is there to hear it.
    window.loadFile(staticFile(this.deps.distDir, "desk-hide.html")).then(
      () => {
        this.told = "";
        this.draw();
      },
      (error: unknown) => {
        this.deps.log.event("ask.desk_hide_load_failed", loadFailureFields(error));
        if (this.window === window) this.destroy();
      },
    );
    this.window = window;
    this.pointer = new CardPointer(window, () => screen.getCursorScreenPoint());
    return window;
  }

  private fromPage(event: IpcMainEvent): boolean {
    return this.window !== null && !this.window.isDestroyed() && event.sender === this.window.webContents && event.senderFrame?.parent === null;
  }
}

// The desk Hide (Ask with a hotkey; Doop page `Hide & Peek 책상 위 Hide · 시나리오 (12-17)`): Hide's owl, sitting on the
// screen while Hide & Peek is on, the one thing of it that floats. Its pose says what the hotkey conversation does
// (`deskPose`), a bubble over it says it in one line, the small window unfolds beside it and folds back into it, and
// the screen mini's cards pop out over it. A press that does not move it unfolds or folds the small window; a drag puts
// it elsewhere, which is kept (`places.ts`), and one against the screen's left or right edge leaves it half hidden there,
// peeking out while it has something to say. After a long rest it dozes, and wakes when the pointer comes near. A right
// press shows the tray's menu of Hide & Peek. The tray's `화면 위에 Hide 보이기` takes it off the screen. It shows without the keyboard (a panel shown inactive on macOS, a window
// that cannot be focused on Windows), never brings Hide in front (`keepBehind.ts`), takes the mouse only over its body
// and its bubble (`CardPointer`), and its page is a static one of the host's own (`desktop/static/desk-hide.*`).

import path from "node:path";
import { BrowserWindow, ipcMain, nativeTheme, screen, type IpcMainEvent, type Rectangle } from "electron";
import type { TFunction } from "i18next";
import { DESK_HIDE_BUBBLE_CHANNEL, DESK_HIDE_CARD_CHANNEL, DESK_HIDE_MENU_CHANNEL, DESK_HIDE_PRESS_CHANNEL, DESK_HIDE_STATE_CHANNEL } from "../../channel";
import { readCardBox, type AskActivity } from "../../../../web/src/hostAsk";
import { loadFailureFields, type LogFields } from "../log";
import { staticFile } from "../statusPage";
import { CardPointer } from "./cardPointer";
import { follow, type Held } from "./follow";
import { onScreen, workAreaOf, type AskPlaces, type Dock, type HidePlace } from "./places";
import type { KeepBehind } from "../keepBehind";

/**
 * The owl's body and the room its window keeps around it, in DIPs: the body stands at the window's bottom right, `pad`
 * in (its badge and its hop reach into that), and the bubble and its badge take the room above and to its left.
 */
export const DESK_HIDE = { body: 56, width: 320, height: 132, pad: 12, margin: 24 } as const;

/** What the desk Hide shows by its pose (Doop `책상 위 Hide · 모습 7개`). */
export type DeskPose = "rest" | "picking" | "working" | "asking" | "using" | "done" | "dozing";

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
export function deskBody(kept: HidePlace | null, workArea: Rectangle, workAreas: readonly Rectangle[]): Rectangle {
  const size = { width: DESK_HIDE.body, height: DESK_HIDE.body };
  if (kept) return onScreen({ x: kept.x, y: kept.y, ...size }, workAreas);
  return { x: workArea.x + workArea.width - DESK_HIDE.body - DESK_HIDE.margin, y: workArea.y + workArea.height - DESK_HIDE.body - DESK_HIDE.margin, ...size };
}

/** How near the screen's left or right edge a dragged Hide has to be let go to dock there, in DIPs. */
export const DOCK_REACH = 20;
/** How far a docked Hide stands in from its edge while it peeks out. */
const PEEK_IN = 4;

/** The edge a body let go at stands against, or none. */
export function dockOf(body: Rectangle, workArea: Rectangle): Dock | null {
  if (body.x - workArea.x <= DOCK_REACH) return "left";
  if (workArea.x + workArea.width - (body.x + body.width) <= DOCK_REACH) return "right";
  return null;
}

/** A docked body half behind its edge, or peeking out just inside it. */
export function dockedBody(body: Rectangle, workArea: Rectangle, dock: Dock, peeking: boolean): Rectangle {
  const left = dock === "left";
  const x = peeking ? (left ? workArea.x + PEEK_IN : workArea.x + workArea.width - body.width - PEEK_IN) : left ? workArea.x - body.width / 2 : workArea.x + workArea.width - body.width / 2;
  return { ...body, x: Math.round(x) };
}

/** How long Hide rests before it dozes, and how near the pointer wakes it. */
export const DOZE_MS = 5 * 60_000;
export const WAKE_REACH = 120;

/**
 * The window around a body, and the body inside a window: the body at the window's bottom right, the room for its line
 * to its left, or, docked at the screen's left edge (`mirrored`), at its bottom left with the room to its right.
 */
export function deskWindowOf(body: Rectangle, mirrored = false): Rectangle {
  const x = mirrored ? body.x - DESK_HIDE.pad : body.x + body.width + DESK_HIDE.pad - DESK_HIDE.width;
  return { x, y: body.y + body.height + DESK_HIDE.pad - DESK_HIDE.height, width: DESK_HIDE.width, height: DESK_HIDE.height };
}
export function deskBodyOf(window: Rectangle, mirrored = false): Rectangle {
  const x = mirrored ? window.x + DESK_HIDE.pad : window.x + window.width - DESK_HIDE.pad - DESK_HIDE.body;
  return { x, y: window.y + window.height - DESK_HIDE.pad - DESK_HIDE.body, width: DESK_HIDE.body, height: DESK_HIDE.body };
}

/** How long a finished answer's bubble stays before only the check on Hide says it (Doop ⑥: 잠시 뒤 접히고 점만 남아요). */
export const DONE_BUBBLE_MS = 6_000;
/** How often the eyes look again for the pointer while the operator picks. */
const LOOK_MS = 50;

/**
 * How many times in a row Hide's window is made again after its page went or did not load, with no load between: past
 * it Hide stays off the screen, said once in the log (`ask.desk_hide_given_up`), and what stood beside it opens under
 * the tray, until the switch or `화면 위에 Hide 보이기` shows it again.
 */
export const DESK_HIDE_REMAKES = 3;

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
  /** A right press on Hide: the tray's menu of Hide & Peek. */
  menu: () => void;
  /** What Hide's pose says now, and what the conversation does in a few words, told on each change: the tray's dot and status follow it. */
  said: (pose: DeskPose, doing: string | null) => void;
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
  private activity: AskActivity = { working: false, doing: null, asking: null, unread: false, thread: null, about: null, talking: false };
  private picking = false;
  private screenShown: DeskScreen = "idle";
  /** A card of the mini stands over Hide: the bubble gives it the room. */
  private carded = false;
  /** The finished answer's bubble has had its time: the check alone says it now. */
  private doneQuiet = false;
  private doneTimer: NodeJS.Timeout | undefined;
  private looking: NodeJS.Timeout | undefined;
  private told = "";
  /** The window's page went or failed to load this many times since it last loaded (`DESK_HIDE_REMAKES`). */
  private lostRun = 0;
  private toldPose = "";
  /** The edge Hide stands half behind, if it was put against one. */
  private dock: Dock | null = null;
  /** The small window stands out beside Hide: a docked Hide peeks out for it. */
  private open = false;
  private dozing = false;
  private dozeTimer: NodeJS.Timeout | undefined;
  private waking: NodeJS.Timeout | undefined;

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
    ipcMain.on(DESK_HIDE_MENU_CHANNEL, (event) => {
      if (this.fromPage(event)) this.deps.menu();
    });
  }

  /** Docked at the screen's left edge, the window holds the body at its left, the room for its line to its right. */
  private get mirrored(): boolean {
    return this.dock === "left";
  }

  /** Whether Hide sits on the screen (the tray's `화면 위에 Hide 보이기`). */
  get enabled(): boolean {
    return this.deps.places.deskShown();
  }

  /** Its window went or did not load more than `DESK_HIDE_REMAKES` times in a row: it stays off the screen. */
  get gaveUp(): boolean {
    return this.lostRun > DESK_HIDE_REMAKES;
  }

  /** Where the owl's body stands while it shows; null while it does not. */
  body(): Rectangle | null {
    const window = this.window;
    return this.shown && window && !window.isDestroyed() ? deskBodyOf(window.getBounds(), this.mirrored) : null;
  }

  /** Where the small window and the cards stand beside Hide: its body, or, docked, where it peeks out from. */
  spot(): Rectangle | null {
    const body = this.body();
    if (!body || !this.dock) return body;
    const area = workAreaOf(body, workAreas());
    return area ? dockedBody(body, area, this.dock, true) : body;
  }

  /** Whether `window` is the desk Hide's: it never keeps the app open (`index.ts`), and a pick never takes it. */
  owns(window: BrowserWindow): boolean {
    return window === this.window;
  }

  /** Hide & Peek is on: Hide sits where it was put, or the primary work area's bottom right, unless the operator took it off the screen. */
  show(): void {
    this.restartDoze();
    if (!this.enabled) return this.draw();
    const window = this.ready();
    if (!window) return;
    if (!this.shown) {
      const primary = screen.getPrimaryDisplay().workArea;
      const kept = this.deps.places.of(displays());
      const body = deskBody(kept, primary, workAreas());
      this.dock = kept?.dock ?? null;
      window.setBounds(deskWindowOf(this.dock ? dockedBody(body, workAreaOf(body, workAreas()) ?? primary, this.dock, false) : body, this.mirrored));
    }
    this.shown = true;
    this.draw();
    // The mini's level: shown this way at `floating`, Windows left it without the topmost style, under Hide's own
    // window, where no press reached it (measured 2026-12-16).
    window.setAlwaysOnTop(true, "screen-saver");
    this.pointer?.follow();
    window.showInactive();
  }

  /** Puts Hide's body at `body` (the small window held and moved with it), keeping it whole on the screen, off any edge. */
  moveTo(body: Rectangle): void {
    const window = this.window;
    if (!this.shown || !window || window.isDestroyed()) return;
    this.dock = null;
    window.setBounds(deskWindowOf(onScreen(body, workAreas()), this.mirrored));
  }

  /** Where Hide stands now is kept for the next start, with the edge it stands against. */
  keep(): void {
    const body = this.body();
    if (body) this.deps.places.keep({ x: body.x, y: body.y }, displays(), this.dock);
  }

  /** The tray's `화면 위에 Hide 보이기`: Hide sits on the screen again, or goes, the small window and the cards opening under the tray meanwhile. */
  setEnabled(on: boolean): void {
    this.deps.places.setDeskShown(on);
    this.lostRun = 0;
    if (on) this.show();
    else this.away();
  }

  /** The small window stands out beside Hide, or went: a docked Hide peeks out meanwhile. */
  opened(open: boolean): void {
    if (this.open === open) return;
    this.open = open;
    this.restartDoze();
    this.draw();
  }

  /** What the conversation does changed. */
  follow(activity: AskActivity): void {
    if (activity.unread && !this.activity.unread) this.restartDone();
    this.activity = activity;
    this.restartDoze();
    this.draw();
  }

  /** Picking came on or went off: the eyes follow the pointer meanwhile. */
  picks(picking: boolean): void {
    if (this.picking === picking) return;
    this.picking = picking;
    clearInterval(this.looking);
    this.looking = picking ? setInterval(() => this.look(), LOOK_MS) : undefined;
    this.restartDoze();
    this.draw();
  }

  /** What the screen mini shows, and whether its card stands over Hide. */
  screen(shown: DeskScreen, carded: boolean): void {
    this.screenShown = shown;
    this.carded = carded;
    this.restartDoze();
    this.draw();
  }

  /** Hide & Peek went off: Hide goes, and nothing of it runs on. */
  hide(): void {
    this.picks(false);
    clearTimeout(this.doneTimer);
    clearTimeout(this.dozeTimer);
    clearInterval(this.waking);
    this.away();
  }

  /** Hide leaves the screen; what it says goes on to the tray. */
  private away(): void {
    this.held?.cancel();
    this.held = null;
    this.shown = false;
    clearInterval(this.waking);
    const window = this.window;
    if (!window || window.isDestroyed()) return;
    // The page drew nothing from here: what it is told next is told again, or turned back on it would stand empty
    // (2026-12-18, `화면 위에 Hide 보이기` turned off and on again).
    this.told = "";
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

  /**
   * The window's page went, or did not load: the window is not kept, and while Hide stood on the screen it is made
   * again at once (review O6: nothing else would show it while the switch stays on), up to `DESK_HIDE_REMAKES` in a row.
   */
  private lost(window: BrowserWindow, event: string, fields: LogFields): void {
    this.deps.log.event(event, fields);
    if (this.window !== window) return;
    const showing = this.shown;
    this.held?.cancel();
    this.held = null;
    this.shown = false;
    this.told = "";
    this.window = null;
    this.pointer?.rest();
    this.pointer = null;
    if (!window.isDestroyed()) window.destroy();
    this.lostRun += 1;
    if (!showing) return;
    if (this.lostRun > DESK_HIDE_REMAKES) return this.deps.log.event("ask.desk_hide_given_up", { times: this.lostRun });
    this.show();
  }

  private restartDone(): void {
    this.doneQuiet = false;
    clearTimeout(this.doneTimer);
    this.doneTimer = setTimeout(() => {
      this.doneQuiet = true;
      this.draw();
    }, DONE_BUBBLE_MS);
  }

  /** Rest starts over: a rest this long dozes (`DOZE_MS`), and anything going on wakes Hide. */
  private restartDoze(): void {
    clearTimeout(this.dozeTimer);
    if (this.dozing) {
      this.dozing = false;
      clearInterval(this.waking);
      this.waking = undefined;
    }
    this.dozeTimer = setTimeout(() => this.doze(), DOZE_MS);
  }

  /** Rest went on long enough: Hide dozes, until something goes on or the pointer comes near (`WAKE_REACH`). */
  private doze(): void {
    if (deskPose(this.activity, this.picking, this.screenShown) !== "rest" || this.open) return this.restartDoze();
    this.dozing = true;
    this.draw();
    clearInterval(this.waking);
    this.waking = setInterval(() => {
      const body = this.body();
      if (!body) return;
      const at = screen.getCursorScreenPoint();
      if (Math.hypot(at.x - (body.x + body.width / 2), at.y - (body.y + body.height / 2)) > WAKE_REACH) return;
      this.restartDoze();
      this.draw();
    }, 500);
  }

  private draw(): void {
    const awake = deskPose(this.activity, this.picking, this.screenShown);
    const pose: DeskPose = awake === "rest" && this.dozing ? "dozing" : awake;
    const doing = pose === "working" ? this.activity.doing : null;
    const toldPose = JSON.stringify([pose, doing]);
    if (toldPose !== this.toldPose) {
      this.toldPose = toldPose;
      this.deps.said(pose, doing);
    }
    if (!this.shown || !this.window || this.window.isDestroyed()) return;
    // A docked Hide peeks out while it has something to say or the small window stands beside it.
    const peeking = this.open || this.held !== null || (pose !== "rest" && pose !== "dozing");
    if (this.dock && !this.held) {
      const body = deskBodyOf(this.window.getBounds(), this.mirrored);
      const area = workAreaOf(body, workAreas());
      if (area) {
        const placed = deskWindowOf(dockedBody(body, area, this.dock, peeking), this.mirrored);
        if (placed.x !== this.window.getBounds().x) this.window.setBounds(placed);
      }
    }
    const t = this.deps.t();
    // One line over Hide while it works, a question of the conversation's own or a finished answer, until a card of the
    // mini stands there instead; a screen question and the screen in use are the mini's cards.
    const bubble =
      this.carded || this.held ? null
      : pose === "working" ? { text: this.activity.doing ?? t("native.deskHide.working"), action: null }
      : pose === "asking" && this.screenShown !== "asking" ? { text: t("native.deskHide.asking"), action: t("native.deskHide.see") }
      : pose === "done" && !this.doneQuiet ? { text: t("native.deskHide.done"), action: t("native.deskHide.see") }
      : null;
    const state = { dark: nativeTheme.shouldUseDarkColors, platform: process.platform, pose, bubble, label: t("native.deskHide.label"), dock: this.dock };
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
      keep: (bounds) => deskWindowOf(onScreen(deskBodyOf(bounds, this.mirrored), workAreas()), this.mirrored),
      place: (bounds) => {
        window.setBounds(bounds);
        this.deps.moved();
      },
    });
    this.restartDoze();
    this.draw();
  }

  private release(): void {
    const held = this.held;
    this.held = null;
    if (!held) return;
    const { moved } = held.end();
    if (!moved) {
      this.draw();
      return this.deps.toggle();
    }
    // Let go against the screen's left or right edge, Hide docks there, half hidden until it has something to say.
    const body = this.body();
    const area = body && workAreaOf(body, workAreas());
    this.dock = body && area ? dockOf(body, area) : null;
    if (body && this.window && !this.window.isDestroyed()) this.window.setBounds(deskWindowOf(body, this.mirrored));
    this.keep();
    this.draw();
    this.deps.moved();
    this.deps.log.event("ask.desk_hide_moved", { docked: this.dock !== null });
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
    if (process.platform === "darwin") {
      window.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true, skipTransformProcessType: true });
      // macOS grows the frameless panel upward by a title bar (28 DIP) once it has been pressed (measured 2026-12-18 on
      // 15.1, as the pick's overlay does): it is set back to its own size, its foot, where the body stands, kept.
      window.on("resize", () => {
        const { x, y, width, height } = window.getBounds();
        if (width !== DESK_HIDE.width || height !== DESK_HIDE.height) window.setBounds({ x, y: y + height - DESK_HIDE.height, width: DESK_HIDE.width, height: DESK_HIDE.height });
      });
    }
    window.webContents.setWindowOpenHandler(() => ({ action: "deny" }));
    window.webContents.on("will-navigate", (event) => event.preventDefault());
    window.webContents.on("render-process-gone", (_event, details) => this.lost(window, "ask.desk_hide_gone", { reason: details.reason }));
    // What it shows is sent again once its page is there to hear it.
    window.loadFile(staticFile(this.deps.distDir, "desk-hide.html")).then(
      () => {
        this.lostRun = 0;
        this.told = "";
        this.draw();
      },
      (error: unknown) => this.lost(window, "ask.desk_hide_load_failed", loadFailureFields(error)),
    );
    this.window = window;
    this.pointer = new CardPointer(window, () => screen.getCursorScreenPoint());
    return window;
  }

  private fromPage(event: IpcMainEvent): boolean {
    return this.window !== null && !this.window.isDestroyed() && event.sender === this.window.webContents && event.senderFrame?.parent === null;
  }
}

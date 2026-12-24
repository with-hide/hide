// The screen mini's window (mission-156 takeover, Doop ③): one line where the
// system's notices appear, near the top right on macOS and just above the
// taskbar at the bottom right on Windows, 12 DIPs in from the work area. It
// never takes the keyboard (whatever the operator types keeps going where it
// went), sits above other windows, and stays until the takeover says `idle`.
// The page is the shell's own with `?mini=1` (`web/src/ask/MiniApp.tsx`), on
// a connection of its own to Hide, so it binds to the thread's question and
// answers it the way the phone does; it reaches the host only through
// `window.hideMini` (`desktop/src/preload/mini.ts`), heard here from its own
// top frame on the daemon origin.

import path from "node:path";
import { BrowserWindow, ipcMain, screen, type IpcMainEvent, type Rectangle } from "electron";
import { MINI_CARD_CHANNEL, MINI_EXPAND_CHANNEL, MINI_GET_CHANNEL, MINI_SETTLE_CHANNEL, MINI_SHOWN_CHANNEL, MINI_SMALL_CHANNEL, MINI_STOP_CHANNEL, MINI_VIEW_CHANNEL } from "../../../channel";
import type { HostMiniView } from "../physical/takeover";
import type { MiniView } from "../../../../../web/src/ask/hostMini";
import { readCardBox } from "../../../../../web/src/hostAsk";
import { CardPointer } from "../cardPointer";
import { miniAbove, miniBounds, miniOtherEdge, miniUnder, miniUrl } from "./placement";
import type { KeepBehind } from "../../keepBehind";
import { loadFailureFields, type LogFields } from "../../log";

type Log = { event(name: string, fields: LogFields): void };

export type MiniDeps = {
  daemonUrl: () => string | null;
  language: () => string;
  distDir: string;
  log: Log;
  /** On macOS a press on the mini (멈추기, 허락) never brings Hide in front (`keepBehind.ts`). */
  keepBehind: KeepBehind;
  settle: (id: string, allow: boolean) => void;
  stop: () => void;
  expand: () => void;
  /** What the mini pops out over instead of the system's corner: the desk Hide, or the small window beside it; null with neither. */
  anchor: () => Rectangle | null;
  /** `작은 창에서 보기`: the small window unfolds beside the desk Hide. */
  small: () => void;
  /** The window or its page went while a request showed: the running step stops (review S8). Stepping aside is not going. */
  gone: () => void;
  /** The desk thread whose conversation the small window shows now (`AskHost.shownThread`); null while it shows none. */
  smallThread: () => number | null;
  /** A point in agent-desktop's unit, where Electron draws it. */
  toDip: (point: { x: number; y: number }) => { x: number; y: number };
};

/**
 * Whether the small window already shows `view`, so the mini steps aside for it (operator, 2026-12-18: one question
 * stands in one window): a question asked in a thread (`asked: "thread"`) while the small window shows that thread, its
 * card in the conversation. A question asked in the mini alone, or of another conversation, stays here, and so do the
 * screen in use (its `멈추기` is the mini's alone, and a step runs only once it stands, review S8) and a step's
 * finished line, which no conversation shows.
 */
export function shownInSmall(view: HostMiniView, smallThread: number | null): boolean {
  return view.kind === "asking" && view.asked === "thread" && view.threadId !== null && view.threadId === smallThread;
}

export class MiniWindow {
  private window: BrowserWindow | null = null;
  private pointer: CardPointer | null = null;
  private url: string | null = null;
  private view: HostMiniView = { kind: "idle" };
  /** The display a request's mini stands on, picked once when it first shows (review m4): a step that moves the pointer never moves the mini. */
  private placed: { id: string; workArea: Rectangle; flipped: boolean } | null = null;
  /** What the page last said it drew: a request's view (`asking`, `using`, `done`) and its id. */
  private drawn: string | null = null;
  /** Those waiting for the page to draw a view (`showing`). */
  private readonly waiting = new Set<() => void>();
  /** The view stands in the small window, so the mini's window is hidden, its request still waiting (`shownInSmall`). */
  private aside = false;

  constructor(private readonly deps: MiniDeps) {
    ipcMain.on(MINI_GET_CHANNEL, (event) => {
      if (this.fromMini(event)) event.sender.send(MINI_VIEW_CHANNEL, this.view);
    });
    ipcMain.on(MINI_SETTLE_CHANNEL, (event, id: unknown, allow: unknown) => {
      if (this.fromMini(event) && typeof id === "string" && typeof allow === "boolean") this.deps.settle(id, allow);
    });
    ipcMain.on(MINI_STOP_CHANNEL, (event) => {
      if (this.fromMini(event)) this.deps.stop();
    });
    ipcMain.on(MINI_EXPAND_CHANNEL, (event) => {
      if (this.fromMini(event)) this.deps.expand();
    });
    ipcMain.on(MINI_SMALL_CHANNEL, (event) => {
      if (this.fromMini(event)) this.deps.small();
    });
    ipcMain.on(MINI_CARD_CHANNEL, (event, value: unknown) => {
      const card = readCardBox(value);
      if (this.fromMini(event) && card) this.pointer?.card(card);
    });
    ipcMain.on(MINI_SHOWN_CHANNEL, (event, id: unknown, kind: unknown) => {
      if (!this.fromMini(event) || typeof id !== "string" || this.view.kind === "idle" || this.view.id !== id || this.view.kind !== kind) return;
      this.drawn = `${kind}:${id}`;
      for (const wake of this.waiting) wake();
    });
  }

  private drew(id: string, kind: MiniView["kind"]): boolean {
    return this.drawn === `${kind}:${id}` && this.window !== null && !this.window.isDestroyed() && this.window.isVisible();
  }

  /**
   * Whether the page draws request `id`'s `kind` view in a window on the screen, waiting up to `ms` for it to say so:
   * a step runs only once its own `화면 쓰는 중 · 멈추기` stands (review S8).
   */
  showing(id: string, kind: MiniView["kind"], ms: number): Promise<boolean> {
    if (this.drew(id, kind)) return Promise.resolve(true);
    return new Promise((resolve) => {
      const done = (shown: boolean) => {
        clearTimeout(timer);
        this.waiting.delete(wake);
        resolve(shown);
      };
      const wake = () => {
        if (this.drew(id, kind)) done(true);
      };
      const timer = setTimeout(() => done(this.drew(id, kind)), ms);
      this.waiting.add(wake);
    });
  }

  /**
   * Moves the mini to the work area's other edge when `point` (agent-desktop's unit) falls on it, so a step's real
   * click never lands on the mini (review S8); answers once it moved.
   */
  async avoid(point: { x: number; y: number }): Promise<void> {
    const window = this.window;
    if (!window || window.isDestroyed() || !this.placed) return;
    const at = this.deps.toDip(point);
    if (!miniUnder(window.getBounds(), at)) return;
    this.placed = { ...this.placed, flipped: !this.placed.flipped };
    window.setBounds(miniOtherEdge(process.platform, this.placed.workArea, this.placed.flipped));
    await new Promise((resolve) => setTimeout(resolve, 120));
  }

  /** Whether `window` is the mini (it never keeps the app open, `resident.ts`). */
  owns(window: BrowserWindow): boolean {
    return window === this.window;
  }

  /**
   * The small window came out, folded, hid or moved to another conversation: the mini steps aside for a question the
   * small window shows now, or comes back over the desk Hide once it no longer does.
   */
  smallMoved(): void {
    if (this.view.kind === "idle" || shownInSmall(this.view, this.deps.smallThread()) === this.aside) return;
    // Where it pops out of is found again (`show`): the small window, or the desk Hide it folded into.
    this.show(this.view);
  }

  /** Shows `view`, or hides the mini for `idle` and while the small window shows it (`shownInSmall`). */
  show(view: HostMiniView): void {
    this.view = view;
    this.aside = view.kind !== "idle" && shownInSmall(view, this.deps.smallThread());
    if (this.aside) {
      // Hidden, not gone: the request waits, answered in the small window, or here once the mini comes back.
      if (this.window && !this.window.isDestroyed() && this.window.isVisible()) {
        this.window.hide();
        this.pointer?.rest();
        this.deps.log.event("ask.mini_aside", {});
      }
      return;
    }
    if (view.kind === "idle") {
      // The page draws nothing too, so the next request never shows the last one's line for a moment.
      if (this.window && !this.window.isDestroyed()) {
        this.window.webContents.send(MINI_VIEW_CHANNEL, view);
        this.window.hide();
        this.pointer?.rest();
      }
      return;
    }
    const daemon = this.deps.daemonUrl();
    // A queued question keeps the language it was written in, even when answered here alone.
    const language = view.kind === "asking" ? view.language : this.deps.language();
    const url = daemon ? miniUrl(daemon, language, process.platform) : null;
    if (!url) {
      this.deps.log.event("ask.mini_unavailable", { daemon: daemon !== null });
      return;
    }
    if (this.window && (this.window.isDestroyed() || this.url !== url)) this.drop();
    if (this.placed?.id !== view.id) this.placed = { id: view.id, workArea: screen.getDisplayNearestPoint(screen.getCursorScreenPoint()).workArea, flipped: false };
    // While the desk Hide sits on the screen, the mini pops out over it (or the small window beside it), so all of
    // Hide & Peek stands in one place.
    const anchor = this.placed.flipped ? null : this.deps.anchor();
    const tall = view.kind === "asking" && view.confirm !== undefined;
    const bounds = anchor ? miniAbove(anchor, screen.getDisplayMatching(anchor).workArea, tall) : tall ? miniBounds(process.platform, this.placed.workArea, true) : miniOtherEdge(process.platform, this.placed.workArea, this.placed.flipped);
    view = { ...view };
    if (anchor) view.at = "hide";
    else delete view.at;
    this.view = view;
    if (!this.window) {
      this.window = this.make(url, bounds);
      this.pointer = new CardPointer(this.window, () => screen.getCursorScreenPoint());
    } else this.window.setBounds(bounds);
    this.window.webContents.send(MINI_VIEW_CHANNEL, view);
    this.window.setAlwaysOnTop(true, "screen-saver");
    this.pointer?.follow();
    this.window.showInactive();
  }

  /** On quit. */
  destroy(): void {
    this.drop();
  }

  private make(url: string, bounds: Rectangle): BrowserWindow {
    const window = new BrowserWindow({
      ...bounds,
      show: false,
      frame: false,
      transparent: true,
      hasShadow: false,
      // Its shadow's room reaches past the work area, where macOS would push the window back.
      enableLargerThanScreen: true,
      resizable: false,
      movable: false,
      minimizable: false,
      maximizable: false,
      fullscreenable: false,
      skipTaskbar: true,
      // Never the key window: the keyboard stays where the operator was typing (Doop ③, 키보드).
      focusable: false,
      acceptFirstMouse: true,
      ...(process.platform === "darwin" ? { type: "panel" as const } : {}),
      webPreferences: { preload: path.join(this.deps.distDir, "mini-preload.js"), sandbox: true, contextIsolation: true, nodeIntegration: false, webSecurity: true, spellcheck: false, backgroundThrottling: false },
    });
    this.deps.keepBehind(window);
    // A pick's capture never shows it.
    window.setContentProtection(true);
    if (process.platform === "darwin") window.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true, skipTransformProcessType: true });
    const origin = new URL(url).origin;
    window.webContents.on("will-navigate", (event, next) => {
      if (new URL(next).origin === origin) return;
      event.preventDefault();
      this.deps.log.event("ask.mini_navigation_refused", {});
    });
    window.webContents.setWindowOpenHandler(() => ({ action: "deny" }));
    window.on("closed", () => {
      if (this.window !== window) return;
      this.window = null;
      this.url = null;
      this.drawn = null;
      this.deps.gone();
    });
    window.webContents.on("render-process-gone", () => {
      this.deps.log.event("ask.mini_page_gone", {});
      this.drawn = null;
      // Not kept: the next request makes the window again.
      if (this.window === window) this.drop();
      this.deps.gone();
    });
    window.loadURL(url).catch((error: unknown) => {
      this.deps.log.event("ask.mini_load_failed", loadFailureFields(error));
      if (this.window === window) this.drop();
    });
    this.url = url;
    return window;
  }

  private drop(): void {
    const window = this.window;
    this.window = null;
    this.url = null;
    if (window && !window.isDestroyed()) window.destroy();
  }

  private fromMini(event: IpcMainEvent): boolean {
    const frame = event.senderFrame;
    if (!this.window || this.window.isDestroyed() || event.sender !== this.window.webContents || !frame || frame.parent !== null || !this.url) return false;
    try {
      return new URL(frame.url).origin === new URL(this.url).origin;
    } catch {
      return false;
    }
  }
}

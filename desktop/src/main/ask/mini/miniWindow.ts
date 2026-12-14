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
import { MINI_EXPAND_CHANNEL, MINI_GET_CHANNEL, MINI_SETTLE_CHANNEL, MINI_STOP_CHANNEL, MINI_VIEW_CHANNEL } from "../../../channel";
import { MINI_PARAM, MINI_WINDOW, type MiniView } from "../../../../../web/src/ask/hostMini";
import { isInterfaceLanguage } from "../../../../../web/src/i18n/locale";
import { loadFailureFields, type LogFields } from "../../log";

type Log = { event(name: string, fields: LogFields): void };

/** Where the mini stands on a display's work area: top right on macOS, bottom right above the taskbar elsewhere. */
export function miniBounds(platform: NodeJS.Platform, workArea: Rectangle): Rectangle {
  const width = Math.min(MINI_WINDOW.width, workArea.width);
  const height = Math.min(MINI_WINDOW.height, workArea.height);
  const x = workArea.x + workArea.width - width - MINI_WINDOW.margin;
  const y = platform === "darwin" ? workArea.y + MINI_WINDOW.margin : workArea.y + workArea.height - height - MINI_WINDOW.margin;
  return { x: Math.round(Math.max(workArea.x, x)), y: Math.round(Math.max(workArea.y, y)), width, height };
}

/** The mini's address: the daemon URL with its token kept in the hash, `mini=1`, the language and the OS; null for a language that is not one of the four. */
export function miniUrl(daemonUrl: string, language: unknown, platform: string): string | null {
  if (!isInterfaceLanguage(language)) return null;
  const url = new URL(daemonUrl);
  url.search = new URLSearchParams({ [MINI_PARAM]: "1", lang: language, host: "electron", platform }).toString();
  return url.href;
}

export type MiniDeps = {
  daemonUrl: () => string | null;
  language: () => string;
  distDir: string;
  log: Log;
  settle: (id: string, allow: boolean) => void;
  stop: () => void;
  expand: () => void;
};

export class MiniWindow {
  private window: BrowserWindow | null = null;
  private url: string | null = null;
  private view: MiniView = { kind: "idle" };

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
  }

  /** Whether `window` is the mini (it never keeps the app open, `resident.ts`). */
  owns(window: BrowserWindow): boolean {
    return window === this.window;
  }

  /** Shows `view`, or hides the mini for `idle`. */
  show(view: MiniView): void {
    this.view = view;
    if (view.kind === "idle") {
      if (this.window && !this.window.isDestroyed()) this.window.hide();
      return;
    }
    const daemon = this.deps.daemonUrl();
    const url = daemon ? miniUrl(daemon, this.deps.language(), process.platform) : null;
    if (!url) {
      this.deps.log.event("ask.mini_unavailable", { daemon: daemon !== null });
      return;
    }
    if (this.window && (this.window.isDestroyed() || this.url !== url)) this.drop();
    const display = screen.getDisplayNearestPoint(screen.getCursorScreenPoint());
    const bounds = miniBounds(process.platform, display.workArea);
    if (!this.window) this.window = this.make(url, bounds);
    else this.window.setBounds(bounds);
    this.window.webContents.send(MINI_VIEW_CHANNEL, view);
    this.window.setAlwaysOnTop(true, "screen-saver");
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

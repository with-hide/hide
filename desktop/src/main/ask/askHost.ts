// Ask with a hotkey, the host's side (UI_BEHAVIOR.md, Ask with a hotkey):
// the press reads the screen as it is at that moment (agent-desktop's window
// list and one capture of every display), then shows the pick overlay on
// every display and the small window beside the frontmost window, which is
// picked. A click on another window picks it, a drag picks a region, Escape
// closes both. Each pick is read (agent-desktop's snapshot of its window) and
// sent to the small window as a bundle (`web/src/hostAsk.ts`).
//
//   idle -> picking   the hotkey, once the press-time read is in
//   picking -> idle   Escape, the small window's close, or its endPicking
//
// The overlay never takes the keyboard (a non-activating panel on macOS, a
// window that cannot be focused on Windows), so typing goes to the small
// window from the first key while the mouse picks (D3).

import path from "node:path";
import { app, BrowserWindow, globalShortcut, ipcMain, screen, shell, systemPreferences, type IpcMainEvent, type Rectangle } from "electron";
import type { TFunction } from "i18next";
import { ASK_CLOSE_CHANNEL, ASK_END_PICKING_CHANNEL, ASK_GET_CHANNEL, ASK_HEIGHT_CHANNEL, ASK_OPEN_HIDE_CHANNEL, ASK_UPDATE_CHANNEL, PICK_POINTER_CHANNEL, PICK_STATE_CHANNEL } from "../../channel";
import type { AskTarget, AskUpdate } from "../../../../web/src/hostAsk";
import { AgentDesktopError, type AdRect, type AdSnapshot, type AgentDesktop } from "./agentDesktop";
import { askWindowBounds, askWindowResized, askWindowUrl } from "./askWindow";
import { buildBundle } from "./bundle";
import type { LogFields } from "../log";
import { captureScreens, cropShot, type ScreenShot } from "./capture";
import { coordsFor, type Coords } from "./coords";
import { dragRegion, frontWindow, inFrontOf, pickable, windowAt, type PickWindow } from "./pick";
import { MacStack, stackWindows } from "./stack";

type Log = { event(name: string, fields: LogFields): void };

export type AskHostDeps = {
  log: Log;
  reader: AgentDesktop;
  /** The daemon URL the main window loads (its token in the hash), or null while no core is attached. */
  daemonUrl: () => string | null;
  language: () => { code: string; t: TFunction<"translation"> };
  /** Hide's own window forward with Hide Bot's room (`DesktopHost.openHideBot`). */
  openHide: () => void;
  /** A notice through the host's own notification path. */
  notify: (id: string, title: string, body: string) => void;
  /** `dist/`, where the preloads are; the overlay page is in its `static/`. */
  distDir: string;
  chord: string;
  background: string;
  /** Under the e2e switch nothing takes the keyboard. */
  showInactive: boolean;
};

type Overlay = { window: BrowserWindow; display: Rectangle; ready: Promise<boolean> };

type Target = { kind: "window"; window: PickWindow } | { kind: "region"; window: PickWindow; region: AdRect };

type Session = {
  id: string;
  capturedAt: number;
  coords: Coords;
  windows: PickWindow[];
  shots: ScreenShot[] | null;
  displays: AdRect[];
  target: Target;
  /** Each window is read once per press: the screen as it was then, not as it moves after. */
  reads: Map<string, Promise<AdSnapshot>>;
};

/** The macOS permissions a read needs, by the words a notice names them with. */
type Missing = "accessibility" | "screenRecording";

/** The System Settings page of each permission, opened at a press that still lacks it. */
const PRIVACY_PANES: Record<Missing, string> = {
  accessibility: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
  screenRecording: "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture",
};

let sessions = 0;

export class AskHost {
  private session: Session | null = null;
  private pressing = false;
  private ask: BrowserWindow | null = null;
  private askUrl: string | null = null;
  /**
   * The pick overlay, one window per display, made while the hotkey is on and
   * hidden between picks: made at the press, its page took about two seconds
   * to show on Windows, and a drag in that time fell through to the app under it.
   */
  private overlays: Overlay[] = [];
  private escape = false;
  private last: AskUpdate | null = null;
  private readonly stack = process.platform === "darwin" ? new MacStack() : null;
  private watchingDisplays = false;
  /** macOS asks for its permissions once per launch, at the first press that lacks them (D6). */
  private asked = false;

  constructor(private readonly deps: AskHostDeps) {
    ipcMain.on(ASK_GET_CHANNEL, (event) => {
      if (this.fromAsk(event) && this.last) event.sender.send(ASK_UPDATE_CHANNEL, this.last);
    });
    ipcMain.on(ASK_END_PICKING_CHANNEL, (event) => {
      if (this.fromAsk(event)) this.endPicking("sent");
    });
    ipcMain.on(ASK_CLOSE_CHANNEL, (event) => {
      if (this.fromAsk(event)) this.close("page");
    });
    ipcMain.on(ASK_OPEN_HIDE_CHANNEL, (event) => {
      if (this.fromAsk(event)) this.deps.openHide();
    });
    ipcMain.on(ASK_HEIGHT_CHANNEL, (event, height: unknown) => {
      if (!this.fromAsk(event) || !this.ask) return;
      const bounds = askWindowResized(this.ask.getBounds(), height, screen.getDisplayMatching(this.ask.getBounds()).workArea);
      if (bounds) this.ask.setBounds(bounds);
    });
    ipcMain.on(PICK_POINTER_CHANNEL, (event, kind: unknown, x: unknown, y: unknown, x2: unknown, y2: unknown) => {
      if (!this.overlays.some((overlay) => overlay.window.webContents === event.sender) || !this.session) return;
      if (![x, y].every((n) => typeof n === "number" && Number.isFinite(n))) return;
      if (kind === "click") this.clicked({ x: x as number, y: y as number });
      else if (kind === "region" && [x2, y2].every((n) => typeof n === "number" && Number.isFinite(n))) this.dragged({ x: x as number, y: y as number }, { x: x2 as number, y: y2 as number });
    });
  }

  /** The hotkey. A press while a pick is up is ignored; one while the last pick is still being read waits for none. */
  async press(): Promise<void> {
    // Every press is one line, so a press that changes nothing on the screen still shows in the log.
    this.deps.log.event("ask.press", { picking: this.session !== null, reading: this.pressing });
    if (this.session || this.pressing) return;
    const url = this.deps.daemonUrl();
    const { code, t } = this.deps.language();
    const pageUrl = url ? askWindowUrl(url, code, process.platform) : null;
    if (!pageUrl) {
      this.deps.log.event("ask.refused", { reason: url ? "language" : "no_core" });
      return;
    }
    const missing = this.missingPermissions();
    if (missing.length > 0) {
      this.askPermissions(missing, t);
      return;
    }
    this.pressing = true;
    const capturedAt = Date.now();
    const id = `ask-${capturedAt}-${(sessions += 1)}`;
    try {
      const coords = coordsFor(process.platform, screen);
      const displays = screen.getAllDisplays();
      const [listed, shots, stack] = await Promise.all([this.deps.reader.listWindows(), captureScreens(displays).catch(() => null), this.stack?.read().catch(() => null) ?? Promise.resolve(null)]);
      if (this.stack && !stack) this.deps.log.event("ask.stack_unread", {});
      const windows = stackWindows(pickable(listed, process.pid), stack);
      const front = frontWindow(windows, process.platform !== "darwin" || stack !== null);
      if (!front) {
        this.deps.log.event("ask.no_window", { listed: listed.length });
        return;
      }
      const session: Session = { id, capturedAt, coords, windows, shots, displays: displays.map((display) => coords.toNative(display.bounds)), target: { kind: "window", window: front }, reads: new Map() };
      this.session = session;
      this.deps.log.event("ask.pick_started", { windows: windows.length, displays: displays.length, picture: shots !== null });
      // The windows a pick can take, front to back, by app only: which stood in front of which.
      this.deps.log.event("ask.windows", { order: windows.slice(0, 16).map((window) => window.app_name).join(" > "), listed: listed.length, stacked: stack !== null });
      void this.showOverlays(session, t);
      this.showAsk(pageUrl, coords.toDip(front.bounds));
      this.holdEscape();
      void this.read(session, session.target);
    } catch (error) {
      const reason = error instanceof AgentDesktopError ? error.reason : "read";
      this.deps.log.event("ask.press_failed", { reason, code: error instanceof AgentDesktopError ? error.code : String(error) });
      if (reason === "permission") this.askPermissions(["accessibility"], t);
    } finally {
      this.pressing = false;
    }
  }

  /** The hotkey is on: the overlay is made now, hidden, so a press only draws and shows it; a display change makes it again. */
  warm(): void {
    if (!this.watchingDisplays) {
      this.watchingDisplays = true;
      const remake = () => {
        if (this.overlays.length === 0) return;
        this.cool();
        this.warm();
      };
      screen.on("display-added", remake);
      screen.on("display-removed", remake);
      screen.on("display-metrics-changed", remake);
    }
    if (this.overlays.length === 0) this.overlays = screen.getAllDisplays().map((display) => this.makeOverlay(display.bounds));
  }

  /** The hotkey is off, or the displays changed: the overlay's windows go. */
  cool(): void {
    if (this.session) this.endPicking("closed");
    for (const overlay of this.overlays) if (!overlay.window.isDestroyed()) overlay.window.destroy();
    this.overlays = [];
  }

  /** On quit: the overlay, the small window and Escape go with the app. */
  stop(): void {
    this.endPicking("quit");
    this.cool();
    this.ask?.destroy();
    this.ask = null;
    this.deps.reader.stop();
    this.stack?.stop();
  }

  // --- the pick ---------------------------------------------------------------

  private clicked(dip: { x: number; y: number }): void {
    const session = this.session!;
    const point = session.coords.toNative({ ...dip, width: 1, height: 1 });
    const window = windowAt(session.windows, point);
    if (!window || (session.target.kind === "window" && session.target.window.id === window.id)) return;
    this.retarget(session, { kind: "window", window });
  }

  private dragged(from: { x: number; y: number }, to: { x: number; y: number }): void {
    const session = this.session!;
    const start = session.coords.toNative({ ...from, width: 1, height: 1 });
    const end = session.coords.toNative({ ...to, width: 1, height: 1 });
    const region = dragRegion(start, end);
    if (!region) return this.clicked(from);
    // The region's window is the one it starts on, else the one picked before (a drag across the desktop).
    const window = windowAt(session.windows, start) ?? session.target.window;
    this.retarget(session, { kind: "region", window, region });
  }

  private retarget(session: Session, target: Target): void {
    session.target = target;
    this.deps.log.event("ask.target", { kind: target.kind });
    this.drawOverlays(session, this.deps.language().t);
    void this.read(session, target);
  }

  private async read(session: Session, target: Target): Promise<void> {
    const chip: AskTarget = { kind: target.kind, app: target.window.app_name, title: target.window.title };
    const current = () => this.session === session && session.target === target;
    this.send({ session: session.id, picking: true, state: "reading", target: chip, bundle: null, failure: null });
    let snapshot: AdSnapshot;
    let textState: "read" | "unavailable" = "read";
    try {
      let pending = session.reads.get(target.window.id);
      if (!pending) {
        pending = this.deps.reader.snapshot(target.window.id);
        session.reads.set(target.window.id, pending);
      }
      snapshot = await pending;
    } catch (error) {
      const failure = error instanceof AgentDesktopError ? error : new AgentDesktopError("read", String(error));
      this.deps.log.event("ask.read_failed", { reason: failure.reason, code: failure.code });
      if (!current()) return;
      if (failure.reason === "permission") {
        this.send({ session: session.id, picking: true, state: "failed", target: chip, bundle: null, failure: "permission" });
        return;
      }
      // The picture alone stands for a window whose text could not be read in time.
      snapshot = { app: target.window.app_name, snapshot_id: "", complete: false, tree: { role: "window" } };
      textState = "unavailable";
    }
    if (!current()) return;
    const area = target.kind === "region" ? target.region : target.window.bounds;
    const image = session.shots ? cropShot(session.shots, session.coords.toDip(area), session.coords) : null;
    const bundle = buildBundle({
      kind: target.kind,
      unit: session.coords.unit,
      capturedAt: session.capturedAt,
      window: target.window,
      snapshot,
      displays: session.displays,
      inFront: inFrontOf(session.windows, target.window.id),
      region: target.kind === "region" ? target.region : undefined,
      image,
      imageState: image ? "captured" : session.shots ? "failed" : process.platform === "darwin" ? "permission" : "failed",
      textState,
    });
    this.deps.log.event("ask.read", { kind: target.kind, pieces: bundle.pieces.length, elements: bundle.elements.length, picture: image !== null, text: textState });
    this.send({ session: session.id, picking: true, state: "ready", target: chip, bundle, failure: null });
  }

  private send(update: AskUpdate): void {
    this.last = update;
    if (this.ask && !this.ask.isDestroyed()) this.ask.webContents.send(ASK_UPDATE_CHANNEL, update);
  }

  /** The pick is over; the small window stays for the answer (`sent`) or goes too (`close`). */
  private endPicking(why: "sent" | "escape" | "page" | "closed" | "quit"): void {
    const session = this.session;
    this.session = null;
    for (const overlay of this.overlays) if (!overlay.window.isDestroyed()) overlay.window.hide();
    if (this.escape) globalShortcut.unregister("Escape");
    this.escape = false;
    if (!session) return;
    this.deps.log.event("ask.pick_ended", { why });
    if (this.last?.session === session.id) this.send({ ...this.last, picking: false });
    if (this.ask && !this.ask.isDestroyed()) this.ask.setAlwaysOnTop(false);
  }

  private close(why: "escape" | "page"): void {
    this.endPicking(why);
    // Hidden, not closed: the page keeps what was typed for the next press.
    this.ask?.hide();
  }

  /** Escape belongs to the pick while it is up, wherever the keyboard is. */
  private holdEscape(): void {
    this.escape = globalShortcut.register("Escape", () => this.close("escape"));
    if (!this.escape) this.deps.log.event("ask.escape_taken", {});
  }

  // --- the windows ------------------------------------------------------------

  private makeOverlay(display: Rectangle): Overlay {
    const window = new BrowserWindow({
      ...display,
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
      // Never the key window: the keyboard stays with the small window (D3).
      focusable: false,
      acceptFirstMouse: true,
      enableLargerThanScreen: true,
      ...(process.platform === "darwin" ? { type: "panel" as const } : {}),
      webPreferences: { preload: path.join(this.deps.distDir, "pick-preload.js"), sandbox: true, contextIsolation: true, nodeIntegration: false, spellcheck: false, backgroundThrottling: false },
    });
    // Windows makes a new window no larger than the work area, which would leave the taskbar undimmed; set after, the bounds hold.
    if (process.platform === "win32") window.setBounds(display);
    window.setAlwaysOnTop(true, "pop-up-menu");
    if (process.platform === "darwin") window.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true, skipTransformProcessType: true });
    window.webContents.setWindowOpenHandler(() => ({ action: "deny" }));
    window.webContents.on("will-navigate", (event) => event.preventDefault());
    const ready = window.loadFile(path.join(this.deps.distDir, "static", "pick.html")).then(
      () => true,
      (error: unknown) => {
        this.deps.log.event("ask.overlay_load_failed", { detail: String(error) });
        return false;
      },
    );
    return { window, display, ready };
  }

  /** Draws the press on every display's overlay and shows it, without taking the keyboard. */
  private async showOverlays(session: Session, t: TFunction<"translation">): Promise<void> {
    this.warm();
    for (const overlay of this.overlays) {
      if (!(await overlay.ready) || this.session !== session || overlay.window.isDestroyed()) continue;
      this.drawOverlay(overlay, session, t);
      overlay.window.showInactive();
      this.deps.log.event("ask.overlay_shown", { after_ms: Date.now() - session.capturedAt });
    }
    // Shown after the overlay, the small window stays above it.
    if (this.session === session) this.ask?.moveTop();
  }

  private drawOverlays(session: Session, t: TFunction<"translation">): void {
    for (const overlay of this.overlays) this.drawOverlay(overlay, session, t);
  }

  /** What one display's overlay draws: the windows a click can pick (front to back, for its hover), and the picked target, in DIPs. */
  private drawOverlay(overlay: Overlay, session: Session, t: TFunction<"translation">): void {
    if (overlay.window.isDestroyed()) return;
    const target = session.target;
    overlay.window.webContents.send(PICK_STATE_CHANNEL, {
      display: overlay.display,
      windows: session.windows.map((window) => ({ rect: session.coords.toDip(window.bounds), app: window.app_name })),
      target: { kind: target.kind, rect: session.coords.toDip(target.kind === "region" ? target.region : target.window.bounds), app: target.window.app_name },
      words: { window: t("native.pick.window"), region: t("native.pick.region") },
      unit: session.coords.unit,
    });
  }

  private showAsk(url: string, target: Rectangle): void {
    if (this.ask && (this.ask.isDestroyed() || this.askUrl !== url)) {
      this.ask.destroy();
      this.ask = null;
    }
    const bounds = askWindowBounds(target, screen.getDisplayMatching(target).workArea, this.ask?.getBounds().height);
    if (!this.ask) {
      const window = new BrowserWindow({
        ...bounds,
        show: false,
        frame: false,
        resizable: false,
        minimizable: false,
        maximizable: false,
        fullscreenable: false,
        skipTaskbar: true,
        backgroundColor: this.deps.background,
        webPreferences: { preload: path.join(this.deps.distDir, "ask-preload.js"), sandbox: true, contextIsolation: true, nodeIntegration: false, webSecurity: true, spellcheck: false },
      });
      const origin = new URL(url).origin;
      window.webContents.on("will-navigate", (event, next) => {
        if (new URL(next).origin === origin) return;
        event.preventDefault();
        this.deps.log.event("ask.navigation_refused", {});
      });
      window.webContents.setWindowOpenHandler(() => {
        this.deps.log.event("ask.window_refused", {});
        return { action: "deny" };
      });
      // Whether the keyboard is with the small window while a pick is up is the focus split's one sign (D3); the log says when it comes and goes.
      window.on("focus", () => this.deps.log.event("ask.window_focus", { focused: true, picking: this.session !== null }));
      window.on("blur", () => this.deps.log.event("ask.window_focus", { focused: false, picking: this.session !== null }));
      window.on("closed", () => {
        if (this.ask !== window) return;
        this.ask = null;
        this.askUrl = null;
        this.endPicking("closed");
      });
      window.loadURL(url).catch((error: unknown) => this.deps.log.event("ask.load_failed", { detail: String(error) }));
      this.ask = window;
      this.askUrl = url;
    } else {
      this.ask.setBounds(bounds);
    }
    // Above the overlay while the pick is up (the overlay sits at pop-up-menu level).
    this.ask.setAlwaysOnTop(true, "screen-saver");
    if (this.deps.showInactive) this.ask.showInactive();
    else {
      // The press asked for the small window, so the app takes the keyboard from whatever had it; macOS needs the app active for that.
      if (process.platform === "darwin") app.focus({ steal: true });
      this.ask.show();
      this.ask.focus();
    }
  }

  /** A message from the small window's own top frame, on the daemon origin it loaded. */
  private fromAsk(event: IpcMainEvent): boolean {
    const frame = event.senderFrame;
    if (!this.ask || this.ask.isDestroyed() || event.sender !== this.ask.webContents || !frame || frame.parent !== null || !this.askUrl) return false;
    try {
      return new URL(frame.url).origin === new URL(this.askUrl).origin;
    } catch {
      return false;
    }
  }

  // --- macOS permissions (D6) -------------------------------------------------

  private missingPermissions(): Missing[] {
    if (process.platform !== "darwin") return [];
    const missing: Missing[] = [];
    if (!systemPreferences.isTrustedAccessibilityClient(false)) missing.push("accessibility");
    if (systemPreferences.getMediaAccessStatus("screen") !== "granted") missing.push("screenRecording");
    return missing;
  }

  /** Says what is missing; the first such press of a launch asks macOS for both at once, a later one opens the setting. */
  private askPermissions(missing: Missing[], t: TFunction<"translation">): void {
    this.deps.log.event("ask.permission_missing", { missing: missing.join(","), asked: this.asked });
    if (!this.asked && process.platform === "darwin") {
      this.asked = true;
      if (missing.includes("accessibility")) systemPreferences.isTrustedAccessibilityClient(true);
      // A capture is what makes macOS ask for Screen Recording; its picture is not kept.
      if (missing.includes("screenRecording")) void captureScreens(screen.getAllDisplays()).catch(() => null);
    } else if (process.platform === "darwin") {
      // macOS asks once; after that a press opens the setting itself, which shows even where notifications are off.
      shell.openExternal(PRIVACY_PANES[missing[0]!]).catch((error: unknown) => this.deps.log.event("ask.settings_open_failed", { detail: String(error) }));
    }
    const names = new Intl.ListFormat(this.deps.language().code, { type: "conjunction" }).format(missing.map((name) => t(`native.ask.${name}`)));
    this.deps.notify("ask-permission", t("native.ask.permissionTitle"), t("native.ask.permission", { missing: names, chord: this.deps.chord }));
  }
}

// Ask with a hotkey, the host's side (UI_BEHAVIOR.md, Ask with a hotkey).
//
// The press takes the screen as it is at that moment: agent-desktop's window
// list and one picture of every display, and starts every window's own
// picture. Once the list and the displays are in, the pick overlay shows on
// every display and the small window beside the frontmost window, which is
// picked, and takes the keyboard at once (D3); the windows' pictures, which
// took seconds on Windows, come in behind them, and the app's own windows are
// kept out of every capture (`setContentProtection`). The
// front window's text is read right after, and another window's when the
// pointer first enters it, each bundle saying when (I1). The overlay outlines
// the element under the pointer; a click picks what it outlined (an element,
// else the window under it), a drag picks a region, Escape closes both.
//
//   idle -> pressing  the hotkey; Escape is held from here, and cancels
//   pressing -> picking   once the window list and the displays' pictures are in
//   picking -> idle   Escape, the small window's close, its endPicking,
//                     the switch going off, quit, or a part failing to show
//
// Every end of a pick bumps `generation`: a read, a capture or a press still
// running for an earlier one finds its generation gone and does nothing.
// The overlay never takes the keyboard (a non-activating panel on macOS, a
// window that cannot be focused on Windows); typing goes to the small window
// from the first key while the mouse picks.

import path from "node:path";
import { BrowserWindow, globalShortcut, ipcMain, nativeTheme, screen, shell, systemPreferences, type IpcMainEvent, type Rectangle } from "electron";
import type { TFunction } from "i18next";
import { ASK_CARD_CHANNEL, ASK_CLOSE_CHANNEL, ASK_END_PICKING_CHANNEL, ASK_GET_CHANNEL, ASK_HEIGHT_CHANNEL, ASK_OPEN_HIDE_CHANNEL, ASK_OPEN_SETTINGS_CHANNEL, ASK_UPDATE_CHANNEL, PICK_POINTER_CHANNEL, PICK_STATE_CHANNEL } from "../../channel";
import { ASK_WINDOW, readCardBox, type AskImage, type AskTarget, type AskUpdate } from "../../../../web/src/hostAsk";
import { loadFailureFields, type LogFields } from "../log";
import { staticFile } from "../statusPage";
import { AgentDesktopError, type AdRect, type AdSnapshot, type AgentDesktop } from "./agentDesktop";
import { askWindowBounds, askWindowResized, askWindowUrl } from "./askWindow";
import { buildBundle } from "./bundle";
import { captureScreens, captureWindowPictures, cropShot, iconUrl, windowImage, windowNumber, type ScreenShot, type WindowPictures } from "./capture";
import { CardPointer } from "./cardPointer";
import { coordsFor, type Coords } from "./coords";
import { dragRegion, extractPickElements, frontWindow, MAX_PICK_ELEMENTS, inFrontOf, pickable, windowAt, type PickElement, type PickTargetState, type PickWindow } from "./pick";
import { buildOverlayState } from "./pickPage";
import type { AppNotes } from "./notes/appNotes";
import { stackWindows, type MacStack } from "./stack";
import type { WindowFrames } from "./winFrames";

type Log = { event(name: string, fields: LogFields): void };

export type AskHostDeps = {
  log: Log;
  reader: Pick<AgentDesktop, "listWindows" | "snapshot" | "cancel" | "stop">;
  /** Windows' visible frames (`winFrames.ts`); null on macOS, whose bounds are the frame. */
  frames: Pick<WindowFrames, "read" | "cancel" | "stop"> | null;
  /** macOS's stacking order (`stack.ts`); null on Windows, whose list is in that order. */
  stack: Pick<MacStack, "read" | "cancel" | "stop"> | null;
  /** What is known about each app from earlier acts, which goes with the pick (`notes/`); none in tests. */
  notes?: Pick<AppNotes, "known"> | null;
  /** The daemon URL the main window loads (its token in the hash), or null while no core answers. */
  daemonUrl: () => string | null;
  language: () => { code: string; t: TFunction<"translation"> };
  /** Hide's own window forward with Hide Bot's room (`DesktopHost.openHideBot`). */
  openHide: () => void;
  /** A notice through the host's own notification path. */
  notify: (id: string, title: string, body: string) => void;
  /** The small window was hidden or closed: whether the app's last window closed is asked again (`index.ts`). */
  windowsChanged: () => void;
  /** `dist/`, where the preloads are; the overlay page is in its `static/`. */
  distDir: string;
  chord: string;
  /** Under the e2e switch nothing takes the keyboard. */
  showInactive: boolean;
};

type Overlay = { window: BrowserWindow; display: Rectangle; ready: Promise<boolean> };

type Target = PickTargetState;

/** A window's text as the reader gave it, or why it did not, and when. */
type WindowRead = { snapshot: AdSnapshot | null; failure: AgentDesktopError | null; readAt: number };

type Session = {
  id: string;
  generation: number;
  capturedAt: number;
  coords: Coords;
  windows: PickWindow[];
  /** Each window's bounds as listed at the press, which its own picture covers; Windows' frames replace `windows`' bounds later. */
  listed: Map<string, AdRect>;
  /** Each display's picture at the press, for a region. */
  shots: ScreenShot[] | null;
  /** Each window's own picture, taken from the press, for a window or element pick; it comes in after the pick shows. */
  pictures: Promise<WindowPictures | null>;
  /** Each window's app icon, once the pictures are in. */
  icons: Map<number, string>;
  /** Windows' visible frames once read; macOS's bounds are the frames. */
  frames: Promise<Map<string, AdRect>> | null;
  displays: AdRect[];
  target: Target;
  /** The pick was voided (`voidPick`): the target is the window only for the outline, and no pick stands until the operator points again. */
  voided: boolean;
  /** Bumped by each click or drag of the operator's, never by a frame arriving: a read finishes only for the pick it began for. */
  pick: number;
  reads: Map<string, Promise<WindowRead>>;
  /** Resolved snapshots per window, kept to refresh element hit boxes when Windows DWM frames arrive. */
  snapshots: Map<string, AdSnapshot>;
  /** Extracted hit-testable elements per window once its snapshot completes (empty array when an app exposes none). */
  elements: Map<string, PickElement[]>;
};

/** The macOS permissions a read needs, by the words a notice names them with. */
type Missing = "accessibility" | "screenRecording";

/** The System Settings page of each permission, opened at a press that still lacks it. */
const PRIVACY_PANES: Record<Missing, string> = {
  accessibility: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
  screenRecording: "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture",
};

/**
 * The read failures' codes the log may keep: the reader's own (`agentDesktop.ts`) and agent-desktop's error codes.
 * Anything else, such as a thrown message that may hold a path or what was read, is logged as `other`.
 */
const LOGGED_CODES = new Set([
  "spawn_failed", "timed_out", "too_large", "not_json", "windows_shape", "snapshot_shape", "stopped", "cancelled",
  "ACTION_FAILED", "ACTION_NOT_SUPPORTED", "AMBIGUOUS_TARGET", "APP_NOT_FOUND", "APP_UNRESPONSIVE", "ELEMENT_NOT_FOUND",
  "INTERNAL", "INVALID_ARGS", "NOTIFICATION_NOT_FOUND", "PERM_DENIED", "PLATFORM_NOT_SUPPORTED", "POLICY_DENIED",
  "SANDBOX_NOT_FOUND", "SNAPSHOT_NOT_FOUND", "STALE_REF", "TEXT_DROPPED", "TIMEOUT", "TREE_TOO_LARGE", "WINDOW_NOT_FOUND",
]);

function loggedCode(code: string): string {
  return LOGGED_CODES.has(code) ? code : "other";
}

/** Windows a pick offers and reads at most, front to back: more would keep more trees and pictures than a pick needs; the rest are counted in the log. */
const MAX_WINDOWS = 16;
/** A quit waits this long at most for the pick's children to exit and their state to go. */
const STOP_DEADLINE_MS = 3_000;

let sessions = 0;

const sameRect = (a: AdRect, b: AdRect) => a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height;

export class AskHost {
  private session: Session | null = null;
  /** Bumped by every end of a pick, so work for an earlier one stops (see the top of this file). */
  private generation = 0;
  private pressing = false;
  private ask: BrowserWindow | null = null;
  private pointer: CardPointer | null = null;
  /** The height the small window's page last asked for its card: kept here, never read back from the window, whose size a scaled display rounds. */
  private askHeight: number = ASK_WINDOW.initialHeight;
  private askUrl: string | null = null;
  /**
   * The pick overlay, one window per display, made while the hotkey is on and
   * hidden between picks: made at the press, its page took about two seconds
   * to show on Windows, and a drag in that time fell through to the app under it.
   */
  private overlays: Overlay[] = [];
  /** Whether the hotkey switch keeps fresh hidden overlays pre-warmed between picks. */
  private warmed = false;
  private escape = false;
  private last: AskUpdate | null = null;
  private readonly stack: AskHostDeps["stack"];
  private watchingDisplays = false;
  /** macOS asks for its permissions once per launch, at the first press that lacks them (D6). */
  private asked = false;

  constructor(private readonly deps: AskHostDeps) {
    this.stack = deps.stack;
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
    ipcMain.on(ASK_OPEN_SETTINGS_CHANNEL, (event) => {
      if (!this.fromAsk(event) || process.platform !== "darwin") return;
      // The overlay stands over every window, the settings among them.
      this.endPicking("settings");
      this.openPrivacy("accessibility");
    });
    ipcMain.on(ASK_CARD_CHANNEL, (event, value: unknown) => {
      const card = readCardBox(value);
      if (this.fromAsk(event) && card) this.pointer?.card(card);
    });
    ipcMain.on(ASK_HEIGHT_CHANNEL, (event, height: unknown) => {
      if (!this.fromAsk(event) || !this.ask) return;
      const bounds = askWindowResized(this.ask.getBounds(), height, screen.getDisplayMatching(this.ask.getBounds()).workArea);
      if (!bounds) return;
      this.askHeight = height as number;
      this.ask.setBounds(bounds);
    });
    ipcMain.on(PICK_POINTER_CHANNEL, (event, kind: unknown, x: unknown, y: unknown, x2: unknown, y2: unknown) => {
      if (!this.overlays.some((overlay) => overlay.window.webContents === event.sender) || !this.session) return;
      if (![x, y].every((n) => typeof n === "number" && Number.isFinite(n))) return;
      // A click names what the overlay outlined under it, its window's id and its element's, each or null; a hover names
      // the window it entered.
      const id = (value: unknown) => (typeof value === "string" ? value : null);
      if (kind === "click") this.clicked({ window: id(x2), element: id(y2) });
      else if (kind === "hover" && typeof x2 === "string") this.hovered(x2);
      else if (kind === "region" && [x2, y2].every((n) => typeof n === "number" && Number.isFinite(n))) this.dragged({ x: x as number, y: y as number }, { x: x2 as number, y: y2 as number });
    });
  }

  /** Whether `window` is one of the pick's own: the overlay always, the small window while it is hidden (`index.ts`, the last window's close). */
  owns(window: BrowserWindow): boolean {
    if (this.overlays.some((overlay) => overlay.window === window)) return true;
    return window === this.ask && !window.isVisible();
  }

  /** The hotkey. A press while a pick is up, or while one is being taken, is ignored. */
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
    // Escape is the pick's from the press: one pressed while the screen is being taken cancels it, and nothing shows.
    this.holdEscape();
    const generation = this.generation;
    const capturedAt = Date.now();
    const id = `ask-${capturedAt}-${(sessions += 1)}`;
    try {
      const coords = coordsFor(process.platform, screen);
      const displays = screen.getAllDisplays();
      // Started with the rest at the press, and not waited for: on Windows a dozen windows' pictures took about 3 s, and the keyboard is the small window's at once (D3).
      const taking = captureWindowPictures();
      const [listed, shots, stack] = await Promise.all([this.deps.reader.listWindows(), captureScreens(displays), this.stack?.read().catch(() => null) ?? Promise.resolve(null)]);
      if (generation !== this.generation) {
        this.deps.log.event("ask.press_cancelled", {});
        return;
      }
      if (this.stack && !stack) this.deps.log.event("ask.stack_unread", {});
      const stacked = stackWindows(pickable(listed, process.pid), stack);
      const windows = stacked.slice(0, MAX_WINDOWS);
      const front = frontWindow(windows, process.platform !== "darwin" || stack !== null);
      // Pictures are kept only for the windows a pick can take.
      const kept = new Set(windows.map((window) => windowNumber(window.id)));
      const icons = new Map<number, string>();
      const pictures = taking.then((taken) => {
        for (const number of [...(taken?.pictures.keys() ?? [])]) if (!kept.has(number)) taken!.pictures.delete(number);
        for (const [number, icon] of taken?.icons ?? []) if (kept.has(number)) icons.set(number, iconUrl(icon));
        if (generation === this.generation) this.deps.log.event("ask.pictures", { window_pictures: taken?.pictures.size ?? 0, icons: icons.size, after_ms: Date.now() - capturedAt });
        if (this.ask && !this.ask.isDestroyed()) this.ask.setContentProtection(false);
        return taken?.pictures ?? null;
      });
      if (!front) {
        this.deps.log.event("ask.no_window", { listed: listed.length });
        this.releaseEscape();
        return;
      }
      const frames = this.deps.frames ? this.deps.frames.read(windows.map((window) => window.id)) : null;
      const session: Session = { id, generation, capturedAt, coords, windows, listed: new Map(windows.map((window) => [window.id, window.bounds])), shots, pictures, icons, frames, displays: displays.map((display) => coords.toNative(display.bounds)), target: { kind: "window", window: front }, voided: false, pick: 0, reads: new Map(), snapshots: new Map(), elements: new Map() };
      this.session = session;
      // I1: read the front window immediately at press (warming slow Electron/Chromium trees); other windows load lazily on first hover so they never clog the serial reader queue.
      this.readWindow(session, front);
      this.deps.log.event("ask.pick_started", { windows: windows.length, left_out: stacked.length - windows.length, displays: displays.length, screen_picture: shots !== null });
      this.deps.log.event("ask.windows", { order: windows.map((window) => window.app_name).join(" > "), listed: listed.length, stacked: stack !== null });
      void this.showOverlays(session, t);
      // An overlay that could not be made ended the pick and said so: the small window stays hidden, with nothing to read.
      if (this.session !== session) return;
      this.showAsk(pageUrl, coords.toDip(front.bounds));
      void this.read(session, session.target);
      // A pick told before the pictures were in (a region's has its own) gets its app's icon with them.
      void pictures.then(() => {
        const icon = icons.get(windowNumber(session.target.window.id));
        if (this.session === session && icon && this.last?.session === session.id && this.last.pick === session.pick && this.last.icon === null) this.send({ ...this.last, icon });
      });
      // Windows' frames come later than the list; the outline and the hits follow them once they are in.
      void frames?.then((map) => this.applyFrames(session, map));
    } catch (error) {
      const failure = error instanceof AgentDesktopError ? error : null;
      this.deps.log.event("ask.press_failed", { reason: failure?.reason ?? "read", code: failure ? loggedCode(failure.code) : "other" });
      if (generation === this.generation) this.endPicking("failed");
      if (failure?.reason === "permission") this.askPermissions(["accessibility"], t);
    } finally {
      this.pressing = false;
    }
  }

  /** The hotkey is on: the overlay is made now, hidden, so a press only draws and shows it; a display change makes it again. */
  warm(): void {
    this.warmed = true;
    if (!this.watchingDisplays) {
      this.watchingDisplays = true;
      const remake = () => {
        if (!this.warmed) return;
        this.cool();
        this.warm();
      };
      screen.on("display-added", remake);
      screen.on("display-removed", remake);
      screen.on("display-metrics-changed", remake);
    }
    if (this.overlays.length > 0) return;
    // Every display's overlay or none: one display failing takes down those made before it, so the next warm makes all.
    const made: Overlay[] = [];
    try {
      for (const display of screen.getAllDisplays()) made.push(this.makeOverlay(display.bounds));
    } catch (error) {
      for (const overlay of made) overlay.window.destroy();
      throw error;
    }
    this.overlays = made;
  }

  /** The hotkey is off, or the displays changed: the pick ends and the overlay's windows go. */
  cool(): void {
    this.warmed = false;
    this.endPicking("closed");
    this.destroyOverlays();
  }

  private destroyOverlays(): void {
    for (const overlay of this.overlays) if (!overlay.window.isDestroyed()) overlay.window.destroy();
    this.overlays = [];
  }

  private stopping: Promise<void> | null = null;

  /**
   * On quit: the pick, the overlay, the small window and Escape go at once,
   * no read starts after, and the answer comes once the pick's children have
   * exited and the reader's state folder is gone, or after `STOP_DEADLINE_MS`,
   * logged; a second quit gets the same answer. The next start clears what a
   * stop that ran out of time left.
   */
  stop(): Promise<void> {
    if (this.stopping) return this.stopping;
    this.cool();
    const ask = this.ask;
    this.ask = null;
    ask?.destroy();
    // Every child is waited for, a refusal of one included, before the stop answers.
    const children = Promise.allSettled([this.deps.reader.stop(), this.stack?.stop(), this.deps.frames?.stop()]).then((outcomes) => {
      const refused = outcomes.find((outcome): outcome is PromiseRejectedResult => outcome.status === "rejected");
      if (refused) throw refused.reason;
      return "done" as const;
    });
    const deadline = new Promise<"timeout">((resolve) => setTimeout(() => resolve("timeout"), STOP_DEADLINE_MS));
    this.stopping = Promise.race([children, deadline]).then(
      (outcome) => {
        if (outcome === "timeout") this.deps.log.event("ask.stop_timeout", { after_ms: STOP_DEADLINE_MS });
      },
      // The reason is one of the children's fixed codes (`reader_state_left`), never a path or what was read.
      (error: unknown) => this.deps.log.event("ask.stop_failed", { detail: error instanceof Error ? error.message : "unknown" }),
    );
    return this.stopping;
  }

  // --- the pick ---------------------------------------------------------------

  /** The pointer entered a window the overlay names: its tree is read once, on that first visit (I1). */
  private hovered(windowId: string): void {
    const session = this.session!;
    const window = session.windows.find((candidate) => candidate.id === windowId);
    if (window && !session.reads.has(window.id)) this.readWindow(session, window);
  }

  /**
   * A click picks what the overlay outlined under it, by the ids it names: the
   * page tests the point against what it drew, in DIPs, and testing it again
   * here in native units could land on a neighbour at an edge (125 %, 150 %).
   * A click on no window (the desktop) picks nothing.
   */
  private clicked(shown: { window: string | null; element: string | null }): void {
    const session = this.session!;
    const window = shown.window !== null ? session.windows.find((candidate) => candidate.id === shown.window) : undefined;
    if (!window) return;
    const hit = shown.element !== null ? session.elements.get(window.id)?.find((element) => element.id === shown.element) : undefined;
    if (shown.element !== null && !hit) return this.voidPick(session, window, "");
    if (hit) {
      if (!session.voided && session.target.kind === "element" && session.target.window.id === window.id && session.target.element.id === hit.id) return;
      this.retarget(session, { kind: "element", window, element: hit });
      return;
    }
    // The window already picked is picked again only after a void, when nothing stands for it.
    if (!session.voided && session.target.kind === "window" && session.target.window.id === window.id) return;
    this.retarget(session, { kind: "window", window });
  }

  /**
   * The element the operator pointed at is gone from its window's list (a frame or a redraw crossed the click): the
   * pick is void until they point again. The read under way is dropped, the small window says so, and nothing is
   * sent for it, neither the earlier pick nor the window in its place; the overlay keeps only the window's edge.
   */
  private voidPick(session: Session, window: PickWindow, role: string): void {
    session.pick += 1;
    session.voided = true;
    session.target = { kind: "window", window };
    this.deps.log.event("ask.pick_stale", {});
    this.drawOverlays(session, this.deps.language().t);
    this.sendPick(session, window, { state: "failed", target: { kind: "element", app: window.app_name, title: window.title, element: { role, name: "", snippet: "" } }, failure: "gone" });
  }

  private dragged(from: { x: number; y: number }, to: { x: number; y: number }): void {
    const session = this.session!;
    const start = session.coords.toNative({ ...from, width: 1, height: 1 });
    const region = dragRegion(start, session.coords.toNative({ ...to, width: 1, height: 1 }));
    // The region's window is the one it starts on, else the one picked before (a drag across the desktop).
    const window = windowAt(session.windows, start) ?? session.target.window;
    this.retarget(session, { kind: "region", window, region });
  }

  private retarget(session: Session, target: Target): void {
    session.target = target;
    session.voided = false;
    session.pick += 1;
    this.deps.log.event("ask.target", { kind: target.kind });
    this.drawOverlays(session, this.deps.language().t);
    // The small window follows the pick, beside it as at the press (D8).
    // The screen it opens on is the pick's own: a region or element on another display takes the small window there.
    const nativeRect = target.kind === "region" ? target.region : target.kind === "element" ? target.element.hitBounds : target.window.bounds;
    const dip = session.coords.toDip(nativeRect);
    if (this.ask && !this.ask.isDestroyed()) this.ask.setBounds(askWindowBounds(dip, screen.getDisplayMatching(dip).workArea, this.askHeight));
    void this.read(session, target);
  }

  /** A window's elements a hover can outline, the smallest `MAX_PICK_ELEMENTS`; a cut is logged once, with the window's first read. */
  private elementsOf(session: Session, window: PickWindow, snapshot: AdSnapshot, first: boolean): PickElement[] {
    const all = extractPickElements(snapshot.tree, window.bounds, session.displays, inFrontOf(session.windows, window.id));
    if (first && all.length > MAX_PICK_ELEMENTS) this.deps.log.event("ask.elements_cut", { kept: MAX_PICK_ELEMENTS, cut: all.length - MAX_PICK_ELEMENTS });
    return all.slice(0, MAX_PICK_ELEMENTS);
  }

  /** Starts reading a window's text once per pick; once loaded, its hit-testable elements are pushed to the overlay. */
  private readWindow(session: Session, window: PickWindow): Promise<WindowRead> {
    const known = session.reads.get(window.id);
    if (known) return known;
    const read = this.deps.reader.snapshot(window.id).then(
      (snapshot): WindowRead => ({ snapshot, failure: null, readAt: Date.now() }),
      (error: unknown): WindowRead => ({ snapshot: null, failure: error instanceof AgentDesktopError ? error : new AgentDesktopError("read", String(error)), readAt: Date.now() }),
    );
    session.reads.set(window.id, read);
    void read.then((result) => {
      if (this.session !== session || session.generation !== this.generation) return;
      const latest = session.windows.find((candidate) => candidate.id === window.id) ?? window;
      if (result.snapshot) {
        session.snapshots.set(window.id, result.snapshot);
        session.elements.set(window.id, this.elementsOf(session, latest, result.snapshot, true));
      } else {
        // An app that lists no elements has an empty tree, not a failure; a failed read is logged here, once per window and pick, by its fixed code.
        this.deps.log.event("ask.read_failed", { reason: result.failure!.reason, code: loggedCode(result.failure!.code) });
        session.elements.set(window.id, []);
      }
      this.drawOverlays(session, this.deps.language().t);
    });
    return read;
  }

  private async read(session: Session, picked: Target): Promise<void> {
    let target = picked;
    const chip: AskTarget =
      target.kind === "element"
        ? { kind: "element", app: target.window.app_name, title: target.window.title, element: { role: target.element.role, name: target.element.named ? target.element.name : "", snippet: target.element.snippet } }
        : { kind: target.kind, app: target.window.app_name, title: target.window.title };
    // Current while the pick it began for is the session's pick: a frame arriving redraws the target without making it another pick.
    const pick = session.pick;
    const current = () => this.session === session && session.pick === pick && session.generation === this.generation;
    // What the press took of the pick shows while its text is still read: a region's at once, a window's or an element's
    // once the windows' pictures are in.
    const needsWindowPicture = target.kind === "window" || target.kind === "element";
    let preview: { image: AskImage; of: AdRect } | null = null;
    const reading = (image: AskImage | null, of: AdRect) => {
      preview = image && { image, of };
      this.sendPick(session, picked.window, { state: "reading", target: chip, preview: image });
    };
    reading(this.pictureOf(session, target, target.window, null), target.window.bounds);
    const knowing = this.deps.notes?.known(target.window);
    let answered = false;
    if (needsWindowPicture) void session.pictures.then((pictures) => {
      if (answered || !current()) return;
      const image = this.pictureOf(session, session.target, session.target.window, pictures);
      if (image) reading(image, session.target.window.bounds);
    });
    const [read, frames, pictures] = await Promise.all([this.readWindow(session, target.window), session.frames ?? Promise.resolve(null), needsWindowPicture ? session.pictures : Promise.resolve(null)]);
    answered = true;
    if (!current()) return;
    // The same pick, with what arrived meanwhile: Windows' frames move the window's bounds and an element's visible part.
    target = session.target;
    if (read.failure?.reason === "permission") {
      this.sendPick(session, target.window, { state: "failed", target: chip, failure: "permission" });
      return;
    }
    // On Windows the frame DWM gave, else the list's bounds marked approximate; macOS's bounds are the frame.
    const frame = frames?.get(target.window.id);
    const window = { ...target.window, bounds: frame ?? target.window.bounds };
    // The picture shown is the one sent, cut again only when Windows' frame moved the window's edge meanwhile.
    const shown = preview as { image: AskImage; of: AdRect } | null;
    const image = shown && sameRect(shown.of, window.bounds) ? shown.image : this.pictureOf(session, target, window, pictures);
    // Neither text nor a picture says nothing about the pick: it failed, and another pick or press may do better.
    if (!read.snapshot && !image) {
      this.sendPick(session, window, { state: "failed", target: chip, failure: "read" });
      return;
    }
    const bundle = buildBundle({
      kind: target.kind,
      unit: session.coords.unit,
      capturedAt: session.capturedAt,
      readAt: read.readAt,
      window,
      frame: process.platform === "win32" && !frame ? "approximate" : "visible",
      snapshot: read.snapshot ?? { app: target.window.app_name, snapshot_id: "", complete: false, tree: { role: "window" } },
      displays: session.displays,
      inFront: inFrontOf(session.windows, target.window.id),
      region: target.kind === "region" ? target.region : undefined,
      picked: target.kind === "element" ? target.element : undefined,
      image,
      imageState: image ? "captured" : (target.kind === "region" ? session.shots : pictures) === null && process.platform === "darwin" ? "permission" : "failed",
      textState: read.snapshot ? "read" : "unavailable",
    });
    // After the region filter, nothing of the pick may be left (a region of empty desktop): that says nothing either.
    if (bundle.pieces.length === 0 && bundle.elements.length === 0 && !bundle.focus && !bundle.picked && !bundle.image) {
      this.sendPick(session, window, { state: "failed", target: chip, failure: "read" });
      return;
    }
    const known = await knowing;
    if (!current()) return;
    if (known && known.length > 0) bundle.known = known;
    this.deps.log.event("ask.read", { kind: target.kind, pieces: bundle.pieces.length, elements: bundle.elements.length, picture: image?.source ?? "none", text: bundle.completeness.text, frame: bundle.window.frame, read_after_ms: read.readAt - session.capturedAt });
    this.sendPick(session, window, { state: "ready", target: chip, bundle });
  }

  /** The press's picture of a pick: a region's is cut from its display's, a window's or an element's from the window's own (`pictures`, null before they are in). */
  private pictureOf(session: Session, target: Target, window: PickWindow, pictures: WindowPictures | null): AskImage | null {
    if (target.kind === "region") return session.shots ? cropShot(session.shots, session.coords.toDip(target.region), session.coords, session.capturedAt) : null;
    return windowImage(pictures, { id: window.id, bounds: session.listed.get(window.id) }, window.bounds, this.pixelsPerUnit(session, window.bounds), session.capturedAt, target.kind === "element" ? target.element.bounds : undefined);
  }

  /** A window's own pixels per bundle unit: 1 on Windows, whose unit is the pixel; its display's scale on macOS, whose unit is the point. */
  private pixelsPerUnit(session: Session, frame: AdRect): number {
    return session.coords.unit === "pixel" ? 1 : screen.getDisplayMatching(session.coords.toDip(frame)).scaleFactor;
  }

  /** Windows' frames arrived: the outline and the hits use what a person sees. */
  private applyFrames(session: Session, frames: Map<string, AdRect>): void {
    if (this.session !== session || frames.size === 0) return;
    session.windows = session.windows.map((window) => ({ ...window, bounds: frames.get(window.id) ?? window.bounds }));
    for (const [windowId, snapshot] of session.snapshots) {
      const latest = session.windows.find((candidate) => candidate.id === windowId);
      if (latest) session.elements.set(windowId, this.elementsOf(session, latest, snapshot, false));
    }
    const target = session.target;
    const window = session.windows.find((candidate) => candidate.id === target.window.id) ?? target.window;
    if (target.kind === "window") {
      session.target = { kind: "window", window };
    } else if (target.kind === "element") {
      // The frame may leave the picked element nowhere on the screen: then the pick is void, never its old bounds.
      const refreshed = session.elements.get(window.id)?.find((el) => el.id === target.element.id);
      if (!refreshed) return this.voidPick(session, window, target.element.role);
      session.target = { kind: "element", window, element: refreshed };
    } else {
      session.target = { ...target, window };
    }
    this.drawOverlays(session, this.deps.language().t);
  }

  /** A state of the session's pick, with its window's icon once the system gave it. */
  private sendPick(session: Session, window: PickWindow, state: Pick<AskUpdate, "state" | "target"> & Partial<Pick<AskUpdate, "preview" | "bundle" | "failure">>): void {
    const room = this.ask && !this.ask.isDestroyed() ? screen.getDisplayMatching(this.ask.getBounds()).workArea.height : ASK_WINDOW.maxHeight;
    this.send({ session: session.id, pick: session.pick, picking: true, maxHeight: Math.min(ASK_WINDOW.maxHeight, room), icon: session.icons.get(windowNumber(window.id)) ?? null, preview: null, bundle: null, failure: null, ...state });
  }

  private send(update: AskUpdate): void {
    this.last = update;
    if (this.ask && !this.ask.isDestroyed()) this.ask.webContents.send(ASK_UPDATE_CHANNEL, update);
  }

  /**
   * The pick is over: its reads stop, the overlay is destroyed (never hidden and
   * reused, since Windows drops left-button `mousedown` on a non-focusable
   * transparent overlay after hide/show) and a fresh hidden one is pre-created
   * while the hotkey stays on, Escape is released; the small window stays for
   * the answer (`sent`) or goes too (`close`).
   */
  private endPicking(why: "sent" | "escape" | "page" | "settings" | "closed" | "quit" | "failed" | "load_failed" | "page_gone"): void {
    const session = this.session;
    this.session = null;
    this.generation += 1;
    this.deps.reader.cancel();
    this.stack?.cancel();
    this.deps.frames?.cancel();
    try {
      // A shown overlay is remade, not hidden: only a pick shows one, and an end with no pick (a second end, a press
      // cancelled before it showed) keeps the hidden one made for the next press.
      if (session) {
        this.destroyOverlays();
        if (this.warmed && why !== "closed" && why !== "quit" && why !== "load_failed") this.warm();
      }
    } catch (error) {
      // The pick still ends; the next press makes the overlay again (`showOverlays`), and fails that pick if it cannot.
      this.deps.log.event("ask.overlay_remake_failed", { code: error instanceof Error ? error.name : "other" });
    } finally {
      this.releaseEscape();
    }
    if (!session) return;
    this.deps.log.event("ask.pick_ended", { why });
    if (this.last?.session === session.id) this.send({ ...this.last, picking: false });
    if (this.ask && !this.ask.isDestroyed()) this.ask.setAlwaysOnTop(false);
  }

  private close(why: "escape" | "page" | "load_failed" | "page_gone"): void {
    this.endPicking(why);
    const ask = this.ask;
    if (!ask || ask.isDestroyed() || !ask.isVisible()) return;
    // The keyboard goes back to the app that had it: on Windows `blur` hands the foreground to the window under the
    // small one (which hiding alone does not), on macOS the small window is a panel that never made the app active.
    ask.blur();
    // Hidden, not closed: the page keeps what was typed for the next press.
    ask.hide();
    this.pointer?.rest();
    this.deps.windowsChanged();
  }

  /** Something the pick needs did not show: it ends, says so, and the next press makes the overlay again. */
  private failPick(reason: string): void {
    this.deps.log.event("ask.pick_failed", { reason });
    this.close("load_failed");
    this.destroyOverlays();
    const { t } = this.deps.language();
    this.deps.notify("ask-failed", t("native.ask.failedTitle"), t("native.ask.failed", { chord: this.deps.chord }));
  }

  private holdEscape(): void {
    if (this.escape) return;
    this.escape = globalShortcut.register("Escape", () => this.close("escape"));
    if (!this.escape) this.deps.log.event("ask.escape_taken", {});
  }

  private releaseEscape(): void {
    if (this.escape) globalShortcut.unregister("Escape");
    this.escape = false;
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
    try {
      // Windows makes a new window no larger than the work area, which would leave the taskbar undimmed; set after, the bounds hold.
      if (process.platform === "win32") window.setBounds(display);
      window.setAlwaysOnTop(true, "pop-up-menu");
      // The windows' pictures are still being taken while it shows; nothing of it may be in them.
      window.setContentProtection(true);
      if (process.platform === "darwin") window.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true, skipTransformProcessType: true });
      window.webContents.setWindowOpenHandler(() => ({ action: "deny" }));
      window.webContents.on("will-navigate", (event) => event.preventDefault());
    } catch (error) {
      window.destroy();
      throw error;
    }
    // Read from beside the archive when packaged, where `loadFile` can reach it (`statusPage.ts`).
    const ready = window.loadFile(staticFile(this.deps.distDir, "pick.html")).then(
      () => true,
      (error: unknown) => {
        this.deps.log.event("ask.overlay_load_failed", loadFailureFields(error));
        return false;
      },
    );
    return { window, display, ready };
  }

  /** Draws the press on every display's overlay and shows it, without taking the keyboard; one that cannot show fails the pick. */
  private async showOverlays(session: Session, t: TFunction<"translation">): Promise<void> {
    try {
      this.warm();
    } catch {
      // The overlay could not be made (again: a pick's end could not remake it either): this pick ends and says so.
      this.failPick("overlay");
      return;
    }
    const shown = await Promise.all(this.overlays.map((overlay) => overlay.ready));
    if (this.session !== session) return;
    if (shown.includes(false) || this.overlays.some((overlay) => overlay.window.isDestroyed())) {
      this.failPick("overlay");
      return;
    }
    for (const overlay of this.overlays) {
      this.drawOverlay(overlay, session, t);
      overlay.window.showInactive();
    }
    this.deps.log.event("ask.overlay_shown", { after_ms: Date.now() - session.capturedAt });
    // Shown after the overlay, the small window stays above it.
    this.ask?.moveTop();
  }

  private drawOverlays(session: Session, t: TFunction<"translation">): void {
    for (const overlay of this.overlays) this.drawOverlay(overlay, session, t);
  }

  /** What one display's overlay draws: windows front to back with their elements, and the picked target, in DIPs. */
  private drawOverlay(overlay: Overlay, session: Session, t: TFunction<"translation">): void {
    if (overlay.window.isDestroyed()) return;
    overlay.window.webContents.send(
      PICK_STATE_CHANNEL,
      buildOverlayState({
        session: session.id,
        display: overlay.display,
        dark: nativeTheme.shouldUseDarkColors,
        platform: process.platform,
        coords: session.coords,
        windows: session.windows,
        elementsByWindow: session.elements,
        target: session.target,
        t,
      }),
    );
  }

  private showAsk(url: string, target: Rectangle): void {
    if (this.ask && (this.ask.isDestroyed() || this.askUrl !== url)) this.dropAsk();
    const bounds = askWindowBounds(target, screen.getDisplayMatching(target).workArea, this.ask ? this.askHeight : undefined);
    if (!this.ask) {
      const window = new BrowserWindow({
        ...bounds,
        show: false,
        frame: false,
        // See-through around the card, whose corners, edge and shadow the page draws (`CARD_SHADOW`).
        transparent: true,
        hasShadow: false,
        // macOS would push a window whose shadow reaches under the menu bar down, and the card with it.
        enableLargerThanScreen: true,
        resizable: false,
        minimizable: false,
        maximizable: false,
        fullscreenable: false,
        skipTaskbar: true,
        // The first press on the card after another window took the keyboard is the card's, as on the mini.
        acceptFirstMouse: true,
        // On macOS a panel takes the keyboard without making the app active, so the app the operator was in is still
        // active and gets the keyboard back when the panel hides.
        ...(process.platform === "darwin" ? { type: "panel" as const } : {}),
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
      // Whether the keyboard is with the small window while a pick is up is the focus split's one sign (D3).
      window.on("focus", () => this.deps.log.event("ask.window_focus", { focused: true, picking: this.session !== null }));
      window.on("blur", () => this.deps.log.event("ask.window_focus", { focused: false, picking: this.session !== null }));
      window.on("closed", () => {
        if (this.ask !== window) return;
        this.ask = null;
        this.askUrl = null;
        this.endPicking("closed");
        this.deps.windowsChanged();
      });
      // A page that did not load, or went, is not kept: the pick ends and the next press makes the window again.
      const lost = (why: "load_failed" | "page_gone") => {
        if (this.ask !== window) return;
        if (this.session) this.endPicking(why);
        this.dropAsk();
        this.deps.windowsChanged();
      };
      window.loadURL(url).catch((error: unknown) => {
        this.deps.log.event("ask.load_failed", loadFailureFields(error));
        lost("load_failed");
      });
      window.webContents.on("render-process-gone", (_event, details) => {
        this.deps.log.event("ask.page_gone", { reason: details.reason });
        lost("page_gone");
      });
      this.ask = window;
      this.askUrl = url;
      this.pointer = new CardPointer(window, () => screen.getCursorScreenPoint());
    } else {
      this.ask.setBounds(bounds);
    }
    // Above the overlay while the pick is up (the overlay sits at pop-up-menu level).
    this.ask.setAlwaysOnTop(true, "screen-saver");
    // Kept out of the windows' pictures still being taken (`press`), and shown to a screen share again once they are in.
    this.ask.setContentProtection(true);
    this.pointer?.follow();
    if (this.deps.showInactive) this.ask.showInactive();
    else {
      this.ask.show();
      this.ask.focus();
    }
  }

  /** The small window goes without its `closed` ending a later pick: it is no longer the small window when that fires. */
  private dropAsk(): void {
    const ask = this.ask;
    this.ask = null;
    this.askUrl = null;
    this.askHeight = ASK_WINDOW.initialHeight;
    if (ask && !ask.isDestroyed()) ask.destroy();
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

  private openPrivacy(missing: Missing): void {
    shell.openExternal(PRIVACY_PANES[missing]).catch((error: unknown) => this.deps.log.event("ask.settings_open_failed", { detail: String(error) }));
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
      this.openPrivacy(missing[0]!);
    }
    const names = new Intl.ListFormat(this.deps.language().code, { type: "conjunction" }).format(missing.map((name) => t(`native.ask.${name}`)));
    this.deps.notify("ask-permission", t("native.ask.permissionTitle"), t("native.ask.permission", { missing: names, chord: this.deps.chord }));
  }
}

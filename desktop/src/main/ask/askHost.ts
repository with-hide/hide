// Ask with a hotkey, the host's side (UI_BEHAVIOR.md, Ask with a hotkey).
//
// The press puts Hide's face beside the pointer and the keyboard in the small
// window at once, and everything it reads comes in behind them: one picture of
// every display, the window list, every window's own picture, then the text of
// the window under the pointer, and another's when the pointer first enters it
// (I1), each bundle saying when. The small window is folded until then: it has
// the keyboard, draws nothing and lets the mouse through. The overlay outlines
// the window under the pointer once the list is in, and the element once that
// window is read; a click picks what it outlined, a drag picks a region, and
// the first typing picks what it outlines at that moment, or nothing when it
// outlines nothing. Each of them unfolds the small window there; another click
// or drag replaces the pick and keeps the words; Escape closes both.
//
//   idle -> choosing   the hotkey; Escape is held from here
//   choosing -> picked a click, a drag or typing over an outline; the next one
//                      picks again
//   any -> idle        Escape, the small window's close, its endPicking,
//                      the switch going off, quit, or a part failing to show
//
// The order at the press is the system's. On macOS the overlay takes the mouse
// at once, drawing nothing, then the screen's picture begins, and the face
// follows `FACE_AFTER_CAPTURE_MS` later, since the newest macOS pictures a
// window that asked to be left out. On Windows a capture holds the app for
// about 0.1 s, so the face goes first, in a window that is left out.
//
// Every end of a pick bumps `generation`: a read, a capture or a press still
// running for an earlier one finds its generation gone and does nothing.
// The overlay never takes the keyboard (a non-activating panel on macOS, a
// window that cannot be focused on Windows).

import path from "node:path";
import { app, BrowserWindow, globalShortcut, ipcMain, Menu, nativeTheme, screen, shell, systemPreferences, type Display, type IpcMainEvent, type NativeImage, type Rectangle } from "electron";
import type { TFunction } from "i18next";
import { ASK_ACTIVITY_CHANNEL, ASK_CARD_CHANNEL, ASK_CLOSE_CHANNEL, ASK_DRAWN_CHANNEL, ASK_END_PICKING_CHANNEL, ASK_FOLD_CHANNEL, ASK_GET_CHANNEL, ASK_HEIGHT_CHANNEL, ASK_MOVE_CHANNEL, ASK_OPEN_HIDE_CHANNEL, ASK_OPEN_SETTINGS_CHANNEL, ASK_TYPED_CHANNEL, ASK_UPDATE_CHANNEL, PICK_POINTER_CHANNEL, PICK_STATE_CHANNEL } from "../../channel";
import { ASK_WINDOW, readAskActivity, readCardBox, type AskActivity, type AskImage, type AskTarget, type AskUpdate } from "../../../../web/src/hostAsk";
import { loadFailureFields, type LogFields } from "../log";
import { staticFile } from "../statusPage";
import { AgentDesktopError, type AdRect, type AdSnapshot, type AdWindow, type AgentDesktop } from "./agentDesktop";
import { askWindowAt, askWindowBounds, askWindowResized, askWindowUrl, cardAbove, cardOf, windowOf, type AskPlace } from "./askWindow";
import { buildBundle } from "./bundle";
import { captureScreens, captureWindowPictures, cropShot, iconUrl, windowImage, windowNumber, type ScreenShot, type WindowPictures } from "./capture";
import { CardPointer } from "./cardPointer";
import { coordsFor, type Coords } from "./coords";
import { follow, type Held } from "./follow";
import { dragRegion, extractPickElements, MAX_PICK_ELEMENTS, inFrontOf, NO_WINDOW, pickable, regionWindow, targetRect, windowAt, type PickElement, type PickTargetState, type PickWindow, type Point } from "./pick";
import { buildOverlayState } from "./pickPage";
import type { AppNotes } from "./notes/appNotes";
import { KeyboardHome } from "./keyboardHome";
import { AskPill, pillState } from "./pill";
import { onScreen, type AskPlaces } from "./places";
import { holds } from "./rect";
import type { MacStack } from "./stack";
import type { WindowFrames } from "./winFrames";

type Log = { event(name: string, fields: LogFields): void };

export type AskHostDeps = {
  log: Log;
  reader: Pick<AgentDesktop, "listWindows" | "snapshot" | "cancel" | "stop">;
  /** Windows' visible frames (`winFrames.ts`); null on macOS, whose bounds are the frame. */
  frames: Pick<WindowFrames, "read" | "cancel" | "stop"> | null;
  /** macOS's window list in the order it stands (`stack.ts`); null on Windows, whose reader lists it so. */
  stack: Pick<MacStack, "windows" | "cancel" | "stop"> | null;
  /** macOS: one app's icon by its process, for the window picked; null on Windows, whose icons come with the pictures (`capture.ts`). */
  appIcon: ((pid: number) => Promise<NativeImage | null>) | null;
  /** Where the operator dragged the small window and its pill (`places.ts`). */
  places: AskPlaces;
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
  /** The chord as this system writes it now, which the operator may change while the app runs. */
  chord: () => string;
  /** Under the e2e switch nothing takes the keyboard. */
  showInactive: boolean;
};

/** One display's overlay: loaded once (`ready`), and between picks drawn empty and put away (`parked`), then used again. */
type Overlay = { window: BrowserWindow; display: Rectangle; ready: Promise<boolean>; parked: Promise<void> };

type Target = PickTargetState;

/** A window's text as the reader gave it, or why it did not, and when. */
type WindowRead = { snapshot: AdSnapshot | null; failure: AgentDesktopError | null; readAt: number };

/** Something the press asked the system for: the answer, and what it is once it came (`undefined` until then). */
type Coming<T> = { promise: Promise<T>; value: T | undefined };

function coming<T>(promise: Promise<T>): Coming<T> {
  const one: Coming<T> = { promise, value: undefined };
  one.promise = promise.then((value) => (one.value = value));
  return one;
}

type Session = {
  id: string;
  generation: number;
  capturedAt: number;
  coords: Coords;
  /** The pointer at the press, in screen DIPs. */
  pointer: Point;
  /** The windows a pick can take, front to back; null until the press's list is in. */
  windows: PickWindow[] | null;
  /** Each window's bounds as listed at the press, which its own picture covers; Windows' frames replace `windows`' bounds later. */
  listed: Map<string, AdRect>;
  /** Each display's picture at the press, for a region; null when the system gave none. */
  shots: Coming<ScreenShot[] | null>;
  /** Each window's own picture, taken from the press, for a window or element pick. */
  pictures: Coming<WindowPictures | null>;
  /** Each window's app icon, once the pictures are in. */
  /** Each window's app icon as the system gave it, or as the small window draws it once that was asked for (`iconOf`); null while macOS is asked for it. */
  icons: Map<number, NativeImage | string | null>;
  /** Windows' visible frames, asked for once the list is in; macOS's bounds are the frames. */
  frames: Promise<Map<string, AdRect>> | null;
  displays: AdRect[];
  /** What is picked; null while the operator still chooses. */
  target: Target | null;
  /** What the overlay outlines under the pointer now, which typing without a pick asks about. */
  outlined: { window: string; element: string | null } | null;
  /** Hide's face may show: on macOS once the screen's picture has begun (`FACE_AFTER_CAPTURE_MS`), at once on Windows. */
  face: boolean;
  /** A drag is under way: the card folds so nothing of it covers what is dragged over. */
  dragging: boolean;
  /** Where the card stands for this pick; null while it has not unfolded. */
  place: AskPlace | null;
  /** Whether it opened above what was picked; a card keeps its side as it grows. */
  above: boolean;
  /** The pick was voided (`voidPick`): the target is the window only for the outline, and no pick stands until the operator points again. */
  voided: boolean;
  /** Bumped by each click and by a drag's start, never by a frame arriving: what waited on the pick before it ends there. */
  pick: number;
  /** Bumped by each read that begins: only the newest one's answer is the pick's. */
  turn: number;
  /** The windows are known as a person sees them: the list is in, and on Windows their visible frames too. */
  seen: boolean;
  /** A click made before the list was in: where, and the region it stood for, kept until its window is decided, once (`settle`). */
  early: { at: Point; region: (Target & { kind: "region" }) | null; place: AskPlace | null } | null;
  /** A window clicked before the windows were known as a person sees them, by its point, decided again once they are (`settle`). */
  unseen: Point | null;
  /** What this press still waits for before the operator can pick and type. */
  awaiting: Set<"overlay" | "page">;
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
  "spawn_failed", "timed_out", "too_large", "not_json", "windows_shape", "windows_unread", "snapshot_shape", "stopped", "cancelled",
  "ACTION_FAILED", "ACTION_NOT_SUPPORTED", "AMBIGUOUS_TARGET", "APP_NOT_FOUND", "APP_UNRESPONSIVE", "ELEMENT_NOT_FOUND",
  "INTERNAL", "INVALID_ARGS", "NOTIFICATION_NOT_FOUND", "PERM_DENIED", "PLATFORM_NOT_SUPPORTED", "POLICY_DENIED",
  "SANDBOX_NOT_FOUND", "SNAPSHOT_NOT_FOUND", "STALE_REF", "TEXT_DROPPED", "TIMEOUT", "TREE_TOO_LARGE", "WINDOW_NOT_FOUND",
]);

function loggedCode(code: string): string {
  return LOGGED_CODES.has(code) ? code : "other";
}

/** Windows a pick offers and reads at most, front to back: more would keep more trees and pictures than a pick needs; the rest are counted in the log. */
const MAX_WINDOWS = 16;
/**
 * macOS: the face shows this long after the screen's capture began, since the newest systems picture the overlay too.
 * With the overlay's own exclusion from captures off (macOS 15.1, a busy machine), a face shown at once was in 6 of 6
 * pictures, one 20 ms later in 2 of 12, and one 40 ms later in none of 12.
 */
const FACE_AFTER_CAPTURE_MS = 40;
/** A page that has not said it drew nothing by then is put away all the same; it is drawn again before it shows. */
const PARK_DEADLINE_MS = 400;
/**
 * A press whose overlay has not shown or whose small window has not drawn by then has failed: the keyboard is with a
 * window nobody sees. Well past a page still loading from a core that just started.
 */
const READY_DEADLINE_MS = 8_000;
/** A quit waits this long at most for the pick's children to exit and their state to go. */
const STOP_DEADLINE_MS = 3_000;

let sessions = 0;

const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

/** The displays as a kept place depends on them (`places.ts`), and their work areas. */
const placeDisplays = () => screen.getAllDisplays().map(({ bounds, scaleFactor }) => ({ bounds, scaleFactor }));
const workAreas = () => screen.getAllDisplays().map((display) => display.workArea);

export class AskHost {
  private session: Session | null = null;
  /** Bumped by every end of a pick, so work for an earlier one stops (see the top of this file). */
  private generation = 0;
  private ask: BrowserWindow | null = null;
  private pointer: CardPointer | null = null;
  /** The height the small window's page last asked for its card: kept here, never read back from the window, whose size a scaled display rounds. */
  private askHeight: number = ASK_WINDOW.initialHeight;
  private askUrl: string | null = null;
  /**
   * The pick overlay, one window per display, made while the hotkey is on and
   * used again by every pick: made at the press, its page took about two
   * seconds to show on Windows, and a drag in that time fell through to the
   * app under it; made again after each pick, its first face took 0.1 to 0.3 s
   * more to reach the screen than a page that had drawn before (measured
   * 2026-12-15). Between picks macOS keeps it hidden, and Windows keeps it
   * on its display at opacity 0, letting every mouse event through: showing a
   * hidden window there takes 0.17 s, and one that takes no focus and was
   * hidden, or moved off every display, and then brought back no longer got
   * the left button's press.
   */
  private overlays: Overlay[] = [];
  /** Whether the hotkey switch keeps a fresh overlay and the small window ready between picks. */
  private warmed = false;
  private escape = false;
  /** An overlay drawn empty after its pick, waiting to be put away. */
  private readonly cleared = new Map<Overlay, () => void>();
  private last: AskUpdate | null = null;
  private watchingDisplays = false;
  /** Ends a press that never became ready (`READY_DEADLINE_MS`). */
  private late: NodeJS.Timeout | undefined;
  /** macOS asks for its permissions once per launch, at the first press that lacks them (D6). */
  private asked = false;
  /** The small window held by its handle: it follows the pointer until let go. */
  private held: Held | null = null;
  /** The pill the small window folds into. */
  private readonly pill: AskPill;
  /** Whether its conversation works, asks or holds an unread answer now, as the page last said. */
  private activity: AskActivity = { working: false, asking: null, unread: false };
  /** The operator folded the small window (`–`): the pill stands for it until its `×`, and a question brings it back. */
  private folded = false;
  /** Where the keyboard goes when a small window goes away: never to Hide's main window, which never comes forward for it. */
  private readonly keyboard: KeyboardHome;

  constructor(private readonly deps: AskHostDeps) {
    this.pill = new AskPill({ distDir: deps.distDir, places: deps.places, log: deps.log, t: () => deps.language().t, back: () => this.back(true), close: () => this.closePill(), pressed: () => this.keyboard.pressed(), moved: () => this.keyboard.away(() => undefined) });
    this.keyboard = new KeyboardHome({
      platform: process.platform,
      app,
      windows: () => BrowserWindow.getAllWindows(),
      focused: () => BrowserWindow.getFocusedWindow(),
      ours: (window) => this.isSmall(window) || this.overlays.some((overlay) => overlay.window === window),
      pointerOnOurs: () => this.pointerOnOurs(),
      unhide: () => Menu.sendActionToFirstResponder("unhideWithoutActivation"),
      later: (run) => void setImmediate(run),
      log: deps.log,
    });
    ipcMain.on(ASK_MOVE_CHANNEL, (event, phase: unknown) => {
      if (!this.fromAsk(event)) return;
      if (phase === "start") {
        this.keyboard.pressed();
        this.hold();
      }
      else if (phase === "end") this.letGo();
    });
    ipcMain.on(ASK_ACTIVITY_CHANNEL, (event, value: unknown) => {
      const activity = readAskActivity(value);
      if (this.fromAsk(event) && activity) this.followActivity(activity);
    });
    ipcMain.on(ASK_GET_CHANNEL, (event) => {
      if (this.fromAsk(event) && this.last) event.sender.send(ASK_UPDATE_CHANNEL, this.last);
    });
    // Only once the page has drawn this press may its window show: it could still hold an earlier press's card.
    ipcMain.on(ASK_DRAWN_CHANNEL, (event, session: unknown) => {
      if (!this.fromAsk(event) || this.last?.session !== session) return;
      this.ask?.setOpacity(1);
      const picking = this.session;
      if (picking && picking.id === session) this.arrived(picking, "page");
    });
    ipcMain.on(ASK_TYPED_CHANNEL, (event) => {
      if (this.fromAsk(event)) this.typed();
    });
    ipcMain.on(ASK_END_PICKING_CHANNEL, (event) => {
      if (this.fromAsk(event)) this.endPicking("sent");
    });
    ipcMain.on(ASK_CLOSE_CHANNEL, (event) => {
      if (this.fromAsk(event)) this.close("page");
    });
    ipcMain.on(ASK_FOLD_CHANNEL, (event) => {
      if (this.fromAsk(event)) this.fold();
    });
    // Hide's own window opens beside the small one, which stays as the operator left it.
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
      if (!this.fromAsk(event) || !card) return;
      // A press on the card, which on macOS brings Hide in front (`keyboardHome.ts`).
      if (card.held) this.keyboard.pressed();
      this.pointer?.card(card);
    });
    ipcMain.on(ASK_HEIGHT_CHANNEL, (event, height: unknown) => {
      if (!this.fromAsk(event) || !this.ask) return;
      const area = screen.getDisplayMatching(this.ask.getBounds()).workArea;
      const resized = askWindowResized(this.ask.getBounds(), height, area);
      if (!resized) return;
      this.askHeight = height as number;
      // A window the operator holds is where the pointer puts it, and takes this height once let go (`letGo`).
      if (!this.held) this.fitAsk();
    });
    ipcMain.on(PICK_POINTER_CHANNEL, (event, kind: unknown, x: unknown, y: unknown, x2: unknown, y2: unknown) => {
      const from = this.overlays.find((overlay) => overlay.window.webContents === event.sender);
      if (from && kind === "cleared") return void this.cleared.get(from)?.();
      if (!from || !this.session) return;
      if (![x, y].every((n) => typeof n === "number" && Number.isFinite(n))) return;
      if (kind === "click" || kind === "drag") this.keyboard.pressed();
      const at = { x: x as number, y: y as number };
      // An outline and a click name what the overlay outlined there, its window's id and its element's, each or null.
      const id = (value: unknown) => (typeof value === "string" ? value : null);
      if (kind === "click") this.clicked(at, id(x2), id(y2));
      else if (kind === "outline") this.outlined(id(x2), id(y2));
      else if (kind === "drag") this.dragging();
      else if (kind === "region" && [x2, y2].every((n) => typeof n === "number" && Number.isFinite(n))) this.dragged(at, { x: x2 as number, y: y2 as number });
    });
  }

  /** Whether `window` is one of the pick's own: the overlay always, the small window while it is away (`index.ts`, the last window's close). */
  owns(window: BrowserWindow): boolean {
    if (this.overlays.some((overlay) => overlay.window === window) || this.pill.owns(window)) return true;
    return window === this.ask && !this.askOut();
  }

  /** Whether the pointer stands where a press is one of the hotkey's own: anywhere while a pick's overlay is up, else on the small window or the pill shown. */
  private pointerOnOurs(): boolean {
    if (this.session) return true;
    const at = screen.getCursorScreenPoint();
    return this.pill.under(at) || (this.askOut() && holds(this.ask!.getBounds(), at));
  }

  /** Whether `window` is the small window or the pill it leaves, which stand beside what was asked over and a background press goes through (`ActHostDeps.seeThrough`). */
  isSmall(window: BrowserWindow): boolean {
    return window === this.ask || this.pill.owns(window);
  }

  /** Windows keeps one click-through window per display between picks. During a pick it takes the mouse. */
  passesMouse(window: AdWindow): boolean {
    return process.platform === "win32" && !this.session && window.pid === process.pid &&
      this.overlays.some(({ window: overlay }) => !overlay.isDestroyed() && window.id === `w-${overlay.getNativeWindowHandle().readBigUInt64LE()}`);
  }

  /** The hotkey. A press while a pick is up is ignored. */
  async press(): Promise<void> {
    // Every press is one line, so a press that changes nothing on the screen still shows in the log.
    this.deps.log.event("ask.press", { picking: this.session !== null });
    if (this.session) return;
    const { t } = this.deps.language();
    const url = this.pageUrl();
    if (!url) {
      this.deps.log.event("ask.refused", { reason: this.deps.daemonUrl() ? "language" : "no_core" });
      return;
    }
    const missing = this.missingPermissions();
    if (missing.length > 0) {
      this.askPermissions(missing, t);
      return;
    }
    // Escape is the pick's from the press.
    this.holdEscape();
    const capturedAt = Date.now();
    const coords = coordsFor(process.platform, screen);
    const displays = screen.getAllDisplays();
    const none = coming<null>(Promise.resolve(null));
    const session: Session = {
      id: `ask-${capturedAt}-${(sessions += 1)}`, generation: this.generation, capturedAt, coords, pointer: screen.getCursorScreenPoint(),
      windows: null, listed: new Map(), shots: none, pictures: none, icons: new Map(), frames: null, displays: displays.map((display) => coords.toNative(display.bounds)),
      target: null, outlined: null, face: false, dragging: false, place: null, above: false, voided: false, pick: 0, turn: 0, seen: false, early: null, unseen: null, awaiting: new Set(["overlay", "page"]), reads: new Map(), snapshots: new Map(), elements: new Map(),
    };
    this.session = session;
    this.late = setTimeout(() => this.neverReady(session), READY_DEADLINE_MS);
    try {
      await this.begin(session, url, displays);
    } catch (error) {
      this.deps.log.event("ask.press_failed", { code: error instanceof Error ? error.name : "other" });
      if (this.session === session) this.failPick("press");
    }
  }

  /** A part of the press is ready; with both, nothing is late. */
  private arrived(session: Session, part: "overlay" | "page"): void {
    session.awaiting.delete(part);
    if (session.awaiting.size === 0) clearTimeout(this.late);
  }

  private neverReady(session: Session): void {
    if (this.session !== session) return;
    const page = session.awaiting.has("page");
    this.failPick(page ? "page_late" : "overlay_late");
    if (page) this.dropAsk();
  }

  /** The face, the keyboard and what the press takes of the screen, in the system's order (see the top of this file). */
  private async begin(session: Session, url: string, displays: Display[]): Promise<void> {
    const current = () => this.session === session;
    const picture = () => {
      session.shots = coming(captureScreens(displays).catch(() => null));
    };
    if (process.platform === "darwin") {
      // An earlier press's answer still in front goes first, so it is neither in the picture nor in the operator's way.
      if (this.askOut()) {
        this.ask!.setOpacity(0);
        await wait(FACE_AFTER_CAPTURE_MS);
        if (!current()) return;
      }
      // The overlay takes the mouse at once, drawing nothing yet; the face shows once the screen's picture has begun.
      this.holdKeyboard(session, url);
      await this.showOverlays(session);
      if (!current()) return;
      picture();
      await wait(FACE_AFTER_CAPTURE_MS);
      if (!current()) return;
      session.face = true;
      this.drawOverlays(session);
    } else {
      session.face = true;
      this.holdKeyboard(session, url);
      await this.showOverlays(session);
      if (current()) picture();
    }
    if (!current()) return;
    const taking = captureWindowPictures().catch(() => null);
    const listing = this.list(session);
    session.pictures = coming(Promise.all([taking, listing]).then(([taken]) => this.keepPictures(session, taken)));
    // A picture that comes in is the pick's made meanwhile.
    void session.shots.promise.then(() => current() && this.pictured(session, "region"));
    void session.pictures.promise.then(() => current() && this.pictured(session, "window"));
    // The small window is left out of every capture of its press, and shown to a screen share again once they are in.
    void Promise.all([session.shots.promise, session.pictures.promise]).then(() => {
      if (this.last?.session === session.id && this.ask && !this.ask.isDestroyed()) this.ask.setContentProtection(false);
    });
    await listing;
  }

  /** The press's window list: what the overlay outlines, and whose window each pick is. A list that cannot be read ends the pick and says so. */
  private async list(session: Session): Promise<void> {
    let listed: AdWindow[];
    try {
      listed = await (this.deps.stack ? this.deps.stack.windows() : this.deps.reader.listWindows());
    } catch (error) {
      if (this.session !== session) return;
      const failure = error instanceof AgentDesktopError ? error : null;
      this.deps.log.event("ask.list_failed", { reason: failure?.reason ?? "read", code: failure ? loggedCode(failure.code) : "other" });
      if (failure?.reason === "permission") {
        this.close("load_failed");
        this.askPermissions(["accessibility"], this.deps.language().t);
      } else this.failPick("list");
      return;
    }
    if (this.session !== session) return;
    const all = pickable(listed, process.pid);
    const windows = all.slice(0, MAX_WINDOWS);
    session.windows = windows;
    session.listed = new Map(windows.map((window) => [window.id, window.bounds]));
    this.deps.log.event("ask.windows", { windows: windows.length, left_out: all.length - windows.length, listed: listed.length, after_ms: Date.now() - session.capturedAt });
    if (this.deps.frames) {
      session.frames = this.deps.frames.read(windows.map((window) => window.id));
      // Windows' frames come later than the list; the outline and the hits follow them once they are in.
      void session.frames.then((map) => {
        if (this.session === session) this.deps.log.event("ask.frames", { frames: map.size, after_ms: Date.now() - session.capturedAt });
        this.applyFrames(session, map);
        this.settle(session);
      });
    } else this.settle(session);
    this.drawOverlays(session);
  }

  /**
   * The windows are known as a person sees them, so what the operator did before is decided, once: the window under an
   * early click, or whose region they dragged. A click that was on no window picks nothing, and all is as before it. The
   * operator did nothing new, so the keyboard stays where it is now.
   */
  private settle(session: Session): void {
    if (this.session !== session || !session.windows) return;
    session.seen = true;
    const { early } = session;
    session.early = null;
    if (early) {
      const window = windowAt(session.windows, this.native(session, early.at));
      session.target = window ? { kind: "window", window } : early.region;
      if (!window && early.place) this.stand(session, early.place);
      else if (!window) {
        session.place = null;
        this.pointer?.pass();
      }
    }
    // A window clicked before the frames came is decided again by its point, as the same pick: a send that waits on it
    // still goes, and the keyboard stays where it is; a point over no window picks nothing, and nothing goes for it.
    const { unseen } = session;
    session.unseen = null;
    if (unseen && session.target?.kind === "window") {
      const shown = windowAt(session.windows, this.native(session, unseen));
      if (!shown) {
        session.target = null;
        session.turn += 1;
        this.sendChoosing(session);
        this.drawOverlays(session);
        return;
      }
      if (shown.id !== session.target.window.id) {
        session.target = { kind: "window", window: shown };
        this.drawOverlays(session);
        return void this.read(session);
      }
    }
    const { target } = session;
    if (target?.kind === "region") session.target = { ...target, window: regionWindow(session.windows, target.from, target.region) };
    if (early && !target) this.sendChoosing(session);
    else if (early || target?.window === NO_WINDOW) void this.read(session);
    this.drawOverlays(session);
  }

  /** The windows' own pictures and icons, kept only for the windows a pick can take. */
  private keepPictures(session: Session, taken: Awaited<ReturnType<typeof captureWindowPictures>>): WindowPictures | null {
    const kept = new Set((session.windows ?? []).map((window) => windowNumber(window.id)));
    for (const number of [...(taken?.pictures.keys() ?? [])]) if (!kept.has(number)) taken!.pictures.delete(number);
    for (const [number, icon] of taken?.icons ?? []) if (kept.has(number)) session.icons.set(number, icon);
    if (this.session === session) this.deps.log.event("ask.pictures", { window_pictures: taken?.pictures.size ?? 0, icons: session.icons.size, after_ms: Date.now() - session.capturedAt });
    return taken?.pictures ?? null;
  }

  /**
   * The hotkey is on: the overlay and the small window are made now, so a press only draws and shows them; a display
   * change makes the overlay again. One that cannot be made now is logged and made at the press, which says so if it
   * cannot then either: neither the app's start nor the switch waits on it.
   */
  warm(): void {
    try {
      this.make();
    } catch (error) {
      this.deps.log.event("ask.warm_failed", { code: error instanceof Error ? error.name : "other" });
    }
  }

  private make(): void {
    this.warmed = true;
    if (!this.watchingDisplays) {
      this.watchingDisplays = true;
      const remake = () => {
        if (!this.warmed) return;
        // A pick under way cannot go on over displays that changed: it goes whole, and the keyboard goes back.
        if (this.session) this.close("displays");
        // Where the operator put the small window and the pill was of the displays before: the old rule is back.
        this.deps.places.forget();
        this.cool();
        this.warm();
      };
      screen.on("display-added", remake);
      screen.on("display-removed", remake);
      // The Dock or a full-screen app's menu bar moves the work area alone, which the overlay does not follow.
      screen.on("display-metrics-changed", (_event, _display, changed) => changed.some((metric) => metric !== "workArea") && remake());
    }
    this.warmAsk();
    if (this.overlays.length > 0) return;
    // Every display's overlay or none: one display failing takes down those made before it, so the next warm makes all.
    const made: Overlay[] = [];
    try {
      for (const display of screen.getAllDisplays().map((each) => each.bounds)) made.push(this.makeOverlay(display));
    } catch (error) {
      for (const overlay of made) overlay.window.destroy();
      throw error;
    }
    this.overlays = made;
  }

  /** A core answers now, or another one: the small window's page, which is its own, is loaded from it before a press needs it. */
  attached(): void {
    if (this.warmed) this.warmAsk();
  }

  private warmAsk(): void {
    const url = this.pageUrl();
    if (url && !this.session && !this.askOut()) this.readyAsk(url);
  }

  private pageUrl(): string | null {
    const url = this.deps.daemonUrl();
    return url ? askWindowUrl(url, this.deps.language().code, process.platform) : null;
  }

  /** The hotkey is off, or the displays changed: the pick ends and the overlay's windows go. */
  cool(): void {
    this.warmed = false;
    this.endPicking("closed");
    this.destroyOverlays();
  }

  /** The switch went off: the pick, the overlay and the small window go, so nothing of the feature is left on the machine. */
  turnOff(): void {
    this.cool();
    this.dropHeld();
    this.pill.destroy();
    this.folded = false;
    this.dropAsk();
    this.deps.windowsChanged();
  }

  private destroyOverlays(): void {
    for (const overlay of this.overlays) if (!overlay.window.isDestroyed()) overlay.window.destroy();
    this.overlays = [];
    for (const away of [...this.cleared.values()]) away();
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
    this.dropHeld();
    this.pill.destroy();
    const ask = this.ask;
    this.ask = null;
    ask?.destroy();
    // Every child is waited for, a refusal of one included, before the stop answers.
    const children = Promise.allSettled([this.deps.reader.stop(), this.deps.stack?.stop(), this.deps.frames?.stop()]).then((outcomes) => {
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

  private native(session: Session, at: Point): AdRect {
    return session.coords.toNative({ ...at, width: 1, height: 1 });
  }

  /** The overlay outlines another window or element, or nothing: typing without a pick asks about it, and a window's tree is read once, on the pointer's first visit (I1). */
  private outlined(windowId: string | null, element: string | null): void {
    const session = this.session!;
    session.outlined = windowId === null ? null : { window: windowId, element };
    const window = session.windows?.find((candidate) => candidate.id === windowId);
    if (window && !session.reads.has(window.id)) void this.readWindow(session, window);
  }

  /** The first typing in the folded window: what is outlined at this moment is picked, and with nothing outlined the words wait for a pick. */
  private typed(): void {
    const session = this.session;
    if (!session || session.place || session.dragging) return;
    const at = screen.getCursorScreenPoint();
    if (session.outlined) this.clicked(at, session.outlined.window, session.outlined.element);
    // The outline may have named a window that is gone; the words are never left unseen.
    if (!session.place) this.unfold(session, { pointer: at, beside: null });
  }

  /**
   * A click picks what the overlay outlined under it, by the ids it names: the
   * page tests the point against what it drew, in DIPs, and testing it again
   * here in native units could land on a neighbour at an edge (125 %, 150 %).
   * Before the window list is in nothing is outlined: the input opens at the
   * click and its window is decided later (`settle`); a click on no window (the desktop) picks nothing. Every click is a pick of its own, on what is picked already
   * too: its picture may have been left out with `✕`, or a send may wait on it. What was read of its window stands.
   */
  private clicked(at: Point, windowId: string | null, elementId: string | null): void {
    const session = this.session!;
    if (!session.windows) {
      const before = session.early ?? { region: session.target?.kind === "region" ? session.target : null, place: session.place };
      this.nextPick(session);
      session.early = { ...before, at };
      return this.retarget(session, { kind: "window", window: NO_WINDOW }, at);
    }
    const window = session.windows.find((candidate) => candidate.id === windowId);
    if (!window) return;
    const hit = elementId !== null ? session.elements.get(window.id)?.find((element) => element.id === elementId) : undefined;
    if (elementId !== null && !hit) return this.voidPick(session, window, "", at);
    const target: Target = hit ? { kind: "element", window, element: hit } : { kind: "window", window };
    this.nextPick(session);
    // Before Windows' visible frames are in, the list's bounds reach past what shows: a window clicked then is taken at
    // once and decided again by its point once they come (`settle`).
    if (!hit && !session.seen) session.unseen = at;
    this.retarget(session, target, at);
  }

  /**
   * The element the operator pointed at is gone from its window's list (a frame or a redraw crossed the click): the
   * pick is void until they point again. The read under way is dropped, the small window says so, and nothing is
   * sent for it, neither the earlier pick nor the window in its place; the overlay keeps only the window's edge.
   */
  private voidPick(session: Session, window: PickWindow, role: string, at: Point | null): void {
    this.nextPick(session);
    session.voided = true;
    session.target = { kind: "window", window };
    this.deps.log.event("ask.pick_stale", {});
    if (at && !session.place) this.unfold(session, { pointer: at, beside: null });
    this.drawOverlays(session);
    this.sendPick(session, window, { state: "failed", target: { kind: "element", app: window.app_name, title: window.title, element: { role, name: "", snippet: "" } }, failure: "gone" });
  }

  /** A click, or a drag's start: the operator left the pick before it, and what waited on that one ends. */
  private nextPick(session: Session): void {
    session.pick += 1;
    session.turn += 1;
    session.early = null;
    session.unseen = null;
    session.voided = false;
  }

  /**
   * A drag began: it is a pick of its own from here, as a click is, with nothing to show until it is let go. The pick
   * before it ends now, and what waited on that one with it; the card folds, its box keeping the keyboard and the words.
   */
  private dragging(): void {
    const session = this.session!;
    if (session.dragging) return;
    session.dragging = true;
    this.nextPick(session);
    session.target = null;
    this.pointer?.pass();
    this.sendChoosing(session);
  }

  private dragged(from: Point, to: Point): void {
    const session = this.session!;
    if (!session.dragging) this.nextPick(session);
    const start = this.native(session, from);
    const region = dragRegion(start, this.native(session, to));
    session.dragging = false;
    this.retarget(session, { kind: "region", from: start, window: session.seen ? regionWindow(session.windows!, start, region) : NO_WINDOW, region }, to);
  }

  /** The operator picked: the small window unfolds where they let go, or moves there with its words, and the pick is read. */
  private retarget(session: Session, target: Target, at: Point): void {
    session.target = target;
    this.deps.log.event("ask.target", { kind: target.kind, after_ms: Date.now() - session.capturedAt });
    this.unfold(session, { pointer: at, beside: target.kind === "window" ? null : session.coords.toDip(targetRect(target)) });
    this.drawOverlays(session);
    void this.read(session);
  }

  /**
   * The card shows at `place`, with the keyboard still in its box: taken back here, at the operator's own pick, when
   * something took it meanwhile, and never when a picture or a text comes in later.
   */
  private unfold(session: Session, place: AskPlace): void {
    this.stand(session, place);
    const ask = this.ask;
    if (!ask || ask.isDestroyed()) return;
    if (!this.deps.showInactive && !ask.isFocused()) ask.focus();
    this.pointer?.follow();
    if (!session.target) {
      this.sendChoosing(session);
      this.drawOverlays(session);
    }
  }

  /** Where the small window stands for a pick; nothing of the keyboard moves. */
  private stand(session: Session, place: AskPlace): void {
    session.place = place;
    const ask = this.ask;
    if (!ask || ask.isDestroyed()) return;
    // The screen it opens on is the pick's own: a region or element on another display takes the small window there.
    const display = place.beside ? screen.getDisplayMatching(place.beside) : screen.getDisplayNearestPoint(place.pointer);
    // Where the operator put it, it opens, whatever is picked; else beside the pick.
    const kept = this.deps.places.of("card", placeDisplays());
    const bounds = kept ? askWindowAt(kept, workAreas(), this.askHeight) : askWindowBounds(place, display.workArea, this.askHeight);
    session.above = cardAbove(bounds, place.beside);
    if (!this.held) ask.setBounds(bounds);
  }

  /** A window's elements a hover can outline, the smallest `MAX_PICK_ELEMENTS`; a cut is logged once, with the window's first read. */
  private elementsOf(session: Session, window: PickWindow, snapshot: AdSnapshot, first: boolean): PickElement[] {
    const all = extractPickElements(snapshot.tree, window.bounds, session.displays, inFrontOf(session.windows ?? [], window.id));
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
      const latest = session.windows?.find((candidate) => candidate.id === window.id) ?? window;
      if (result.snapshot) {
        session.snapshots.set(window.id, result.snapshot);
        session.elements.set(window.id, this.elementsOf(session, latest, result.snapshot, true));
      } else {
        // An app that lists no elements has an empty tree, not a failure; a failed read is logged here, once per window and pick, by its fixed code.
        this.deps.log.event("ask.read_failed", { reason: result.failure!.reason, code: loggedCode(result.failure!.code) });
        session.elements.set(window.id, []);
      }
      this.drawOverlays(session);
    });
    return read;
  }

  /** The chip's words for a target, before anything of it is read. */
  private chip(target: Target): AskTarget {
    const { app_name: app, title } = target.window;
    if (target.kind !== "element") return { kind: target.kind, app, title };
    return { kind: "element", app, title, element: { role: target.element.role, name: target.element.named ? target.element.name : "", snippet: target.element.snippet } };
  }

  /** The pick while its text is still read, with the press's picture of it once that is in. */
  private sendReading(session: Session, target: Target): void {
    this.sendPick(session, target.window, { state: "reading", target: this.chip(target), preview: this.pictureOf(session, target, target.window) });
  }

  /**
   * A window's app icon as the small window draws it, null while the system gave none. Drawn only for a window picked.
   */
  private iconOf(session: Session, window: PickWindow): string | null {
    const icon = session.icons.get(windowNumber(window.id));
    if (!icon || typeof icon === "string") return icon ?? null;
    const url = iconUrl(icon);
    session.icons.set(windowNumber(window.id), url);
    return url;
  }

  /** macOS: the picked window's app is asked for its icon, once a press, and the small window gets it when it comes. */
  private async askIcon(session: Session, window: PickWindow): Promise<void> {
    const number = windowNumber(window.id);
    if (!this.deps.appIcon || window === NO_WINDOW || session.icons.has(number)) return;
    session.icons.set(number, null);
    const icon = await this.deps.appIcon(window.pid).catch(() => null);
    if (!icon || icon.isEmpty() || this.session !== session) return;
    session.icons.set(number, icon);
    this.pictured(session, "window");
  }

  /** The displays' pictures came in, or the windows': a pick still being read shows its own, and one read already gets its app's icon. */
  private pictured(session: Session, of: "region" | "window"): void {
    const { target } = session;
    if (!target || session.voided || this.last?.session !== session.id) return;
    if (this.last.state === "reading" && (target.kind === "region") === (of === "region") && this.pictureOf(session, target, target.window)) return this.sendReading(session, target);
    const icon = this.iconOf(session, target.window);
    if (icon !== null && this.last.icon === null) this.send({ ...this.last, icon });
  }

  /** Reads the pick: its window's text with its picture, as one bundle. */
  private async read(session: Session): Promise<void> {
    let target = session.target!;
    // Current until another read of the session begins, for another pick or for a region found to be another window's; a
    // frame arriving redraws the target without either.
    const turn = (session.turn += 1);
    const current = () => this.session === session && session.turn === turn && session.generation === this.generation;
    this.sendReading(session, target);
    // Whose window it is waits until the windows are known as a person sees them, and is read then (`settle`).
    if (!session.windows || (target.window === NO_WINDOW && !session.seen)) return;
    void this.askIcon(session, target.window);
    const bare = target.window === NO_WINDOW;
    const [read, frames] = await Promise.all([
      bare ? Promise.resolve<WindowRead>({ snapshot: null, failure: null, readAt: session.capturedAt }) : this.readWindow(session, target.window),
      session.frames ?? Promise.resolve(null),
      target.kind === "region" ? session.shots.promise : session.pictures.promise,
    ]);
    if (!current()) return;
    // The same pick, with what arrived meanwhile: Windows' frames move the window's bounds and an element's visible part.
    target = session.target!;
    const chip = this.chip(target);
    if (read.failure?.reason === "permission") {
      this.sendPick(session, target.window, { state: "failed", target: chip, failure: "permission" });
      return;
    }
    // On Windows the frame DWM gave, else the list's bounds marked approximate; macOS's bounds are the frame.
    const frame = frames?.get(target.window.id);
    const window = { ...target.window, bounds: frame ?? target.window.bounds };
    const image = this.pictureOf(session, target, window);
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
      frame: process.platform === "win32" && !bare && !frame ? "approximate" : "visible",
      snapshot: read.snapshot ?? { app: target.window.app_name, snapshot_id: "", complete: false, tree: { role: "window" } },
      displays: session.displays,
      inFront: inFrontOf(session.windows, target.window.id),
      region: target.kind === "region" ? target.region : undefined,
      picked: target.kind === "element" ? target.element : undefined,
      image,
      imageState: image ? "captured" : (target.kind === "region" ? session.shots.value : session.pictures.value) === null && process.platform === "darwin" ? "permission" : "failed",
      textState: read.snapshot ? "read" : "unavailable",
    });
    // After the region filter, nothing of the pick may be left (a region of empty desktop): that says nothing either.
    if (bundle.pieces.length === 0 && bundle.elements.length === 0 && !bundle.focus && !bundle.picked && !bundle.image) {
      this.sendPick(session, window, { state: "failed", target: chip, failure: "read" });
      return;
    }
    // A pick over no window is of no app.
    const known = bare ? [] : (this.deps.notes?.known(target.window.app_name) ?? []);
    if (known.length > 0) bundle.known = known;
    this.deps.log.event("ask.read", { kind: target.kind, pieces: bundle.pieces.length, elements: bundle.elements.length, picture: image?.source ?? "none", text: bundle.completeness.text, frame: bundle.window.frame, read_after_ms: read.readAt - session.capturedAt });
    this.sendPick(session, window, { state: "ready", target: chip, bundle });
  }

  /** The press's picture of a pick, null before it is in: a region's is cut from its display's, a window's or an element's from the window's own. */
  private pictureOf(session: Session, target: Target, window: PickWindow): AskImage | null {
    if (target.kind === "region") return session.shots.value ? cropShot(session.shots.value, session.coords.toDip(target.region), session.coords, session.capturedAt) : null;
    return windowImage(session.pictures.value ?? null, { id: window.id, bounds: session.listed.get(window.id) }, window.bounds, this.pixelsPerUnit(session, window.bounds), session.capturedAt, target.kind === "element" ? target.element.bounds : undefined);
  }

  /** A window's own pixels per bundle unit: 1 on Windows, whose unit is the pixel; its display's scale on macOS, whose unit is the point. */
  private pixelsPerUnit(session: Session, frame: AdRect): number {
    return session.coords.unit === "pixel" ? 1 : screen.getDisplayMatching(session.coords.toDip(frame)).scaleFactor;
  }

  /** Windows' frames arrived: the outline and the hits use what a person sees. */
  private applyFrames(session: Session, frames: Map<string, AdRect>): void {
    if (this.session !== session || !session.windows || frames.size === 0) return;
    const windows = session.windows.map((window) => ({ ...window, bounds: frames.get(window.id) ?? window.bounds }));
    session.windows = windows;
    for (const [windowId, snapshot] of session.snapshots) {
      const latest = windows.find((candidate) => candidate.id === windowId);
      if (latest) session.elements.set(windowId, this.elementsOf(session, latest, snapshot, false));
    }
    const target = session.target;
    const window = target && windows.find((candidate) => candidate.id === target.window.id);
    if (target && window) {
      if (target.kind === "element") {
        // The frame may leave the picked element nowhere on the screen: then the pick is void, never its old bounds.
        const refreshed = session.elements.get(window.id)?.find((el) => el.id === target.element.id);
        if (!refreshed) return this.voidPick(session, window, target.element.role, null);
        session.target = { kind: "element", window, element: refreshed };
      } else session.target = { ...target, window };
    }
    this.drawOverlays(session);
  }

  private sendChoosing(session: Session): void {
    this.sendState(session, { state: "choosing", target: null });
  }

  /** A state of the session's pick, with its window's icon once the system gave it. */
  private sendPick(session: Session, window: PickWindow, state: Pick<AskUpdate, "state"> & { target: AskTarget } & Partial<Pick<AskUpdate, "preview" | "bundle" | "failure">>): void {
    this.sendState(session, { icon: this.iconOf(session, window), ...state });
  }

  private sendState(session: Session, state: Pick<AskUpdate, "state" | "target"> & Partial<AskUpdate>): void {
    const room = this.ask && !this.ask.isDestroyed() ? screen.getDisplayMatching(this.ask.getBounds()).workArea.height : ASK_WINDOW.maxHeight;
    this.send({ session: session.id, pick: session.pick, picking: true, folded: session.place === null || session.dragging, maxHeight: Math.min(ASK_WINDOW.maxHeight, room), icon: null, preview: null, bundle: null, failure: null, ...state });
  }

  private send(update: AskUpdate): void {
    this.last = update;
    if (this.ask && !this.ask.isDestroyed()) this.ask.webContents.send(ASK_UPDATE_CHANNEL, update);
  }

  /**
   * The pick is over: its reads stop, the overlay is put away for the next
   * pick (`park`), Escape is released, and the small window stays for the
   * answer (`sent`) or goes too (`close`).
   */
  private endPicking(why: "sent" | "escape" | "page" | "fold" | "settings" | "closed" | "failed" | "load_failed" | "page_gone" | "displays"): void {
    const session = this.session;
    this.session = null;
    clearTimeout(this.late);
    this.generation += 1;
    this.deps.reader.cancel();
    this.deps.stack?.cancel();
    this.deps.frames?.cancel();
    this.releaseEscape();
    if (!session) return;
    for (const overlay of this.overlays) this.park(overlay);
    this.deps.log.event("ask.pick_ended", { why, after_ms: Date.now() - session.capturedAt });
    if (this.last?.session === session.id) this.send({ ...this.last, picking: false });
    if (!this.ask || this.ask.isDestroyed()) return;
    // An answer stays above every window while the operator moves to another app or opens Hide's own beside it, in the
    // Space it was asked in, full screen or not, and follows the operator into no other.
    if (process.platform === "darwin") this.ask.setVisibleOnAllWorkspaces(false, { visibleOnFullScreen: true, skipTransformProcessType: true });
  }

  /**
   * The pick's overlay is drawn empty and put away once its page says so, or after `PARK_DEADLINE_MS`: the mouse is the
   * app's under it at once (it takes none while it waits), and no frame of this pick shows when the next one shows it.
   */
  private park(overlay: Overlay): void {
    if (overlay.window.isDestroyed()) return;
    overlay.window.setIgnoreMouseEvents(true);
    overlay.parked = new Promise<void>((resolve) => {
      const away = () => {
        clearTimeout(timer);
        this.cleared.delete(overlay);
        if (!overlay.window.isDestroyed()) {
          if (process.platform === "win32") overlay.window.setOpacity(0);
          else {
            overlay.window.hide();
            overlay.window.setIgnoreMouseEvents(false);
          }
        }
        resolve();
      };
      const timer = setTimeout(() => {
        this.deps.log.event("ask.overlay_park_late", {});
        away();
      }, PARK_DEADLINE_MS);
      this.cleared.set(overlay, away);
    });
    overlay.window.webContents.send(PICK_STATE_CHANNEL, null);
  }

  /**
   * The small window closes (`×`, Esc, or a part of it failing) and leaves no pill: the conversation goes on in the bot's
   * room, and nothing of it comes back until the next press.
   */
  private close(why: "escape" | "page" | "load_failed" | "page_gone" | "displays"): void {
    this.closePill();
    // The pick ends inside: Hide's main window must not take the keyboard while its overlay and the window go.
    this.keyboard.away(() => {
      this.endPicking(why);
      this.letGo();
      if (this.askOut()) this.hideAsk(this.ask!);
    }, () => this.overlaysParked());
  }

  /** The operator folded the small window (`–`): the pill stands for it, saying what its conversation does, until its `×`. */
  private fold(): void {
    if (!this.askOut()) {
      this.endPicking("fold");
      return this.letGo();
    }
    const ask = this.ask!;
    const where = screen.getDisplayMatching(ask.getBounds()).workArea;
    this.folded = true;
    // The pick ends inside: Hide's main window must not take the keyboard while its overlay and the window go.
    this.keyboard.away(() => {
      this.endPicking("fold");
      this.letGo();
      this.hideAsk(ask);
      this.pill.show(pillState(this.activity), where);
    }, () => this.overlaysParked());
    this.deps.log.event("ask.window_folded", {});
  }

  /** The pill's `×`, or the small window closed: the pill goes and nothing brings the window back. */
  private closePill(): void {
    if (!this.folded) return;
    this.folded = false;
    this.keyboard.away(() => this.pill.hide());
    this.deps.log.event("ask.pill_closed", {});
  }

  /**
   * The page says what its conversation does now. While the operator folded the small window the pill says it, and a new
   * question brings the window back, without the keyboard: the operator may be typing elsewhere.
   */
  private followActivity(next: AskActivity): void {
    const before = this.activity;
    this.activity = next;
    if (!this.folded) return;
    if (next.asking !== null && next.asking !== before.asking) return this.back(false);
    this.pill.says(pillState(next));
  }

  /** The small window comes back where it was, from the pill (`focus`: the operator pressed it) or for a question. */
  private back(focus: boolean): void {
    this.folded = false;
    const ask = this.ask;
    if (!ask || ask.isDestroyed() || this.session) return this.keyboard.away(() => this.pill.hide());
    this.deps.log.event("ask.window_back", { focus });
    // It comes back with its conversation and no pick: a pick cancelled with it, read or not, is not brought back, while
    // the words typed stay in its box.
    if (this.last) this.send({ ...this.last, state: "choosing", target: null, bundle: null, preview: null, failure: null, icon: null, folded: false, picking: false });
    if (ask.isMinimized()) {
      // Windows keeps it minimized: shown again without being activated unless the operator asked for it.
      if (focus) ask.restore();
      else ask.showInactive();
    }
    ask.setOpacity(1);
    // Over the app the operator is in, as long as it waits for them, at the level it picks at (`pill.ts` says why not `floating`).
    ask.setAlwaysOnTop(true, "screen-saver");
    if (focus && !this.deps.showInactive) {
      ask.show();
      ask.focus();
    } else ask.showInactive();
    ask.moveTop();
    // Once the window has the keyboard, or not: the pill going first would hand it to Hide's main window.
    if (focus) this.pill.hide();
    else this.keyboard.away(() => this.pill.hide());
    this.pointer?.follow();
    this.deps.windowsChanged();
  }

  /**
   * The small window at the height its page asked for: where the operator put it, it stays as it grows; else while a pick
   * stands the card keeps its place beside it, and after, its top.
   */
  private fitAsk(): void {
    const ask = this.ask;
    if (!ask || ask.isDestroyed()) return;
    const area = screen.getDisplayMatching(ask.getBounds()).workArea;
    const kept = this.deps.places.of("card", placeDisplays());
    const bounds = kept ? askWindowAt(kept, workAreas(), this.askHeight) : this.session?.place ? askWindowBounds(this.session.place, area, this.askHeight) : askWindowResized(ask.getBounds(), this.askHeight, area);
    if (bounds) ask.setBounds(bounds);
  }

  /** The window, or the feature, went while it was held: nothing more follows the pointer or moves. */
  private dropHeld(): void {
    this.held?.cancel();
    this.held = null;
  }

  /** The handle was pressed: the small window follows the pointer, its card kept whole on a screen. */
  private hold(): void {
    const ask = this.ask;
    if (!ask || ask.isDestroyed() || this.held) return;
    this.held = follow({
      from: ask.getBounds(),
      cursor: () => screen.getCursorScreenPoint(),
      keep: (bounds) => windowOf(onScreen(cardOf(bounds), workAreas())),
      place: (bounds) => ask.setBounds(bounds),
    });
  }

  /** The handle was let go: where the card stands is kept, and the next question opens there. */
  private letGo(): void {
    const held = this.held;
    this.held = null;
    if (!held) return;
    const { moved, bounds } = held.end();
    if (moved) {
      const card = cardOf(bounds);
      this.deps.places.keep("card", { x: card.x, y: card.y }, placeDisplays());
      this.deps.log.event("ask.window_moved", {});
    }
    // A height the page asked for while it was held, and the room of the screen it was let go on, apply now, moved or not.
    this.fitAsk();
    const ask = this.ask;
    if (ask && !ask.isDestroyed() && this.last) {
      const room = screen.getDisplayMatching(ask.getBounds()).workArea.height;
      this.send({ ...this.last, maxHeight: Math.min(ASK_WINDOW.maxHeight, room) });
    }
    if (!moved) return;
    const session = this.session;
    if (session) {
      session.above = false;
      this.drawOverlays(session);
    }
  }

  /** Whether the small window is out on the screen, folded or not: neither hidden nor, as Windows keeps it between picks, minimized. */
  private askOut(): boolean {
    return this.ask !== null && !this.ask.isDestroyed() && this.ask.isVisible() && !this.ask.isMinimized();
  }

  /**
   * Put away, not closed: the page keeps what was typed for the next press. The keyboard goes back to the app that had
   * it: on macOS the small window is a panel that never made Hide the active app; on Windows only minimizing gives the
   * foreground back to that app (hiding leaves it with the unseen window, and letting go of it hands it to whatever
   * stands topmost, measured 2026-12-15).
   */

  /** Once every overlay a pick that ended is putting away is away: Hide hiding before then brought its main window forward (measured 2026-12-17). */
  private overlaysParked(): Promise<unknown> {
    return Promise.all(this.overlays.map((overlay) => overlay.parked));
  }

  /** The small window out of sight, the keyboard where `close` or `fold` sends it. */
  private hideAsk(ask: BrowserWindow): void {
    ask.setOpacity(0);
    if (process.platform === "win32") ask.minimize();
    else {
      ask.blur();
      ask.hide();
    }
    this.pointer?.rest();
    this.deps.windowsChanged();
  }

  /** Something the pick needs did not show: it ends, says so, and the next press makes the overlay again. */
  private failPick(reason: string): void {
    this.deps.log.event("ask.pick_failed", { reason });
    this.close("load_failed");
    this.destroyOverlays();
    const { t } = this.deps.language();
    this.deps.notify("ask-failed", t("native.ask.failedTitle"), t("native.ask.failed", { chord: this.deps.chord() }));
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
      // The pictures are still being taken while it shows; nothing of it may be in them.
      window.setContentProtection(true);
      if (process.platform === "darwin") {
        window.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true, skipTransformProcessType: true });
        // Once, some time after it first shows, macOS grows the frameless window upward by a title bar (28 DIP, measured
        // on 15.1): every outline would stand that much above what it names, and a click pick what is under the one seen.
        window.on("resize", () => {
          const { x, y, width, height } = window.getBounds();
          if (x !== display.x || y !== display.y || width !== display.width || height !== display.height) window.setBounds(display);
        });
      }
      window.webContents.setWindowOpenHandler(() => ({ action: "deny" }));
      window.webContents.on("will-navigate", (event) => event.preventDefault());
      // A page that went leaves its window, which would take every click and draw nothing: the next press makes all again.
      window.webContents.on("render-process-gone", (_event, details) => {
        if (!this.overlays.some((overlay) => overlay.window === window)) return;
        this.deps.log.event("ask.overlay_gone", { reason: details.reason });
        if (this.session) this.failPick("overlay_gone");
        else this.destroyOverlays();
      });
    } catch (error) {
      window.destroy();
      throw error;
    }
    // Read from beside the archive when packaged, where `loadFile` can reach it (`statusPage.ts`).
    const ready = window.loadFile(staticFile(this.deps.distDir, "pick.html")).then(
      () => {
        // Shown from now on, see-through and letting every mouse event through, so a press only lets it take the mouse (`overlays`).
        if (process.platform === "win32" && !window.isDestroyed()) {
          window.setIgnoreMouseEvents(true);
          window.setOpacity(0);
          window.showInactive();
        }
        return true;
      },
      (error: unknown) => {
        this.deps.log.event("ask.overlay_load_failed", loadFailureFields(error));
        return false;
      },
    );
    return { window, display, ready, parked: Promise.resolve() };
  }

  /** Draws the press on every display's overlay and shows it, without taking the keyboard; one that cannot show fails the pick. */
  private async showOverlays(session: Session): Promise<void> {
    try {
      this.make();
    } catch {
      // The overlay could not be made (again: a pick's end could not remake it either): this pick ends and says so.
      this.failPick("overlay");
      return;
    }
    const shown = await Promise.all(this.overlays.map((overlay) => overlay.ready));
    // An overlay still being put away from the pick before is put away first, then shown with this one.
    await Promise.all(this.overlays.map((overlay) => overlay.parked));
    if (this.session !== session) return;
    if (shown.includes(false) || this.overlays.some((overlay) => overlay.window.isDestroyed())) {
      this.failPick("overlay");
      return;
    }
    for (const overlay of this.overlays) {
      this.drawOverlay(overlay, session);
      if (process.platform === "win32") {
        overlay.window.setOpacity(1);
        overlay.window.setIgnoreMouseEvents(false);
        overlay.window.moveTop();
      } else overlay.window.showInactive();
    }
    this.arrived(session, "overlay");
    this.deps.log.event("ask.overlay_shown", { after_ms: Date.now() - session.capturedAt, displays: this.overlays.length });
    // Shown after the overlay, the small window stays above it.
    this.ask?.moveTop();
  }

  private drawOverlays(session: Session): void {
    for (const overlay of this.overlays) this.drawOverlay(overlay, session);
  }

  /** What one display's overlay draws: Hide's face, the windows front to back with their elements, and the picked target, in DIPs. */
  private drawOverlay(overlay: Overlay, session: Session): void {
    if (overlay.window.isDestroyed()) return;
    overlay.window.webContents.send(
      PICK_STATE_CHANNEL,
      buildOverlayState({
        session: session.id,
        display: overlay.display,
        dark: nativeTheme.shouldUseDarkColors,
        platform: process.platform,
        coords: session.coords,
        pointer: session.pointer,
        choosing: session.place === null && session.face,
        windows: session.windows ?? [],
        elementsByWindow: session.elements,
        // An early click has no window to clear yet, so nothing dims for it.
        target: session.early ? session.early.region : session.target,
        cardAbove: session.above,
        t: this.deps.language().t,
      }),
    );
  }

  /** The small window, made when there is none for `url`, away until a press. */
  private readyAsk(url: string): BrowserWindow {
    if (this.ask && (this.ask.isDestroyed() || this.askUrl !== url)) this.dropAsk();
    if (this.ask) return this.ask;
    const window = new BrowserWindow({
      ...askWindowBounds({ pointer: screen.getPrimaryDisplay().bounds, beside: null }, screen.getPrimaryDisplay().workArea),
      show: false,
      frame: false,
      // See-through around the card, whose corners, edge and shadow the page draws (`CARD_SHADOW`).
      transparent: true,
      hasShadow: false,
      // macOS would push a window whose shadow reaches under the menu bar down, and the card with it.
      enableLargerThanScreen: true,
      resizable: false,
      // Windows puts it away by minimizing it (`hideAsk`).
      minimizable: process.platform === "win32",
      maximizable: false,
      fullscreenable: false,
      skipTaskbar: true,
      // The first press on the card after another window took the keyboard is the card's, as on the mini.
      acceptFirstMouse: true,
      // On macOS a panel takes the keyboard without making the app active, so the app the operator was in is still
      // active and gets the keyboard back when the panel hides.
      ...(process.platform === "darwin" ? { type: "panel" as const } : {}),
      // Throttled when hidden, as a page is: only such a page hears that its window hid. It still follows the conversation
      // over its connection, which the pill and a question that brings it back go by.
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
      this.dropHeld();
      this.folded = false;
      this.pill.hide();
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
    return window;
  }

  /**
   * The folded small window takes the keyboard where the pointer is: unseen until its page has drawn this press
   * (`ASK_DRAWN_CHANNEL`), and letting every mouse event through to the overlay until the card unfolds.
   */
  private holdKeyboard(session: Session, url: string): void {
    // A press brings the small window back itself: the pill goes.
    this.folded = false;
    this.pill.hide();
    const ask = this.readyAsk(url);
    ask.setOpacity(0);
    // Back from minimized first: a window put on top while Windows holds it minimized comes back under the overlay,
    // where Chromium takes it for covered and its page stops drawing.
    if (ask.isMinimized()) ask.restore();
    ask.setBounds(askWindowBounds({ pointer: session.pointer, beside: null }, screen.getDisplayNearestPoint(session.pointer).workArea, this.askHeight));
    // Above the overlay while the pick is up (the overlay sits at pop-up-menu level), over a full-screen app too.
    ask.setAlwaysOnTop(true, "screen-saver");
    if (process.platform === "darwin") ask.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true, skipTransformProcessType: true });
    // Kept out of the pictures still being taken (`press`).
    ask.setContentProtection(true);
    this.pointer?.pass();
    this.sendChoosing(session);
    if (this.deps.showInactive) ask.showInactive();
    else {
      ask.show();
      ask.focus();
    }
  }

  /** The small window goes without its `closed` ending a later pick: it is no longer the small window when that fires. */
  private dropAsk(): void {
    this.dropHeld();
    // With its page gone nothing tells the pill what the conversation does, and nothing would come back from it.
    this.folded = false;
    this.pill.hide();
    const ask = this.ask;
    this.ask = null;
    this.askUrl = null;
    // What it showed, a picture and a window's text, goes with it.
    this.last = null;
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
    this.deps.notify("ask-permission", t("native.ask.permissionTitle"), t("native.ask.permission", { missing: names, chord: this.deps.chord() }));
  }
}

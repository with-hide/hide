// Ask with a hotkey, the host's side (UI_BEHAVIOR.md, Ask with a hotkey).
//
// The press opens the small window at the pointer with the keyboard in its box
// at once, and everything it reads comes in behind it: one picture of every
// display, the window list, every window's own picture, then the text of the
// window picked, each bundle saying when. Nothing is picked at the press: words
// sent before a pick go alone; the overlay stays over the screen, and a click
// picks the app it outlined there, a drag a region, each moving the small window
// there with its words. Escape closes both; `고르는 중` ends the pick and leaves
// the small window; its `앱 붙이기` while the window stands turns picking on again
// with the window where it is, and the chord then folds it (`chordPressed`).
//
//   idle -> choosing   the hotkey with nothing out, or `앱 붙이기`; Escape is held from here
//   choosing -> picked a click or a drag; the next one picks again
//   any -> idle        Escape, `고르는 중`, the chord, the small window's close, its
//                      endPicking, the switch going off, quit, or a part failing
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
import { BrowserWindow, globalShortcut, ipcMain, nativeTheme, screen, shell, systemPreferences, type Display, type IpcMainEvent, type IpcMainInvokeEvent, type NativeImage, type Rectangle } from "electron";
import type { TFunction } from "i18next";
import { ASK_ACTIVITY_CHANNEL, ASK_CARD_CHANNEL, ASK_CLOSE_CHANNEL, ASK_CONTINUE_CHANNEL, ASK_DRAWN_CHANNEL, ASK_END_PICKING_CHANNEL, ASK_FOLD_CHANNEL, ASK_GET_CHANNEL, ASK_HEIGHT_CHANNEL, ASK_LIVE_SPEECH_CHANNELS, ASK_MOVE_CHANNEL, ASK_OPEN_HIDE_CHANNEL, ASK_OPEN_PATH_CHANNEL, ASK_OPEN_SETTINGS_CHANNEL, ASK_PICK_CHANNEL, ASK_PROBE_PATHS_CHANNEL, ASK_RESIZE_CHANNEL, ASK_UPDATE_CHANNEL, PICK_POINTER_CHANNEL, PICK_STATE_CHANNEL } from "../../channel";
import { bindLiveSpeechChannels, type LiveSpeechHost } from "../liveSpeech";
import { ASK_WINDOW, readAskActivity, readAskEdge, readCardBox, type AskActivity, type AskEdge, type AskImage, type AskTarget, type AskUpdate } from "../../../../web/src/hostAsk";
import { loadFailureFields, type LogFields } from "../log";
import { staticFile } from "../statusPage";
import { AgentDesktopError, type AdRect, type AdSnapshot, type AdWindow, type AgentDesktop } from "./agentDesktop";
import { askCardSize, askWindowBeside, askWindowBounds, askWindowResized, askWindowUrl, cardAbove, cardOf, tailToward, windowOf, type AskPlace, type StandingSize } from "./askWindow";
import { buildBundle } from "./bundle";
import { captureScreens, captureWindowPictures, cropShot, iconUrl, windowImage, windowNumber, windowThumb, type ScreenShot, type WindowPictures } from "./capture";
import { CardPointer } from "./cardPointer";
import { coordsFor, type Coords } from "./coords";
import { follow, FOLLOW_MS, type Held } from "./follow";
import { dragRegion, inFrontOf, NO_WINDOW, pickable, regionWindow, targetRect, windowAt, type PickTargetState, type PickWindow, type Point } from "./pick";
import { buildOverlayState, type OverlayLook } from "./pickPage";
import type { AppNotes } from "./notes/appNotes";
import { DeskHide, type DeskPose, type DeskScreen } from "./deskHide";
import { onScreen, type AskPlaces } from "./places";
import type { MacStack } from "./stack";
import type { WindowFrames } from "./winFrames";
import type { KeepBehind } from "../keepBehind";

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
  /** Where the operator put the desk Hide, which the small window unfolds beside (`places.ts`). */
  places: AskPlaces;
  /** What is known about each app from earlier acts, which goes with the pick (`notes/`); none in tests. */
  notes?: Pick<AppNotes, "known"> | null;
  /** The daemon URL the main window loads (its token in the hash), or null while no core answers. */
  daemonUrl: () => string | null;
  language: () => { code: string; t: TFunction<"translation"> };
  /** Hide's own window forward with Hide Bot's room (`DesktopHost.openHideBot`). */
  openHide: () => void;
  /**
   * What the small window has no Views for goes to the system, as the main window's checks hand it there
   * (`DesktopHost.openExternal`, `probeLocalPaths`, `openLocalPath`): a web or mail address its conversation links, and
   * a path it names, probed for whether it is there and opened in its default app (a folder, or a file that would run,
   * shown in the file manager).
   */
  openExternal: (url: string) => void;
  probePaths: (reported: unknown) => Promise<unknown[]>;
  openPath: (reported: unknown) => void;
  /** A notice through the host's own notification path. */
  notify: (id: string, title: string, body: string) => void;
  /** The small window was hidden or closed: whether the app's last window closed is asked again (`index.ts`). */
  windowsChanged: () => void;
  /** The thread the small window shows changed (`shownThread`): the screen mini sees again whether it steps aside for it. */
  smallMoved: () => void;
  /** `dist/`, where the preloads are; the overlay page is in its `static/`. */
  distDir: string;
  /** The chord as this system writes it now, which the operator may change while the app runs. */
  chord: () => string;
  /** Under the e2e switch nothing takes the keyboard. */
  showInactive: boolean;
  /** On macOS a press on the small window, the desk Hide or the overlay never brings Hide in front (`keepBehind.ts`). */
  keepBehind: KeepBehind;
  /** A right press on the desk Hide: the tray's menu of Hide & Peek, at the pointer. */
  menu: () => void;
  /** Where the tray's item stands, which the small window and the cards open under while the desk Hide is off; null where the system does not say. */
  trayAnchor: () => Rectangle | null;
  /** What goes on, as the desk Hide's pose says it, for the tray's dot and status; told on each change, the desk Hide shown or not. */
  said: (pose: DeskPose, doing: string | null) => void;
  /** Shared on-device live-speech helper controller for dictation inside the small window. */
  liveSpeech?: LiveSpeechHost;
};

/** Whether `url` is on `origin`; an address that does not parse is not. */
function onOrigin(url: string, origin: string): boolean {
  try {
    return new URL(url).origin === origin;
  } catch {
    return false;
  }
}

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
  /** Each window's own picture, taken from the press, for a window pick. */
  pictures: Coming<WindowPictures | null>;
  /** Each window's app icon, once the pictures are in. */
  /** Each window's app icon as the system gave it, or as the small window draws it once that was asked for (`iconOf`); null while macOS is asked for it. */
  icons: Map<number, NativeImage | string | null>;
  /** Windows' visible frames, asked for once the list is in; macOS's bounds are the frames. */
  frames: Promise<Map<string, AdRect>> | null;
  displays: AdRect[];
  /** What is picked; null while the operator still chooses. */
  target: Target | null;
  /** The window under the pointer, as the overlay last told it; null over none. */
  under: string | null;
  /** What the pointer's label shows of each window it was over, by window id (`look`). */
  looks: Map<string, OverlayLook>;
  /** Hide's face may show: on macOS once the screen's picture has begun (`FACE_AFTER_CAPTURE_MS`), at once on Windows. */
  face: boolean;
  /** A drag is under way: the card folds so nothing of it covers what is dragged over. */
  dragging: boolean;
  /** Where the card stands for this pick; null while it has not unfolded. */
  place: AskPlace | null;
  /** The press came while the small window stood open: it stays where it is, its card as it was, until a click or a drag picks. */
  stays: boolean;
  /** Whether it opened above what was picked; a card keeps its side as it grows. */
  above: boolean;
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
  /** When the screen stood as the list and the pictures show it: the press, or the last time picking found it changed (`restack`). */
  seenAt: number;
  /** Reads the window list again while picking is on (`restack`). */
  restacking: NodeJS.Timeout | undefined;
  /** A read of the list again is under way. */
  relisting: boolean;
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
/** The height of a window's picture in the pointer's label, in pixels: twice what `pick.css` draws it at (`--pick-picture-height`). */
const LOOK_PICTURE_PIXELS = 56;
/**
 * macOS: the face shows this long after the screen's capture began, since the newest systems picture the overlay too.
 * With the overlay's own exclusion from captures off (macOS 15.1, a busy machine), a face shown at once was in 6 of 6
 * pictures, one 20 ms later in 2 of 12, and one 40 ms later in none of 12.
 */
const FACE_AFTER_CAPTURE_MS = 40;
/**
 * How often picking reads the window list again, so the label, the ring and a pick follow what the screen shows now
 * (operator, 2026-12-17: switched to another app with ⌘Tab, the label still named the one in front at the press).
 * Electron says nothing when the front app changes, so this light read is the sign: macOS's list takes about 0.03 s,
 * Windows' (agent-desktop's) about 0.5 s, read less often. Pictures are taken again only when it changed.
 */
const restackMs = (): number => (process.platform === "darwin" ? 600 : 1_500);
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
const workAreas = () => screen.getAllDisplays().map((display) => display.workArea);

export class AskHost {
  private session: Session | null = null;
  /** Bumped by every end of a pick, so work for an earlier one stops (see the top of this file). */
  private generation = 0;
  private ask: BrowserWindow | null = null;
  private pointer: CardPointer | null = null;
  /** The height the small window's page last asked for its card: kept here, never read back from the window, whose size a scaled display rounds. */
  private askHeight: number = ASK_WINDOW.initialHeight;
  /** The card's size the operator chose by its edges, kept per displays (`places.ts`); null while it follows what it holds. */
  private chosen: { width: number; height: number } | null = null;
  /** A press on one of the card's edges sizes the window while it is held. */
  private sizing: { timer: NodeJS.Timeout; tick: () => void } | null = null;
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
  /** The desk thread the small window's page shows, as it last said (`AskActivity.thread`). */
  private thread: number | null = null;
  /** Whether a conversation is chosen in the small window, drawn or not (`AskActivity.talking`): the chosen height stands meanwhile. */
  private talking = false;
  /** The conversation the desk Hide's pose speaks of, as the page last said (`AskActivity.about`). */
  private about: number | null = null;
  /** `shownThread` as `smallMoved` last told it. */
  private toldThread: number | null = null;
  private watchingDisplays = false;
  /** Ends a press that never became ready (`READY_DEADLINE_MS`). */
  private late: NodeJS.Timeout | undefined;
  /** macOS asks for its permissions once per launch, at the first press that lacks them (D6). */
  private asked = false;
  /** The small window held by its handle: it follows the pointer until let go. */
  private held: Held | null = null;
  /** The desk Hide, which the small window unfolds beside and folds into, sitting on the screen while the switch is on. */
  private readonly desk: DeskHide;
  /** A pick ended by `고르는 중` while its target was still read: that read still ends in the small window's chip. */
  private finishing: Session | null = null;

  constructor(private readonly deps: AskHostDeps) {
    this.desk = new DeskHide({ distDir: deps.distDir, places: deps.places, log: deps.log, t: () => deps.language().t, toggle: () => this.toggle(), moved: () => this.fitAsk(), keepBehind: deps.keepBehind, menu: deps.menu, said: deps.said });
    ipcMain.on(ASK_MOVE_CHANNEL, (event, phase: unknown) => {
      if (!this.fromAsk(event)) return;
      if (phase === "start") this.hold();
      else if (phase === "end") this.letGo();
    });
    ipcMain.on(ASK_RESIZE_CHANNEL, (event, phase: unknown, value: unknown) => {
      const edge = readAskEdge(value);
      if (!this.fromAsk(event) || !edge) return;
      if (phase === "start") this.startSizing(edge);
      else if (phase === "end") this.endSizing();
    });
    ipcMain.on(ASK_ACTIVITY_CHANNEL, (event, value: unknown) => {
      const activity = readAskActivity(value);
      if (this.fromAsk(event) && activity) this.followActivity(activity);
    });
    ipcMain.handle(ASK_PROBE_PATHS_CHANNEL, async (event, reported: unknown) => {
      if (!this.fromAsk(event)) return [];
      return this.deps.probePaths(reported);
    });
    ipcMain.on(ASK_OPEN_PATH_CHANNEL, (event, reported: unknown) => {
      if (this.fromAsk(event)) this.deps.openPath(reported);
    });
    if (deps.liveSpeech) {
      bindLiveSpeechChannels(ASK_LIVE_SPEECH_CHANNELS, (event) => (this.fromAsk(event) ? event.sender : null), deps.liveSpeech);
    }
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
    ipcMain.on(ASK_END_PICKING_CHANNEL, (event) => {
      if (this.fromAsk(event)) this.endPicking("sent");
    });
    ipcMain.on(ASK_PICK_CHANNEL, (event) => {
      if (!this.fromAsk(event)) return;
      if (this.session) this.endPicking("button");
      else void this.press();
    });
    ipcMain.on(ASK_CLOSE_CHANNEL, (event) => {
      if (this.fromAsk(event)) this.close("page");
    });
    ipcMain.on(ASK_FOLD_CHANNEL, (event) => {
      if (this.fromAsk(event)) this.fold();
    });
    // Hide's own window opens: a pick still up ends, since its overlay would take every press on that window, and the
    // keyboard is Hide's own window's from now on, so the small window folds into the desk Hide (`otherWindowFocused`).
    ipcMain.on(ASK_OPEN_HIDE_CHANNEL, (event) => {
      if (!this.fromAsk(event)) return;
      this.endPicking("open");
      this.deps.openHide();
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
      this.pointer?.card(card);
    });
    ipcMain.on(ASK_HEIGHT_CHANNEL, (event, height: unknown) => {
      if (!this.fromAsk(event) || !this.ask) return;
      const area = screen.getDisplayMatching(this.ask.getBounds()).workArea;
      const resized = askWindowResized(this.ask.getBounds(), height, area);
      if (!resized) return;
      this.askHeight = height as number;
      // A height the operator chose stands while a conversation does, whatever it holds; it scrolls inside.
      if (this.standing()?.height != null) return;
      // A window the operator holds is where the pointer puts it, and takes this height once let go (`letGo`).
      if (!this.held) this.fitAsk();
    });
    ipcMain.on(PICK_POINTER_CHANNEL, (event, kind: unknown, x: unknown, y: unknown, x2: unknown, y2: unknown) => {
      const from = this.overlays.find((overlay) => overlay.window.webContents === event.sender);
      if (from && kind === "cleared") return void this.cleared.get(from)?.();
      if (!from || !this.session) return;
      if (![x, y].every((n) => typeof n === "number" && Number.isFinite(n))) return;
      const at = { x: x as number, y: y as number };
      // A click names the window under it as the overlay found it, or null, and the pointer's moves each window it comes over.
      const id = (value: unknown) => (typeof value === "string" ? value : null);
      if (kind === "outline") this.over(this.session, id(x2));
      else if (kind === "click") this.clicked(at, id(x2));
      else if (kind === "drag") this.dragging();
      else if (kind === "region" && [x2, y2].every((n) => typeof n === "number" && Number.isFinite(n))) this.dragged(at, { x: x2 as number, y: y2 as number });
    });
  }

  /** Whether `window` is one of the pick's own: the overlay always, the small window while it is away (`index.ts`, the last window's close). */
  owns(window: BrowserWindow): boolean {
    if (this.overlays.some((overlay) => overlay.window === window) || this.desk.owns(window)) return true;
    return window === this.ask && !this.askOut();
  }

  /** Whether `window` is the small window or the desk Hide, which stand beside what was asked over and a background press goes through (`ActHostDeps.seeThrough`). */
  isSmall(window: BrowserWindow): boolean {
    return window === this.ask || this.desk.owns(window);
  }

  /**
   * The ids of Hide's windows a person sees as Hide (the main window, the screen mini), in the list's terms: the
   * capturer's window number, which is the list's on macOS (CoreGraphics) and on Windows (the handle). The overlay, the
   * small window and the desk Hide are left out: the pointer is never over them where a pick is made.
   */
  private shownAsHide(): Set<string> {
    const ids = new Set<string>();
    for (const window of BrowserWindow.getAllWindows()) {
      if (window.isDestroyed() || window === this.ask || this.desk.owns(window) || this.overlays.some((overlay) => overlay.window === window)) continue;
      const number = /^window:(\d+):/.exec(window.getMediaSourceId())?.[1];
      if (number) ids.add(`w-${number}`);
    }
    return ids;
  }

  /** Windows keeps one click-through window per display between picks. During a pick it takes the mouse. */
  passesMouse(window: AdWindow): boolean {
    return process.platform === "win32" && !this.session && window.pid === process.pid &&
      this.overlays.some(({ window: overlay }) => !overlay.isDestroyed() && window.id === `w-${overlay.getNativeWindowHandle().readBigUInt64LE()}`);
  }

  /**
   * The chord: while the small window is out or a pick is up, it hides in one press whatever stands in it (a pick, the
   * list of past conversations), folding into the desk Hide with the work going on (operator decision, 2026-12-18);
   * else a press (`press`), which brings it back with its conversation.
   */
  chordPressed(): void {
    if (this.session || this.askOut()) return this.fold();
    void this.press();
  }

  /**
   * A press: the chord with nothing out, and `앱 붙이기`. A press while a pick is up is ignored; one while the small window
   * stands open turns picking on with the window where it is and its conversation and words as they are.
   */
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
    // A read an earlier pick left to finish is the earlier pick's: it no longer reaches the chip.
    if (this.finishing) {
      this.finishing = null;
      this.deps.reader.cancel();
    }
    const capturedAt = Date.now();
    const coords = coordsFor(process.platform, screen);
    const displays = screen.getAllDisplays();
    const none = coming<null>(Promise.resolve(null));
    const session: Session = {
      id: `ask-${capturedAt}-${(sessions += 1)}`, generation: this.generation, capturedAt, coords, pointer: screen.getCursorScreenPoint(),
      windows: null, listed: new Map(), shots: none, pictures: none, icons: new Map(), frames: null, displays: displays.map((display) => coords.toNative(display.bounds)),
      target: null, under: null, looks: new Map(), face: false, dragging: false, place: null, stays: false, above: false, pick: 0, turn: 0, seen: false, early: null, unseen: null, awaiting: new Set(["overlay", "page"]), reads: new Map(), seenAt: capturedAt, restacking: undefined, relisting: false,
    };
    session.stays = this.askOut();
    this.session = session;
    this.desk.picks(true);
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
      // An earlier press's card still in front goes first, so it is neither in the picture nor in the operator's way, unless
      // the press turns picking on in it, which keeps it where it stands, unblinking.
      if (this.askOut() && !session.stays) {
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
    const all = pickable(listed, process.pid, this.shownAsHide());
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
    // From here on picking follows the screen: the list is read again, and what changed is taken again (`restack`).
    clearInterval(session.restacking);
    session.restacking = setInterval(() => void this.restack(session), restackMs());
  }

  /**
   * While picking is on, the window list read again: when another app came in front, or a window opened, closed or
   * moved, the overlay is drawn from the new list and the screen's and the windows' pictures are taken again, so the
   * label, the ring and a pick show what is on the screen now. Nothing is taken while the list stays as it was, while a
   * drag runs, or while a pick is still read (the reader reads it). On macOS the overlay draws nothing for the moment the
   * screen's picture begins, as at the press (`FACE_AFTER_CAPTURE_MS`), since the newest macOS pictures a window that
   * asked to be left out; elsewhere it is left out.
   */
  private async restack(session: Session): Promise<void> {
    const current = () => this.session === session && session.generation === this.generation;
    if (!current() || session.relisting || session.dragging || !session.windows || !session.seen) return;
    if (this.last?.session === session.id && this.last.state === "reading") return;
    session.relisting = true;
    let listed: AdWindow[];
    try {
      listed = await (this.deps.stack ? this.deps.stack.windows() : this.deps.reader.listWindows());
    } catch {
      // A read again that fails leaves the press's list standing; the next one tries again.
      session.relisting = false;
      return;
    }
    if (!current() || session.dragging) {
      session.relisting = false;
      return;
    }
    const windows = pickable(listed, process.pid, this.shownAsHide()).slice(0, MAX_WINDOWS);
    const said = (all: readonly PickWindow[]) => JSON.stringify(all.map(({ id, bounds }) => [id, bounds]));
    if (said(windows) === said(session.windows)) {
      session.relisting = false;
      return;
    }
    const at = Date.now();
    this.deps.log.event("ask.restacked", { windows: windows.length, after_ms: at - session.capturedAt });
    session.windows = windows;
    session.listed = new Map(windows.map((window) => [window.id, window.bounds]));
    session.seenAt = at;
    // What was read of a window is of the screen before; what the label showed of each is taken again as it comes.
    session.reads.clear();
    session.looks.clear();
    const { target } = session;
    const still = target && windows.find((window) => window.id === target.window.id);
    if (target && still) session.target = { ...target, window: still };
    if (this.deps.frames) {
      session.frames = this.deps.frames.read(windows.map((window) => window.id));
      void session.frames.then((map) => this.applyFrames(session, map));
    }
    const displays = screen.getAllDisplays();
    if (process.platform === "darwin") {
      session.face = false;
      this.drawOverlays(session);
      await wait(FACE_AFTER_CAPTURE_MS);
      if (!current()) return;
    }
    session.shots = coming(captureScreens(displays).catch(() => null));
    if (process.platform === "darwin") {
      await wait(FACE_AFTER_CAPTURE_MS);
      if (!current()) return;
      session.face = true;
    }
    session.pictures = coming(captureWindowPictures().catch(() => null).then((taken) => this.keepPictures(session, taken)));
    void session.shots.promise.then(() => current() && this.pictured(session, "region"));
    void session.pictures.promise.then(() => current() && this.pictured(session, "window"));
    if (session.under !== null) this.over(session, session.windows.some((window) => window.id === session.under) ? session.under : null);
    this.drawOverlays(session);
    await Promise.all([session.shots.promise, session.pictures.promise]);
    session.relisting = false;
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
    if (target?.kind === "region") session.target = { ...target, window: regionWindow(session.windows, target.region) };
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
    // The size the operator gave the small window on these displays, if any.
    this.chosen = this.deps.places.sizeOf(screen.getAllDisplays().map(({ bounds, scaleFactor }) => ({ bounds, scaleFactor })));
    // The desk Hide sits on the screen while the switch is on, whatever else could be made.
    this.desk.show();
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
        // Where the operator put the desk Hide was of the displays before: it sits at the bottom right again.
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
    this.desk.hide();
  }

  /** The switch went off: the pick, the overlay and the small window go, so nothing of the feature is left on the machine. */
  turnOff(): void {
    this.cool();
    this.dropHeld();
    this.desk.destroy();
    this.dropAsk();
    this.deps.windowsChanged();
    this.moved();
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
    this.desk.destroy();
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

  /**
   * The press opens the card at once, the keyboard in its box, at the pointer (or where the operator put it), with nothing
   * picked: words sent now go alone, and a click picks an app or a drag a region (operator decisions of 2026-12-17).
   */
  private openAtPress(session: Session): void {
    // Open already, it stays as it stands: the press turns picking on in it.
    if (session.stays) session.place = { pointer: session.pointer, beside: null };
    else this.stand(session, { pointer: session.pointer, beside: null });
    this.pointer?.follow();
    this.sendChoosing(session);
  }

  /**
   * A click picks the app whose window the overlay outlined under it, by the id it names: the
   * page tests the point against what it drew, in DIPs, and testing it again
   * here in native units could land on a neighbour at an edge (125 %, 150 %).
   * Before the window list is in nothing is outlined: the input opens at the
   * click and its window is decided later (`settle`); a click on no window (the desktop) picks nothing. Every click is a pick of its own, on what is picked already
   * too: its picture may have been left out with `✕`, or a send may wait on it. What was read of its window stands.
   */
  private clicked(at: Point, windowId: string | null): void {
    const session = this.session!;
    if (!session.windows) {
      const before = session.early ?? { region: session.target?.kind === "region" ? session.target : null, place: session.place };
      this.nextPick(session);
      session.early = { ...before, at };
      return this.retarget(session, { kind: "window", window: NO_WINDOW }, at);
    }
    const window = session.windows.find((candidate) => candidate.id === windowId);
    if (!window) return;
    this.nextPick(session);
    // Before Windows' visible frames are in, the list's bounds reach past what shows: a window clicked then is taken at
    // once and decided again by its point once they come (`settle`).
    if (!session.seen) session.unseen = at;
    this.retarget(session, { kind: "window", window }, at);
  }

  /** A click, or a drag's start: the operator left the pick before it, and what waited on that one ends. */
  private nextPick(session: Session): void {
    session.pick += 1;
    session.turn += 1;
    session.early = null;
    session.unseen = null;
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
    this.retarget(session, { kind: "region", window: session.seen ? regionWindow(session.windows!, region) : NO_WINDOW, region }, to);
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
    session.stays = false;
    const ask = this.ask;
    if (!ask || ask.isDestroyed()) return;
    // It unfolds beside the desk Hide, whatever is picked (Doop page `Hide & Peek 책상 위 Hide · 시나리오 (12-17)`); with no
    // desk Hide (its window could not be made), beside the pick.
    const display = place.beside ? screen.getDisplayMatching(place.beside) : screen.getDisplayNearestPoint(place.pointer);
    const bounds = this.besideHide() ?? askWindowBounds(place, display.workArea, this.askHeight);
    session.above = cardAbove(bounds, place.beside);
    if (!this.held) ask.setBounds(bounds);
  }

  /** Starts reading a window's text once per pick. */
  private readWindow(session: Session, window: PickWindow): Promise<WindowRead> {
    const known = session.reads.get(window.id);
    if (known) return known;
    const read = this.deps.reader.snapshot(window.id).then(
      (snapshot): WindowRead => ({ snapshot, failure: null, readAt: Date.now() }),
      (error: unknown): WindowRead => ({ snapshot: null, failure: error instanceof AgentDesktopError ? error : new AgentDesktopError("read", String(error)), readAt: Date.now() }),
    );
    session.reads.set(window.id, read);
    void read.then((result) => {
      if (this.session !== session || session.generation !== this.generation || result.snapshot) return;
      // A failed read is logged here, once per window and pick, by its fixed code.
      this.deps.log.event("ask.read_failed", { reason: result.failure!.reason, code: loggedCode(result.failure!.code) });
    });
    return read;
  }

  /** The chip's words for a target, before anything of it is read. */
  private chip(target: Target): AskTarget {
    const { app_name: app, title } = target.window;
    return { kind: target.kind, app, title };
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

  /**
   * The pointer came over a window, or off every window: the label shows that window's picture and its app's icon, once
   * each is in. macOS gives an app's icon only when asked, once a press per window, and the pictures come about 1.5 s
   * after the press (measured 2026-12-17): until then the label shows what is in.
   */
  private over(session: Session, id: string | null): void {
    session.under = id;
    const window = id === null ? undefined : session.windows?.find((one) => one.id === id);
    if (!window) return;
    this.look(session, window);
    void this.askIcon(session, window);
  }

  /** The label's look of `window` as it stands now; the overlay is drawn again when it changed. */
  private look(session: Session, window: PickWindow): void {
    const had = session.looks.get(window.id);
    const picture = had?.picture ?? windowThumb(session.pictures.value ?? null, { id: window.id, bounds: session.listed.get(window.id) }, window.bounds, this.pixelsPerUnit(session, window.bounds), LOOK_PICTURE_PIXELS);
    const icon = had?.icon ?? this.iconOf(session, window);
    if (had && had.picture === picture && had.icon === icon) return;
    session.looks.set(window.id, { picture, icon });
    this.drawOverlays(session);
  }

  /** The displays' pictures came in, or the windows', or an app's icon: the label shows them, a pick still being read shows its own, and one read already gets its app's icon. */
  private pictured(session: Session, of: "region" | "window"): void {
    const under = of === "window" && session.under !== null ? session.windows?.find((one) => one.id === session.under) : undefined;
    if (under) this.look(session, under);
    const { target } = session;
    if (!target || this.last?.session !== session.id) return;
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
    // A pick that Escape or `앱 붙이기` ended while this read ran still gets what it read (`finishing`).
    const current = () => session.turn === turn && ((this.session === session && session.generation === this.generation) || this.finishing === session);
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
      capturedAt: session.seenAt,
      readAt: read.readAt,
      window,
      frame: process.platform === "win32" && !bare && !frame ? "approximate" : "visible",
      snapshot: read.snapshot ?? { app: target.window.app_name, snapshot_id: "", complete: false, tree: { role: "window" } },
      displays: session.displays,
      inFront: inFrontOf(session.windows, target.window.id),
      region: target.kind === "region" ? target.region : undefined,
      image,
      imageState: image ? "captured" : (target.kind === "region" ? session.shots.value : session.pictures.value) === null && process.platform === "darwin" ? "permission" : "failed",
      textState: read.snapshot ? "read" : "unavailable",
    });
    // After the region filter, nothing of the pick may be left (a region of empty desktop): that says nothing either.
    if (bundle.pieces.length === 0 && bundle.elements.length === 0 && !bundle.focus && !bundle.image) {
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
    if (target.kind === "region") return session.shots.value ? cropShot(session.shots.value, session.coords.toDip(target.region), session.coords, session.seenAt) : null;
    return windowImage(session.pictures.value ?? null, { id: window.id, bounds: session.listed.get(window.id) }, window.bounds, this.pixelsPerUnit(session, window.bounds), session.seenAt);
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
    const target = session.target;
    const window = target && windows.find((candidate) => candidate.id === target.window.id);
    if (target && window) session.target = { ...target, window };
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
    this.send({ session: session.id, pick: session.pick, picking: this.session === session, folded: session.place === null || session.dragging, maxHeight: Math.min(ASK_WINDOW.maxHeight, room), tail: null, height: null, icon: null, preview: null, bundle: null, failure: null, ...state });
  }

  private send(given: AskUpdate): void {
    const update = { ...given, tail: this.tail(), height: this.standing()?.height ?? null };
    this.last = update;
    if (this.ask && !this.ask.isDestroyed()) this.ask.webContents.send(ASK_UPDATE_CHANNEL, update);
    this.moved();
  }

  /**
   * The pick is over: its reads stop, the overlay is put away for the next
   * pick (`park`), Escape is released, and the small window stays for the
   * answer (`sent`) or goes too (`close`).
   */
  private endPicking(why: "sent" | "escape" | "button" | "page" | "fold" | "open" | "settings" | "closed" | "failed" | "load_failed" | "page_gone" | "displays"): void {
    const session = this.session;
    this.session = null;
    clearTimeout(this.late);
    this.generation += 1;
    // `고르는 중` ends only the picking: the small window stays, and a target still read keeps its read, which ends in the
    // chip as it would have (`finishing`). One whose window is not known yet is let go, since only the pick could decide it.
    const reading = this.last?.session === session?.id && this.last?.state === "reading";
    const keep = why === "button" && session !== null && reading && session.windows !== null && session.target !== null && (session.target.window !== NO_WINDOW || session.seen);
    this.finishing = keep ? session : null;
    if (!keep) this.deps.reader.cancel();
    this.deps.stack?.cancel();
    if (!keep) this.deps.frames?.cancel();
    this.releaseEscape();
    this.desk.picks(false);
    if (!session) return;
    clearInterval(session.restacking);
    for (const overlay of this.overlays) this.park(overlay);
    this.deps.log.event("ask.pick_ended", { why, after_ms: Date.now() - session.capturedAt });
    if (this.last?.session === session.id) {
      const dropped = reading && !keep && why === "button";
      this.send(dropped ? { ...this.last, picking: false, state: "choosing", target: null, preview: null, icon: null } : { ...this.last, picking: false });
    }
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
   * The small window folds into the desk Hide (`×`, Esc, or a part of it failing): the pick ends with it, and the
   * conversation goes on, which Hide's pose and a press on it bring back.
   */
  private close(why: "escape" | "page" | "load_failed" | "page_gone" | "displays"): void {
    this.endPicking(why);
    this.letGo();
    if (this.askOut()) this.hideAsk(this.ask!);
  }

  /** The operator folded the small window (`–`, Esc in it, the chord while it is out): it folds into the desk Hide. */
  private fold(): void {
    this.endPicking("fold");
    this.letGo();
    if (!this.askOut()) return;
    this.hideAsk(this.ask!);
    this.deps.log.event("ask.window_folded", {});
  }

  /**
   * A press on the desk Hide, or its bubble's `보기`: the small window folds into it when it is out, else unfolds beside it
   * with the conversation Hide's pose speaks of (the one that asks or answered, `about`, review S1), or the one it showed,
   * or opens as the chord does when no conversation stood in it yet.
   */
  private toggle(): void {
    if (this.askOut()) return this.fold();
    if (this.ask && !this.ask.isDestroyed() && this.last && !this.session) {
      if (this.about !== null && this.about !== this.thread) this.ask.webContents.send(ASK_CONTINUE_CHANNEL, this.about);
      return this.back(true);
    }
    void this.press();
  }

  /** The page says what its conversation does now, which the desk Hide shows by its pose and the bubble over it. */
  private followActivity(next: AskActivity): void {
    this.desk.follow(next);
    const was = this.talking;
    this.thread = next.thread;
    this.about = next.about;
    this.talking = next.talking;
    // A conversation was chosen in the window, or left for a new one: the height the operator chose stands, or goes.
    if (was !== next.talking && this.chosen) {
      this.fitAsk();
      if (this.last) this.send(this.last);
    }
    this.moved();
  }

  /**
   * The size the small window stands at, as the operator chose it by its edges: its height while a conversation is chosen
   * in it (its list or a switch to another drawing nothing meanwhile), and one with nothing in it yet fits what it holds at the chosen width, growing to that height with its first
   * words (operator, 2026-12-18: a new conversation stood tall and empty); null with no size chosen.
   */
  private standing(): StandingSize | null {
    return this.chosen && { width: this.chosen.width, height: this.talking ? this.chosen.height : null };
  }

  /**
   * The desk thread whose conversation the small window shows now: out on the screen with its card unfolded; null while it
   * is folded into the desk Hide, hidden, minimized, picking with its card folded, or shows none. A question of that
   * thread stands in it alone, so the screen mini steps aside meanwhile (`MiniWindow`; operator, 2026-12-18: one
   * question, one window).
   */
  shownThread(): number | null {
    return this.askOut() && this.last !== null && !this.last.folded ? this.thread : null;
  }

  /** Tells `smallMoved` when `shownThread` changed, at every change of the small window or what its page shows. */
  private moved(): void {
    const now = this.shownThread();
    if (now === this.toldThread) return;
    this.toldThread = now;
    this.deps.smallMoved();
  }

  /**
   * What the screen mini pops out over: the small window while it is out beside the desk Hide, else Hide itself; null with
   * neither on the screen.
   */
  miniAnchor(): Rectangle | null {
    const spot = this.spot();
    if (!spot) return null;
    return this.askOut() ? cardOf(this.ask!.getBounds()) : spot;
  }

  /**
   * What the small window and the cards stand beside: the desk Hide (where a docked one peeks out), or the tray's item
   * while the operator took Hide off the screen (Doop ⑧) or its window could not be made again, else the work area's
   * corner the tray stands in; null while Hide & Peek is off, and while the desk Hide is being made.
   */
  private spot(): Rectangle | null {
    if (!this.warmed) return null;
    // Hide stands where it was put; once its window could not be made again (`DeskHide.gaveUp`), what stood beside it
    // opens under the tray, as with Hide off the screen.
    if (this.desk.enabled && !this.desk.gaveUp) return this.desk.spot();
    const tray = this.deps.trayAnchor();
    if (tray) return tray;
    const area = screen.getPrimaryDisplay().workArea;
    const y = process.platform === "darwin" ? area.y - 1 : area.y + area.height;
    return { x: area.x + area.width - 1, y, width: 1, height: 1 };
  }

  /** Whether the desk Hide sits on the screen (the tray's `화면 위에 Hide 보이기`). */
  get deskShown(): boolean {
    return this.desk.enabled;
  }

  /** The tray's `화면 위에 Hide 보이기`: Hide sits on the screen again, or goes, what stood beside it moving with it. */
  setDeskShown(on: boolean): void {
    this.desk.setEnabled(on);
    this.fitAsk();
  }

  /** The tray's `작은 창 열기`: the small window unfolds beside Hide, or opens as the chord does when no conversation stood in it yet. */
  openSmall(): void {
    if (!this.askOut()) this.toggle();
  }

  /** What the screen mini shows now, which the desk Hide's pose follows; its card stands over Hide meanwhile. */
  screenShown(shown: DeskScreen): void {
    this.desk.screen(shown, shown !== "idle");
  }

  /**
   * One of Hide's other windows took the keyboard, the main window brought up most of all: the small window folds into
   * the desk Hide, which stays where it is (operator, 2026-12-18: the small window came up and went with Hide's main
   * window; with Hide in front it should step aside, and with Hide hidden or behind stay as it was left).
   */
  otherWindowFocused(): void {
    if (this.askOut()) this.fold();
  }

  /**
   * An app-menu command while the small window holds the keyboard: its close (`close_tab`, `close_pane`: ⌘W, Ctrl+W, and
   * with ⇧) folds it as the chord does, whatever stands in it, and goes no further, so it never closes a tab of Hide's main
   * window (operator, 2026-12-18); whether it took the command.
   */
  menuCommand(id: string): boolean {
    const ask = this.ask;
    if (!ask || ask.isDestroyed() || !ask.isFocused() || (id !== "close_tab" && id !== "close_pane")) return false;
    this.fold();
    return true;
  }

  /**
   * `작은 창에서 이어가기` on a Hide & Peek conversation in Hide's window: the small window shows that conversation and
   * unfolds beside the desk Hide with the keyboard, or, never opened yet, opens as the chord does.
   */
  continueIn(thread: number): void {
    const ask = this.ask;
    if (!ask || ask.isDestroyed()) return;
    this.deps.log.event("ask.continue", { thread });
    ask.webContents.send(ASK_CONTINUE_CHANNEL, thread);
    if (!this.askOut()) this.toggle();
  }

  /** `작은 창에서 보기` on a card over the desk Hide: the small window unfolds beside it with the keyboard. */
  unfoldBesideHide(): void {
    if (!this.askOut()) this.toggle();
  }

  /** The small window unfolds beside the desk Hide with its conversation and no pick, with the keyboard when `focus`. */
  private back(focus: boolean): void {
    const ask = this.ask;
    if (!ask || ask.isDestroyed() || this.session) return;
    this.deps.log.event("ask.window_back", { focus });
    this.desk.opened(true);
    const beside = this.besideHide();
    if (beside) ask.setBounds(beside);
    // It comes back with its conversation and no pick: a pick cancelled with it, read or not, is not brought back, while
    // the words typed stay in its box.
    if (this.last) this.send({ ...this.last, state: "choosing", target: null, bundle: null, preview: null, failure: null, icon: null, folded: false, picking: false });
    if (ask.isMinimized()) {
      // Windows keeps it minimized: shown again without being activated unless the operator asked for it.
      if (focus) ask.restore();
      else ask.showInactive();
    }
    ask.setOpacity(1);
    // Over the app the operator is in, at the level it picks at (shown at `floating`, Windows left a window of it under
    // Hide's own window, where no press reached it, measured 2026-12-16).
    ask.setAlwaysOnTop(true, "screen-saver");
    // In the Space the operator is in, a full-screen app's included: macOS would show it in the one its last pick ended in
    // (`endPicking`), out of sight. In every Space only while it shows, so it stays in this one after.
    const mac = process.platform === "darwin";
    if (mac) ask.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true, skipTransformProcessType: true });
    if (focus && !this.deps.showInactive) {
      ask.show();
      ask.focus();
    } else ask.showInactive();
    ask.moveTop();
    if (mac) ask.setVisibleOnAllWorkspaces(false, { visibleOnFullScreen: true, skipTransformProcessType: true });
    this.pointer?.follow();
    this.deps.windowsChanged();
    this.moved();
  }

  /** The small window beside the desk Hide (or the tray) at the height its page asked for; null with neither on the screen. */
  private besideHide(): Rectangle | null {
    const spot = this.spot();
    return spot ? askWindowBeside(spot, screen.getDisplayMatching(spot).workArea, this.askHeight, this.standing()) : null;
  }

  /** Where the desk Hide stands from the small window's card, which the card's tail points at; none under the tray. */
  private tail(): AskUpdate["tail"] {
    const body = this.desk.enabled ? this.desk.spot() : null;
    const ask = this.ask;
    return body && ask && !ask.isDestroyed() ? tailToward(cardOf(ask.getBounds()), body) : null;
  }

  /**
   * The small window at the height its page asked for: beside the desk Hide, growing away from it; with no desk Hide,
   * where it stands, its top kept.
   */
  private fitAsk(): void {
    const ask = this.ask;
    if (!ask || ask.isDestroyed() || this.held) return;
    const area = screen.getDisplayMatching(ask.getBounds()).workArea;
    const bounds = this.besideHide() ?? askWindowResized(ask.getBounds(), this.askHeight, area, this.standing());
    if (bounds) ask.setBounds(bounds);
  }

  /** The window, or the feature, went while it was held: nothing more follows the pointer or moves. */
  private dropHeld(): void {
    this.held?.cancel();
    this.held = null;
    if (this.sizing) clearInterval(this.sizing.timer);
    this.sizing = null;
  }

  /**
   * A press on one of the card's outer edges or its corner: the card grows or shrinks with the pointer from the size it
   * had (the left edge its width, the top or bottom edge its height), within `ASK_WINDOW`'s widths and the work area's
   * height, and stands beside the desk Hide as it does (operator, 2026-12-18).
   */
  private startSizing(edge: AskEdge): void {
    const ask = this.ask;
    if (!ask || ask.isDestroyed() || this.held || this.sizing) return;
    const from = cardOf(ask.getBounds());
    const start = screen.getCursorScreenPoint();
    const area = screen.getDisplayMatching(ask.getBounds()).workArea;
    const tick = () => {
      const at = screen.getCursorScreenPoint();
      const [dx, dy] = [at.x - start.x, at.y - start.y];
      const width = edge.endsWith("left") ? from.width - dx : from.width;
      const height = edge.startsWith("top") ? from.height - dy : edge.startsWith("bottom") ? from.height + dy : from.height;
      const next = askCardSize({ width, height }, area);
      if (next.width === this.chosen?.width && next.height === this.chosen.height) return;
      this.chosen = next;
      this.fitAsk();
      if (this.last) this.send(this.last);
    };
    this.sizing = { timer: setInterval(tick, FOLLOW_MS), tick };
  }

  /** The edge was let go: the size it stands at is kept, and the small window opens at it from now on. */
  private endSizing(): void {
    const sizing = this.sizing;
    if (!sizing) return;
    clearInterval(sizing.timer);
    sizing.tick();
    this.sizing = null;
    if (!this.chosen) return;
    this.deps.places.keepSize(this.chosen, screen.getAllDisplays().map(({ bounds, scaleFactor }) => ({ bounds, scaleFactor })));
    this.deps.log.event("ask.window_sized", { width: this.chosen.width, height: this.chosen.height });
  }

  /** The handle was pressed: the small window follows the pointer, its card kept whole on a screen, and the desk Hide with it, as one. */
  private hold(): void {
    const ask = this.ask;
    if (!ask || ask.isDestroyed() || this.held) return;
    const card = cardOf(ask.getBounds());
    const body = this.desk.body();
    const offset = body ? { x: body.x - card.x, y: body.y - card.y } : null;
    this.held = follow({
      from: ask.getBounds(),
      cursor: () => screen.getCursorScreenPoint(),
      keep: (bounds) => windowOf(onScreen(cardOf(bounds), workAreas())),
      place: (bounds) => {
        ask.setBounds(bounds);
        const moved = cardOf(bounds);
        if (body && offset) this.desk.moveTo({ ...body, x: moved.x + offset.x, y: moved.y + offset.y });
      },
    });
  }

  /** The handle was let go: where the desk Hide stands with it is kept, and the small window unfolds there next time. */
  private letGo(): void {
    const held = this.held;
    this.held = null;
    if (!held) return;
    const { moved } = held.end();
    if (moved) {
      this.desk.keep();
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
   * it: on macOS the small window takes the keyboard without making Hide the active app, a press on it included
   * (`keepBehind.ts`), so that app is still the active one; on Windows only minimizing gives the foreground back to that
   * app (hiding leaves it with the unseen window, and letting go of it hands it to whatever stands topmost, measured
   * 2026-12-15).
   */
  private hideAsk(ask: BrowserWindow): void {
    this.desk.opened(false);
    ask.setOpacity(0);
    if (process.platform === "win32") ask.minimize();
    else {
      ask.blur();
      ask.hide();
    }
    this.pointer?.rest();
    this.deps.windowsChanged();
    this.moved();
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
    this.escape = globalShortcut.register("Escape", () => this.escaped());
    if (!this.escape) this.deps.log.event("ask.escape_taken", {});
  }

  /**
   * Escape over a pick (operator, 2026-12-17): with a window or a region picked, it drops that pick alone and picking goes
   * on, so the pointer picks again at once; with nothing picked, it hides the small window and ends the pick with it.
   * `고르는 중` turns picking off with the window kept.
   */
  private escaped(): void {
    const session = this.session;
    if (!session || !(session.target || session.early)) return this.close("escape");
    this.nextPick(session);
    session.target = null;
    this.sendChoosing(session);
    this.drawOverlays(session);
    this.deps.log.event("ask.pick_dropped", {});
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
      // A click or a drag on it never brings Hide in front (macOS).
      this.deps.keepBehind(window);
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
        // The pick shows (the face and the dim) from the press: on macOS once the screen's picture has begun.
        shown: session.face || session.target !== null,
        windows: session.windows ?? [],
        looks: session.looks,
        // An early click has no window to outline yet.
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
      // On macOS a panel takes the keyboard without making the app active, a press on it included (`keepBehind.ts`), so
      // the app the operator was in is still active and gets the keyboard back when the panel hides.
      ...(process.platform === "darwin" ? { type: "panel" as const } : {}),
      // Throttled when hidden, as a page is: only such a page hears that its window hid. It still follows the conversation
      // over its connection, which the desk Hide's pose goes by.
      webPreferences: { preload: path.join(this.deps.distDir, "ask-preload.js"), sandbox: true, contextIsolation: true, nodeIntegration: false, webSecurity: true, spellcheck: false },
    });
    this.deps.keepBehind(window);
    const origin = new URL(url).origin;
    window.webContents.on("will-navigate", (event, next) => {
      if (new URL(next).origin === origin) return;
      event.preventDefault();
      this.deps.log.event("ask.navigation_refused", {});
    });
    // A link its conversation opens leaves for the system's default browser, as a page's own link in the main window
    // does (whose check refuses any other address); nothing opens a window of its own here, Hide's own pages included.
    window.webContents.setWindowOpenHandler(({ url: opened }) => {
      if (onOrigin(opened, origin)) this.deps.log.event("ask.window_refused", {});
      else this.deps.openExternal(opened);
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
      this.endPicking("closed");
      this.deps.windowsChanged();
      this.moved();
    });
    // A page that did not load, or went, is not kept: the pick ends and the next press makes the window again.
    const lost = (why: "load_failed" | "page_gone") => {
      if (this.ask !== window) return;
      if (this.session) this.endPicking(why);
      this.dropAsk();
      this.deps.windowsChanged();
      this.moved();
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
   * The small window opens where the pointer is with the keyboard in its box, unseen until its page has drawn this press
   * (`ASK_DRAWN_CHANNEL`).
   */
  private holdKeyboard(session: Session, url: string): void {
    const ask = this.readyAsk(url);
    this.desk.opened(true);
    // Unseen until its page drew the press, unless it stands open already with what it shows (`stays`).
    if (!session.stays) ask.setOpacity(0);
    // Back from minimized first: a window put on top while Windows holds it minimized comes back under the overlay,
    // where Chromium takes it for covered and its page stops drawing.
    if (ask.isMinimized()) ask.restore();
    // Above the overlay while the pick is up (the overlay sits at pop-up-menu level), over a full-screen app too.
    ask.setAlwaysOnTop(true, "screen-saver");
    if (process.platform === "darwin") ask.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true, skipTransformProcessType: true });
    // Kept out of the pictures still being taken (`press`).
    ask.setContentProtection(true);
    this.openAtPress(session);
    if (this.deps.showInactive) ask.showInactive();
    else {
      ask.show();
      ask.focus();
    }
  }

  /** The small window goes without its `closed` ending a later pick: it is no longer the small window when that fires. */
  private dropAsk(): void {
    this.dropHeld();
    const ask = this.ask;
    this.ask = null;
    this.askUrl = null;
    // What it showed, a picture and a window's text, goes with it.
    this.last = null;
    this.askHeight = ASK_WINDOW.initialHeight;
    this.thread = null;
    this.talking = false;
    if (ask && !ask.isDestroyed()) ask.destroy();
    this.moved();
  }

  /** A message from the small window's own top frame, on the daemon origin it loaded. */
  private fromAsk(event: IpcMainEvent | IpcMainInvokeEvent): boolean {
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

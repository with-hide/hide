// Which host runs the shell: a browser tab, or the desktop app
// (`desktop/`), whose preload exposes `window.hideHost` and nothing else.
// The bridge carries the app menu's commands in, the operator's macOS pane
// chords out, so the menu shows and answers the chords the page runs, the
// host's OS, a file or folder to show in the OS file manager, the paths a terminal link names and handing one
// to macOS, places the pages of browser displays (issue 155), and shows the
// Factory's notifications with their clicks back; the shell
// never reaches the host any other way (desktop PRD B11).

import type { RecordUpdate, ReleaseFeed, WhatsNewRecord } from "./releases";
import { revealLabel, type RevealHost } from "./revealExternal";
import { holdsFieldModifier, keySystemOf, type Chord, type KeySystem } from "./shortcuts";
import type { DisplayPreferences } from "./displayPreferences";
import { remoteBridge, type RemoteWork, type RemoteWorkResult, type ShownGuestPane } from "./remoteView";
import type { HideAskBridge } from "./hostAsk";
import type { ExternalKind } from "./generated/snapshot";

export type { ExternalKind } from "./generated/snapshot";

export type HostKind = "browser" | "electron";

/** A browser display's place in the window, in the shell's CSS pixels. */
export type BrowserRect = { x: number; y: number; width: number; height: number };

/** One browser display of the front Workspace as the host places it. */
export type BrowserPlacement = {
  /** The display id; unique within `BrowserSync.workspace` only. */
  id: string;
  /** The authoritative View area containing this display. */
  area_id: string;
  url: string;
  /** The core's load stamp: a larger one than the page last loaded loads `url` again. */
  load: number;
  /** Where its page shows; null while it is not on screen, which keeps the page alive but hidden. */
  rect: BrowserRect | null;
  /** False while a still or a notice stands in its place. */
  visible: boolean;
  /**
   * The device size its page lays out at (PRD browser-width-zoom D-10, D-12):
   * `rect` is then the page's own rectangle, centered or fitted in its slot,
   * and the page's viewport is `width` CSS pixels wide, scaled to fill
   * `rect`; `mobile` lays it out as a phone or tablet does (its meta
   * viewport applies). Null, or absent from an older shell, fits the slot.
   */
  device?: BrowserDevicePlacement | null;
  /**
   * An outside HTML file's grant (PRD outside-path-in-hide): the host loads
   * the file it granted, and `url` is empty, since the path never leaves the
   * host.
   */
  grant?: string;
  /**
   * The page fills a place of Hide's that Escape leaves (모아보기's page
   * opened whole): Escape pressed in the page is told as an `escape` event
   * rather than left to it. An older host leaves Escape to the page.
   */
  escape?: true;
};

/** A device size as the host emulates it. */
export type BrowserDevicePlacement = { width: number; mobile: boolean };

/**
 * Every browser display of the front Workspace, or the one page 모아보기 has
 * open whole over it, and every one the core retains. The host closes a page the retained list no longer names, hides
 * every page not placed on screen, and loads a web page off screen when the
 * core asks it to (PRD lane-desk-pair-view B32).
 */
export type BrowserSync = {
  workspace: string | null;
  displays: BrowserPlacement[];
  /**
   * Core-owned inventory; a hidden native page absent here is closed. A web
   * page carries its address and the load the core last asked of it, which
   * the host loads hidden when no slot shows it.
   */
  retained: { workspace: string; id: string; area_id: string; url?: string; load?: number }[];
  /**
   * Present once `retained` is the core's inventory. A shell's first sync
   * goes before its snapshot does, with an empty list; the host takes the
   * newest load of the first inventory it is sent as asked before this
   * shell, so a relaunch or a reload loads none of the saved pages (B32).
   */
  inventoried?: true;
  /** Changes on controller mount or reconnect so the host replays actual attachment facts once. */
  attachment_epoch?: string;
  /** Positive core area authority, including empty areas; absent grants no debugger access. Incarnation changes on revoke/regrant. */
  authorized_scopes?: { workspace: string; area_id: string; incarnation: number }[];
  /** The core's own node id, whose pages load this computer's loopback directly; absent until the snapshot names it. */
  node?: string;
  /**
   * Every outside-file grant a tab stands on, the core's and the opens still
   * on their way; the host lets go of every other one. Absent until the shell
   * has the core's tabs, so a reload lets go of nothing (PRD outside-path-in-hide B15).
   */
  external_grants?: string[];
  /**
   * The grants of the outside files this window draws now, which the host
   * counts as seen and never puts to sleep; absent from an older shell.
   */
  external_shown?: string[];
};

/**
 * `zoom_in`, `zoom_out` and `zoom_reset` step the page's zoom the way Chrome's ⌘= / ⌘- / ⌘0 do, without moving the keyboard.
 * `address` moves the keyboard from the page, while it still holds it, to this shell, whose address field took the page's ⌘L.
 */
export type BrowserCommand = "back" | "forward" | "reload" | "stop" | "focus" | "address" | "zoom_in" | "zoom_out" | "zoom_reset";

/** What the page itself says, which only the host can read. */
export type BrowserPageState = {
  url: string;
  title: string;
  loading: boolean;
  canGoBack: boolean;
  canGoForward: boolean;
  /** Why the last load failed or the page stopped; null while it shows. */
  failure: string | null;
  /**
   * The page's zoom factor, 1 for 100%. Chromium keeps one per host of a
   * session, so a zoom anywhere is reported again for every page of that
   * host. Absent from an older host.
   */
  zoom?: number;
};

export type BrowserHostEvent =
  | { kind: "window-focus"; focused: boolean }
  /** `external` marks an outside file's page, whose address is a path the core never holds (PRD outside-path-in-hide). */
  | { kind: "state"; workspace: string; id: string; load: number; state: BrowserPageState; external?: true; /** A slot on screen shows the page now, so it has drawn; absent from an older host. */ shown?: boolean; /** How many loads its contents started, so a load faster than a report is still told; absent from an older host. */ loads?: number }
  /** Actual debugger ownership, scoped to `device_id + NUL + checkout_path`. */
  | { kind: "attached"; workspace: string; id: string; attached: boolean }
  /** The host unloaded the page (hidden and idle, or past its live-page cap); the core reports that load `unloaded` until it loads again. */
  | { kind: "gone"; workspace: string; id: string; load: number; url: string; external?: true }
  /** The page opened a tab: it becomes another browser display, beside the page `id`. */
  | { kind: "open"; workspace: string; id: string; url: string }
  /** A file page's link named a file of its checkout at `root` that is not a page (`path`, wire spelling): it opens in the file view beside the page `id`, which stays. */
  | { kind: "open-file"; workspace: string; id: string; root: string; path: string }
  /** The operator clicked or tabbed into the page. */
  | { kind: "focus"; workspace: string; id: string }
  /** The operator pressed the page's address key (⌘L) in it: the page's address field takes it and asks for the keyboard with `address`; a shell with no such field leaves the page the keyboard. */
  | { kind: "address"; workspace: string; id: string }
  /** The operator pressed Escape in a page placed with `escape`; the shell takes the keyboard with `address` as it leaves. */
  | { kind: "escape"; workspace: string; id: string }
  | { kind: "cycle-input"; cycleId: number; workspace: string; id: string; type: "keyDown" | "keyUp"; key: string; code: string; control: boolean; alt: boolean; meta: boolean; shift: boolean }
  | { kind: "cycle-cancel"; cycleId: number; workspace: string; id: string };

export type BrowserBridge = {
  sync(state: BrowserSync): void;
  /** The shell ended a held cycle, including a release delivered to the shell after hiding a page. */
  endCycle(cycleId: number): void;
  /** A still of the page as a data URL, or null when it has none to give. */
  capture(workspace: string, id: string): Promise<string | null>;
  command(workspace: string, id: string, command: BrowserCommand): void;
  onEvent(listener: (event: BrowserHostEvent) => void): () => void;
};

/** A path on this computer as the host found it: its physical path in the wire spelling (`/` between names, `C:/...` on Windows) and whether it is a folder; null when it does not exist. */
export type ProbedPath = { real: string; kind: "file" | "directory" } | null;

/** An outside file this window's host granted: never its path, which only `describe` gives this window. */
export type ExternalGrant = { id: string; name: string; kind: ExternalKind };
/** A granted file's read: its bytes, a text past the tab's size, or why it could not be read. */
export type ExternalRead = { bytes: Uint8Array } | { preview_only: true } | { failure: string };

/** The outside files this window may show (PRD outside-path-in-hide); only a desktop window has them. */
export type ExternalBridge = {
  /**
   * Grants the clicked file at `path` (its physical wire spelling) to this
   * window for its viewer, `source` asking for an HTML file's text; null
   * when the host handed it to the system instead (a program, audio, a
   * folder, past the size, or the grants are full).
   */
  open(path: string, mode: "auto" | "source"): Promise<ExternalGrant | null>;
  /** The granted file's bytes, read from the disk now. */
  read(grant: string): Promise<ExternalRead>;
  /** The granted file's path and kind for this window's badge, awake or asleep; null when this window's host does not hold it. */
  describe(grant: string): Promise<{ path: string; name: string; kind: ExternalKind } | null>;
  /**
   * The operator shows the file's tab: the host counts it seen and wakes an
   * asleep file, judging it again as at its first open, or says why it cannot
   * show it. Absent from an older host, whose files never sleep.
   */
  wake?(grant: string): Promise<ExternalWake>;
  /** Every file the host remembers now, awake or asleep. */
  live(): Promise<string[]>;
  /** Called with the grants of the files the host forgot, so the core closes their tabs; returns the unsubscribe. Absent from an older host. */
  onForgot?(listener: (grants: string[]) => void): () => void;
  /** Called with a file's name when an agent's open of it was refused because no more outside files can be open; returns the unsubscribe. Absent from an older host. */
  onRefused?(listener: (name: string) => void): () => void;
};

/**
 * Why a shown outside file cannot be shown (`ExternalFiles.wake` in
 * `desktop/src/main/externalFiles.ts`): gone from its place, no longer a file
 * its viewer shows, unreadable, no room to wake it, or not this host's.
 */
export type ExternalWakeFailure = "missing" | "changed" | "unreadable" | "full" | "gone";
export type ExternalWake = { awake: true } | { failure: ExternalWakeFailure };

/**
 * Ask with a hotkey's one switch and its chord, which the desktop app keeps (`ask-hotkey.json` in its profile,
 * `desktop/src/main/ask/hotkey.ts`): whether the chord is this app's now, the chord as this system writes it and its
 * keys, whether it is the operator's own rather than the default, and the chord another app holds when the last turn
 * on or change of chord could not take it (null otherwise).
 */
export type AskHotkeyStatus = { on: boolean; chord: string; keys: Chord; custom: boolean; taken: string | null };

export type AskHotkeyBridge = {
  /** Delivers the status at once and on every change; never, where this app has no Ask with a hotkey (Linux). Returns the unsubscribe. */
  onStatus(listener: (status: AskHotkeyStatus) => void): () => void;
  set(on: boolean): void;
  /** The operator's chord, or null for the default; the app checks it again and answers with a status. */
  choose(chord: Chord | null): void;
  /** While the page records a chord (true) the app lets its chord go, so the key pressed reaches the page; false when the recording ends. */
  pause(paused: boolean): void;
  /** `작은 창에서 이어가기`: the small window shows Hide & Peek conversation `thread` and unfolds with the keyboard; absent from an older host. */
  continueIn?(thread: number): void;
};

/** One app's notes (`desktop/src/main/ask/notes/`): its name, how many tries did not go through in the background, and the lines agents left, the newest first. */
export type AppNotesRow = { key: string; name: string; tries: number; lines: string[] };

export type AppNotesBridge = {
  /** Delivers every app with notes, the one learned about last first, at once and on every change; none while Ask with a hotkey is off. Returns the unsubscribe. */
  onList(listener: (apps: AppNotesRow[]) => void): () => void;
  /** Forgets one app by its key, or all of them with none; false when it could not be deleted. */
  forget(key?: string): Promise<boolean>;
};

/** Why live on-device words are unavailable for this session; dictation continues with Whisper alone. */
export type LiveSpeechUnavailableReason = "permission_denied" | "permission_not_determined" | "no_on_device_model" | "busy" | "unsupported" | "failed";

/** An event from the host's on-device live-speech helper (macOS; docs/ui-behavior/voice-input.md). */
export type LiveSpeechEvent =
  | { kind: "ready"; session: string; locale: string }
  | { kind: "partial"; session: string; text: string; epoch?: number }
  | { kind: "unavailable"; session: string; reason: LiveSpeechUnavailableReason };

/**
 * Feeds the page's 16 kHz PCM16 dictation frames to the desktop host's on-device live-speech helper and receives live
 * partial words while Whisper confirms each phrase. Absent in a plain browser tab and on systems without a local live
 * recognizer.
 */
export type LiveSpeechBridge = {
  /** Starts the helper and warms the authorized on-device recognizer for `language` when a voice box takes focus; never prompts for permission. */
  prewarm?(language: string): void;
  /** Begins a live-speech session for `session` in BCP 47 `language` (e.g. `ko-KR`). */
  start(session: string, language: string): void;
  /** Sends one 16 kHz mono signed 16-bit little-endian PCM frame for `session`. */
  audio(session: string, pcm16: Uint8Array): void;
  /** Whisper confirmed a phrase ending at `endMs` ms from session start (at sequence `epoch`): rotate and replay any audio after `endMs`. */
  confirm(session: string, endMs?: number, epoch?: number): void;
  /** Clears live words and rotates cleanly from now (at sequence `epoch`, e.g. after talk mode finishes reading aloud). */
  reset(session: string, epoch?: number): void;
  /** Stops `session` and releases its recognition task. */
  stop(session: string): void;
  /** Receives `ready`, `partial`, and `unavailable` events for sessions started from this page; returns unsubscribe. */
  onEvent(listener: (event: LiveSpeechEvent) => void): () => void;
};

export type HostBridge = {
  kind: "electron";
  /** Replays system use once, then reports transitions only; absent on an older host. */
  onComputerUse?(listener: (inUse: boolean) => void): () => void;
  /** The host's OS as Node names it (`process.platform`): what the OS file manager is called. */
  platform: string;
  /** Delivers each app-menu command id, a registry command's or `SETUP_COMMAND`; returns the unsubscribe. */
  onCommand(listener: (id: string) => void): () => void;
  /** Hands the host the stored macOS pane chords (`ui_state.shortcut_bindings`) it builds the menu from. */
  reportBindings(bindings: Record<string, string>): void;
  /** Hands the host the core's explicit interface language (`ui_state.interface_language`, null for the system's) once a snapshot confirms it; the app menu and status page are drawn in it. */
  reportLanguage(language: string | null): void;
  /** Hands the host whether Settings › 봇 has Desk on (D-76): the app menu carries Desk's command only then. An app built before the switch has none, and keeps its menu as it was. */
  reportDesk?(on: boolean): void;
  /** Shows a file or folder of this computer, named in the wire spelling, in the OS file manager, selected in its parent folder; nothing is opened. */
  revealPath(path: string): void;
  /** The native folder picker, modal to the window; the chosen folder in the wire spelling, or null when the operator cancelled. */
  pickFolder(): Promise<string | null>;
  /** The system's own picker for one HTML file, answered in the wire spelling; null for a cancel. Absent from an older host. */
  pickPage?(): Promise<string | null>;
  /** What each absolute (in the wire spelling) or `~/` path names on this computer, in order; at most `MAX_PROBE_PATHS` (64) per call. */
  probePaths(paths: string[]): Promise<ProbedPath[]>;
  /** Hands an absolute path, in the wire spelling, to the system: its default application, a folder window, or a file manager reveal when opening would run it. */
  openPath(path: string): void;
  /** Outside files shown in Hide; absent from an older host. */
  external?: ExternalBridge;
  /** Another machine's own Hide screen in this window (PRD device-connect-iroh D-67); absent on an older host. */
  remoteScreens?: RemoteScreensBridge;
  /**
   * Shows a system notification about one Factory item (PRD factory-observer
   * D-50) or agent (PRD first-run-onboarding D-10) while the app runs; a
   * newer one with the same id replaces it. With `unlessFocused` the host
   * drops it while a Hide window has the keyboard.
   */
  notify(id: string, title: string, body: string, options?: { unlessFocused?: boolean }): void;
  /** Delivers the id of a notification the operator clicked; returns the unsubscribe. */
  onNotificationOpen(listener: (id: string) => void): () => void;
  /** Closes the shown notifications with these ids (an agent the operator has seen); at most 64. */
  withdrawNotifications(ids: string[]): void;
  reconcilePeerNotices?(peer: string, kept: string[]): void;
  /** Whether the system lets Hide show notifications; read on each call, at most one read at a time. */
  notificationPermission(): Promise<NotificationPermission>;
  /** Opens Hide's page of the system's notification settings (macOS). */
  openNotificationSettings(): void;
  /**
   * Whether the Windows firewall rules that let same-network machines reach
   * this PC are in place (PRD device-connect-iroh B32); `not_used` outside
   * Windows. Absent in an older host.
   */
  firewallState?(): Promise<FirewallState>;
  /**
   * Asks Windows once, through its permission prompt, for those rules: when
   * the operator shares this PC, allows its first pairing, or presses
   * [허용하기] on a device's details. Never at login.
   */
  allowFirewall?(): Promise<FirewallAnswer>;
  /**
   * Hands the host how many root agents are in enabled notification groups, for the app icon
   * (the Dock badge, the Windows taskbar overlay); zero clears it. Reported
   * once the page holds a live snapshot, which is also when the host hands
   * over a notification click that started the app, and then on each change.
   */
  reportBadge(count: number): void;
  /** Brings the window forward, as a Dock click does, after `hide <path>` brought a project in front (the daemon's `window_call`); absent from an older host. */
  comeForward?(): void;
  /**
   * The window frame the shell draws its top row inside (PRD
   * sidebar-titlebar-refresh D-15, D-17): delivered once at once and again on
   * every change; returns the unsubscribe.
   */
  onWindowChrome(listener: (chrome: WindowChrome) => void): () => void;
  /** Whether VS Code is installed on this computer, as the host found it once per launch (D-14). */
  editorAvailable(): Promise<boolean>;
  /**
   * Opens a folder of this computer, named in the wire spelling, as a VS Code
   * window; the host logs the outcome without the path and shows nothing (B16).
   */
  openInEditor(path: string): void;
  /**
   * Opens the practice window in `language`, on `chapter` when one is named, or brings the open one forward (`practice/channel.ts`).
   */
  openPractice(language: string, chapter?: string): void;
  browser: BrowserBridge;
  /** This app's own updates (PRD auto-update), which only the desktop host has. */
  updates: UpdatesBridge;
  /** What each released version brought, from the file built into the app (`desktop/src/main/whatsNew.ts`). */
  whatsNew: WhatsNewBridge;
  /** Settings › Labs' switch for Ask with a hotkey; absent from an older host. */
  askHotkey?: AskHotkeyBridge;
  /** What Ask with a hotkey learned about each app, for Settings › Labs; absent from an older host. */
  appNotes?: AppNotesBridge;
  /** On-device live speech words while dictating or talking (macOS); absent on other hosts and older apps. */
  liveSpeech?: LiveSpeechBridge;
};

/**
 * Where this app's update stands (PRD auto-update D-17 to D-22), as the
 * desktop host's updater reports it:
 * - `off`: this app does not update itself: a development or CI build, or an
 *   app not installed from a package (`development`, B23), or a macOS app in
 *   a place it cannot replace itself, such as the disk image (`location`, B27);
 * - `idle`: nothing newer; `checkedAt` is the last check that finished, in ms;
 * - `checking`, `downloading` (with its version and 0-100 percent);
 * - `ready`: downloaded and verified, waiting for a restart or the next quit;
 * - `failed`: the last `check` (which includes the update's signature) or
 *   `download` (which includes its sha512 and, on macOS, Developer ID check) failed; the reason is in the host's log.
 */
export type UpdatePhase =
  | { kind: "off"; reason: "development" | "location" }
  | { kind: "idle"; checkedAt: number | null }
  | { kind: "checking" }
  | { kind: "downloading"; version: string; percent: number }
  | { kind: "ready"; version: string }
  | { kind: "failed"; stage: "check" | "download" };

export type UpdateStatus = {
  phase: UpdatePhase;
  /** Whether preview releases (`-rc.N`) are taken too; this installation's choice, off at first (D-22). */
  prerelease: boolean;
  /** Whether a ready update installs when the app quits; Linux asks for the system password, so only on Restart (D-18). */
  installOnQuit: boolean;
  /** The ready version whose card the operator closed, kept across launches; a newer ready version shows the card again. */
  dismissed: string | null;
  /** Whether a release names a minimum version above this app (`<!-- hide-min-version: X.Y.Z -->`): the card stays open with no close until the restart. */
  required: boolean;
  /** The ready version whose install failed after a restart began, until another attempt begins or another version is ready; absent from an app before issue 3786. */
  installFailed?: string | null;
};

export type UpdatesBridge = {
  /** Delivers the status at once and on every change; returns the unsubscribe. */
  onStatus(listener: (status: UpdateStatus) => void): () => void;
  /** Checks now, as Check for Updates… or About's button does. */
  check(): void;
  /** Installs the ready update and opens the new version; the core and its agents keep running (D-19). */
  restart(): void;
  /** Takes preview releases from the next check on, or stops taking them; never installs a lower version (D-22). */
  setPrerelease(on: boolean): void;
  /** Closes the ready card for `version`; Help's dot and line and About keep the update. */
  dismiss(version: string): void;
};

/**
 * The releases file as the desktop host holds it (`desktop/src/main/whatsNew.ts`):
 * the parsed file built into the app, and the record of the last version
 * whose window closed and the newest version opened in the history.
 */
export type WhatsNewState = {
  appVersion: string;
  feed: ReleaseFeed;
  record: WhatsNewRecord | null;
};

export type WhatsNewBridge = {
  /** Delivers the state at once and on every change; returns the unsubscribe. */
  onState(listener: (state: WhatsNewState) => void): () => void;
  /** Moves the record forward: a version's window closed (`shown`), a version opened in the history (`opened`). */
  save(update: RecordUpdate): void;
};

/**
 * What the window's own frame takes of the shell's top row: `trafficLights`
 * while macOS draws its window buttons over the row's left end (the title
 * bar is hidden only there), and `fullscreen` while the window fills the
 * screen, where macOS takes those buttons away.
 */
export type WindowChrome = { trafficLights: boolean; fullscreen: boolean };

/** Whether the window's buttons stand over the top row's left end now: the one rule this window's row and a shown computer's row both follow. */
export function buttonsShow(chrome: WindowChrome): boolean {
  return chrome.trafficLights && !chrome.fullscreen;
}

/**
 * The app-menu commands the desktop host alone has, outside the shortcut
 * registry, so neither a browser tab's palette nor Settings > Shortcuts
 * offers them: Help > Set up Hide reopens the first-run wizard (PRD
 * first-run-onboarding B45).
 */
export const SETUP_COMMAND = "setup_hide";

/**
 * The app menu's Check for Updates… (PRD auto-update D-25): the host starts a
 * check and the shell opens Settings > About, where its outcome shows.
 */
export const CHECK_UPDATES_COMMAND = "check_updates";

/**
 * Ask with a hotkey's small window asked for Hide itself (`hideAsk.openHide`,
 * `web/src/hostAsk.ts`): the host brings the window forward and the shell
 * opens Hide Bot's room.
 */
export const OPEN_HIDE_BOT_COMMAND = "open_hide_bot";

/**
 * Copy diagnostics, handed to another machine's screen by the window that
 * shows it, from its `?` Help (issue 3786): that screen's page puts
 * its own machine's diagnostics on the clipboard and says so.
 */
export const COPY_DIAGNOSTICS_COMMAND = "copy_diagnostics";

/**
 * The system's notification permission for Hide (`desktop/src/main/notificationPermission.ts`):
 * `unsupported` where the system has none to read (Windows, Linux), `no_service`
 * where it cannot show a notification at all (a Linux desktop with no
 * notification service, PRD first-run-onboarding D-24), `unknown` where macOS
 * has one Hide could not read.
 */
/** Whether the Windows firewall rules for same-network machines are in place (`desktop/src/main/firewall.ts`). */
export type FirewallState = "allowed" | "missing" | "no_port" | "not_used" | "unknown";
/** What one ask of Windows for those rules came to. */
export type FirewallAnswer = "allowed" | "declined" | "failed" | "not_used";

export type NotificationPermission = "granted" | "denied" | "not_determined" | "unknown" | "unsupported" | "no_service";

declare global {
  interface Window {
    hideHost?: HostBridge;
  }
}

/**
 * Another machine's Hide screen, which the desktop host draws in a sandboxed
 * view of its own over the window (PRD device-connect-iroh D-67, B20): the
 * shell says which machine and where, and hears how its page loaded.
 */
export type RemoteScreensBridge = {
  /**
   * Shows that machine's screen over `rect` of the window, in the shell's CSS
   * pixels, or none. Its socket to that machine lives only while it shows
   * (B63); a screen whose page could not load loads again when shown. `key`
   * is the key the machine is paired under now: a page loaded under another
   * key is closed and the machine's page loaded anew. `name` is what this
   * window calls the machine, which its page names itself by, and `display`
   * this window's View menu choices, which its page draws with.
   */
  show(view: { device: string; key: string; rect: BrowserRect; name?: string | null; display?: DisplayPreferences } | null): void;
  /**
   * The operator's ask of that machine's screen (PRD device-connect-iroh
   * D-73, D-78): its work to show, or a start to make there. Made as the
   * screen is asked to show; its page takes it once loaded under `key`, or
   * drops it when it does not load. Absent on an older desktop app.
   */
  go?(request: { device: string; key: string; work: RemoteWork }): void;
  /**
   * The machines this window's core (`core`, its own machine's id) holds
   * pairings with, each by its device and the key it was paired under, sent
   * once the shell holds a snapshot with its device list and again when the
   * list changes: a screen's login storage here lives while its pair does.
   * Absent on an older desktop app.
   */
  paired?(paired: { core: string; pairs: { device: string; key: string }[] }): void;
  /**
   * Settings from this window's chrome (the rail's gear): the Settings of
   * the screen in front, as ⌘, opens (B20), else this window's own. Absent
   * on an older desktop app.
   */
  settings?(): void;
  /**
   * Copy diagnostics of `device`'s screen, from this window's `?` Help while
   * it shows that screen (issue 3786): its page copies its own
   * machine's (`COPY_DIAGNOSTICS_COMMAND`) once the screen shows again,
   * since the menu stood over it. Absent on an older desktop app.
   */
  copyDiagnostics?(device: string): void;
  /** How the shown screen's page loaded; returns the unsubscribe. */
  onState(listener: (state: RemoteScreenState) => void): () => void;
  /** How each start handed by `go` ended, by its request id; returns the unsubscribe. Absent with `go`. */
  onWorkResult?(listener: (result: RemoteWorkResult & { device: string }) => void): () => void;
  /**
   * The desktop hands a show's `request` to the page and its answer back
   * through `onWorkResult` (D-55); absent on an older desktop app, which
   * drops the request, so this computer's own work opens in its own tile.
   */
  showAnswers?: true;
  /** Delivers, per screen, the pane of another machine's work its page shows now, or none (D-55); returns the unsubscribe. Absent on an older desktop app. */
  onShowing?(listener: (showing: { device: string; shown: ShownGuestPane | null }) => void): () => void;
};

/** `failed` carries the reason this computer's daemon gave (`not_connected`, `paused`, `paused_there`, `no_grant`, ...). */
export type RemoteScreenState = { device: string; state: "opening" | "shown" | "failed"; reason?: string };

export function hostBridge(): HostBridge | null {
  return typeof window !== "undefined" && window.hideHost?.kind === "electron" ? window.hideHost : null;
}

/**
 * What finds and opens this computer's paths: the main window's host, or the small ask window's (`window.hideAsk`), whose
 * probe and open are the same checks on the same machine; none in a browser tab.
 */
export function pathHost(): Pick<HostBridge, "probePaths" | "openPath"> | null {
  const ask: HideAskBridge | null = typeof window !== "undefined" ? (window.hideAsk ?? null) : null;
  return hostBridge() ?? ask;
}

/**
 * The keyboard convention of the machine the operator types on: the desktop
 * app's OS, or the browser's. The shell's chords, their glyphs and its
 * field chords all follow it (`shortcuts.ts`).
 */
export function keySystem(): KeySystem {
  return keySystemOf(hostPlatform());
}

/**
 * The system of the machine the shell runs on, as a platform name: the
 * desktop app's `process.platform`, else the browser's own report, else its
 * user agent; empty with neither.
 */
export function hostPlatform(): string {
  const bridge = hostBridge();
  if (bridge) return bridge.platform;
  if (typeof navigator === "undefined") return "";
  const agent = navigator as Navigator & { userAgentData?: { platform?: string } };
  return agent.userAgentData?.platform || navigator.platform || navigator.userAgent;
}

/**
 * Whether a press or a click holds the system's own command key: ⌘ on macOS,
 * Ctrl elsewhere (`fieldChord`), as ⌘↵ in a palette does and as a click that
 * asks for the operating system rather than the shell does (Ctrl-click is
 * not the context menu off macOS).
 */
export function holdsCommandKey(event: { metaKey: boolean; ctrlKey: boolean }): boolean {
  return holdsFieldModifier(event, keySystem());
}

/** The OS file manager item's host: its label on this OS, or null in a plain browser tab, which has none. */
export function revealHost(): RevealHost {
  const bridge = hostBridge();
  return bridge ? { label: revealLabel(bridge.platform) } : null;
}

let editorFound = false;

/**
 * Asks the desktop host once per page whether VS Code is on this computer
 * (D-14); the row menus read the answer through `editorHost`. A browser tab
 * has no host to ask, and a refused question leaves the item out.
 */
export function readEditorAvailability(): void {
  const bridge = hostBridge();
  if (!bridge) return;
  bridge.editorAvailable().then(
    (found) => {
      editorFound = found;
    },
    () => {
      editorFound = false;
    },
  );
}

/** Whether the desktop host found VS Code on this computer. */
export function editorHost(): boolean {
  return editorFound;
}

export function hostKind(): HostKind {
  return hostBridge() ? "electron" : "browser";
}

/**
 * The host's browser views, or null in a plain browser tab, which cannot
 * draw a page in a View area. In another computer's screen they are the
 * showing window's, which draws this machine's pages there; an older
 * desktop app there gives none.
 */
export function browserBridge(): BrowserBridge | null {
  return hostBridge()?.browser ?? remoteBridge()?.browser ?? null;
}

/**
 * The host's on-device live-speech bridge (macOS desktop main window, Hide & Peek small window, and remote screens in
 * the desktop window), or null in a plain browser tab or on a system without a live recognizer.
 */
export function liveSpeechBridge(): LiveSpeechBridge | null {
  const ask: HideAskBridge | null = typeof window !== "undefined" ? (window.hideAsk ?? null) : null;
  return hostBridge()?.liveSpeech ?? ask?.liveSpeech ?? remoteBridge()?.liveSpeech ?? null;
}

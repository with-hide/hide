// Another machine's view of its Hide (PRD device-connect-iroh D-67, B17,
// B20, B63): the desktop app shows the host's own page in a sandboxed view
// whose preload exposes `window.hideRemote` and nothing else. Its bridge
// carries the screen socket, clipboard writes, the app menu's commands and
// the work the guest's operator asked of this screen (D-73, D-78); the page
// in it has no token of the host, no `/health` to ask and no rail.
//
// The socket is the bridge's: the desktop opens it only while the tile
// shows, closes it when the tile is hidden (`hidden`) and says when it shows
// again, so the page opens it at once rather than after a reconnect wait.

import type { Clipboard } from "./clipboard";
import type { BrowserBridge, LiveSpeechBridge } from "./host";
import { readDisplayPreferences, sameDisplayPreferences, type DisplayPreferences } from "./displayPreferences";
import { readStoredSet } from "./shortcuts";

/** What the socket of the bridge tells the page. */
export type BridgeSocketEvent =
  | { op: "open" }
  | { op: "message"; data: string | ArrayBuffer }
  | { op: "close"; code: number; reason: string };

/**
 * What the operator asked of another computer's screen from their own
 * (PRD device-connect-iroh D-73, D-78): one of its works to show, by the
 * pane its core knows it by, or a start to make there, which is then that
 * computer's own work. A show with a `request` is this computer's own work
 * that runs on that computer (D-55), named by its guest address there
 * (`guestPaneAddress`): that computer's page answers it (`RemoteShowResult`),
 * and one that cannot show it leaves the asking window to open it in its own
 * tile.
 */
export type RemoteWork =
  | { op: "show"; pane: string; request?: string }
  /** A line of that computer's 내 차례 no agent row carries, or several at once (`list`), opened as its notice's click opens it there. */
  | { op: "open"; line: OwnLine }
  | { op: "start"; request: string; place: RemotePlace; provider: string; model: string | null; /** The reasoning effort; absent from a window of a Hide before it, and passed by a page of one. */ effort?: string | null; prompt: string | null; profile: string | null };

/** What a notice of a line no agent row carries opens: its mission, automation or Hide Bot question, or 내 차례 for several at once. */
export type OwnLine = { kind: (typeof OWN_LINE_KINDS)[number]; id: string };

/** The kinds of {@link OwnLine}, as a notice's tag spells them after `hide:`. */
export const OWN_LINE_KINDS = ["list", "mission", "automation", "bot"] as const;

/** Where a start goes on that computer: one checkout's folder, or a new worktree of a repository, each in the wire spelling. */
export type RemotePlace = { checkout: string } | { repository: string; branch: string; base: string | null };

/**
 * How a start handed to another computer's screen ended, by its request id:
 * started there, or why not. `not_shown`: that screen did not load in time,
 * failed to load, went, or a later ask took its place, so its page never had
 * the start. `late`: the page held no snapshot, or did not list the folder
 * it added, within `TAKE_WITHIN_MS`. `not_added`: that computer refused to
 * add the folder as its project. The rest are that computer's core's own
 * answer to the start, as the start panel reads one of its own.
 */
export type RemoteWorkResult =
  | RemoteShowResult
  | { request: string; outcome: "started" }
  /** Not an end: the tab exists and its agent is still coming up; `started` or `agent_failed` follows, or `unconfirmed`. */
  | { request: string; outcome: "starting" }
  /** The start was made, and what became of it can no longer be read: its page went, or lost its core. */
  | { request: string; outcome: "unconfirmed" }
  /** Not made: the page still follows as many starts as it may. */
  | { request: string; outcome: "busy" }
  | { request: string; outcome: "not_shown" | "late" | "no_answer" }
  | { request: string; outcome: "not_added" | "refused"; kind: string }
  | { request: string; outcome: "failed"; code: string | null }
  | { request: string; outcome: "agent_failed"; reason: string | null; line: string | null };

/**
 * How a show with a `request` ended on that computer's page: `shown`, its
 * guest pane is on that screen now; `not_listed`, that computer lists no such
 * pane of this one's (not yet, or no more), so nothing opened there. The page
 * answers `late` for one it held past its wait or that a later ask replaced,
 * the desktop `not_shown` for one that never reached the page and
 * `unconfirmed` for one whose page went before it answered.
 */
export type RemoteShowResult = { request: string; outcome: "shown" } | { request: string; outcome: "not_listed" };

/**
 * How long the asking window waits for a show's answer before it opens the
 * work in its own tile: past a page's load and its first snapshot. A page of
 * an older build answers no show, and this bound is how the window learns it.
 */
export const SHOW_ANSWER_MS = 10_000;

/**
 * How long the desktop holds a start for its screen's page to load: a page
 * loads in a second or two, and a start that went out much later, when the
 * operator no longer looks at it, would surprise them.
 */
export const HAND_WITHIN_MS = 30_000;

/**
 * How long the page that took a start waits for its first snapshot and for
 * a folder it added to be listed, together, from when the start reached it.
 */
export const TAKE_WITHIN_MS = 30_000;

/** The preload's bridge, version 1. */
export type RemoteBridge = {
  bridge: 1;
  socket: {
    /** Delivers the open socket's events; one socket at a time. */
    events(listener: (event: BridgeSocketEvent) => void): void;
    open(): void;
    send(data: string | ArrayBuffer): void;
    close(): void;
  };
  /** Writes the guest machine's clipboard, which the sandbox keeps from the page. */
  clipboardWrite(text: string): Promise<boolean>;
  /** Delivers each app-menu command id while the tile shows. */
  onMenuCommand(listener: (id: string) => void): void;
  /** Says when the tile shows or hides. */
  onVisible(listener: (visible: boolean) => void): void;
  /** Delivers what the window that shows this screen calls its machine, that window's language, its display choices, what its buttons cover of this page and its shortcuts; absent from an older desktop app. */
  onViewer?(listener: (viewer: { language: string; name: string | null; display?: unknown; buttons?: unknown; bindings?: unknown }) => void): void;
  /** Delivers each work the guest's operator asked of this screen; absent from an older desktop app. */
  onWork?(listener: (work: RemoteWork) => void): void;
  /** Tells the guest how a start it handed here ended. */
  workResult?(result: RemoteWorkResult): void;
  /**
   * Tells the window that shows this screen which pane of another machine's
   * work this page shows now, or none (D-55): that window counts its own
   * work as looked at while it shows here. Absent from an older desktop app.
   */
  showing?(shown: ShownGuestPane | null): void;
  /**
   * The browser displays this screen places, which the showing window's
   * desktop app draws in this screen's tile with every request leaving
   * through this machine (docs/BROWSER_DISPLAYS.md, A page in another
   * computer's screen); absent from an older desktop app. `bridge` stays 1,
   * so an older page ignores it.
   */
  browser?: BrowserBridge;
  /** On-device live speech words on this Mac while dictating in another machine's screen; absent elsewhere. */
  liveSpeech?: LiveSpeechBridge;
};

/** A pane of another machine's work a page shows: that machine's device id and its node's own id for the pane (`navigator.guest_panes`). */
export type ShownGuestPane = { device: string; pane: string };

/** The close the desktop gives the socket of a tile it hid: nothing to show, nothing to reconnect. */
export const HIDDEN_CLOSE = 4012;

/** The bridge of another machine's view, or null in a window of this machine. */
export function remoteBridge(): RemoteBridge | null {
  if (typeof window === "undefined") return null;
  const bridge = (window as unknown as { hideRemote?: RemoteBridge }).hideRemote;
  return bridge?.bridge === 1 ? bridge : null;
}

/** Whether this page is another machine's view of its Hide. */
export function isRemoteView(): boolean {
  return remoteBridge() !== null;
}

/**
 * The bridge's socket as the shell reads a WebSocket: the events it listens
 * to and the calls it makes, nothing more.
 */
export class BridgeSocket extends EventTarget {
  static readonly CONNECTING = 0;
  static readonly OPEN = 1;
  static readonly CLOSING = 2;
  static readonly CLOSED = 3;
  readyState = BridgeSocket.CONNECTING;
  binaryType: BinaryType = "arraybuffer";

  constructor(private readonly bridge: RemoteBridge) {
    super();
    bridge.socket.events((event) => {
      if (event.op === "open") {
        if (this.readyState !== BridgeSocket.CONNECTING) return;
        this.readyState = BridgeSocket.OPEN;
        this.dispatchEvent(new Event("open"));
      } else if (event.op === "message") {
        if (this.readyState !== BridgeSocket.OPEN) return;
        this.dispatchEvent(new MessageEvent("message", { data: event.data }));
      } else {
        this.closed(event.code, event.reason);
      }
    });
    bridge.socket.open();
  }

  send(data: string | ArrayBufferLike | ArrayBufferView): void {
    if (this.readyState !== BridgeSocket.OPEN) throw new DOMException("the screen socket is not open", "InvalidStateError");
    if (typeof data === "string") this.bridge.socket.send(data);
    else if (ArrayBuffer.isView(data)) this.bridge.socket.send(data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength) as ArrayBuffer);
    else this.bridge.socket.send(data as ArrayBuffer);
  }

  close(): void {
    if (this.readyState >= BridgeSocket.CLOSING) return;
    this.readyState = BridgeSocket.CLOSING;
    this.bridge.socket.close();
    this.closed(1000, "");
  }

  private closed(code: number, reason: string): void {
    if (this.readyState === BridgeSocket.CLOSED) return;
    this.readyState = BridgeSocket.CLOSED;
    this.dispatchEvent(new CloseEvent("close", { code, reason, wasClean: true }));
  }
}

/** The clipboard of another machine's view: writes go through the bridge; nothing reads the guest's clipboard. */
export function remoteClipboard(bridge: RemoteBridge, diagnostic: (message: string) => void): Clipboard {
  return {
    reads: false,
    async write(text, what) {
      const written = await bridge.clipboardWrite(text).catch(() => false);
      if (!written) diagnostic(`copy ${what}: the desktop app refused the clipboard`);
      return written;
    },
    async read(what) {
      diagnostic(`paste ${what}: another machine's view reads no clipboard; paste with the keyboard`);
      return null;
    },
  };
}

/** The app menu's commands of another machine's view, in the shape the keyboard reads a host's. */
export function remoteCommands(): { onCommand(listener: (id: string) => void): () => void } | null {
  const bridge = remoteBridge();
  if (!bridge) return null;
  return {
    onCommand(listener) {
      let on = true;
      bridge.onMenuCommand((id) => {
        if (on) listener(id);
      });
      return () => {
        on = false;
      };
    },
  };
}

/**
 * The window that shows this screen: what it calls this machine, its
 * language, its View menu's display choices, which this screen draws with,
 * how many of this page's pixels at its left end that window's buttons
 * cover (macOS's traffic lights), which this screen's top row starts past,
 * and its own stored shortcut set, which this screen's keys run
 * (`screenShortcuts`); `display`, `buttons` and `bindings` are null from an
 * older desktop app, which sends none of them, and `refused` says why a set
 * it sent was not read (two builds with different caps), for a diagnostic.
 */
export type Viewer = { language: string; name: string | null; display: DisplayPreferences | null; buttons: number | null; bindings: Readonly<Record<string, string>> | null; refused: string | null };

let viewer: Viewer | null = null;
const viewerListeners = new Set<() => void>();
let viewerHeard = false;

/** Starts hearing the showing window once, in a remote view only. */
function hearViewer(): void {
  if (viewerHeard) return;
  viewerHeard = true;
  remoteBridge()?.onViewer?.((told) => {
    const buttons = typeof told.buttons === "number" && Number.isFinite(told.buttons) && told.buttons >= 0 ? told.buttons : null;
    // A set this build cannot read is no set: the screen keeps its own, as from an older desktop app.
    const set = told.bindings === undefined || told.bindings === null ? null : readStoredSet(told.bindings);
    const bindings = set === null || "refused" in set ? null : set.stored;
    const refused = set !== null && "refused" in set ? set.refused : null;
    // An unchanged set stays the same object, so the registry resolved from it is reused (`resolvedRegistry`).
    const sameSet = viewer !== null && JSON.stringify(bindings) === JSON.stringify(viewer.bindings);
    const next: Viewer = { language: told.language, name: told.name, display: readDisplayPreferences(told.display), buttons, bindings: sameSet ? viewer!.bindings : bindings, refused };
    if (viewer && sameSet && next.language === viewer.language && next.name === viewer.name && sameDisplayPreferences(next.display, viewer.display) && next.buttons === viewer.buttons && next.refused === viewer.refused) return;
    viewer = next;
    for (const listener of viewerListeners) listener();
  });
}

/**
 * The window that shows this screen, or null outside a remote view and
 * before the desktop said it. A machine whose operator chose no language is
 * read in that window's language, not its operating system's, and its own
 * page names it as that window does rather than This Mac, and its rows,
 * tabs and panes draw with that window's display choices
 * (docs/LOCALIZATION.md; UI_BEHAVIOR.md, Device rail; `displayPreferences.ts`).
 */
export function subscribeViewer(listener: () => void): () => void {
  hearViewer();
  viewerListeners.add(listener);
  return () => viewerListeners.delete(listener);
}

export function readViewer(): Viewer | null {
  return viewer;
}

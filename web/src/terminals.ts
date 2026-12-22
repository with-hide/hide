// One xterm.js instance per attached pane, keyed by pane id.
//
// An instance outlives the tab it is drawn in (PRD S2 D-05, amendment 1):
// the core keeps the panes of the last `ATTACHED_TAB_LIMIT` tabs attached and
// streams their output, so their instances stay alive, fed, and parked out of
// view while another tab is shown. Coming back to a tab shows the last frame
// at once; nothing is re-requested unless the size changed. An instance is
// disposed only when the core reports the pane released or no longer lists
// it (`retainTerminals`), never on a tab switch. A released pane's screen is
// kept as text (`lastScreens.ts`) and drawn into the pane's next instance
// until its first full frame, which clears it; it is not live, so meanwhile
// it has no cursor and takes no selection, link or press (`Instance.last`).
//
// The wheel is the engine's too (PRD S2 B19): the pane has no local scrollback,
// so a wheel batch becomes one `terminal_scroll` per animation frame, which
// goes to the pane's node beside the core, and the pane's holder answers with
// the viewport it now shows.
//
// A pointer gesture follows the routing policy (PRD S2 B20), as a native
// terminal routes it: a program that takes the pointer (the holder says so,
// `terminalView.ts`) gets the press, the drag and the release as
// `terminal_mouse`, unless ⇧ is held; otherwise a drag selects over the
// pane's history, scrolling it while the pointer is past the top or bottom
// edge, and a press that never dragged is sent as a click the holder reports
// only to a program that tracks the mouse. ⌥ + press and a multi-click stay
// xterm's, and so does a press on a link, whose click is the link's
// (`terminalLinkProvider.ts`). A copy of the selection is assembled here
// (`selection.ts`), not by xterm.

import { FitAddon } from "@xterm/addon-fit";
import { UnicodeGraphemesAddon } from "@xterm/addon-unicode-graphemes";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { Terminal, type IDisposable, type ITheme } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { paneAcceptsInput } from "./deviceReach";
import { afterComposition } from "./afterComposition";
import { followComposition, type ComposedText } from "./composedText";
import { followInputMethodEdits, type InputMethodEdits } from "./inputMethodEdits";
import { submitExplorerImage, submitFiles } from "./attachments";
import { copiedExplorerFile, isImageDrag, terminalPathText, type ExplorerDrag } from "./explorerDrag";
import { useUiStore } from "./ui";
import { localDeviceId } from "./snapshot";
import { keySystem } from "./host";
import { terminalKey } from "./keys";
import { noteWriteComplete, probeEnabled } from "./probe";
import { loadTerminalRenderer } from "./terminalRenderer";
import { cellWidth, holdTerminalFont, setTerminalFontFamily, terminalFontFamily, watchPixelRatio, type TerminalFont } from "./terminalFonts";
import { linkedCore } from "./keptThreads";
import { forgetLastScreen, keepLastScreen, lastScreen, lastScreensKept, retainLastScreens } from "./lastScreens";
import { remoteControl, remoteTargetOfPane } from "./remote";
import { keyPayload, noteTerminalFocus } from "./keyTarget";
import { autoscrollRows, bufferRow, drawnSelection, orderPoints, selectionToText, type CellRow, type HistoryPoint } from "./selection";
import { followWraps, forgetWraps, paneRowWraps } from "./terminalWrap";
import { followView, forgetView, terminalView, type View } from "./terminalView";
import { forgetBellLines, queueBellLines, type BellColors } from "./terminalBellLines";
import { osc8Handler, registerTerminalLinks, terminalLinkAtCell, terminalPathOwner, type LinkState, type TerminalContextLink, type TerminalLinkActions } from "./terminalLinkProvider";
import { isHtmlFile } from "./address";
import { pointerModifiers, wheelRows } from "./wheel";
import { SHELL_DRAG_ATTRIBUTES, shellDragging } from "./shellDrag";
import { useShellStore, type TerminalChunk } from "./store";
import { outsideFilesShown } from "./externalFiles";
import { catalogWorkspaces, type SnapshotRest } from "./snapshot";
import type { DispatchFn } from "./ws";
import { isGuestPaneId } from "./guestWork";
import type { ClipboardContent } from "./clipboard";

/** What a terminal asks of the shell's actions: where a clicked link goes, and the clipboard its copy and paste use. */
export type TerminalActions = TerminalLinkActions & {
  copyText(text: string, what: string): Promise<boolean>;
  readsClipboard: boolean;
  readClipboard(what: string): Promise<ClipboardContent | null>;
};

type Instance = {
  /** Mutable routing address; the engine may rekey it while retaining the terminal. */
  paneId: string;
  identity: string | null;
  term: Terminal;
  fit: FitAddon;
  /** Lives with the instance, including while parked; no retry after fallback. */
  renderer: IDisposable | null;
  dispatch: DispatchFn;
  /** Where a clicked link goes and the clipboard copy and paste use; replaced on every attach, like `dispatch`. */
  actions: TerminalActions;
  /** Whether the pointer is over a link. */
  link: LinkState;
  scale: number;
  /** The fonts for its size, held while it lives (`terminalFonts.ts`). */
  font: TerminalFont;
  /** The element the terminal was opened in; it moves between a host and the parking lot. */
  element: HTMLDivElement;
  /** The pane host it is shown in, or null while parked. */
  host: HTMLElement | null;
  /** Shown in a View tab beside another session: taking the keys there chooses no pane, so its own tab stays where it is. */
  beside: boolean;
  observer: ResizeObserver | null;
  /** A self-contained snapshot arrived while parked; the next show asks for a full frame. */
  stale: boolean;
  /** It draws the pane's kept screen (`lastScreens.ts`), not a live one, until the first full frame. */
  last: boolean;
  /** The grid the core last got from this instance, so a host resize that keeps it sends nothing; null when the core may not have one. */
  grid: { cols: number; rows: number } | null;
  /** What the core last got measured with that grid (`floorMeasure`), as sent. */
  floor: string | null;
  /** Wheel rows accumulated toward the next flush, and the pending flush. */
  wheel: { rows: number; remainder: number; column: number; row: number; modifiers: number; frame: number | null };
  /** The drag selection, in history rows, with every row it covers as last shown. */
  selection: Selection | null;
  /** The primary press being held, or null. */
  gesture: SelectGesture | ProgramGesture | null;
  /** The view the last frame left, to tell a frame that shows another screen. */
  lastView: View | null;
  /** True while this module changes xterm's selection itself. */
  drawing: boolean;
  /** The copy text of a selection none of which is on screen, held in the textarea for ⌘C. */
  kept: string | null;
  /**
   * An input method just finished a composition and xterm has not sent it
   * yet: it sends the composed text one task after `compositionend`, once the
   * textarea holds the final syllable (its `CompositionHelper`). Set by
   * `composedText.ts`.
   */
  commitPending: boolean;
  /** Inputs waiting behind that commit or an earlier held input, in order. */
  keysWaiting: number;
  /** Sends what an input method changes outside a composition; from the terminal's first open. */
  inputMethod: InputMethodEdits | null;
  /** The composed text the program has not had yet; from the terminal's first open. */
  composed: ComposedText<ReturnType<typeof takeKeyPayload>> | null;
  disposeHandlers: () => void;
};

/**
 * A drag selection from where it was pressed to where the pointer is, in
 * history rows (`selection.ts`), so it stays on its text while the history
 * scrolls under it. Each row it covers is read whenever a frame shows it, so
 * a copy has the rows scrolled away too.
 */
type Selection = {
  anchor: HistoryPoint;
  head: HistoryPoint;
  rows: Map<number, { cells: CellRow; wraps: boolean | null }>;
  /** What xterm draws of it now, to draw again only on a change. */
  drawn: string | null;
  /** The width it was made at; another width rewraps every row. */
  cols: number;
};

/** A press that selects: a click until it drags. */
type SelectGesture = {
  kind: "select";
  press: { column: number; row: number };
  anchor: HistoryPoint;
  pointer: { clientX: number; clientY: number };
  dragged: boolean;
  modifiers: number;
  /** A scroll sent for the drag whose frame has not come, with when to stop waiting for it. */
  scroll: { top: number; until: number } | null;
  /** The autoscroll interval while the pointer is past the top or bottom edge. */
  timer: number | null;
  capped?: boolean;
  listeners: () => void;
};

/** A press the program takes: its drag and release go to the program too. */
type ProgramGesture = {
  kind: "program";
  cell: { column: number; row: number };
  /** The cell the pointer reached past the grid's edge, or null over the grid. */
  outside: { column: number; row: number } | null;
  /** The motion waiting for the next animation frame. */
  motion: number | null;
  modifiers: number;
  listeners: () => void;
};

/** The most history rows one drag selects (each kept as its cells until the selection ends). */
const MAX_SELECTION_ROWS = 20_000;
/** How often a drag past the screen's edge scrolls. */
const AUTOSCROLL_MS = 30;
/** How long a drag's scroll waits for its frame before the next may go. */
const SCROLL_ANSWER_MS = 500;

const instances = new Map<string, Instance>();

let identityCatalog: SnapshotRest | null | undefined;
const identities = new Map<string, string>();
/** The terminals whose pane still runs what it ran: neither asleep nor failed to start again. */
const standing = new Set<string>();
let reconciledCatalog: SnapshotRest | null | undefined;

function terminalIdentity(paneId: string): string | null {
  const rest = useShellStore.getState().rest;
  if (identityCatalog !== rest) {
    identityCatalog = rest;
    identities.clear();
    standing.clear();
    for (const workspace of catalogWorkspaces(rest)) {
      for (const checkout of workspace.checkouts) {
        for (const tab of checkout.tabs) {
          for (const pane of tab.panes) {
            if (!pane.terminal_id) continue;
            const identity = JSON.stringify([workspace.device_id, pane.terminal_id]);
            identities.set(pane.id, identity);
            if (!pane.sleep && !pane.failed_terminal_id) standing.add(identity);
          }
        }
      }
    }
  }
  return identities.get(paneId) ?? null;
}

/** Readdress once per snapshot, before an old host parks or a new one attaches. */
function reconcileTerminalIds() {
  const rest = useShellStore.getState().rest;
  if (reconciledCatalog === rest) return;
  reconciledCatalog = rest;
  const attached = new Set(attachedPaneIds());
  const addresses = new Map<string, string | null>();
  for (const paneId of attached) {
    const identity = terminalIdentity(paneId);
    if (identity) addresses.set(identity, addresses.has(identity) ? null : paneId);
  }
  for (const [previous, instance] of instances) {
    instance.identity ??= terminalIdentity(previous);
    if (!instance.identity || attached.has(previous)) continue;
    const current = addresses.get(instance.identity);
    if (!current || instances.has(current)) continue;
    instances.delete(previous);
    instance.paneId = current;
    instance.element.dataset.terminal = current;
    instances.set(current, instance);
  }
}

/** One inert image of a cached terminal, without fitting or attaching its PTY. */
export function mountTerminalPreview(paneId: string, host: HTMLElement): boolean {
  reconcileTerminalIds();
  const instance = instances.get(paneId);
  if (!instance) return false;
  const canvases = [...instance.element.querySelectorAll("canvas")];
  if (canvases.reduce((pixels, canvas) => pixels + canvas.width * canvas.height, 0) > 16_777_216) return false;
  const clone = instance.element.cloneNode(true) as HTMLElement;
  const copies = [...clone.querySelectorAll("canvas")];
  for (const [index, canvas] of canvases.entries()) {
    const copy = copies[index];
    if (!copy) return false;
    const context = copy.getContext("2d");
    if (!context) return false;
    context.drawImage(canvas, 0, 0);
  }
  clone.setAttribute("aria-hidden", "true");
  clone.inert = true;
  clone.style.pointerEvents = "none";
  clone.removeAttribute("data-terminal");
  for (const element of clone.querySelectorAll("[id]")) element.removeAttribute("id");
  host.replaceChildren(clone);
  return true;
}

/** Keys that end nothing by themselves: the chord they begin may be Copy. */
const MODIFIER_KEYS = new Set(["Meta", "Control", "Shift", "Alt", "AltGraph", "CapsLock", "Fn", "OS"]);

/** The most lines one `terminal_scroll` carries (hided reads a u16). */
const SCROLL_LINES_MAX = 65535;

let parking: HTMLDivElement | null = null;

/** A hidden lot in the document, so a parked terminal keeps its canvas and layout state. */
function parkingLot(): HTMLDivElement {
  if (!parking) {
    parking = document.createElement("div");
    parking.hidden = true;
    parking.dataset.terminalParking = "true";
    document.body.append(parking);
  }
  return parking;
}

function token(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

const ANSI = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"] as const;

/** The terminal's colors from the current theme's tokens, ANSI 16 included. */
function terminalTheme(): ITheme {
  const theme: Record<string, string> = {
    background: token("--background"),
    foreground: token("--foreground"),
    cursor: token("--foreground"),
    cursorAccent: token("--background"),
    selectionBackground: token("--terminal-selection"),
  };
  for (const name of ANSI) {
    theme[name] = token(`--terminal-${name}`);
    theme[`bright${name[0]?.toUpperCase()}${name.slice(1)}`] = token(`--terminal-bright-${name}`);
  }
  return theme;
}

/**
 * Re-color every terminal after a theme change. The instances are kept, so a
 * pane's content, scroll position and a half-typed line stay (B13).
 */
export function applyTerminalTheme() {
  const theme = terminalTheme();
  for (const instance of instances.values()) {
    instance.term.options.theme = theme;
    queueBellLines(instance.term, bellLineColors);
  }
}

function tokenPx(name: string): number {
  const value = Number.parseFloat(token(name));
  if (!Number.isFinite(value)) throw new Error(`token ${name} is not a length`);
  return value;
}

/** Appearance's Terminal text size, or null for the token's until the core reports one. */
let baseFontSize: number | null = null;

function fontSizeAt(scale: number): number {
  return sizeAt(baseFontSize, scale);
}

/** A terminal's font size for a pane at `scale`, with Appearance's Terminal text size `base` (null for the token's). */
function sizeAt(base: number | null, scale: number): number {
  return Math.round((base ?? tokenPx("--text-terminal-base")) * scale);
}

/**
 * Applies Appearance's Terminal text size to every terminal, each still
 * multiplied by its own pane's scale; a pane whose size moved sends its new
 * fit as `terminal_resize`, as a pane's own zoom does. A pane whose size
 * rounds to the one it had still sends its measure, taken at the new size,
 * since the core judges no measure of a size it no longer has.
 */
export function applyTerminalFontSize(size: number | null) {
  if (baseFontSize === size) return;
  baseFontSize = size;
  warmTerminalFonts();
  for (const instance of instances.values()) {
    if (instance.term.options.fontSize === fontSizeAt(instance.scale)) sendGrid(instance.paneId, instance, false, true);
    else applyFont(instance, false);
  }
}

/**
 * Applies General's Terminal font, the installed font every terminal draws
 * in ahead of the `--font-mono` token; empty is the token alone. A pane
 * whose cell it changes sends its new fit.
 */
export function applyTerminalFontFamily(family: string) {
  if (!setTerminalFontFamily(family)) return;
  warmTerminalFonts();
  for (const instance of instances.values()) applyFont(instance, true);
}

/** Fits the icon font for the base size before a terminal asks for it, so the first one draws its icons at once. */
function warmTerminalFonts() {
  holdTerminalFont(fontSizeAt(1), token("--font-mono")).release();
}

let pixelRatioWatched = false;

/** The fallbacks are fitted in device pixels, so another display or the browser's zoom fits them again. */
function watchFontPixelRatio() {
  if (pixelRatioWatched) return;
  pixelRatioWatched = true;
  watchPixelRatio(() => {
    for (const instance of instances.values()) applyFont(instance, true);
  });
}

/**
 * Points the terminal at the fonts for its size: it holds the fitted set for
 * that size, the Terminal font and the pixel ratio, draws in its family, and
 * sends the fit (only a changed one with `onlyChanged`).
 */
function applyFont(instance: Instance, onlyChanged: boolean) {
  const size = fontSizeAt(instance.scale);
  const previous = instance.font;
  instance.font = holdTerminalFont(size, token("--font-mono"));
  previous.release();
  instance.term.options.fontSize = size;
  instance.term.options.fontFamily = instance.font.family();
  sendGrid(instance.paneId, instance, false, onlyChanged);
  followFont(instance);
}

/**
 * Once the fallbacks for the held size are fitted, draws in them. xterm
 * measures its cell again on the family change, so the fit that goes out
 * is measured with every font loaded; only a changed grid is sent.
 */
function followFont(instance: Instance) {
  const font = instance.font;
  void font.ready.then(() => {
    if (instance.font !== font || instances.get(instance.paneId) !== instance) return;
    if (instance.term.options.fontFamily === font.family()) return;
    instance.term.options.fontFamily = font.family();
    sendGrid(instance.paneId, instance, false, true);
  });
}

function decodeChunk(chunk: TerminalChunk): Uint8Array | null {
  if (!chunk.bytes_base64) return null;
  const binary = atob(chunk.bytes_base64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

function bytesBase64(bytes: Uint8Array): string {
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary);
}

export function feedChunks(chunks: TerminalChunk[]) {
  reconcileTerminalIds();
  for (const chunk of chunks) {
    const instance = instances.get(chunk.pane_id);
    if (!instance) continue;
    const bytes = decodeChunk(chunk);
    if (!bytes) continue;
    if (probeEnabled()) {
      const term = instance.term;
      term.write(bytes, () => {
        afterFrame(instance);
        noteWriteComplete(term);
      });
    } else {
      instance.term.write(bytes, () => afterFrame(instance));
    }
  }
}

/** A self-contained snapshot may follow a core restart; every pane redraws from its next full frame. */
export function resetAllTerminals() {
  retainLastScreens(new Set());
  for (const instance of instances.values()) {
    endGesture(instance);
    clearSelection(instance);
    instance.term.reset();
    forgetWraps(instance.term);
    forgetView(instance.term);
    forgetBellLines(instance.term);
    instance.lastView = null;
    instance.grid = null;
    setLast(instance, false);
    if (!instance.host) instance.stale = true;
  }
}

/** Marks the instance as drawing its pane's kept screen; the mark also takes the pointer off the cells (`createInstance`). */
function setLast(instance: Instance, last: boolean) {
  instance.last = last;
  instance.element.toggleAttribute("data-last-screen", last);
}

/** The terminals whose program still runs, by pane: a screen kept of any other is of a program that is gone. */
function runningTerminals(): Map<string, string> {
  const running = new Map<string, string>();
  for (const pane of useShellStore.getState().rest?.terminal?.panes ?? []) {
    const identity = terminalIdentity(pane.pane_id);
    if (identity && standing.has(identity) && !pane.closed && !["ended", "unavailable", "closing"].includes(pane.transport_state)) running.set(pane.pane_id, identity);
  }
  return running;
}

/**
 * Whether the pane's first full frame is on its way, the only time its kept
 * screen may stand in for it: its program runs, and the core and the pane's
 * device are linked.
 */
function comingBack(paneId: string, running = runningTerminals()): boolean {
  return running.has(paneId) && !!linkedCore() && paneAcceptsInput(paneId);
}

/** Draws the pane's kept screen into its new instance, at the grid it was left at only: rows of another grid would wrap or stand elsewhere. */
function drawLastScreen(instance: Instance) {
  const { term, grid } = instance;
  const kept = instance.identity ? lastScreen(instance.identity) : null;
  if (!kept || grid?.cols !== kept.cols || grid.rows !== kept.rows || !comingBack(instance.paneId)) return;
  setLast(instance, true);
  if (term.unicode.activeVersion !== kept.widths) term.unicode.activeVersion = kept.widths;
  writeNow(term, kept.text);
  queueBellLines(term, bellLineColors);
}

/**
 * Parses `text` before this returns. xterm's `write` parses in a later task,
 * which the browser may paint before, and the pane then shows one blank
 * frame; its core still has the write that does not wait, which its typings
 * leave out. Without it the text comes one frame late.
 */
function writeNow(term: Terminal, text: string) {
  const core = (term as unknown as { _core: { _writeBuffer?: { writeSync?(data: string): void } } })._core;
  if (core._writeBuffer?.writeSync) core._writeBuffer.writeSync(text);
  else term.write(text);
}

/** Takes a kept screen off again, once what is already on its way to the terminal was read: a full frame in it is live and stays. */
function clearLastScreen(instance: Instance) {
  instance.term.write("", () => {
    if (!instance.last) return;
    instance.term.reset();
    forgetBellLines(instance.term);
    setLast(instance, false);
  });
}

/**
 * Follows a change of the snapshot or of the core's link: takes the kept
 * screen off every pane whose full frame is no longer on its way, and lets
 * the one kept of a program that is gone go, so what runs there next never
 * starts under it.
 */
export function settleLastScreens() {
  const waiting = [...instances.values()].filter((instance) => instance.last);
  if (waiting.length === 0 && lastScreensKept() === 0) return;
  const running = runningTerminals();
  for (const instance of waiting) if (!comingBack(instance.paneId, running)) clearLastScreen(instance);
  retainLastScreens(new Set(running.values()));
}

export function terminalFor(paneId: string | null): Terminal | null {
  return paneId ? (instances.get(paneId)?.term ?? null) : null;
}

/**
 * True while `focusTerminal` moves DOM focus to follow the snapshot, so the
 * textarea's focus listener does not report the core's own move back to it
 * as an operator action; that echo, met by the engine's later confirmation of the
 * previous move, kept two panes trading focus on a slow runner.
 */
let followingSnapshot = false;

/** Moves keyboard focus to the pane the snapshot names; not an operator action. */

export function focusTerminal(paneId: string) {
  // Every return to a pane follows its visible body, including lane/dialog
  // closure and a device's unzoom, which keeps the pane mounted.
  // A toggle updates the window choice before React removes the old cover.
  // Its closing composer must not take focus back from the live terminal.
  const cover = useUiStore.getState().paneConversation?.paneId === paneId ? document.querySelector<HTMLElement>("[data-pane-conversation]") : null;
  if (cover?.dataset.paneConversation === paneId) {
    const composer = cover.querySelector<HTMLTextAreaElement>("[data-desk-composer-input]:not(:disabled)");
    if (composer && !composer.closest("[inert]")) composer.focus();
    else (cover.querySelector<HTMLButtonElement>("[data-thread-reclaim]") ?? cover).focus();
    return;
  }
  const instance = instances.get(paneId);
  if (!instance) return;
  followingSnapshot = true;
  try {
    instance.term.focus();
  } finally {
    followingSnapshot = false;
  }
}

/**
 * Gives keyboard focus back after a sheet or dialog closes. A terminal gets it
 * through `focusTerminal` on the pane the core says is focused, never by
 * re-focusing the textarea that held it: that focus would be reported as the
 * operator moving to that pane, and undo a move the dialog itself caused (a
 * created worktree's pane). Any other element simply takes focus back.
 */
export function restoreFocus(previous: HTMLElement | null) {
  if (previous?.closest(".xterm")) {
    // A session's terminal in a View tab is not the pane the core has focused, and taking the keys back there reports nothing.
    const beside = [...instances.values()].find((instance) => instance.beside && instance.host !== null && instance.element.contains(previous));
    const paneId = beside?.paneId ?? useShellStore.getState().focusedPaneId;
    if (paneId) focusTerminal(paneId);
    return;
  }
  if (previous?.isConnected) previous.focus();
}

/**
 * Whether the pane's terminal is on this window's screen now: in a pane
 * host, not parked. Only the shown tab's panes get a host (only the zoomed
 * one under a zoom), so a pane kept attached behind another tab, another
 * screen or a zoom has none.
 */
export function terminalShown(paneId: string): boolean {
  return instances.get(paneId)?.host?.isConnected ?? false;
}

/** Whether the pane's terminal is shown in a session's tab on a desk now, outside its own tab (`attachTerminal`'s `beside`). */
export function terminalShownBeside(paneId: string): boolean {
  const instance = instances.get(paneId);
  return instance?.beside === true && instance.host !== null;
}

/** Pane ids that currently hold an instance, shown or parked (measurement and e2e seam). */
export function liveTerminalIds(): string[] {
  return [...instances.keys()];
}

/** Pane ids the core streams right now: listed in the terminal section and not released. */
export function attachedPaneIds(): string[] {
  return (useShellStore.getState().rest?.terminal?.panes ?? [])
    .filter((pane) => pane.transport_state !== "released")
    .map((pane) => pane.pane_id);
}

/** Disposes an instance the core no longer streams, keeping its screen while the core still lists the pane, as `released`. */
function letGo(paneId: string, instance: Instance) {
  const listed = useShellStore.getState().rest?.terminal?.panes?.some((pane) => pane.pane_id === paneId);
  if (listed && instance.identity) keepLastScreen(instance.identity, instance.term);
  disposeInstance(paneId, instance);
}

function disposeInstance(paneId: string, instance: Instance) {
  instance.disposeHandlers();
  instance.font.release();
  instance.renderer?.dispose();
  forgetBellLines(instance.term);
  instance.term.dispose();
  instance.element.remove();
  instances.delete(paneId);
}

/**
 * Fits the terminal to its host and sends the grid out when it changed. The
 * grid follows the rectangle drawn for the pane the moment it is drawn,
 * whether or not the engine has confirmed the layout behind it (PRD
 * grid-ahead-of-herdr D-03): the PTY size is this controller's to set, so a
 * layout the engine draws differently only moves the host once more and the
 * observer sends that fit too.
 */
/**
 * What the core's pane floor judges this pane's tab by (docs/UI_BEHAVIOR.md,
 * The pane floor), in CSS pixels: the pane's own cell, and the width of the
 * tab's canvas its panes are laid out in, the inset a terminal stands from
 * each side of its pane and the cell at no per-pane scale; with the text
 * scale, Terminal text size and Terminal font they were measured at, so the
 * core takes no measure of a setting it has since changed.
 */
export type FloorMeasure = {
  cell_px: number;
  canvas_px: number;
  inset_px: number;
  base_cell_px: number;
  scale: number;
  font_size: number | null;
  font_family: string;
};

/**
 * The pane's measure (`FloorMeasure`). Null for a pane drawn outside a tab's
 * canvas, a pair view's, and where a cell cannot be measured; the core then
 * takes the tab as not measured, which refuses a split right rather than
 * allowing one it cannot judge.
 */
function floorMeasure(instance: Instance): FloorMeasure | null {
  const canvas = instance.host?.closest<HTMLElement>("[data-canvas]");
  if (!canvas || canvas.dataset.pairedCanvas === "true" || canvas.clientWidth <= 0) return null;
  try {
    const family = terminalFontFamily();
    const mono = token("--font-mono");
    return {
      cell_px: cellWidth(fontSizeAt(instance.scale), family, mono),
      canvas_px: canvas.clientWidth,
      inset_px: tokenPx("--spacing-sm"),
      base_cell_px: cellWidth(fontSizeAt(1), family, mono),
      scale: instance.scale,
      font_size: baseFontSize,
      font_family: family,
    };
  } catch {
    return null;
  }
}

function sendGrid(paneId: string, instance: Instance, newView: boolean, onlyChanged = false) {
  if (!instance.host) return;
  instance.fit.fit();
  const { term } = instance;
  if (term.cols < 2 || term.rows < 2) {
    // A host not laid out yet sent nothing, so its real size must go out.
    instance.grid = null;
    return;
  }
  if (instance.last && (instance.grid?.cols !== term.cols || instance.grid.rows !== term.rows)) clearLastScreen(instance);
  // The measure goes with the grid even when the grid kept its size, since a
  // wider canvas or another cell moves what the floor says without moving it.
  const measured = isGuestPaneId(paneId) ? null : floorMeasure(instance);
  const floor = measured ? JSON.stringify(measured) : null;
  if (onlyChanged && instance.grid?.cols === term.cols && instance.grid.rows === term.rows && instance.floor === floor) return;
  instance.floor = floor;
  instance.grid = { cols: term.cols, rows: term.rows };
  instance.dispatch({
    schema_version: 2,
    kind: "terminal_viewport",
    payload: { pane_id: paneId, cols: term.cols, rows: term.rows, new_view: newView },
  });
  const resize = resizeEvent(paneId, term.cols, term.rows, measured);
  if (resize) instance.dispatch(resize);
}

/**
 * A shown pane's host changed size. While a shell drag runs (a column's edge moving the box beside it, live) the box
 * follows the pointer but the grid waits: the pane is marked pending and nothing is fitted or sent, and once the drag
 * mark goes each pending pane still shown fits and sends its grid once (operator decision 2026-12-12, mission-148,
 * Hide Bot thread 105). So a drag costs one `terminal_viewport` and one `terminal_resize` per pane, not one per pointer move,
 * and the program in the pane reflows once.
 */
function hostResized(instance: Instance) {
  if (!shellDragging()) {
    sendGrid(instance.paneId, instance, false, true);
    return;
  }
  gridsAfterDrag.add(instance.paneId);
  watchDragEnd();
}

/** Panes whose host resized during a shell drag, fitted when it ends. */
const gridsAfterDrag = new Set<string>();
let dragWatch: MutationObserver | null = null;

/** Watches the root's drag mark until it goes, then fits each pending pane once; one watch at a time, gone with the drag. */
function watchDragEnd() {
  if (dragWatch || typeof MutationObserver === "undefined") return;
  dragWatch = new MutationObserver(() => {
    if (shellDragging()) return;
    dragWatch?.disconnect();
    dragWatch = null;
    const pending = [...gridsAfterDrag];
    gridsAfterDrag.clear();
    for (const paneId of pending) {
      const instance = instances.get(paneId);
      // A pane parked or closed meanwhile fits when it is shown again, as any attach does.
      if (instance?.host) sendGrid(paneId, instance, false, true);
    }
  });
  dragWatch.observe(document.documentElement, { attributes: true, attributeFilter: [...SHELL_DRAG_ATTRIBUTES] });
}

/**
 * The core's `terminal_resize` for a pane's grid, with what the window
 * measured to fit it. A device's pane (`remote:`) carries its measure as this
 * machine's do, since the core judges its splits too; another machine's pane
 * running here (`guest:`) is sized by its own node from the view (hided's
 * tap), so the core, which holds no such pane, is sent nothing.
 */
export function resizeEvent(paneId: string, cols: number, rows: number, floor: FloorMeasure | null) {
  if (isGuestPaneId(paneId)) return null;
  return { schema_version: 2, kind: "terminal_resize", payload: { pane_id: paneId, cols, rows, ...(floor ? { floor } : {}) } };
}


/** Asks the core for a full frame of the pane; used after every self-contained snapshot. */
export function requestView(paneId: string) {
  const instance = instances.get(paneId);
  if (!instance) return;
  instance.stale = false;
  sendGrid(paneId, instance, true);
}

/** Applies the core's per-pane text scale; the new fit goes out as `terminal_resize` (PRD S2 B13). */
export function setTextScale(paneId: string, scale: number) {
  const instance = instances.get(paneId);
  if (!instance || instance.scale === scale) return;
  instance.scale = scale;
  applyFont(instance, false);
}

/**
 * Keeps or drops the copy text of a selection no row of which is on screen.
 * The terminal's input textarea holds it selected while kept, since the
 * browser fires a copy event (⌘C, the Edit menu) only for a selection to
 * copy; `onCopy` then puts the text on the clipboard.
 */
function setKept(instance: Instance, text: string | null) {
  if (instance.kept === text) return;
  instance.kept = text;
  const area = instance.term.textarea;
  if (!area) return;
  area.value = text ?? "";
  if (text !== null && document.activeElement === area) area.select();
}

/** The terminal's textarea was focused: xterm empties it on blur, so the kept text is put back. */
function holdKept(instance: Instance) {
  const area = instance.term.textarea;
  if (!area || instance.kept === null) return;
  area.value = instance.kept;
  area.select();
}

/** Whether Copy has something to take: a drag selection, or one xterm drew itself (a double or triple click). */
function hasCopyText(instance: Instance): boolean {
  return instance.selection !== null || instance.term.hasSelection();
}

/** Ends the pane's drag selection and its highlight. */
function clearSelection(instance: Instance) {
  const had = instance.selection !== null;
  instance.selection = null;
  setKept(instance, null);
  if (had) drawing(instance, () => instance.term.clearSelection());
}

/** Runs `change` to xterm's selection as this module's own drawing, which the selection listener ignores. */
function drawing(instance: Instance, change: () => void) {
  instance.drawing = true;
  try {
    change();
  } finally {
    instance.drawing = false;
  }
}

/** The history row the screen's top row is, 0 while the holder has not said (`terminalView.ts`). */
function viewTop(instance: Instance): number {
  return terminalView(instance.term)?.top ?? 0;
}

/**
 * Reads the selected rows the screen shows now into the selection, so a copy
 * finds every row it covers, those scrolled away included: a row is read
 * each time a frame shows it, and a drag reaches a row only by showing it.
 */
function recordRows(instance: Instance, selection: Selection) {
  const { term } = instance;
  const [start, end] = orderPoints(selection.anchor, selection.head);
  const top = viewTop(instance);
  const first = Math.max(start.row - top, 0);
  const last = Math.min(end.row - top, term.rows - 1);
  if (first > last) return;
  const buffer = term.buffer.active;
  const wraps = paneRowWraps(term, instance.paneId, first, last);
  for (let y = first; y <= last; y += 1) {
    selection.rows.set(top + y, { cells: bufferRow(buffer.getLine(y), term.cols), wraps: wraps?.[y - first] ?? null });
  }
}

/** Draws the part of the selection on screen, or keeps its copy text when none of it is. */
function drawSelection(instance: Instance, selection: Selection) {
  const { term } = instance;
  const [start, end] = orderPoints(selection.anchor, selection.head);
  const drawn = drawnSelection(start, end, viewTop(instance), term.rows, term.cols);
  const key = drawn ? `${drawn.column},${drawn.row},${drawn.length}` : "";
  if (key === selection.drawn) return;
  selection.drawn = key;
  drawing(instance, () => (drawn ? term.select(drawn.column, drawn.row, drawn.length) : term.clearSelection()));
  // Rows off screen are not read again, so the text is taken once, as the
  // last of it leaves the screen.
  setKept(instance, drawn ? null : ownText(instance, selection));
}

/** The text of the drag selection, or null when a row it covers was never shown, which the log records. */
function ownText(instance: Instance, selection: Selection): string | null {
  const [start, end] = orderPoints(selection.anchor, selection.head);
  const rows: CellRow[] = [];
  const wraps: (boolean | null)[] = [];
  for (let row = start.row; row <= end.row; row += 1) {
    const read = selection.rows.get(row);
    if (!read) {
      useShellStore.getState().noteDiagnostic(`terminal.selection_row_unread pane=${instance.paneId} row=${row} from=${start.row} to=${end.row}`);
      return null;
    }
    rows.push(read.cells);
    wraps.push(read.wraps);
  }
  return selectionToText(rows, start.column, end.column, wraps);
}

/**
 * Runs after a frame is drawn while the pane has a selection or a gesture:
 * a frame that shows another screen (the alternate one, a cleared history or
 * another width) ends the selection, since its history rows name other text;
 * a drag follows its pointer onto the rows the frame brought; and the
 * selection reads the rows it shows and draws its part on screen.
 */
/** The words and the band a bell line is drawn in, from the tokens, so they follow the theme. */
function bellLineColors(): BellColors {
  return { foreground: token("--terminal-letter-text"), background: token("--terminal-letter-band") };
}

function afterFrame(instance: Instance) {
  queueBellLines(instance.term, bellLineColors);
  const view = terminalView(instance.term);
  const selection = instance.selection;
  const last = instance.lastView;
  instance.lastView = view;
  if (selection && (selection.cols !== instance.term.cols
    || (last && view && (view.alternate !== last.alternate || view.bottom < last.bottom)))) {
    clearSelection(instance);
  }
  const gesture = instance.gesture;
  if (gesture?.kind === "select") {
    if (gesture.scroll && view?.top !== gesture.scroll.top) gesture.scroll = null;
    followPointer(instance, gesture);
  }
  if (instance.selection) {
    recordRows(instance, instance.selection);
    drawSelection(instance, instance.selection);
  }
}

function flushWheel(paneId: string, instance: Instance) {
  const wheel = instance.wheel;
  wheel.frame = null;
  const gesture = instance.gesture?.kind === "select" ? instance.gesture : null;
  // While a drag selects, one wheel at a time and never a whole screen, so
  // every row it passes is shown and read; the rest waits for its frame.
  if (gesture?.scroll && performance.now() < gesture.scroll.until) {
    if (wheel.rows !== 0) wheel.frame = requestAnimationFrame(() => flushWheel(paneId, instance));
    return;
  }
  const rows = gesture ? Math.sign(wheel.rows) * Math.min(Math.abs(wheel.rows), instance.term.rows - 1) : wheel.rows;
  wheel.rows -= rows;
  if (rows === 0) return;
  // Without the holder's view the rows a selection covers cannot be told
  // apart from the ones the wheel brings, so it ends.
  if (!terminalView(instance.term)) clearSelection(instance);
  if (gesture) gesture.scroll = { top: viewTop(instance), until: performance.now() + SCROLL_ANSWER_MS };
  instance.dispatch({
    schema_version: 2,
    kind: "terminal_scroll",
    payload: {
      pane_id: paneId,
      // A DOM deltaY grows downward while AppKit's scrollingDeltaY grows
      // upward, so this ternary reads the DOM sign, not AppKit's; the engine's
      // `up` shows older lines. The core's line count is
      // a u16, so a scripted burst is clamped rather than refused.
      direction: rows > 0 ? "down" : "up",
      lines: Math.min(Math.abs(rows), SCROLL_LINES_MAX),
      column: wheel.column,
      row: wheel.row,
      modifiers: wheel.modifiers,
    },
  });
}

function onWheel(paneId: string, instance: Instance, event: WheelEvent) {
  // The wheel has one owner. Left to xterm, a buffer without scrollback
  // (ours always, and any alternate-screen program) turns the same event
  // into cursor-key bytes on the PTY, and a mouse-tracking program gets
  // xterm's own wheel report; the engine decides both from terminal_scroll.
  event.stopImmediatePropagation();
  // ⌥ + wheel stays with the browser: nothing to the engine and nothing to
  // the PTY.
  if (event.altKey) return;
  event.preventDefault();
  const geometry = cellGeometry(instance);
  if (!geometry) return;
  const wheel = instance.wheel;
  const moved = wheelRows(event.deltaY, event.deltaMode, geometry.rowHeight, wheel.remainder);
  wheel.remainder = moved.remainder;
  wheel.rows += moved.rows;
  const cell = cellAt(geometry, event);
  wheel.column = cell.column;
  wheel.row = cell.row;
  wheel.modifiers = pointerModifiers(event);
  if (wheel.frame === null) wheel.frame = requestAnimationFrame(() => flushWheel(paneId, instance));
}

type CellGeometry = { rect: DOMRect; cols: number; rows: number; colWidth: number; rowHeight: number };

/**
 * The shown pane's cell grid, or null while parked. The grid is read from
 * xterm's own screen element, which is exactly `cols` by `rows` cells: the
 * host is larger by the fit's remainder, so a cell derived from the host
 * drifts by up to one row and one column toward the far edge, which is where
 * a one-row button in a full-screen program sits.
 */
function cellGeometry(instance: Instance): CellGeometry | null {
  if (!instance.host) return null;
  const { term } = instance;
  const screen = instance.element.querySelector(".xterm-screen");
  if (!screen) return null;
  const rect = screen.getBoundingClientRect();
  return {
    rect,
    cols: term.cols,
    rows: term.rows,
    colWidth: term.cols > 0 ? rect.width / term.cols : 0,
    rowHeight: term.rows > 0 ? rect.height / term.rows : 0,
  };
}

/** The zero-based cell under the pointer, clamped to the grid. */
function cellAt(geometry: CellGeometry, event: { clientX: number; clientY: number }): { column: number; row: number } {
  const { rect, cols, rows, colWidth, rowHeight } = geometry;
  return {
    column: colWidth > 0 ? Math.max(0, Math.min(cols - 1, Math.floor((event.clientX - rect.left) / colWidth))) : 0,
    row: rowHeight > 0 ? Math.max(0, Math.min(rows - 1, Math.floor((event.clientY - rect.top) / rowHeight))) : 0,
  };
}

/**
 * The history point under the pointer: the screen row it is over, held to
 * the top or bottom row past the screen's edge, and the column boundary
 * nearest it, so a drag selects whole cells from where it started.
 */
function pointAt(instance: Instance, geometry: CellGeometry, pointer: { clientX: number; clientY: number }): HistoryPoint {
  const { rect, cols, colWidth } = geometry;
  const column = colWidth > 0 ? Math.max(0, Math.min(cols, Math.round((pointer.clientX - rect.left) / colWidth))) : 0;
  return { row: viewTop(instance) + cellAt(geometry, pointer).row, column };
}

/**
 * The cell under the pointer as if the grid went on past its edges: a column
 * or row below zero or past the last one outside it, or null over the grid.
 */
function outsideAt(geometry: CellGeometry, event: { clientX: number; clientY: number }): { column: number; row: number } | null {
  const { rect, cols, rows, colWidth, rowHeight } = geometry;
  if (colWidth <= 0 || rowHeight <= 0) return null;
  const column = Math.floor((event.clientX - rect.left) / colWidth);
  const row = Math.floor((event.clientY - rect.top) / rowHeight);
  return column < 0 || column >= cols || row < 0 || row >= rows ? { column, row } : null;
}

/**
 * Sends a pointer event at `cell`; `outside` is where a held button dragged
 * the pointer past the grid, which the holder tells a program that asked for
 * pixels as it is and any other at `cell`, the grid's nearest.
 */
function sendMouse(
  instance: Instance,
  action: "press" | "release" | "motion",
  cell: { column: number; row: number },
  modifiers: number,
  outside: { column: number; row: number } | null = null,
) {
  instance.dispatch({
    schema_version: 2,
    kind: "terminal_mouse",
    payload: {
      pane_id: instance.paneId,
      action,
      button: "left",
      column: cell.column,
      row: cell.row,
      modifiers,
      ...(outside ? { outside } : {}),
    },
  });
}

/**
 * Starts a gesture for a primary press. A program that takes the pointer
 * gets the press, the drag and the release, as a native terminal gives them,
 * unless ⇧ is held, which selects instead; otherwise a single press starts a
 * drag selection over the pane's history, and a press that never drags is a
 * click the holder reports to the program only if it tracks the mouse. ⌥ +
 * press and a double or triple click stay xterm's (a word, a line), and a
 * press on a link is the link's click.
 */
function onMouseDown(instance: Instance, event: MouseEvent) {
  // A right-click opens the menu, whose Copy still takes the selection.
  // On macOS a ctrl-press is a right-click too.
  if (event.button !== 0 || (event.ctrlKey && keySystem() === "mac")) return;
  endGesture(instance);
  if (instance.link.hovered) return;
  if (instance.last) {
    // Not the pane's screen now, so a press only takes the keyboard.
    event.preventDefault();
    event.stopPropagation();
    instance.term.focus();
    return;
  }
  const geometry = cellGeometry(instance);
  if (!geometry) return;
  const program = terminalView(instance.term)?.mouse === true && !event.shiftKey && !event.altKey;
  if (!program && (event.altKey || event.detail !== 1)) {
    clearSelection(instance);
    return;
  }
  // The gesture is this module's: xterm would start its own selection.
  event.preventDefault();
  event.stopPropagation();
  instance.term.focus();
  const cell = cellAt(geometry, event);
  const modifiers = pointerModifiers(event);
  const move = (moved: MouseEvent) => onPointerMove(instance, moved);
  const up = (released: MouseEvent) => {
    if (released.button === 0) onPointerUp(instance, released);
  };
  // A window that loses focus mid-drag never sees the release: the program
  // is told it now, so it does not keep the button held.
  const blur = () => {
    const gesture = instance.gesture;
    if (gesture?.kind === "program") sendMouse(instance, "release", gesture.cell, gesture.modifiers, gesture.outside);
    endGesture(instance);
  };
  window.addEventListener("mousemove", move, true);
  window.addEventListener("mouseup", up, true);
  window.addEventListener("blur", blur);
  const listeners = () => {
    window.removeEventListener("mousemove", move, true);
    window.removeEventListener("mouseup", up, true);
    window.removeEventListener("blur", blur);
  };
  if (program) {
    clearSelection(instance);
    instance.gesture = { kind: "program", cell, outside: null, motion: null, modifiers, listeners };
    sendMouse(instance, "press", cell, modifiers);
    return;
  }
  clearSelection(instance);
  instance.gesture = {
    kind: "select",
    press: cell,
    anchor: pointAt(instance, geometry, event),
    pointer: { clientX: event.clientX, clientY: event.clientY },
    dragged: false,
    modifiers,
    scroll: null,
    timer: null,
    listeners,
  };
}

function onPointerMove(instance: Instance, event: MouseEvent) {
  const gesture = instance.gesture;
  if (!gesture) return;
  if (gesture.kind === "program") {
    const geometry = cellGeometry(instance);
    if (!geometry) return;
    const cell = cellAt(geometry, event);
    const outside = outsideAt(geometry, event);
    const reached = outside ?? cell;
    const was = gesture.outside ?? gesture.cell;
    if (reached.column === was.column && reached.row === was.row) return;
    gesture.cell = cell;
    gesture.outside = outside;
    gesture.modifiers = pointerModifiers(event);
    // One motion per animation frame, at the cell the pointer reached.
    gesture.motion ??= requestAnimationFrame(() => {
      gesture.motion = null;
      if (instance.gesture === gesture) sendMouse(instance, "motion", gesture.cell, gesture.modifiers, gesture.outside);
    });
    return;
  }
  gesture.pointer = { clientX: event.clientX, clientY: event.clientY };
  followPointer(instance, gesture);
}

function onPointerUp(instance: Instance, event: MouseEvent) {
  const gesture = instance.gesture;
  if (!gesture) return;
  if (gesture.kind === "program") {
    if (gesture.motion !== null) {
      cancelAnimationFrame(gesture.motion);
      gesture.motion = null;
      sendMouse(instance, "motion", gesture.cell, gesture.modifiers, gesture.outside);
    }
    sendMouse(instance, "release", gesture.cell, pointerModifiers(event), gesture.outside);
  } else if (!gesture.dragged) {
    // A click the program hears only if it tracks the mouse.
    sendMouse(instance, "press", gesture.press, gesture.modifiers);
    sendMouse(instance, "release", gesture.press, gesture.modifiers);
  } else if (instance.selection) {
    const [start, end] = orderPoints(instance.selection.anchor, instance.selection.head);
    if (start.row === end.row && start.column === end.column) clearSelection(instance);
  }
  endGesture(instance);
}

/** Ends the pane's gesture, its listeners, its pending motion and its autoscroll. */
function endGesture(instance: Instance) {
  const gesture = instance.gesture;
  if (!gesture) return;
  instance.gesture = null;
  gesture.listeners();
  if (gesture.kind === "program" && gesture.motion !== null) cancelAnimationFrame(gesture.motion);
  if (gesture.kind === "select" && gesture.timer !== null) clearInterval(gesture.timer);
}

/**
 * Moves a drag selection's head to the pointer, on the rows the screen
 * shows now, and scrolls the history while the pointer is past the top or
 * bottom edge, as a native terminal does. The selection is capped at
 * `MAX_SELECTION_ROWS` rows from where it started.
 */
function followPointer(instance: Instance, gesture: SelectGesture) {
  const geometry = cellGeometry(instance);
  if (!geometry) return;
  const head = pointAt(instance, geometry, gesture.pointer);
  if (!gesture.dragged) {
    const cell = cellAt(geometry, gesture.pointer);
    if (cell.column === gesture.press.column && cell.row === gesture.press.row) return;
    gesture.dragged = true;
    instance.selection = { anchor: gesture.anchor, head, rows: new Map(), drawn: null, cols: instance.term.cols };
  }
  const selection = instance.selection;
  if (!selection) return;
  const reach = MAX_SELECTION_ROWS - 1;
  if (Math.abs(head.row - selection.anchor.row) > reach) {
    head.row = selection.anchor.row + Math.sign(head.row - selection.anchor.row) * reach;
    if (!gesture.capped) useShellStore.getState().noteDiagnostic(`terminal.selection_capped pane=${instance.paneId} rows=${MAX_SELECTION_ROWS}`);
    gesture.capped = true;
  }
  selection.head = head;
  recordRows(instance, selection);
  drawSelection(instance, selection);
  const view = terminalView(instance.term);
  const { rect } = geometry;
  const past = gesture.pointer.clientY < rect.top ? "up" : gesture.pointer.clientY >= rect.bottom ? "down" : null;
  // A wheel over a program that tracks the mouse would be its report, not a
  // scroll of the history, so a ⇧ drag there stays on the screen.
  const scrolls = past !== null && view !== null && !view.alternate && !view.mouse && view.bottom > 0 && !gesture.capped;
  if (scrolls && gesture.timer === null) gesture.timer = window.setInterval(() => autoscroll(instance, gesture), AUTOSCROLL_MS);
  if (!scrolls && gesture.timer !== null) {
    clearInterval(gesture.timer);
    gesture.timer = null;
  }
}

/** One autoscroll step: the history moves toward the pointer once the last step's frame came. */
function autoscroll(instance: Instance, gesture: SelectGesture) {
  if (instance.gesture !== gesture) return;
  const now = performance.now();
  if (gesture.scroll && now < gesture.scroll.until) return;
  const geometry = cellGeometry(instance);
  const view = terminalView(instance.term);
  if (!geometry || !view) return;
  const { rect, rowHeight } = geometry;
  const up = gesture.pointer.clientY < rect.top;
  const distance = up ? rect.top - gesture.pointer.clientY : gesture.pointer.clientY - rect.bottom;
  if (up ? view.top === 0 : view.top >= view.bottom) return;
  gesture.scroll = { top: view.top, until: now + SCROLL_ANSWER_MS };
  instance.dispatch({
    schema_version: 2,
    kind: "terminal_scroll",
    payload: {
      pane_id: instance.paneId,
      direction: up ? "up" : "down",
      lines: autoscrollRows(distance, rowHeight, instance.term.rows),
      column: 0,
      row: up ? 0 : instance.term.rows - 1,
      modifiers: 0,
    },
  });
}

/** The text the current selection copies: the drag selection's, or xterm's own (a word or a line), or null. */
function selectedText(instance: Instance): string | null {
  if (instance.selection) return ownText(instance, instance.selection);
  const { term } = instance;
  const range = term.getSelectionPosition();
  if (!range) return null;
  const buffer = term.buffer.active;
  const rows: CellRow[] = [];
  for (let y = range.start.y; y <= range.end.y; y += 1) rows.push(bufferRow(buffer.getLine(y), term.cols));
  return selectionToText(rows, range.start.x, range.end.x, paneRowWraps(term, instance.paneId, range.start.y, range.end.y));
}

/** The copy text of the pane's selection, for the probe; null without a selection or an instance. */
export function terminalSelectionText(paneId: string): string | null {
  const instance = instances.get(paneId);
  return instance ? selectedText(instance) : null;
}

/** Resolves only the cell right-clicked, using the link provider's existing bounds and cache. */
export async function terminalLinkAt(paneId: string, point: { clientX: number; clientY: number }): Promise<TerminalContextLink | null> {
  const instance = instances.get(paneId);
  const geometry = instance && !instance.last && cellGeometry(instance);
  if (!instance || !geometry || point.clientX < geometry.rect.left || point.clientX >= geometry.rect.right
    || point.clientY < geometry.rect.top || point.clientY >= geometry.rect.bottom) return null;
  const cell = cellAt(geometry, point);
  const link = await terminalLinkAtCell(instance.term, paneId, instance.link, cell.column + 1, instance.term.buffer.active.viewportY + cell.row + 1);
  if (link?.target.kind !== "path" || link.found?.kind !== "file" || !isHtmlFile(link.found.real)) return link;
  const owner = await terminalPathOwner(link.found);
  // An HTML file's source opens in Hide inside a checkout, and outside every
  // checkout where this window shows outside files (PRD outside-path-in-hide B9).
  return { ...link, inCheckout: !!owner, sourceInHide: !!owner || (owner === null && outsideFilesShown(useShellStore.getState().rest)) };
}

/** Resolve and admit the input before any asynchronous owner takes it. */
function takeKeyPayload(paneId: string, bytes = "") {
  const payload = keyPayload(paneId, bytes);
  // Creation requests name the local core's new pane, even while the old
  // terminal still holds DOM focus on another device.
  return "pane_id" in payload && !paneAcceptsInput(payload.pane_id) ? null : payload;
}

function dispatchKey(instance: Instance, payload: ReturnType<typeof keyPayload>, paste = false) {
  instance.dispatch({
    schema_version: 2, kind: "key", payload: paste ? { ...payload, paste: true } : payload,
  });
}

/** Input waits behind xterm's own composition commit or earlier held input. */
function sendKey(instance: Instance, payload: ReturnType<typeof takeKeyPayload>, paste = false) {
  if (payload) afterComposition(instance, () => dispatchKey(instance, payload, paste));
}

/** Sends composed text to the pane it was composed in, ahead of any input waiting behind it. */
function sendComposed(instance: Instance, target: ReturnType<typeof takeKeyPayload>, text: string) {
  if (target) dispatchKey(instance, { ...target, bytes_base64: bytesBase64(new TextEncoder().encode(text)) });
}

function pasteInput(instance: Instance, text: string, target = takeKeyPayload(instance.paneId)) {
  if (!target || !text) return;
  const bytes = new TextEncoder().encode(text.replace(/\r?\n/g, "\r"));
  sendKey(instance, { ...target, bytes_base64: bytesBase64(bytes) }, true);
}

/**
 * Pastes text into the pane as a paste: the `key` event marked `paste`, its
 * line breaks carriage returns as a terminal sends them. The pane's holder
 * wraps it in bracketed paste when the program turned that mode on, which
 * this terminal cannot know: it draws from fragments that never carry the
 * mode, so xterm's own paste sent every line as Enter (with-hide/hide issue 2952).
 */
export function pasteText(paneId: string, text: string) {
  const instance = instances.get(paneId);
  if (instance) pasteInput(instance, text);
}

/** Types `text` into the pane as keys, as if each were pressed: a carriage return is Enter. */
export function typeText(paneId: string, text: string) {
  const instance = instances.get(paneId);
  if (!instance || !text) return;
  sendKey(instance, takeKeyPayload(paneId, bytesBase64(new TextEncoder().encode(text))));
}

/** Types an agent reference (`agentReference.ts`) as input, with a space to keep typing after it and never Enter. */
export function typeReference(paneId: string, text: string) {
  pasteText(paneId, `${text} `);
}

/** Explorer Copy retains file identity only while the system text still matches. */
export function pasteExplorerCopy(paneId: string, text: string): boolean {
  const item = explorerCopy(text);
  if (!item) return false;
  pasteExplorerFile(paneId, item);
  return true;
}

function explorerCopy(text: string): ExplorerDrag | null {
  const held = useUiStore.getState().explorerClipboard;
  const item = copiedExplorerFile(held, text);
  if (!item) {
    if (held?.terminalCopy) useUiStore.getState().setExplorerClipboard({ ...held, terminalCopy: false });
    return null;
  }
  return item;
}

/** Drag and Copy share one path/image decision and the existing terminal ingress. */
export function pasteExplorerFile(paneId: string, item: ExplorerDrag): void {
  const instance = instances.get(paneId);
  const target = takeKeyPayload(paneId);
  if (instance && target) pasteExplorerInput(instance, item, target);
}

function pasteExplorerInput(instance: Instance, item: ExplorerDrag, target: ReturnType<typeof keyPayload>): void {
  const paneId = instance.paneId;
  const image = isImageDrag(item);
  // Images attach to an existing pane; text follows the effective key target.
  if (image && !paneAcceptsInput(paneId)) return;
  const state = useShellStore.getState();
  const device = image ? remoteTargetOfPane(state.rest, paneId)
    : "pane_id" in target ? remoteTargetOfPane(state.rest, target.pane_id) : null;
  if (item.device !== (device ?? localDeviceId(state.rest))) {
    state.setAttachmentRefusal({ pane_id: paneId, reason: "source_device" });
    return;
  }
  if (image) void submitExplorerImage(paneId, item);
  else {
    try { pasteInput(instance, terminalPathText(item.path), target); }
    catch { state.setAttachmentRefusal({ pane_id: paneId, reason: "invalid_request_id" }); }
  }
}

/**
 * Puts the pane's selection on the clipboard, for the menu's Copy and the
 * copy chord alike; a refused write is a diagnostic and the answer is false,
 * so the caller keeps the selection.
 */
export async function copySelection(paneId: string, where: string): Promise<boolean> {
  const text = terminalSelectionText(paneId);
  const instance = instances.get(paneId);
  if (text === null || !instance) return false;
  return instance.actions.copyText(text, `${where} selection`);
}

/**
 * Pastes the clipboard into the pane, for the menu's Paste and the paste
 * chord alike: an image as an attachment, the way ⌘V of one is, and text
 * as one paste, which the pane's holder brackets when the program asked for it.
 */
export async function pasteClipboard(paneId: string, where: string): Promise<void> {
  const instance = instances.get(paneId);
  const target = takeKeyPayload(paneId);
  if (!instance || !target) return;
  const content = await instance.actions.readClipboard(where);
  if (!content) return;
  if (content.kind === "image") return void submitFiles(paneId, [content.file], true);
  const item = explorerCopy(content.text);
  if (item) pasteExplorerInput(instance, item, target);
  else pasteInput(instance, content.text, target);
}

/** Selects the pane's whole text, for Copy to take; the pane keeps no scrollback, so that is what it shows. */
export function selectAllText(paneId: string) {
  const instance = instances.get(paneId);
  if (!instance || instance.last) return;
  clearSelection(instance);
  instance.term.selectAll();
}

function onCopy(instance: Instance, event: ClipboardEvent) {
  const text = selectedText(instance);
  if (text === null || !event.clipboardData) return;
  // One owner again: xterm's own copy handler would put its padded,
  // hard-broken rows on the clipboard from the same event.
  event.stopImmediatePropagation();
  event.preventDefault();
  event.clipboardData.setData("text/plain", text);
}

function createInstance(paneId: string, dispatch: DispatchFn, actions: TerminalActions, scale: number): Instance {
  const element = document.createElement("div");
  // Its own stacking context: xterm gives its layers z-indexes up to 11 (the
  // WebGL canvases, the helpers, the scrollbar), which would otherwise paint
  // over, and take the clicks of, whatever a pane draws on top of its terminal
  // (issue 1279). It stands inset from the pane's edges, so the text never
  // touches the pane border; the inset is on the box the fit measures, never a
  // padding inside it, so the grid sent out is the one that fits the inset box.
  // A kept screen takes no pointer on its cells, so no link lights up on it.
  element.className = "absolute inset-x-sm inset-y-xs isolate [&[data-last-screen]_.xterm-screen]:pointer-events-none";
  element.dataset.terminal = paneId;
  const link: LinkState = { hovered: false };
  watchFontPixelRatio();
  const font = holdTerminalFont(fontSizeAt(scale), token("--font-mono"));
  const term = new Terminal({
    fontFamily: font.family(),
    fontSize: fontSizeAt(scale),
    theme: terminalTheme(),
    // Pin xterm's hollow box inactive cursor explicitly so every unfocused pane matches the focus-depth rule.
    cursorInactiveStyle: "outline",
    // The pane holder owns the history; the pane shows the viewport the core sends.
    scrollback: 0,
    allowProposedApi: true,
    // A program's own links open like the ones found in the text, never
    // through xterm's confirm dialog.
    linkHandler: osc8Handler(() => instance.paneId, link, () => instance.actions, () => instance.term.hasSelection()),
    // A right-click opens the pane's menu; it leaves the drag selection as it
    // was, so Copy there copies what the operator selected, not a word.
    rightClickSelectsWord: false,
  });
  const fit = new FitAddon();
  term.loadAddon(fit);
  // Text is measured as the pane holder's parser measures it: by grapheme
  // cluster unless the program turned that off, which the holder's view says
  // (`terminalView.ts`, which switches between the two).
  term.loadAddon(new Unicode11Addon());
  term.loadAddon(new UnicodeGraphemesAddon());
  followWraps(term);
  followView(term);
  // Every full frame starts with a soft reset and a clear (`RESET` in
  // `hide-holder/src/encode.rs`), and nothing else sends one: from here the
  // screen is the pane's own.
  term.parser.registerCsiHandler({ intermediates: "!", final: "p" }, () => {
    if (instance.last) setLast(instance, false);
    if (instance.identity) forgetLastScreen(instance.identity);
    return false;
  });
  const instance: Instance = {
    paneId,
    identity: terminalIdentity(paneId),
    term,
    fit,
    renderer: null,
    dispatch,
    actions,
    link,
    scale,
    font,
    element,
    host: null,
    beside: false,
    observer: null,
    stale: false,
    last: false,
    grid: null,
    floor: null,
    wheel: { rows: 0, remainder: 0, column: 0, row: 0, modifiers: 0, frame: null },
    selection: null,
    gesture: null,
    lastView: null,
    drawing: false,
    kept: null,
    commitPending: false,
    keysWaiting: 0,
    inputMethod: null,
    composed: null,
    disposeHandlers: () => {},
  };
  // Right after a new tab or split was asked for, keys go to that request's
  // pane rather than this one (`keyTarget.ts`).
  const send = (bytes: Uint8Array) => sendKey(instance, takeKeyPayload(instance.paneId, bytesBase64(bytes)));
  const system = keySystem();
  term.attachCustomKeyEventHandler((event) => {
    if (event.type !== "keydown") return true;
    // ⌘ ends no composition, and the key it chords is the shell's: xterm reads
    // either as the end of one, sends the text, and sends it again once the
    // input method ends it.
    if (event.isComposing && (event.metaKey || event.key === "Meta")) return false;
    const action = terminalKey(event, system, hasCopyText(instance), { readsClipboard: instance.actions.readsClipboard });
    // A key that is not a modifier ends the text kept off screen, as it ends
    // a drawn selection; the chord that copies it keeps it for its own read.
    // On macOS ⌘C is the browser's own copy, which `terminalKey` leaves alone.
    const copying = action?.kind === "copy"
      || (system === "mac" && event.metaKey && !event.shiftKey && !event.altKey && (event.code === "KeyC" || event.key.toLowerCase() === "c"));
    if (!copying && !MODIFIER_KEYS.has(event.key)) clearSelection(instance);
    // An input method's key outside a composition sends its change from
    // `inputMethodEdits`; xterm's own read of it would send the whole line.
    if (!action) return !instance.inputMethod?.takes(event, instance.commitPending);
    event.preventDefault();
    if (action.kind === "bytes") {
      send(action.bytes);
      return false;
    }
    if (action.kind === "paste") {
      // Read now so the accepted target survives focus changes; the text
      // itself waits behind the composition commit in `pasteInput`.
      void pasteClipboard(instance.paneId, "terminal");
      return false;
    }
    const run = () => {
      // Clearing the selection once it is copied lets the next Ctrl+C
      // interrupt; a refused copy keeps it. Nothing selected copies nothing.
      if (hasCopyText(instance)) {
        void copySelection(instance.paneId, "terminal").then((copied) => {
          if (!copied) return;
          clearSelection(instance);
          term.clearSelection();
        });
      }
    };
    afterComposition(instance, run);
    return false;
  });
  // A selection xterm draws itself (a double or triple click, select-all)
  // replaces the drag selection; one xterm dropped on its own is drawn
  // again by the next frame.
  term.onSelectionChange(() => {
    if (instance.drawing) return;
    if (term.hasSelection()) {
      instance.selection = null;
      setKept(instance, null);
    } else if (instance.selection) instance.selection.drawn = null;
  });
  // xterm 6 flushes a pending composition before firing onKey, including
  // when it has no text to send (CompositionHelper.keydown). The ordinary
  // key's onData can then join input already waiting behind that commit.
  term.onKey(() => { instance.commitPending = false; });
  term.onData((data) => {
    const composed = instance.composed?.sending(data);
    if (composed) return sendComposed(instance, composed.target, data);
    const payload = takeKeyPayload(instance.paneId, bytesBase64(new TextEncoder().encode(data)));
    // While commitPending, keep xterm's commit and protocol replies direct.
    // term.open installs xterm's compositionend listener before ours
    // (CoreBrowserTerminal.ts:383; CompositionHelper.ts:149; the
    // compositionend listener `attachTerminal` adds after `term.open`),
    // so its flush task precedes our clearing task even without an onKey.
    // Otherwise every follower uses the same hold, with no new allocation
    // or task on the ordinary path when nothing is waiting.
    if (!instance.commitPending && instance.keysWaiting > 0) return sendKey(instance, payload);
    if (payload) dispatchKey(instance, payload);
  });
  const linkProvider = registerTerminalLinks(term, () => instance.paneId, link, () => instance.actions);
  const wheel = (event: WheelEvent) => onWheel(instance.paneId, instance, event);
  const down = (event: MouseEvent) => onMouseDown(instance, event);
  const copy = (event: ClipboardEvent) => onCopy(instance, event);
  element.addEventListener("wheel", wheel, { capture: true, passive: false });
  // A primary press is read on the way down: a gesture this module takes
  // stops there, and the rest (a link, a double click, ⌥) goes on to xterm.
  // xterm's own mouse reports never fire, since the holder's frames carry no
  // mouse mode; the program hears the pointer through `terminal_mouse`.
  element.addEventListener("mousedown", down, { capture: true });
  element.addEventListener("copy", copy, { capture: true });
  instance.disposeHandlers = () => {
    element.removeEventListener("wheel", wheel, { capture: true });
    element.removeEventListener("mousedown", down, { capture: true });
    endGesture(instance);
    element.removeEventListener("copy", copy, { capture: true });
    if (instance.wheel.frame !== null) cancelAnimationFrame(instance.wheel.frame);
    linkProvider.dispose();
  };
  followFont(instance);
  return instance;
}

/**
 * Shows the pane's terminal inside `host`, creating it on first sight, and
 * returns the function that parks it again. The host's size is watched, so a
 * grid change from the engine's new geometry reaches the core as one
 * `terminal_resize` per pane (PRD S2 B6).
 */
export function attachTerminal(
  paneId: string,
  host: HTMLElement,
  dispatch: DispatchFn,
  actions: TerminalActions,
  scale: number,
  beside = false,
): () => void {
  reconcileTerminalIds();
  let instance = instances.get(paneId);
  const fresh = !instance;
  if (!instance) {
    instance = createInstance(paneId, dispatch, actions, scale);
    instances.set(paneId, instance);
  }
  if (instance.host) throw new Error(`pane ${paneId} is already shown`);
  const shown = instance;
  host.append(shown.element);
  shown.host = host;
  shown.beside = beside;
  shown.dispatch = dispatch;
  shown.actions = actions;
  if (fresh) {
    shown.term.open(shown.element);
    const area = shown.term.textarea;
    if (!area) throw new Error(`pane ${paneId}'s terminal opened without its input textarea`);
    shown.inputMethod = followInputMethodEdits(area, (data) => shown.term.input(data));
    shown.composed = followComposition(area, shown, () => takeKeyPayload(shown.paneId), (target, text) => {
      // A pane that closed takes its unfinished syllable with it: closing it
      // was the operator's own act, and a key to it would read as lost.
      if (target && "pane_id" in target && !attachedPaneIds().includes(target.pane_id)) return;
      sendComposed(shown, target, text);
    });
    // On the way down, before xterm's own blur listener empties the textarea.
    shown.element.addEventListener("blur", () => shown.composed?.leave(), { capture: true });
    shown.renderer = loadTerminalRenderer(shown.term, (reason) => {
      if (probeEnabled()) useShellStore.getState().noteDiagnostic(`terminal.renderer pane=${paneId} mode=dom reason=${reason}`);
    });
    // Clicking into a pane is the operator moving keyboard focus; the core
    // owns the focus pane, so the click is an event and the header follows
    // the snapshot, not the click.
    area.addEventListener("focus", () => {
      holdKept(shown);
      noteTerminalFocus(shown.paneId);
      // Another machine's pane is no pane of this core's: the keyboard is
      // this window's own there, and the core is told of no focus.
      if (followingSnapshot || shown.beside || isGuestPaneId(shown.paneId)) return;
      // A snapshot can lag a newer intent. Core owns focus idempotence and
      // coalescing, so every operator focus must reach it.
      // A remote pane's focus is its host's, so it goes there by the pane's
      // own scoped id; this machine's `focus_pane` never carries it.
      const targetId = remoteTargetOfPane(useShellStore.getState().rest, shown.paneId);
      shown.dispatch(
        targetId
          ? remoteControl(targetId, { action: "focus_pane", pane_id: shown.paneId })
          : { schema_version: 2, kind: "focus_pane", payload: { pane_id: shown.paneId, origin: "operator" } },
      );
    });
  }
  // The observer also fires once when it starts watching, with the grid the
  // attach below just sent; only a grid the host's new size changes goes out,
  // and during a shell drag only once the drag ends (`hostResized`).
  const observer = new ResizeObserver(() => hostResized(shown));
  observer.observe(host);
  shown.observer = observer;
  const needsFrame = fresh || shown.stale;
  shown.stale = false;
  sendGrid(paneId, shown, needsFrame);
  if (fresh) drawLastScreen(shown);
  if (!fresh) shown.term.refresh(0, shown.term.rows - 1);
  return () => {
    reconcileTerminalIds();
    observer.disconnect();
    shown.observer = null;
    shown.host = null;
    // Text kept off screen is the shown pane's; coming back to it later must
    // not find Ctrl+C taken for a copy nobody can see.
    endGesture(shown);
    clearSelection(shown);
    shown.composed?.leave();
    parkingLot().append(shown.element);
    // A pane closed while shown left the core's list before its view
    // unmounted, so the park decides for itself instead of waiting for a
    // later change to sweep it.
    if (!attachedPaneIds().includes(shown.paneId)) letGo(shown.paneId, shown);
  };
}

/**
 * Disposes every parked instance whose pane the core no longer streams:
 * released beyond the attach window, or gone with its tab. A shown pane is
 * skipped here; its park checks the same list when the view unmounts.
 */
export function retainTerminals() {
  reconcileTerminalIds();
  const attached = new Set(attachedPaneIds());
  for (const [paneId, instance] of instances) {
    if (attached.has(paneId) || instance.host) continue;
    letGo(paneId, instance);
  }
}

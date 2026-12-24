// Which window is in front of which, on macOS. agent-desktop's `list-windows`
// names every window with its macOS window number (`w-<number>`) but does
// not list them in the order they stand on the screen, and may name no
// window as focused (seen on 2026-12-14: the frontmost window came last), so
// that order is read from CoreGraphics' on-screen list itself, by the
// system's own `osascript`. The pick takes its whole window list from there
// (`windows`): it answers in about 0.03 s where `list-windows` takes 0.5
// (measured 2026-12-15), and the outline under the pointer waits for it.
// Windows lists front to back already (`EnumWindows`), so this is macOS's
// alone.

import { SerialChild } from "./serial";
import { AgentDesktopError, parseWindows, type AdRect, type AdWindow } from "./agentDesktop";
import { contains } from "./rect";

/** The windows on the screen, front to back, as CoreGraphics tells them. */
const ON_SCREEN = 'ObjC.import("CoreGraphics"); JSON.stringify(ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo($.kCGWindowListOptionOnScreenOnly | $.kCGWindowListExcludeDesktopElements, 0)))';
/** Window numbers of the normal windows on the screen (layer 0), front to back, as one JSON array. */
const STACK_SCRIPT = `${ON_SCREEN}.filter((w) => w.kCGWindowLayer === 0).map((w) => w.kCGWindowNumber))`;
/** Every window on the screen, of any layer, front to back: number, layer, process, alpha, place. */
const STANDING_SCRIPT = `${ON_SCREEN}.map((w) => [w.kCGWindowNumber, w.kCGWindowLayer, w.kCGWindowOwnerPID, w.kCGWindowAlpha, w.kCGWindowBounds.X, w.kCGWindowBounds.Y, w.kCGWindowBounds.Width, w.kCGWindowBounds.Height]))`;
/**
 * The normal windows on the screen, front to back, as the pick offers them: number, process, app, title, place. Hide has
 * Screen Recording by then (`askHost.ts` asks for it first), without which macOS gives no other app's titles.
 */
const WINDOWS_SCRIPT = `${ON_SCREEN}.filter((w) => w.kCGWindowLayer === 0).map((w) => ({ id: "w-" + w.kCGWindowNumber, pid: w.kCGWindowOwnerPID, app_name: w.kCGWindowOwnerName || "", title: w.kCGWindowName || "", is_focused: false, bounds: { x: w.kCGWindowBounds.X, y: w.kCGWindowBounds.Y, width: w.kCGWindowBounds.Width, height: w.kCGWindowBounds.Height } })))`;
/** Where the app of a process stands on the disk, empty for one that is no app. */
const appScript = (pid: number) => `ObjC.import("AppKit"); const app = $.NSRunningApplication.runningApplicationWithProcessIdentifier(${pid}); app.isNil() || app.bundleURL.isNil() ? "" : app.bundleURL.path.js`;
/** The layer the pointer's own picture is drawn in (`kCGCursorWindowLevel`), over everything and in nothing's way. */
const CURSOR_LAYER = 2_147_483_630;
const STACK_TIMEOUT_MS = 3_000;

/** The window numbers front to back, or null for an answer that is not one. */
export function parseStack(stdout: string): number[] | null {
  try {
    const value: unknown = JSON.parse(stdout.trim());
    return Array.isArray(value) && value.every((n) => Number.isInteger(n)) ? (value as number[]) : null;
  } catch {
    return null;
  }
}

/** One window on the screen, of any layer: an app's own, or a menu, a panel or a palette drawn over them (a layer above 0). */
export type Standing = { number: number; layer: number; pid: number; bounds: AdRect };

/** The windows that draw something, front to back, or null for an answer that is not a list of them: not the pointer, the desktop's own (under layer 0) or one drawn clear. */
export function parseStanding(stdout: string): Standing[] | null {
  try {
    const value: unknown = JSON.parse(stdout.trim());
    if (!Array.isArray(value) || !value.every((row) => Array.isArray(row) && row.length === 8 && row.every((n) => typeof n === "number"))) return null;
    return (value as number[][])
      .filter(([, layer, , alpha]) => layer! >= 0 && layer! < CURSOR_LAYER && alpha! > 0)
      .map(([number, layer, pid, , x, y, width, height]) => ({ number: number!, layer: layer!, pid: pid!, bounds: { x: x!, y: y!, width: width!, height: height! } }));
  } catch {
    return null;
  }
}

/**
 * The windows in the order they stand, front first, and only those on the
 * screen. Windows lists them in order, including the parked pick overlays that let the mouse through.
 */
export function stackWindows<W extends AdWindow>(windows: readonly W[], stack: readonly number[] | null, passThrough?: (window: AdWindow) => boolean): W[] {
  if (!stack) return windows.filter((window) => !passThrough?.(window));
  const at = new Map(stack.map((number, index) => [number, index]));
  const place = (window: W) => at.get(Number(/^w-(\d+)$/.exec(window.id)?.[1] ?? NaN));
  return windows.filter((window) => place(window) !== undefined).sort((a, b) => place(a)! - place(b)!);
}

/**
 * Every window, those on the screen in the order they stand, front first,
 * then the rest, marked as not on it (`visible`). Where a window stands and
 * whose it is is what the screen says, whatever agent-desktop's own list
 * read a moment apart says. One that list does not name (a menu, a panel,
 * Hide's small windows, any other window) stands in the order too, by its
 * number, process and place alone; but not one above the apps' layer as large as a display, which says
 * nothing of where it draws: the system keeps clear ones over everything
 * (Notification Center's, measured on macOS 15.1), so a notification's
 * banner, drawn in it, cannot be told.
 */
export function frontToBack(windows: readonly AdWindow[], standing: readonly Standing[], displays: readonly AdRect[]): AdWindow[] {
  const ordered = standing.flatMap(({ number, layer, pid, bounds }): AdWindow[] => {
    if (layer > 0 && displays.some((display) => contains(bounds, display))) return [];
    const id = `w-${number}`;
    const listed = windows.find((window) => window.id === id) ?? { title: "", app_name: "", is_focused: false };
    return [{ ...listed, id, pid, bounds, visible: true, minimized: false }];
  });
  return [...ordered, ...windows.filter((window) => !ordered.some((one) => one.id === window.id)).map((window) => ({ ...window, visible: false }))];
}

export class MacStack {
  private readonly child = new SerialChild();

  /** The stack now, or null when it could not be read (the pick then falls back to agent-desktop's order). */
  async read(): Promise<number[] | null> {
    const said = await this.ask(STACK_SCRIPT);
    return said === null ? null : parseStack(said);
  }

  /** The normal windows on the screen now, front to back; refused when the system could not be asked. */
  async windows(): Promise<AdWindow[]> {
    const said = await this.ask(WINDOWS_SCRIPT);
    if (said === null) throw new AgentDesktopError("read", "windows_unread");
    return parseWindows(JSON.parse(said));
  }

  /** The app bundle of a window's process, whose icon the system draws from it; null for a process that is no app. */
  async appPath(pid: number): Promise<string | null> {
    const said = Number.isInteger(pid) ? await this.ask(appScript(pid)) : null;
    return said?.trim() || null;
  }

  /** Every window that draws on the screen now, of any layer, or null when they could not be read. */
  async standing(): Promise<Standing[] | null> {
    const said = await this.ask(STANDING_SCRIPT);
    return said === null ? null : parseStanding(said);
  }

  private async ask(script: string): Promise<string | null> {
    const result = await this.child.run("/usr/bin/osascript", ["-l", "JavaScript", "-e", script], STACK_TIMEOUT_MS, () => ({ PATH: "/usr/bin:/bin" })).catch(() => null);
    return result?.code === 0 ? result.stdout : null;
  }

  /** The pick ended: the read in flight, if any, ends. */
  cancel(): void {
    this.child.cancel();
  }

  stop(): Promise<void> {
    return this.child.stop();
  }
}

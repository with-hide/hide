// The last screen of each terminal this window let go, so coming back to its pane draws it before the pane's first full
// frame arrives (docs/adr/0048-web-panes-tabs-attach.md). A pane past the core's attach window is released and its
// terminal disposed with its graphics; what stays is the screen's cells as text, the bytes that draw them again, which
// costs no renderer, no element and no picture. Kept in the window's memory alone, never in a file or a log, for the
// core run it was drawn under. `terminals.ts` decides when one may be drawn and holds it apart from a live screen.

import type { IBufferCell, Terminal } from "@xterm/xterm";
import { linkedCore } from "./keptThreads";

/** A screen as it was left: its grid, how its text was measured (`terminalView.ts`), and the bytes that draw it. */
export type LastScreen = { cols: number; rows: number; widths: string; text: string };

/** How many screens are kept, and how many bytes of them; past either the one left longest ago goes first. */
export const LAST_SCREENS = 32;
export const LAST_SCREEN_BYTES = 8 * 1024 * 1024;

/** The parts of xterm's cell its typings leave out: the underline's kind and color, a marked link's dashes among them. */
type DrawnCell = IBufferCell & { hasExtendedAttrs?(): number; extended?: { underlineStyle: number; underlineColor: number } };

const COLOR_MODE = 0x3000000;
const COLOR_RGB = 0x3000000;

function color(target: 38 | 48 | 58, value: number, rgb: boolean): string {
  if (rgb) return `;${target};2;${(value >> 16) & 255};${(value >> 8) & 255};${value & 255}`;
  // The theme's own 16 by their short codes, which only an underline has none of.
  if (target !== 58 && value < 16) return `;${target - 8 + (value < 8 ? value : value + 52)}`;
  return `;${target};5;${value & 255}`;
}

/** The SGR parameters that draw `cell`'s look from none; `0` for a plain cell. */
function look(cell: DrawnCell): string {
  let sgr = "0";
  if (cell.isAttributeDefault()) return sgr;
  if (cell.isBold()) sgr += ";1";
  if (cell.isDim()) sgr += ";2";
  if (cell.isItalic()) sgr += ";3";
  if (cell.isUnderline()) {
    const extended = cell.hasExtendedAttrs?.() ? cell.extended : undefined;
    sgr += extended?.underlineStyle ? `;4:${extended.underlineStyle}` : ";4";
    const mode = (extended?.underlineColor ?? 0) & COLOR_MODE;
    if (mode) sgr += color(58, extended!.underlineColor & 0xffffff, mode === COLOR_RGB);
  }
  if (cell.isBlink()) sgr += ";5";
  if (cell.isInverse()) sgr += ";7";
  if (cell.isInvisible()) sgr += ";8";
  if (cell.isStrikethrough()) sgr += ";9";
  if (cell.isOverline()) sgr += ";53";
  if (!cell.isFgDefault()) sgr += color(38, cell.getFgColor(), cell.isFgRGB());
  if (!cell.isBgDefault()) sgr += color(48, cell.getBgColor(), cell.isBgRGB());
  return sgr;
}

/**
 * The bytes that draw the terminal's screen on an empty one of its grid, with the cursor hidden, or null when nothing is
 * on it. A cell that is not plain Latin text is placed by its own position, so no width or joining moves the next one. A
 * marked link keeps its dashes and not its address, so nothing on a kept screen can be opened.
 */
export function screenText(term: Terminal): string | null {
  const buffer = term.buffer.active;
  const cell: DrawnCell = buffer.getNullCell();
  let out = "";
  let style = "0";
  for (let y = 0; y < term.rows; y += 1) {
    const line = buffer.getLine(buffer.viewportY + y);
    // The column the next character lands on by itself, or -1.
    let at = -1;
    for (let x = 0; line && x < term.cols; x += 1) {
      line.getCell(x, cell);
      const width = cell.getWidth();
      if (width === 0) continue;
      const chars = cell.getChars();
      const wanted = look(cell);
      // A written space stays one: a decoration (`terminalBellLines.ts`) covers it, and an empty cell not.
      if (!chars && wanted === "0") continue;
      if (at !== x) out += `\x1b[${y + 1};${x + 1}H`;
      if (wanted !== style) out += `\x1b[${wanted}m`;
      style = wanted;
      out += chars || " ";
      at = width === 1 && chars.length <= 1 && chars < "\u0300" ? x + 1 : -1;
    }
  }
  return out ? `\x1b[?25l${out}\x1b[0m` : null;
}

let under: string | null = null;
const kept = new Map<string, LastScreen>();

/** Whether a screen may be kept or drawn now, every one of another core run let go. */
function settled(): boolean {
  const core = linkedCore();
  if (!core) return false;
  if (under !== core) kept.clear();
  under = core;
  return true;
}

/** Keeps the screen `term` shows now for `terminal`, a pane's terminal as the core names it; an empty one replaces nothing. */
export function keepLastScreen(terminal: string, term: Terminal): void {
  if (!settled()) return;
  const text = screenText(term);
  if (!text) return;
  kept.delete(terminal);
  kept.set(terminal, { cols: term.cols, rows: term.rows, widths: term.unicode.activeVersion, text });
  // A JavaScript string takes two bytes a character at most.
  let held = [...kept.values()].reduce((sum, one) => sum + one.text.length * 2, 0);
  for (const [oldest, one] of kept) {
    if (kept.size <= LAST_SCREENS && held <= LAST_SCREEN_BYTES) return;
    kept.delete(oldest);
    held -= one.text.length * 2;
  }
}

/** The screen kept for `terminal`, null when none may be drawn now. */
export function lastScreen(terminal: string): LastScreen | null {
  return settled() ? (kept.get(terminal) ?? null) : null;
}

/** How many screens are kept now. */
export function lastScreensKept(): number {
  return kept.size;
}

/** Lets every screen go but those of `terminals`. */
export function retainLastScreens(terminals: ReadonlySet<string>): void {
  for (const terminal of [...kept.keys()]) if (!terminals.has(terminal)) kept.delete(terminal);
}

export function forgetLastScreen(terminal: string): void {
  kept.delete(terminal);
}

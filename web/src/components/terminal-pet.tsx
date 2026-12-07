import { useEffect, useState, type RefObject } from "react";
import type { Terminal } from "@xterm/xterm";
import { terminalFor } from "../terminals";
import { BOT_FIGURE_CLASS, HIDE_BOT_COLOR } from "../bots";
import { PixelPet } from "./pixel-figure";

/** How tall the pet stands, in terminal rows. */
const PET_ROWS = 2;
/** How many of its own widths the pet walks in a second. */
const PET_STRIDES_PER_SECOND = 1.4;
/** The share of a trip the pet spends walking; the rest it rests, at each end (`terminal-pet-trip` in `web/src/index.css`). */
const WALKING_SHARE = 0.8;

/** How often the pet looks whether its pane's terminal was made or made again, in ms; a cheap map lookup. */
const TERMINAL_POLL_MS = 1000;
/** How many rows above the cursor the pet looks for an agent's prompt line. */
const PROMPT_REACH = 15;
/** A coding agent's prompt line: its prompt glyph first, inside its input box's side line or not (`> `, `❯ `, `› `, `│ > `). */
const PROMPT_LINE = /^\s*(?:[│|]\s*)?[>❯›](?:\s|$)/;

/**
 * The row the pet stands on top of: the nearest prompt line at or above the cursor, since an agent drawn with a
 * terminal UI leaves the cursor under its input box; else the cursor's own row, as a shell's prompt is.
 */
export function promptRow(cursorY: number, lineAt: (y: number) => string | undefined): number {
  for (let y = cursorY; y >= Math.max(0, cursorY - PROMPT_REACH); y -= 1) {
    if (PROMPT_LINE.test(lineAt(y) ?? "")) return y;
  }
  return cursorY;
}

/** Where the pet stands: the top of the row it walks on, how far it walks and its size, all in CSS pixels of the terminal's host. */
export type Spot = { top: number; left: number; span: number; size: number };

/** The terminal's screen inside the pane's host, in CSS pixels: where it starts, its width and one row's height. */
export type Screen = { top: number; left: number; width: number; row: number };

/** Measures the screen's box, which moves only when the pane or the font is resized; null before the terminal is drawn. */
export function screenOf(term: Terminal, host: HTMLElement): Screen | null {
  const screen = term.element?.querySelector<HTMLElement>(".xterm-screen");
  if (!screen || term.rows === 0) return null;
  const hostBox = host.getBoundingClientRect();
  const screenBox = screen.getBoundingClientRect();
  return { top: screenBox.top - hostBox.top, left: screenBox.left - hostBox.left, width: screen.clientWidth, row: screen.clientHeight / term.rows };
}

/**
 * Where the pet stands in a terminal, from the buffer alone: over the prompt's row (`promptRow`), so it walks on the
 * line over the input a coding agent draws, across the screen's width; null while the operator scrolls back, since the
 * prompt is not on the screen then, or when there is no row above it.
 */
export function spotOf(term: Terminal, screen: Screen): Spot | null {
  const buffer = term.buffer.active;
  if (buffer.viewportY !== buffer.baseY || screen.row === 0) return null;
  const size = screen.row * PET_ROWS;
  const stand = promptRow(buffer.cursorY, (y) => buffer.getLine(buffer.baseY + y)?.translateToString(true));
  const top = screen.top + stand * screen.row - size;
  if (top < 0) return null;
  return { top, left: screen.left, span: Math.max(0, screen.width - size), size };
}

/**
 * The terminal's pet (operator 2026-12-08): Hide's pixel figure walking back and forth on the line over the prompt in
 * every terminal pane, as a tattoo that lives on the window; it does nothing, takes no pointer and no keyboard, and is
 * read by no assistive technology. It follows the cursor's row as the program writes, and leaves while the operator
 * scrolls back.
 */
export function TerminalPet({ paneId, host }: { paneId: string; host: RefObject<HTMLElement | null> }) {
  const [spot, setSpot] = useState<Spot | null>(null);
  useEffect(() => {
    // The terminal this pet reads, which is made when the pane's host is attached and made again after a reset.
    let term: Terminal | null = null;
    let screen: Screen | null = null;
    let listeners: { dispose(): void }[] = [];
    let frame = 0;
    let remeasure = true;
    const follow = () => {
      const now = terminalFor(paneId);
      if (now === term) return;
      for (const listener of listeners) listener.dispose();
      term = now;
      remeasure = true;
      listeners = term ? [term.onCursorMove(schedule), term.onScroll(schedule), term.onWriteParsed(schedule), term.onResize(resized)] : [];
    };
    const measure = () => {
      frame = 0;
      follow();
      const node = host.current;
      if (term && node && remeasure) {
        screen = screenOf(term, node);
        remeasure = screen === null;
      }
      const next = term && screen ? spotOf(term, screen) : null;
      setSpot((was) => (was && next && was.top === next.top && was.left === next.left && was.span === next.span && was.size === next.size ? was : next));
    };
    function schedule() {
      if (!frame) frame = requestAnimationFrame(measure);
    }
    function resized() {
      remeasure = true;
      schedule();
    }
    // The host's size moves the screen; it also tells when the terminal was attached or made again, which the pet follows.
    const observer = new ResizeObserver(resized);
    if (host.current) observer.observe(host.current);
    const poll = window.setInterval(() => {
      if (terminalFor(paneId) !== term) resized();
    }, TERMINAL_POLL_MS);
    resized();
    return () => {
      if (frame) cancelAnimationFrame(frame);
      window.clearInterval(poll);
      observer.disconnect();
      for (const listener of listeners) listener.dispose();
    };
  }, [paneId, host]);
  if (!spot) return null;
  const trip = (2 * spot.span) / (spot.size * PET_STRIDES_PER_SECOND) / WALKING_SHARE;
  return (
    <PixelPet
      span={`${spot.span}px`}
      trip={`${Math.max(trip, 1)}s`}
      className={BOT_FIGURE_CLASS[HIDE_BOT_COLOR]}
      style={{ top: spot.top, marginLeft: spot.left, width: spot.size, height: spot.size }}
    />
  );
}

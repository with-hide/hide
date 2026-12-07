// @vitest-environment jsdom
import type { Terminal } from "@xterm/xterm";
import { describe, expect, it } from "vitest";

import { promptRow, screenOf, spotOf, type Screen } from "./terminal-pet";

/** A screen 10 px into its host, 400 px wide, of 16 px rows. */
const SCREEN: Screen = { top: 10, left: 4, width: 400, row: 16 };

/** A terminal of `rows` rows whose cursor stands on `cursorY`, showing `lines` (by row) under a scrollback of 50. */
function terminal({ rows = 20, cursorY, scrolledBack = false, lines = {} }: { rows?: number; cursorY: number; scrolledBack?: boolean; lines?: Record<number, string> }): Terminal {
  const screen = document.createElement("div");
  screen.className = "xterm-screen";
  Object.defineProperty(screen, "clientHeight", { value: rows * 16 });
  Object.defineProperty(screen, "clientWidth", { value: 400 });
  screen.getBoundingClientRect = () => ({ top: 110, left: 4 }) as DOMRect;
  const element = document.createElement("div");
  element.append(screen);
  const getLine = (y: number) => ({ translateToString: () => lines[y - 50] ?? "" });
  return { rows, element, buffer: { active: { cursorY, baseY: 50, viewportY: scrolledBack ? 30 : 50, getLine } } } as unknown as Terminal;
}

describe("the terminal's pet", () => {
  it("measures the screen inside the pane's host", () => {
    const host = document.createElement("div");
    host.getBoundingClientRect = () => ({ top: 100, left: 0 }) as DOMRect;
    expect(screenOf(terminal({ cursorY: 0 }), host)).toEqual(SCREEN);
  });

  it("stands two rows tall over the cursor's row at a shell, across the screen's width", () => {
    expect(spotOf(terminal({ cursorY: 12 }), SCREEN)).toEqual({ top: 10 + 12 * 16 - 32, left: 4, span: 400 - 32, size: 32 });
  });

  it("stands over a coding agent's prompt line when the cursor is left under its input box", () => {
    const term = terminal({ cursorY: 15, lines: { 11: "────────", 12: "> fix the tests", 13: "────────", 14: "  ? for shortcuts" } });
    expect(spotOf(term, SCREEN)?.top).toBe(10 + 12 * 16 - 32);
  });

  it("reads the prompt line inside a box's side, and keeps the cursor's row for a shell", () => {
    const screen: Record<number, string> = { 3: "> an old message", 8: "│ ❯ draft │", 9: "╰──────╯" };
    expect(promptRow(10, (y) => screen[y])).toBe(8);
    expect(promptRow(10, (y) => ({ 10: "jimin@mac hide % " })[y])).toBe(10);
    expect(promptRow(30, (y) => screen[y])).toBe(30);
  });

  it("leaves while the operator scrolls back, and when no row stands above the prompt", () => {
    expect(spotOf(terminal({ cursorY: 12, scrolledBack: true }), SCREEN)).toBeNull();
    expect(spotOf(terminal({ cursorY: 1 }), SCREEN)).toBeNull();
  });
});

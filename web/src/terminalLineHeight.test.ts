// @vitest-environment jsdom
import { afterAll, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { applyTerminalLineHeight, attachTerminal, terminalFor } from "./terminals";

// docs/UI_BEHAVIOR.md, The pane floor: the program in a pane is told the grid
// the pane fits, so a Terminal line height that changes the cell's height
// must move the rows the pane fits and send them.

const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());
vi.mock("./terminalFonts", async (importOriginal) => ({ ...(await importOriginal<typeof import("./terminalFonts")>()), cellWidth: (size: number) => size * 0.6 }));

// jsdom lays nothing out, so the fit is stood in for by xterm's own rule: a
// pane 480 px high holds as many rows as its cell height divides into it,
// where the cell is 20 px times the line height the terminal was given.
vi.mock("@xterm/addon-fit", () => ({
  FitAddon: class {
    private term: { options: { lineHeight?: number }; resize(cols: number, rows: number): void } | null = null;
    activate(term: NonNullable<typeof this.term>) { this.term = term; }
    dispose() {}
    fit() { this.term?.resize(100, Math.floor(480 / (20 * (this.term.options.lineHeight ?? 1)))); }
  },
}));

type Sent = { kind: string; payload: { rows?: number; cols?: number } };

function attach(sent: Sent[], paneId: string) {
  document.body.innerHTML = `<div data-canvas><div data-pane-view="${paneId}"></div></div>`;
  Object.defineProperty(document.querySelector("[data-canvas]")!, "clientWidth", { value: 1000 });
  attachTerminal(paneId, document.querySelector<HTMLElement>(`[data-pane-view="${paneId}"]`)!, (event) => { sent.push(event as Sent); return true; }, createActions(() => true), 1);
}

it("refits every terminal and sends its new rows when the Terminal line height moves its cell, and nothing when it does not", () => {
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} });
  vi.stubGlobal("matchMedia", () => ({ matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} }));
  document.documentElement.style.setProperty("--text-terminal-base", "14px");
  document.documentElement.style.setProperty("--spacing-sm", "8px");
  const sent: Sent[] = [];
  attach(sent, "p1");
  const term = terminalFor("p1")!;
  // The default cell is the one xterm draws without a line height.
  expect(term.options.lineHeight).toBe(1);
  expect(term.rows).toBe(24);

  sent.length = 0;
  applyTerminalLineHeight(1.5);
  expect(term.options.lineHeight).toBe(1.5);
  expect(term.rows).toBe(16);
  expect(sent.filter((event) => event.kind === "terminal_viewport").map((event) => event.payload.rows)).toEqual([16]);
  expect(sent.filter((event) => event.kind === "terminal_resize").map((event) => event.payload.rows)).toEqual([16]);

  // The same value again changes nothing and tells the program nothing.
  sent.length = 0;
  applyTerminalLineHeight(1.5);
  expect(sent).toEqual([]);

  // A terminal made later draws at the chosen line height from its first frame.
  const later: Sent[] = [];
  attach(later, "p2");
  expect(terminalFor("p2")!.options.lineHeight).toBe(1.5);

  // Back to 1 is the cell it started with, and its rows are sent again.
  sent.length = 0;
  applyTerminalLineHeight(1);
  expect(term.options.lineHeight).toBe(1);
  expect(term.rows).toBe(24);
  expect(sent.filter((event) => event.kind === "terminal_resize").map((event) => event.payload.rows)).toContain(24);
});

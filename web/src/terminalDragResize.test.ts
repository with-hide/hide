// @vitest-environment jsdom
import { afterAll, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { holdShellDrag } from "./shellDrag";
import { attachTerminal } from "./terminals";

// A column's edge moves the box beside it live (operator decision 2026-12-12, mission-148, Hide Bot thread 105): a terminal's
// host follows the pointer, but its grid goes to the core once, when the shell drag ends, not once per move.

// jsdom has no canvas and no layout: answer xterm's capability probe at the browser boundary, and let the fit read the
// grid the host's size would hold from `host`, which the test sets as the drag moves it.
const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());
const host = vi.hoisted(() => ({ cols: 80, rows: 24 }));
vi.mock("@xterm/addon-fit", () => ({
  FitAddon: class {
    private term: { resize: (cols: number, rows: number) => void } | null = null;
    activate(term: { resize: (cols: number, rows: number) => void }) { this.term = term; }
    dispose() {}
    fit() { this.term?.resize(host.cols, host.rows); }
  },
}));

it("keeps a terminal's grid while a shell drag resizes its host, and sends it once when the drag ends", async () => {
  let resized: (() => void) | null = null;
  vi.stubGlobal("ResizeObserver", class { constructor(callback: () => void) { resized = callback; } observe() {} disconnect() {} });
  vi.stubGlobal("matchMedia", () => ({ matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} }));
  document.documentElement.style.setProperty("--text-terminal-base", "14px");
  document.documentElement.style.setProperty("--spacing-sm", "8px");
  document.body.innerHTML = '<div data-canvas><div data-pane-view="p1"></div></div>';
  const sent: { kind: string; payload: { cols?: number } }[] = [];
  attachTerminal("p1", document.querySelector<HTMLElement>('[data-pane-view="p1"]')!, (event) => { sent.push(event as (typeof sent)[number]); return true; }, createActions(() => true), 1);
  sent.length = 0;
  const grids = () => sent.filter((event) => event.kind === "terminal_viewport" || event.kind === "terminal_resize").map((event) => `${event.kind}:${event.payload.cols}`);

  // Outside a drag a host that changed size sends its grid at once.
  host.cols = 90;
  resized!();
  expect(grids()).toEqual(["terminal_viewport:90", "terminal_resize:90"]);
  sent.length = 0;

  // A column's edge holds the drag mark while the box beside it moves three times: nothing goes out.
  const release = holdShellDrag("col-resize");
  for (const cols of [100, 110, 120]) {
    host.cols = cols;
    resized!();
  }
  expect(grids(), "no grid while the drag runs").toEqual([]);

  // The mark goes: the grid the host holds now goes out once.
  release();
  await vi.waitFor(() => expect(grids()).toEqual(["terminal_viewport:120", "terminal_resize:120"]));
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(grids(), "once, not once per move").toEqual(["terminal_viewport:120", "terminal_resize:120"]);
});

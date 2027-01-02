// Nerd Font icons drawn from the bundled font fitted to the terminal's cells
// (`src/terminalFonts.ts`), on the private daemon and a real PTY. The suite's
// DOM renderer lays cells out from the same measure as WebGL; a capture of
// software WebGL comes back blank here, so the pixels are read from the DOM
// rows. The icon comes from the bundled font, so its fit holds on every system.
import { expect, test, type Locator, type Page } from "@playwright/test";
import path from "node:path";
import { chord } from "./chords";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { enterWorkspace, screenshot } from "./wire";

test.use({ deviceScaleFactor: 2 });

/** Material Design's target, U+F04FE: its ink fills the whole 1 em box, which ran 1.6 cells wide unfitted. */
const TARGET = String.fromCodePoint(0xf04fe);
/** Typed into the fixture's agent, which copies its input to its output, after an empty line. */
const SAMPLE = ["", `${TARGET} ${TARGET} |ICONS`, "0123456789|RULER"];

type Ink = { columns: number[]; boxes: { width: number; height: number }[] };

/**
 * The cells of the terminal's screen that hold ink, from a capture of it:
 * per column of `row`, the share of the cell's width inked and the box its
 * ink fills.
 */
async function inkOf(page: Page, screen: Locator, grid: { cols: number; rows: number }, row: number, columns: number): Promise<Ink> {
  const png = (await screen.screenshot()).toString("base64");
  return page.evaluate(async ({ png, grid, row, columns }) => {
    const image = new Image();
    image.src = `data:image/png;base64,${png}`;
    await image.decode();
    const canvas = document.createElement("canvas");
    canvas.width = image.width;
    canvas.height = image.height;
    const context = canvas.getContext("2d")!;
    context.drawImage(image, 0, 0);
    const pixels = context.getImageData(0, 0, image.width, image.height).data;
    const cellWidth = image.width / grid.cols;
    const cellHeight = image.height / grid.rows;
    // The screen's own background, read from its last column.
    const at = (x: number, y: number) => (Math.floor(y) * image.width + Math.floor(x)) * 4;
    const ground = at(image.width - 2, cellHeight * row + cellHeight / 2);
    const inked = (x: number, y: number) => {
      const index = at(x, y);
      return [0, 1, 2].some((channel) => Math.abs(pixels[index + channel]! - pixels[ground + channel]!) > 48);
    };
    // The focused pane's ring overlaps the screen's left edge.
    const ring = Math.ceil(2 * window.devicePixelRatio);
    // Only the pixels wholly inside a cell are its own: where a cell is a
    // fraction of a pixel wide (DejaVu Sans Mono's 16.86 on a 2x Linux
    // runner), the pixel across its edge holds the next cell's antialiasing too.
    const inside = (from: number, to: number) => [Math.ceil(from), Math.floor(to)] as const;
    const share = (x0: number, x1: number, y0: number, y1: number) => {
      const hit = new Set<number>();
      const [left, right] = inside(Math.max(ring, x0), x1);
      const [top, bottom] = inside(y0, y1);
      for (let x = left; x < right; x += 1)
        for (let y = top; y < bottom; y += 1) if (inked(x, y)) hit.add(x);
      return hit.size / (right - left);
    };
    // Per column of `row`, the box its ink fills.
    const box = (column: number) => {
      let left = Infinity, right = -Infinity, top = Infinity, bottom = -Infinity;
      const [first, last] = inside(row * cellHeight, (row + 1) * cellHeight);
      const [start, end] = inside(Math.max(ring, column * cellWidth), (column + 1) * cellWidth);
      for (let y = first; y < last; y += 1)
        for (let x = start; x < end; x += 1)
          if (inked(x, y)) { left = Math.min(left, x); right = Math.max(right, x); top = Math.min(top, y); bottom = Math.max(bottom, y); }
      return right < left ? { width: 0, height: 0 } : { width: right - left + 1, height: bottom - top + 1 };
    };
    return {
      boxes: Array.from({ length: columns }, (_, column) => box(column)),
      columns: Array.from({ length: columns }, (_, column) =>
        share(column * cellWidth, (column + 1) * cellWidth, row * cellHeight, (row + 1) * cellHeight)),
    };
  }, { png, grid, row, columns });
}

async function start(page: Page) {
  const engine = await startFixture();
  let daemon: Daemon | undefined;
  const stop = () => {
    try { daemon?.stop(); } finally { engine.stop(); }
  };
  try {
    daemon = await startHided(engine, "terminal-fonts");
    await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    const view = page.locator('[data-pane-view][data-focused="true"]');
    const paneId = (await view.getAttribute("data-pane-view"))!;
    await view.locator(".xterm-helper-textarea").focus();
    for (const line of SAMPLE) {
      await page.keyboard.type(line);
      await page.keyboard.press("Enter");
    }
    await expect.poll(() => page.evaluate((id) => window.__hideProbe?.paneText(id) ?? "", paneId), { timeout: 15_000 }).toContain("|RULER");
    return { page, paneId, view, stop };
  } catch (error) {
    stop();
    throw error;
  }
}

/** The row the sample line ending in `marker` is drawn on, and the grid. */
async function rowOf(page: Page, paneId: string, marker: string) {
  return page.evaluate(({ id, marker }) => {
    const lines = window.__hideProbe!.paneText(id).split("\n");
    // The terminal's own echo of the typed line, with the blank row before it.
    return { row: lines.findIndex((line) => line.includes(marker)), grid: window.__hideProbe!.paneGrid(id)! };
  }, { id: paneId, marker });
}

/** Two frames, so the canvas holds the rows the probe just read and the fitted font's redraw. */
const painted = (page: Page) => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));

test("a Nerd Font icon stays in its cell", async ({ page }) => {
  const { paneId, view, stop } = await start(page);
  try {
    const screen = view.locator(".xterm-screen");
    const icons = await rowOf(page, paneId, "|ICONS");
    await painted(page);
    if (process.env.HIDE_E2E_SCREENSHOT_DIR) await view.screenshot({ path: path.join(process.env.HIDE_E2E_SCREENSHOT_DIR, "terminal-fonts-default.png") });
    // Icon, space, icon, space, bar.
    let ink = await inkOf(page, screen, icons.grid, icons.row, 5);
    await expect.poll(async () => {
      await painted(page);
      ink = await inkOf(page, screen, icons.grid, icons.row, 5);
      return ink.columns[0]!;
    }, { message: "the icon is drawn across its cell" }).toBeGreaterThan(0.5);
    expect(ink.columns[1], "nothing of the icon reaches the space after it").toBe(0);
    expect(ink.columns[2]).toBeGreaterThan(0.5);
    expect(ink.columns[3]).toBe(0);
    // The target is a circle in a square: drawn from the icon font it is as
    // high as it is wide, where a missing-glyph box is a tall rectangle.
    const target = ink.boxes[2]!;
    expect(Math.abs(target.height - target.width), `the icon is the target, ${target.width}x${target.height}`).toBeLessThanOrEqual(target.width * 0.2);
  } finally {
    stop();
  }
});

// @platform: which installed font a page is drawn in is the system's answer. Windows answers `monospace` by the page's
// language, GulimChe for Korean, letters included (`:root[data-system="windows"]`, `src/index.css`).
test("a terminal on Windows is drawn in Consolas and Malgun Gothic with the shell in Korean", { tag: "@platform" }, async ({ page }) => {
  test.skip(process.platform !== "win32", "these fonts are Windows' own");
  const { paneId, view, stop } = await start(page);
  try {
    await page.evaluate(() => { document.documentElement.lang = "ko"; });
    await page.keyboard.type("한글 letters |HANGUL");
    await page.keyboard.press("Enter");
    await expect.poll(() => page.evaluate((id) => window.__hideProbe!.paneText(id), paneId)).toContain("|HANGUL");
    await painted(page);
    await screenshot(page, "terminal-fonts-windows-ko");
    // The browser names the fonts of a node's own text, which the terminal's rows hold in spans.
    await view.locator(".xterm-rows > div", { hasText: "|HANGUL" }).last().evaluate((row) => row.setAttribute("data-fonts-of", ""));
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("DOM.enable");
    await cdp.send("CSS.enable");
    const { root } = await cdp.send("DOM.getDocument");
    const { nodeIds } = await cdp.send("DOM.querySelectorAll", { nodeId: root.nodeId, selector: "[data-fonts-of] span" });
    const drawn = await Promise.all(nodeIds.map((nodeId) => cdp.send("CSS.getPlatformFontsForNode", { nodeId })));
    const names = drawn.flatMap(({ fonts }) => fonts.map((font) => font.familyName));
    expect(names).toEqual(expect.arrayContaining(["Consolas", "Malgun Gothic"]));
    expect(names).not.toContain("GulimChe");
  } finally {
    stop();
  }
});

test("a Terminal font this machine does not have is said so and keeps the default cell", async ({ page }) => {
  const { paneId, stop } = await start(page);
  try {
    const before = await page.evaluate((id) => window.__hideProbe!.paneGrid(id), paneId);
    await page.keyboard.press(chord("settings"));
    await page.locator('[data-settings-tab="general"]').click();
    const field = page.locator('[data-terminal-font="true"]');
    await field.fill("No Such Font 0");
    await field.press("Enter");
    await expect(page.locator('[data-terminal-font-missing="true"]')).toBeVisible();
    await expect(field).toHaveValue("No Such Font 0");
    await screenshot(page, "terminal-font-missing");
    expect(await page.evaluate((id) => window.__hideProbe!.paneGrid(id), paneId)).toEqual(before);
    await field.fill("");
    await field.press("Enter");
    await expect(page.locator('[data-terminal-font-missing="true"]')).toHaveCount(0);
  } finally {
    stop();
  }
});

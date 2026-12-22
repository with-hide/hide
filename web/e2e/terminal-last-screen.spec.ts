// The screen a released pane was left on (mission-180, docs/adr/0048-web-panes-tabs-attach.md): the core keeps the last
// five shown tabs attached, and a tab past them comes back with its last screen before its pane's first frame arrives.

import { expect, test, type Page } from "@playwright/test";
import { newTab, sendKeys, withControl } from "./daemon-actions";
import { openLayout, startLayoutStack } from "./engine-fixture";
import { printLinesCommand } from "./pane-fixture";

/** The page's socket with the panes' output held back until the test hands it over, and what the page sends. */
async function holdTerminalFrames(page: Page) {
  const waiting: string[] = [];
  const sent: { kind: string; payload: { pane_id?: string } }[] = [];
  let holding = false;
  let toPage: (message: string) => void = () => undefined;
  await page.routeWebSocket(/\/ws$/, (socket) => {
    const server = socket.connectToServer();
    toPage = (message) => socket.send(message);
    socket.onMessage((message) => {
      if (typeof message === "string" && message.includes('"kind"')) sent.push(JSON.parse(message) as (typeof sent)[number]);
      server.send(message);
    });
    server.onMessage((message) => {
      if (holding && typeof message === "string" && (JSON.parse(message) as { type?: string }).type === "terminal") waiting.push(message);
      else socket.send(message);
    });
  });
  return {
    sent,
    hold: () => { holding = true; },
    held: () => waiting.length,
    release: () => {
      holding = false;
      for (const message of waiting.splice(0)) toPage(message);
    },
  };
}

const LINKS = "https://example.com/last-screen/";
const LINK = `${LINKS}2`;

test("coming back to a tab past the attached five shows its last screen before its pane answers, with no link or press on it, and then the live one", async ({ page }) => {
  test.setTimeout(90_000);
  const wire = await holdTerminalFrames(page);
  const stack = await startLayoutStack({ panes: 1 });
  try {
    await openLayout(page, stack);
    const pane = stack.panes[0]!;
    const view = page.locator(`[data-pane-view="${pane}"]`);
    const text = () => page.evaluate((id) => window.__hideProbe?.paneText(id) ?? "", pane);
    const kept = view.locator("[data-last-screen]");
    /** The row and column of the printed link, hovered in its middle. */
    const hoverLink = async () => {
      const at = await page.evaluate(({ id, link }) => {
        const rows = window.__hideProbe!.paneText(id).split("\n");
        return { row: rows.findIndex((row) => row.trim() === link), grid: window.__hideProbe!.paneGrid(id)! };
      }, { id: pane, link: LINK });
      expect(at.row).toBeGreaterThanOrEqual(0);
      const box = (await view.locator(".xterm-screen").boundingBox())!;
      const point = { x: box.x + (10 * box.width) / at.grid.cols, y: box.y + ((at.row + 0.5) * box.height) / at.grid.rows };
      await page.mouse.move(point.x, point.y + box.height / at.grid.rows);
      await page.mouse.move(point.x, point.y);
      return point;
    };
    const pointing = view.locator(".xterm-cursor-pointer");
    await withControl(stack.daemon, async (control) => sendKeys(control, pane, `${printLinesCommand(stack.server.shell, LINKS, 2)}\r`));
    await expect.poll(async () => (await text()).split("\n").map((row) => row.trim())).toContain(LINK);

    // Five more tabs, each shown, so the first is the one the core releases and the window disposes.
    const tabs: string[] = [];
    await withControl(stack.daemon, async (control) => {
      for (let n = 1; n <= 5; n += 1) tabs.push((await newTab(control, { workspace: stack.workspace, checkout: stack.checkout }, `t${n}`)).tab);
    });
    for (const tab of tabs) {
      await page.locator(`[data-tab="${tab}"]`).click();
      await expect(page.locator("[data-canvas]")).toHaveAttribute("data-canvas", tab);
      await expect(page.locator("[data-pane-view]")).toHaveAttribute("data-transport", "controlling");
    }
    await expect.poll(() => page.evaluate(() => window.__hideProbe!.liveTerminals())).not.toContain(pane);

    wire.hold();
    await page.locator(`[data-tab="${stack.tab}"]`).click();
    await expect(kept).toHaveCount(1);
    expect(await text()).toContain(LINK);
    // Only the five tabs shown last hold a terminal, as before.
    await expect.poll(() => page.evaluate(() => window.__hideProbe!.liveTerminals().length)).toBe(5);

    // Not live: its link does not light up and a press tells the program nothing, while a key goes to the pane.
    const point = await hoverLink();
    await expect(pointing).toHaveCount(0);
    wire.sent.length = 0;
    await page.mouse.click(point.x, point.y);
    await page.keyboard.type("typed-meanwhile");
    await expect.poll(() => wire.sent.filter(({ kind }) => kind === "key").length).toBe("typed-meanwhile".length);
    expect(wire.sent.filter(({ kind }) => kind === "terminal_mouse")).toEqual([]);
    await expect.poll(() => wire.held()).toBeGreaterThan(0);
    expect(await text()).not.toContain("typed-meanwhile");
    await expect(kept).toHaveCount(1);

    // The pane's first full frame takes its place, and the same row is a link again.
    wire.release();
    await expect.poll(text).toContain("typed-meanwhile");
    await expect(kept).toHaveCount(0);
    expect(await text()).toContain(LINK);
    await hoverLink();
    await expect(pointing).toHaveCount(1);
  } finally {
    stack.stop();
  }
});

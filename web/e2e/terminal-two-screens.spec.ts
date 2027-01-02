// Which screen a pane's size follows when two draw it (docs/adr/0039-core-on-another-machine.md): a computer's own
// window stays open while another computer shows its screen, whose socket closes each time its tile hides.

import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { sendKeys, withControl } from "./daemon-actions";
import { openLayout, startLayoutStack } from "./engine-fixture";
import { paneCommandLine } from "./pane-fixture";
import { fixtureProgram } from "./platform-fixture";

/** Adds each size its terminal takes to the file it is given; a program on Windows hears of no resize, so it asks. */
const SIZE_SCRIPT = String.raw`
const fs = require("node:fs");
const file = process.argv[2];
let last = "";
const say = () => {
  process.stdout._refreshSize();
  const now = process.stdout.columns + "x" + process.stdout.rows;
  if (now === last) return;
  last = now;
  fs.appendFileSync(file, now + "\n");
};
say();
setInterval(say, 50);
`;

const gridOf = (page: Page, pane: string) => page.evaluate((id) => {
  const grid = window.__hideProbe?.paneGrid(id);
  return grid ? `${grid.cols}x${grid.rows}` : null;
}, pane);

test("a screen that comes back has its panes at its own size again with no key, over a smaller window that stayed open @platform", async ({ page, browser }) => {
  const stack = await startLayoutStack({ panes: 1 });
  const other = await (await browser.newContext({ viewport: { width: 900, height: 600 } })).newPage();
  try {
    const pane = stack.panes[0]!;
    const file = path.join(stack.server.root, "pane-size");
    const sizes = () => (fs.existsSync(file) ? fs.readFileSync(file, "utf8").split("\n").filter(Boolean) : []);
    await openLayout(other, stack);
    await page.setViewportSize({ width: 1500, height: 950 });
    await openLayout(page, stack);
    const program = fixtureProgram(stack.server.root, "pane-size-program", SIZE_SCRIPT);
    await withControl(stack.daemon, (control) => sendKeys(control, pane, `${paneCommandLine(stack.server.shell, [program, file])}\r`));
    const large = (await gridOf(page, pane))!;
    const small = (await gridOf(other, pane))!;
    expect(small).not.toBe(large);
    await expect.poll(sizes).toEqual([large]);
    await page.locator(`[data-pane-view="${pane}"]`).click();
    await page.keyboard.type("x");

    // The large screen's socket ends and comes back, as a hidden tile's does. The pane goes to the window that stayed,
    // and back once the large screen has said its size to its new connection.
    await page.evaluate(() => window.__hideProbe!.dropSocket());
    await expect.poll(sizes).toEqual([large, small, large]);
  } finally {
    await other.context().close();
    stack.stop();
  }
});

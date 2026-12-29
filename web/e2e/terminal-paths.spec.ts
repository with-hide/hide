// A path a pane printed, in a page with no desktop host: the machine that holds the project answers whether it is there,
// as it does for a connected device's pane and another computer's screen (docs/ui-behavior/terminal.md, Terminal links).

import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { sendKeys, withControl } from "./daemon-actions";
import { openLayout, startLayoutStack } from "./engine-fixture";
import { printFileCommand } from "./pane-fixture";

// The unit tests hold which machine is asked and what its answers mean; only the page, the daemon and a real pane together
// show that a click opens the file.
test("a printed path of a project opens beside its pane, and a marked link of a file outside every project says why it cannot", async ({ page }) => {
  test.setTimeout(90_000);
  const stack = await startLayoutStack({ panes: 1 });
  try {
    const pane = stack.panes[0]!;
    fs.mkdirSync(path.join(stack.folder, "notes"));
    fs.writeFileSync(path.join(stack.folder, "notes", "plan.md"), "# The plan\n");
    const outside = path.join(stack.server.root, "outside.md");
    fs.writeFileSync(outside, "outside every project\n");
    const marked = (target: string, label: string) => `\u001b]8;;${pathToFileURL(target).href}\u0007${label}\u001b]8;;\u0007`;
    const printed = path.join(stack.server.root, "printed.txt");
    fs.writeFileSync(printed, ["notes/plan.md", marked(outside, "outside-label"), "printed-end"].join("\n") + "\n");
    await openLayout(page, stack);
    await withControl(stack.daemon, async (control) => sendKeys(control, pane, `${printFileCommand(stack.server.shell, printed)}\r`));
    await expect.poll(() => page.evaluate((id) => window.__hideProbe!.paneText(id), pane)).toContain("printed-end");

    const screen = page.locator(`[data-pane-view="${pane}"] .xterm-screen`);
    /** Moves onto the row that starts with `text` from the next row, so the terminal asks for that row's links. */
    const over = async (text: string) => {
      const at = await page.evaluate(({ id, row }) => ({ row: window.__hideProbe!.paneText(id).split("\n").findIndex((line) => line.startsWith(row)), grid: window.__hideProbe!.paneGrid(id)! }), { id: pane, row: text });
      expect(at.row, text).toBeGreaterThanOrEqual(0);
      const box = (await screen.boundingBox())!;
      const point = { x: box.x + (5.5 * box.width) / at.grid.cols, y: box.y + ((at.row + 0.5) * box.height) / at.grid.rows };
      await page.mouse.move(point.x, point.y + box.height / at.grid.rows);
      await page.mouse.move(point.x, point.y);
      return point;
    };

    const label = await over("outside-label");
    await expect(screen).toHaveClass(/xterm-cursor-pointer/);
    await page.mouse.click(label.x, label.y);
    await expect(page.getByText(/is outside .*projects/)).toBeVisible();

    const plan = await over("notes/plan.md");
    await expect(screen).toHaveClass(/xterm-cursor-pointer/);
    await page.mouse.click(plan.x, plan.y);
    await expect(page.locator('[data-view-tab-bar] [role="tab"][data-tab-kind="file"]')).toHaveAccessibleName(/plan\.md/);
  } finally {
    stack.stop();
  }
});

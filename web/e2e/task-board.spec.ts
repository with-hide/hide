// The task board against a real daemon (docs/ui-behavior/task-board.md): turned on in Settings › Labs, the operator's own
// to-dos are written, edited, ended and brought back on it, keep through a daemon restart, and nothing of it shows once it
// is turned off. Only the page, hided, the core and its file together show that a word typed there is still there.
import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { enterWorkspace, screenshot } from "./wire";

async function turnBoard(page: Page, on: boolean): Promise<void> {
  await page.locator("[data-open-settings]").click();
  await page.locator('[data-settings-tab="labs"]').click();
  const toggle = page.locator("[data-task-board-switch]");
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-checked", String(on));
  await page.locator("[data-settings-close]").click();
}

const cards = (page: Page, column: string) => page.locator(`[data-board-cards="${column}"] [data-board-todo]`);

test("a to-do written on the board is edited, ended and brought back, outlives a restart, and the board goes when it is turned off", async ({ page }) => {
  const fixture = await startFixture({ agents: false });
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(fixture, "task-board");
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    const widen = page.locator("[data-task-board-toggle]");
    await expect(widen).toHaveCount(0);
    await turnBoard(page, true);
    await widen.click();

    const line = page.locator("[data-board-add-input]");
    await line.fill("Book the dentist");
    await line.press("Enter");
    await expect(cards(page, "todo")).toHaveText([/Book the dentist/]);
    await expect(line).toBeFocused();
    await cards(page, "todo").click();
    await page.locator('[data-board-part="work"]').fill("Ask for the afternoon");
    await page.locator('[data-board-part="title"]').fill("Book the dentist for Anna");
    await page.locator('[data-board-criterion="confirm"]').click();
    await expect(cards(page, "todo")).toHaveText([/Book the dentist for Anna/]);
    await page.locator("[data-board-end]").click();
    await expect(page.locator("[data-board-ended]")).toBeVisible();
    await screenshot(page, "task-board-ended");
    await page.keyboard.press("Escape");
    await expect(cards(page, "ended")).toHaveText([/Book the dentist for Anna/]);

    const file = path.join(daemon.stateDir, "local-issues.json");
    await expect.poll(() => (fs.existsSync(file) ? fs.readFileSync(file, "utf8") : "")).toContain('"open": false');
    daemon = await daemon.restart();
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await widen.click();
    await cards(page, "ended").click();
    await expect(page.locator('[data-board-spec="read"]')).toContainText("Ask for the afternoon");
    await page.locator("[data-board-reopen]").click();
    await expect(cards(page, "todo")).toHaveText([/Book the dentist for Anna/]);
    await expect(page.locator('[data-board-part="work"]')).toHaveValue("Ask for the afternoon");

    await page.keyboard.press("Escape");
    await turnBoard(page, false);
    await expect(page.locator("[data-task-board]")).toHaveCount(0);
    await expect(widen).toHaveCount(0);
  } finally {
    daemon?.stop();
    fixture.stop();
  }
});

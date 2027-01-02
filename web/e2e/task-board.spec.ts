// The task board against a real daemon (docs/ui-behavior/task-board.md): turned on in Settings › Labs, the operator's own
// to-dos are written, edited, ended and brought back on it, keep through a daemon restart, and nothing of it shows once it
// is turned off. Only the page, hided, the core and its file together show that a word typed there is still there.
import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { installAgentRunner } from "./agent-pane";
import { startCaller, startFixture } from "./engine-fixture";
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

// The command line, the page, the core and the agent's own pane each hold a part of one run: only together do they show that
// the to-do an agent ends is the one the operator handed over, and that the board follows a command as it follows a press.
test("a to-do added with hide todo is handed over on the board, and its agent ends it by the criterion it was given", async ({ page }) => {
  const fixture = await startCaller();
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(fixture, "task-board-run");
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    await turnBoard(page, true);
    await page.locator("[data-task-board-toggle]").click();

    const todo = async (run: (args: string[]) => Promise<{ status: number; out: string }>, ...args: string[]) => JSON.parse((await run(["todo", ...args])).out) as { ok: boolean; value?: { todo: { id: string; column: string } }; error?: { code: string } };
    const other = fixture.runAs(fixture.pane);
    const added = await todo(other, "add", "Change the photo", "--work", "Pick three", "--criterion", "All three fit");
    expect(added).toMatchObject({ ok: true, value: { todo: { id: "fixture:L-1", column: "todo" } } });
    await expect(cards(page, "todo")).toHaveText([/Change the photo/]);

    const asAgent = installAgentRunner(fixture, daemon.stateDir);
    await cards(page, "todo").dragTo(page.locator('[data-board-column-box="working"]'));
    await expect(page.locator('[data-board-place="hand-over"]')).toBeVisible();
    await page.locator("[data-board-words]").fill("The bright ones");
    await page.locator("[data-board-words]").press("Enter");
    // The stand-in rests once it is started, so its to-do is the operator's turn.
    const card = page.locator('[data-board-cards="turn"] [data-board-task]');
    await expect(card).toHaveText([/Change the photo/], { timeout: 30_000 }); // wait-ok: a folder is made and an agent started in it
    const run = asAgent((await card.getAttribute("data-board-task"))!);
    // The agent asks with no id: its to-do is the one it was handed.
    expect(await todo(run, "show")).toMatchObject({ ok: true, value: { todo: { id: "fixture:L-1", criterion: { kind: "said", text: "All three fit" } } } });
    expect(await todo(other, "edit", "fixture:L-1", "--work", "Pick four")).toMatchObject({ ok: true });
    await expect(page.locator("[data-board-spec-changed]")).toBeVisible();
    expect(await todo(run, "done", "--because", "They fit")).toMatchObject({ ok: false, error: { code: "todo_spec_changed" } });
    expect(await todo(run, "show")).toMatchObject({ ok: true });
    expect(await todo(run, "done", "--because", "All four fit")).toMatchObject({ ok: true });
    await expect(page.locator("[data-board-ended]")).toContainText("All four fit");
    await screenshot(page, "task-board-run-ended");
    expect(await todo(other, "reopen", "fixture:L-1")).toMatchObject({ ok: true });
    await expect(page.locator("[data-board-ended]")).toHaveCount(0);
  } finally {
    daemon?.stop();
    fixture.stop();
  }
});

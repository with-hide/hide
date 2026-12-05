import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startRooms } from "./hide-bot-stack";
import { screenshot, sendEvent } from "./wire";

// mission-134 decision 9 (Doop `2MhprVVwTe` ⑤): with no project in Hide, a bot with no start folder offers
// `프로젝트 추가` in its 개요, which opens Add a project for this bot; the first project added there is the bot's start
// folder, saved as its settings save it, and 개요 then stands it as its start folder's row. Nothing makes the bot take
// one. Runs on an isolated engine and hided whose one project is removed first.

test("a bot's 개요 with no project in Hide adds one through Add a project, and the added project becomes its start folder @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { engine, daemon } = await startRooms(page, "bot-start-folder", false);
  try {
    const projects = page.locator("[data-project]");
    await expect(projects.first()).toBeVisible({ timeout: 20_000 }); // wait-ok: the core reads this machine's projects just after it starts
    for (const id of await projects.evaluateAll((rows) => rows.map((row) => row.getAttribute("data-project")))) {
      await sendEvent(page, daemon, "remove_workspace", { workspace_id: id });
    }
    await expect(projects).toHaveCount(0, { timeout: 30_000 }); // wait-ok: removal goes through the core's catalog
    const made = await sendEvent(page, daemon, "desk_thread_call", { request_id: "e2e-bot", call: { bot_create: { name: "Notes", agent: "claude" } } }, "desk_thread_result");
    expect(made?.payload).toMatchObject({ ok: true, value: { bot: "b1" } });

    await page.locator('[data-sidebar-bot="b1"]').click();
    const start = page.locator('[data-desk-glance-start-folder="none"]');
    await expect(start).toBeVisible();
    await screenshot(page, "bot-start-folder-none");
    await start.locator("[data-desk-glance-start-add]").click();
    const dialog = page.locator("[data-add-project]");
    await expect(dialog.locator('[data-add-project-purpose="bot_start_folder"]')).toBeVisible();

    const folder = path.join(engine.root, "notes");
    fs.mkdirSync(folder, { recursive: true });
    await dialog.locator("[data-add-project-browse]").click();
    await dialog.locator("[data-folder-browser-field]").fill(fs.realpathSync.native(folder));
    await dialog.locator("[data-folder-browser-field]").press("Enter");
    await dialog.locator("[data-folder-browser-submit]").click();
    // A folder outside the fixture's home is asked about once before it is added.
    const confirm = dialog.locator("[data-registration-confirm-add]");
    if (await confirm.isVisible().catch(() => false)) await confirm.click();
    await expect(dialog).toHaveCount(0, { timeout: 30_000 }); // wait-ok: the core registers the folder, then the dialog closes

    // The project added here is the bot's start folder: 개요 stands it with `시작 폴더`, and the offer is gone.
    await expect(start).toHaveCount(0);
    const row = page.locator("[data-desk-glance-project]:has([data-desk-glance-project-working])");
    await expect(row).toContainText("notes");
    await screenshot(page, "bot-start-folder-added");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

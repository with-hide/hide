import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startRooms } from "./hide-bot-stack";
import { screenshot, sendEvent } from "./wire";

// mission-134 decision 9 (Doop `2MhprVVwTe` ⑤; mission-168, design.md 파일 tab with no project): with no project in Hide,
// a bot with no start folder offers `프로젝트 추가` in its panel's 파일 tab, which opens Add a project for this bot; the
// first project added there is the bot's start folder, saved as its settings save it, and the offer goes. Nothing makes
// the bot take one. Runs on an isolated engine and hided whose one project is removed first.

test("a bot's 파일 tab with no project in Hide adds one through Add a project, and the added project becomes its start folder @platform", async ({ page }) => {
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
    await page.locator('[data-room-panel-tab="files"]').click();
    const start = page.locator('[data-desk-glance-start-folder="none"]');
    await expect(start).toBeVisible();
    await screenshot(page, "bot-start-folder-none");
    await start.locator("[data-desk-glance-start-add]").click();
    const dialog = page.locator("[data-add-project]");
    await expect(dialog.locator('[data-add-project-purpose="bot_start_folder"]')).toBeVisible();

    // Inside the fixture's home, so the folder is added with no question about where it lies (review round 1, M7).
    const folder = path.join(daemon.home, "projects", "notes");
    fs.mkdirSync(folder, { recursive: true });
    await dialog.locator("[data-add-project-browse]").click();
    await dialog.locator("[data-folder-browser-field]").fill(fs.realpathSync.native(folder));
    await dialog.locator("[data-folder-browser-field]").press("Enter");
    await dialog.locator("[data-folder-browser-submit]").click();
    await expect(dialog).toHaveCount(0, { timeout: 30_000 }); // wait-ok: the core registers the folder, then the dialog closes

    // The project added here is the bot's start folder, as its settings say, and the offer is gone.
    await expect(start).toHaveCount(0);
    await page.locator("[data-desk-chat-head] [data-desk-head-settings]").click();
    await expect(page.locator("[data-bot-settings='edit']")).toContainText("notes");
    await screenshot(page, "bot-start-folder-added");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

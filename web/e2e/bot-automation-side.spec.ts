// An automation pressed inside a bot keeps the operator in that bot (mission-135 bot-side-automation, operator
// 2026-12-07): on a real core, a bot with an automation that writes to it, and a thread of it whose reply names that
// automation, written as the core keeps them. A row of the 자동화 tab opens its card in place, and the reply's
// automation chip stands the automation screen's own detail at the room's right under `‹ 자동화`, the room staying in
// front; 편집, from the card's `⋯` or the detail, opens the form in a dialog over the bot, and `‹ 자동화` goes back. The same automation pressed from the sidebar still opens the
// automation screen. The decision is `openAutomation`'s unit tests; only a real room shows the presses land there.

import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { automationCall, deskCall, look } from "./bot-calls";
import { startRooms, threadOf } from "./hide-bot-stack";
import { onDisk } from "./wait";
import { enterWorkspace, screenshot } from "./wire";

test.describe.configure({ timeout: 240_000 }); // wait-ok: an engine and a daemon with Hide Bot on, restarted once with the thread

const BOT = "일상봇";
const NAME = "매일 아침 PR 정리";
const THREAD = 12;

/** Thread 12 of bot `b1`, whose reply names automation `id`, written as the core keeps it. */
function seedThread(stateDir: string, id: string) {
  const threads = path.join(stateDir, "desk", "threads");
  fs.mkdirSync(threads, { recursive: true });
  const { line, body } = threadOf(THREAD, "이번 주 머지된 PR 정리해 줘", `정리했어요. 매일 아침 정리는 @automation(${id} ${NAME})로 돌아요.`, [], []);
  const reply = (body as { conversation: { items: { automations?: unknown }[] } }).conversation.items[0]!;
  reply.automations = [{ id, name: NAME }];
  fs.writeFileSync(path.join(threads, "index.json"), JSON.stringify({ schema_version: 1, next_number: THREAD + 1, lines: [{ ...(line as object), bot: "b1" }] }));
  fs.writeFileSync(path.join(threads, `${THREAD}.json`), JSON.stringify(body));
}

/** The ids the core's store `file` lists under `key`, as its last save left them; none before its first. */
function savedIds(file: string, key: string): string[] {
  const text = onDisk(file);
  return text === null ? [] : ((JSON.parse(text) as Record<string, { id: string }[] | undefined>)[key] ?? []).map((entry) => entry.id);
}

test("an automation pressed in a bot's 개요 or in its reply opens at the bot's right, its 편집 a dialog over the bot, and from the sidebar on the automation screen @platform", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const stack = await startRooms(page, "bot-automation-side", false);
  let daemon = stack.daemon;
  try {
    expect(await deskCall(stack, { bot_create: { name: BOT, agent: "claude" } })).toEqual({ bot: "b1" });
    const made = await automationCall(stack, { call: "add", name: NAME, task: "열린 PR을 오래 걸린 순으로 정리해 주세요.", schedule: { kind: "daily", time: "09:00" }, bot: { id: "b1" }, worktree: false, run_now: false });
    const id = String(made.id);
    // The core answers both calls before its save thread writes them, and on Windows `hide stop` ends the daemon at
    // once (docs/install/systems.md), so the restart waits until the bot and its automation are on disk.
    await expect.poll(() => savedIds(path.join(daemon.stateDir, "desk", "bots.json"), "bots"), { message: "the bot is on disk" }).toContain("b1");
    await expect.poll(() => savedIds(path.join(daemon.stateDir, "automations.json"), "automations"), { message: "the automation is on disk" }).toContain(id);
    daemon = await daemon.restart((stateDir) => seedThread(stateDir, id));
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    await look(page, "light");

    // A row in the 자동화 tab opens its card in place (round-3 S16; mission-169 gate 1), the room and its conversation in
    // front, no automation screen; its `⋯` 편집 opens the form in the dialog over the bot, its bot fixed, and 취소 leaves
    // the card standing.
    await page.locator('[data-sidebar-bot="b1"]').click();
    await page.locator('[data-room-panel-tab="automations"]').click();
    await page.locator(`[data-auto-row="${id}"]`).click();
    const card = page.locator(`[data-auto-card="${id}"]`);
    await expect(card).toBeVisible();
    await expect(page.locator(`[data-desk-line="${THREAD}"]`)).toBeVisible();
    await expect(page.locator("[data-automation-screen]")).toHaveCount(0);
    await screenshot(page, "bot-automation-side-light");
    const editing = page.locator('[data-desk-glance-automation-dialog] [data-automation-form="edit"]');
    await card.locator(`[data-auto-card-more="${id}"]`).click();
    await page.getByRole("menuitem", { name: "편집" }).click();
    await expect(editing).toHaveAttribute("data-automation-dialog", "b1");
    await expect(editing.locator("[data-automation-runner-fixed]")).toHaveText(BOT);
    await expect(page.locator("[data-automation-screen]")).toHaveCount(0);
    await editing.locator("[data-automation-cancel]").click();
    await expect(editing).toHaveCount(0);
    await expect(card).toBeVisible();

    // The reply's automation chip, pressed in its thread: the automation screen's detail where the thread stood, under
    // `‹ 자동화`; its 편집 is the same dialog, and `‹ 자동화` goes back to the rows.
    await page.locator(`[data-desk-line="${THREAD}"] [data-desk-line-open]`).click();
    await page.locator(`[data-desk-automation-chip="${id}"]`).first().click();
    const side = page.locator(`[data-desk-automation-side="${id}"]`);
    await expect(side.locator("[data-automation-detail] [data-automation-bot]")).toContainText(BOT);
    await expect(side.locator("[data-desk-glance-crumb]")).toContainText("자동화");
    await expect(page.locator("[data-automation-screen]")).toHaveCount(0);
    await screenshot(page, "bot-automation-side-chip-light");
    await side.locator("[data-automation-edit]").click();
    await expect(editing).toHaveAttribute("data-automation-dialog", "b1");
    await page.keyboard.press("Escape");
    await expect(editing).toHaveCount(0);
    await side.locator("[data-desk-glance-back]").click();
    await expect(side).toHaveCount(0);
    await expect(page.locator(`[data-auto-row="${id}"]`)).toBeVisible();

    // From the sidebar the same automation opens on the automation screen.
    await page.locator("[data-sidebar-automations]").click();
    await page.locator(`[data-automation-open="${id}"]`).first().click();
    await expect(page.locator("[data-automation-screen]")).toHaveAttribute("data-automation-screen", "detail");
    await expect(page.locator("[data-desk-automation-side]")).toHaveCount(0);
  } finally {
    daemon.stop();
    stack.engine.stop();
  }
});

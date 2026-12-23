// Bot automations on a real core (PRD bot-automation B1-B6, B19, D-15, D-17):
// with Hide Bot on, the automation form offers 실행할 것 = 봇, whose bot and
// project the operator picks (its agent is the bot's settings here; another
// agent's pick is the form's unit test), and `만들고 지금 실행` makes it and
// runs it at once. This machine has no agent the bot's post could take, so the
// run stops for a person as the core decides (에이전트 준비 안 됨, 다시 켜기)
// rather than writing a post no one answers; the card wears the bot, and the
// bot's 자동화 tab lists it as a row. A post written and answered in the room is
// the core's tests and the real run on a candidate.

import { expect, test, type Page } from "@playwright/test";
import { automationCall, deskCall, look } from "./bot-calls";
import { startRooms } from "./hide-bot-stack";
import { screenshot } from "./wire";

test.describe.configure({ timeout: 240_000 }); // wait-ok: an engine, a daemon with Hide Bot on, and the screens drawn in two themes

const BOT = "아침 정리";
const TASK = "새 이슈를 읽고 우선순위를 정리해줘. 급한 게 있을 때만 정리 페이지를 열어서 보여줘.";

const card = (page: Page, runner: "bot" | "agent") => page.locator(`[data-automation-runner="${runner}"]`);

test("a bot automation is made in the form with its bot and project, stops its run for a person while no agent can take its post, and shows on its card and in the bot's 개요 @platform", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const stack = await startRooms(page, "bot-automations", false);
  try {
    expect(await deskCall(stack, { bot_create: { name: BOT, agent: "claude" } })).toEqual({ bot: "b1" });
    // An agent automation beside it, as the screen lists both (B5).
    await automationCall(stack, { call: "add", name: "실패한 CI 고치기", task: "main에서 실패한 CI가 있으면 원인을 찾아 고쳐줘.", schedule: { kind: "every_hours", hours: 6, time: "09:00" }, agent: { kind: "claude" }, worktree: false, run_now: false });
    await look(page, "light");
    // mission-134 decision 3: a bot no automation writes to still has its 자동화 part in 개요, one line and `＋ 새 자동화`.
    await page.locator('[data-sidebar-bot="b1"]').click();
    await expect(page.locator("[data-desk-glance]").first()).toBeVisible();
    await expect(page.locator("[data-desk-glance-automations-empty]")).toBeVisible();
    await expect(page.locator("[data-desk-glance-automation-new]")).toBeVisible();

    await page.locator("[data-sidebar-automations]").click();
    await expect(page.locator("[data-automation-screen]")).toBeVisible();
    await page.getByRole("button", { name: "새 자동화" }).first().click();
    await page.locator('[data-automation-field="name"]').fill("아침 이슈 정리");
    await page.locator('[data-automation-runner="bot"]').click();
    await page.locator('[data-automation-field="bot"]').click();
    await page.getByRole("option", { name: BOT }).click();
    await expect(page.locator("[data-automation-bot-note]")).toContainText("봇 설정");
    await page.locator('[data-automation-field="task"]').fill(TASK);
    await screenshot(page, "bot-automation-form-light");
    await page.locator('[data-automation-field="project"]').click();
    await page.getByRole("option", { name: "fixture" }).click();
    await screenshot(page, "bot-automation-form-project-light");
    await page.locator("[data-automation-create-run]").click();

    // The detail of the new automation: its bot, and its run stopped for a person, the agent this machine cannot run (B19).
    await expect(page.locator("[data-automation-detail]")).toBeVisible();
    await expect(page.locator("[data-automation-detail] [data-automation-bot]")).toContainText(BOT);
    await expect(page.locator("[data-automation-detail]")).toContainText("에이전트 준비 안 됨");
    await expect(page.locator("[data-automation-detail] [data-automation-resume]")).toBeVisible();
    await expect(page.locator("[data-automation-run-open]")).toHaveCount(0);
    await screenshot(page, "bot-automation-detail-light");
    await page.locator("[data-automation-back]").first().click();
    await expect(card(page, "bot")).toHaveCount(1);
    await expect(card(page, "agent")).toHaveCount(1);
    await expect(card(page, "bot").locator("[data-automation-bot]")).toContainText(BOT);
    await screenshot(page, "bot-automation-cards-light");

    // The bot's 자동화 tab lists it as one row, in 할 말 있음 as it stopped for a person (round-3 S16; mission-169), and no
    // post went into its room; the row opens its card in place: stopped, its switch is off, and its `⋯` holds 편집 and
    // 삭제. Where its 편집 and the reply's chip land is bot-automation-side.spec.ts.
    await page.locator('[data-sidebar-bot="b1"]').click();
    await page.locator('[data-room-panel-tab="automations"]').click();
    await expect(page.locator("[data-auto-row]")).toHaveCount(1);
    await expect(page.locator('[data-auto-group="say"] [data-auto-row]')).toHaveCount(1);
    await expect(page.locator("[data-desk-thread-automation]")).toHaveCount(0);
    await page.locator("[data-auto-row]").click();
    await expect(page.locator("[data-auto-card-switch]")).toHaveAttribute("data-auto-card-switch", "off");
    await screenshot(page, "bot-automation-glance-light");
    await page.locator("[data-auto-card-more]").click();
    await expect(page.getByRole("menuitem")).toHaveText(["편집", "삭제"]);
    await page.keyboard.press("Escape");
    // 개요: none of its automations runs on its own yet, so its 자동화 part keeps its line and `＋ 새 자동화`
    // (mission-132 three-asks 3), which opens the same form in a dialog over the bot, 실행할 것 this bot, fixed; Esc
    // makes nothing, and 만들기 closes it with the bot in front, 개요's 다가오는 자동화 now listing the new one as its row.
    const dialog = page.locator("[data-automation-dialog]");
    await page.locator('[data-room-panel-tab="overview"]').click();
    await page.locator("[data-desk-glance-automation-new]").click();
    await expect(dialog).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(page.locator("[data-desk-glance-automation-new]")).toBeFocused();
    await page.locator("[data-desk-glance-automation-new]").click();
    await expect(dialog).toHaveAttribute("data-automation-dialog", "b1");
    await expect(dialog.locator("[data-automation-runner-fixed]")).toHaveText(BOT);
    await expect(dialog.locator("[data-automation-runner]")).toHaveCount(0);
    await expect(dialog.locator('[data-automation-field="bot"]')).toHaveCount(0);
    await expect(dialog.locator('[data-automation-field="name"]')).toBeFocused();
    await dialog.locator('[data-automation-field="name"]').fill("주간 사례 정리");
    await dialog.locator('[data-automation-field="task"]').fill(TASK);
    await screenshot(page, "bot-automation-dialog-light");
    await dialog.locator("[data-automation-create]").click();
    await expect(dialog).toHaveCount(0);
    await expect(page.locator("[data-automation-screen]")).toHaveCount(0);
    await expect(page.locator("[data-desk-glance-upcoming] [data-auto-row]")).toHaveCount(1);
    await expect(page.locator("[data-desk-glance-automations-all]")).toHaveAttribute("data-desk-glance-automations-all", "2");
    await page.locator('[data-room-panel-tab="automations"]').click();
    await expect(page.locator("[data-auto-row]")).toHaveCount(2);

    await look(page, "dark");
    await screenshot(page, "bot-automation-glance-dark");
    await page.locator('[data-auto-group="say"] [data-auto-row]').click();
    await page.locator("[data-auto-card-more]").click();
    await page.getByRole("menuitem", { name: "편집" }).click();
    await expect(dialog).toBeVisible();
    await screenshot(page, "bot-automation-dialog-dark");
    await dialog.locator("[data-automation-cancel]").click();
    await expect(dialog).toHaveCount(0);
    await page.locator("[data-sidebar-automations]").click();
    await screenshot(page, "bot-automation-cards-dark");
    await page.getByRole("button", { name: "새 자동화" }).first().click();
    await page.locator('[data-automation-runner="bot"]').click();
    await page.locator('[data-automation-field="bot"]').click();
    await page.getByRole("option", { name: BOT }).click();
    await screenshot(page, "bot-automation-form-dark");
  } finally {
    stack.daemon.stop();
    stack.engine.stop();
  }
});

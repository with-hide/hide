import { expect, test, type Page } from "@playwright/test";
import { chooseCoreLanguage } from "./daemon-actions";
import { setAgentState } from "./fixture-agents";
import { connectStateDir, useControl } from "./hided-control.mjs";
import { startRooms, threadMission } from "./hide-bot-stack";
import { screenshot } from "./wire";

// Operator decision 2026-12-10 (mockup child-working-9 B), on an isolated engine and hided: while Hide Bot rests and the
// sessions its thread started or the mission it leads work, the thread's line in the conversation keeps its still dot
// and grows a line under its title for each: the mission's chip, cells and the step at work, then the sessions, the newest at
// work named with a breathing dot and shimmering name and `외 n개` listing them all. What one asks the operator is the
// line's own words in the warning colour, and once nothing works the lines are gone. Thread 1's two sessions are the stack's two
// stand-in agents, whose states the spec draws on their screens; the second works on the mission it leads.

const bar = (page: Page) => page.locator('[data-desk-line="1"]');

test("a bot thread's line shows its sessions and mission at work under it, what one asks the operator as its own words, and nothing once all rest (operator decision 2026-12-10) @platform", async ({ page }) => {
  test.setTimeout(240_000);
  await page.setViewportSize({ width: 1280, height: 860 });
  const stack = await startRooms(page, "bot-thread-child-work", true, false, null, true);
  const { daemon, engine } = stack;
  const [other, live] = engine.panes;
  try {
    // The room is read in the operator's language, Korean, as the decision drew it.
    await useControl(await connectStateDir(daemon.stateDir), (control) => chooseCoreLanguage(control, "ko"));
    await page.locator('[data-sidebar-bot="hide"]').click();
    const lines = bar(page).locator("[data-desk-thread-child]");
    await expect(bar(page)).toBeVisible();
    await expect(lines).toHaveCount(0);

    // Both at work: one line naming the newest started, its dot and its shimmering name, the other in `외 1개`.
    await setAgentState(daemon, other, "working");
    await setAgentState(daemon, live, "working");
    const sessions = bar(page).locator('[data-desk-thread-child="sessions"]');
    await expect(sessions).toHaveAttribute("data-desk-thread-child-count", "2");
    await expect(sessions.locator(`[data-desk-thread-child-session="${live}"]`)).toBeVisible();
    await expect(sessions.locator("[data-desk-thread-child-dot]")).toBeVisible();
    await expect(sessions.locator("[data-desk-thread-child-name]")).toHaveClass(/working-shimmer/);
    await expect(sessions.locator("[data-desk-thread-child-more]")).toHaveText("외 1개");
    // They stand under the thread's line as its own words do: from its title under a bot's message, and at the right
    // under the operator's own, where the line has no title (Doop frame 23 A).
    const box = async (selector: string) => (await bar(page).locator(selector).first().boundingBox())!;
    const mark = await box("[data-desk-line-mark]");
    const start = await box('[data-desk-thread-child="sessions"] > *');
    if ((await bar(page).getAttribute("data-desk-line-side")) === "right") {
      const line = await box('[data-desk-thread-child="sessions"]');
      const whole = await box("[data-desk-line-open]");
      expect(Math.abs(line.x + line.width - (whole.x + whole.width))).toBeLessThan(12);
    } else {
      const title = await box("[data-desk-line-title]");
      expect(Math.abs(start.x - title.x)).toBeLessThan(8);
    }
    expect(start.y).toBeGreaterThan(mark.y);
    await screenshot(page, "bot-thread-child-sessions");

    // `외 1개` lists both; a row opens its session at the left, as its line inside the thread does.
    await sessions.locator("[data-desk-thread-child-more]").click();
    const list = page.locator("[data-desk-thread-child-list]");
    await expect(list.locator("[data-desk-thread-child-row]")).toHaveCount(2);
    await screenshot(page, "bot-thread-child-sessions-list");
    await list.locator(`[data-desk-thread-child-row="${other}"]`).click();
    await expect(page.locator(`[data-desk-left-session="${other}"]`)).toBeVisible();
    await page.locator("[data-desk-left-strip] [data-desk-panel-close]").click();
    await expect(page.locator(`[data-desk-left-session="${other}"]`)).toHaveCount(0);

    // The other asks for approval, which goes to its bot first (a session's ask wakes its bot, and the operator is called
    // only by the thread's 내 차례 line), so the line's dot is not the operator's turn and no line says it is: the session,
    // not at work, leaves the line rather than turn yellow (operator 2026-12-10: the row's two lines say one thing). The
    // case where the thread calls the operator about it is the core's (`child_work_tests`), drawn by the gallery.
    await setAgentState(daemon, other, "blocked");
    await expect(sessions).toHaveAttribute("data-desk-thread-child-count", "1");
    await expect(sessions.locator(`[data-desk-thread-child-session="${other}"]`)).toHaveCount(0);
    await expect(bar(page).locator("[data-desk-thread-child-held]")).toHaveCount(0);
    await expect(bar(page)).not.toHaveAttribute("data-desk-line-state", "asking");
    await screenshot(page, "bot-thread-child-asks-its-bot");
    await setAgentState(daemon, other, "working");
    await expect(sessions).toHaveAttribute("data-desk-thread-child-count", "2");

    await setAgentState(daemon, other, "idle");
    await setAgentState(daemon, live, "idle");
    await expect(lines).toHaveCount(0);
    await threadMission(stack, "asking");
    // What its mission asks is the one thing the line says, in the operator's colour, its mission not said twice under it.
    await expect(bar(page)).toHaveAttribute("data-desk-line-tone", "ask");
    await expect(bar(page).locator("[data-desk-line-words]")).toContainText("시안 고르기");
    await expect(lines).toHaveCount(0);
    await screenshot(page, "bot-thread-child-mission-turn");
    await bar(page).locator("[data-desk-line-open]").click();
    await expect(page.locator('[data-hide-bot-thread="1"]')).toBeVisible();
    await page.locator("[data-desk-thread-back]").click();

    await threadMission(stack, "cancelled");
    await expect(bar(page)).toBeVisible();
    await expect(lines).toHaveCount(0);
    await screenshot(page, "bot-thread-child-done");
  } finally {
    stack.daemon.stop();
    engine.stop();
  }
});

// Operator, thread #94, 2026-12-11: with thread 2 open at the right, a press on thread 1's sessions' line or its mission's
// chip opened the session or the map beside thread 2. A press on a part of a line brings its thread to the right, as
// a press on the line does, and opens what it names at that thread's left; thread 2 keeps the left it had. The left floats
// over the conversation, so thread 2 open with its left folded is where the operator presses another thread's line.
test("a press on what works under another thread's line brings that thread to the right and opens its session or mission at its left (operator, thread #94, 2026-12-11) @platform", async ({ page }) => {
  test.setTimeout(240_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const stack = await startRooms(page, "bot-thread-row-opens", true, true, null, true);
  const { daemon, engine } = stack;
  const [other, live] = engine.panes;
  const shown = (thread: number) => page.locator(`[data-hide-bot-thread="${thread}"]`);
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    await setAgentState(daemon, other, "working");
    await setAgentState(daemon, live, "working");
    const sessions = bar(page).locator('[data-desk-thread-child="sessions"]');
    await expect(sessions).toHaveAttribute("data-desk-thread-child-count", "2");
    await page.locator('[data-desk-line="2"] [data-desk-line-open]').click();
    await expect(shown(2)).toBeVisible();

    await sessions.locator(`[data-desk-thread-child-session="${live}"]`).click();
    await expect(shown(1)).toBeVisible();
    await expect(shown(2)).toHaveCount(0);
    await expect(page.locator(`[data-desk-left-session="${live}"]`)).toBeVisible();
    await screenshot(page, "bot-thread-row-session-opens-its-thread");
    // The left floats over the conversation: folded, thread 2's line takes the press, and its left is as it was left.
    await page.locator("[data-desk-left-strip] [data-desk-panel-close]").click();
    await page.locator('[data-desk-line="2"] [data-desk-line-open]').click();
    await expect(shown(2)).toBeVisible();
    await expect(page.locator("[data-desk-left-session]"), "thread 2's left as it was left: folded").toHaveCount(0);

    await threadMission(stack, "working");
    await setAgentState(stack.daemon, other, "working");
    const missionLine = bar(page).locator('[data-desk-thread-child="mission"]');
    await expect(missionLine).toHaveAttribute("data-desk-thread-child-moving", "true");
    await expect(missionLine.locator("[data-desk-thread-child-chip]")).toContainText("1.3.1 릴리스");
    await expect(missionLine.locator("[data-desk-thread-child-words]")).toHaveText("릴리스 노트");
    await expect(missionLine.locator("[data-desk-thread-child-counts]")).toHaveText("0/1");
    await expect(sessions).toBeVisible();
    await screenshot(page, "bot-thread-child-mission-and-session");
    await setAgentState(stack.daemon, other, "idle");
    await setAgentState(stack.daemon, live, "idle");
    await expect(sessions).toHaveCount(0);
    await expect(missionLine).toBeVisible();
    await screenshot(page, "bot-thread-child-mission");
    await page.locator('[data-desk-line="2"] [data-desk-line-open]').click();
    await expect(shown(2)).toBeVisible();
    const chip = bar(page).locator('[data-desk-thread-child="mission"] [data-desk-thread-child-chip]');
    await expect(chip).toContainText("1.3.1 릴리스");
    await chip.click();
    await expect(shown(1)).toBeVisible();
    await expect(shown(2)).toHaveCount(0);
    await expect(page.locator("[data-desk-tab-panel] [data-mission-map]")).toBeVisible();
    await screenshot(page, "bot-thread-row-mission-opens-its-thread");
  } finally {
    stack.daemon.stop();
    engine.stop();
  }
});

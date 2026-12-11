import { expect, test, type Page } from "@playwright/test";
import { chooseCoreLanguage } from "./daemon-actions";
import { setAgentState } from "./fixture-agents";
import { connectStateDir, useControl } from "./hided-control.mjs";
import { startRooms, type AgentRunner } from "./hide-bot-stack";
import { screenshot } from "./wire";

// Operator decision 2026-12-10 (mockup child-working-9 B), on an isolated engine and hided: while Hide Bot rests and the
// sessions its thread started or the mission one of them leads work, the post's reply bar keeps its still dot and words
// and grows a line under it for each: the mission's chip, cells and the step at work, then the sessions, the newest at
// work named with a breathing dot and shimmering name and `외 n개` listing them all. One waiting on the operator comes
// first and holds still in the warning colour, a mission that asks shows its to-do, which opens the thread, and once
// nothing works the lines are gone. Thread 1's two sessions are the stack's two
// stand-in agents, whose states the spec draws on their screens; the second leads the mission by `hide mission`.

const bar = (page: Page) => page.locator('[data-desk-thread-bar="1"]');

/** One `hide mission` command run as the thread's live session, which must succeed. */
async function mission(agent: AgentRunner, args: string[]): Promise<void> {
  const ran = await agent(args);
  expect(ran.out.trim().split("\n").at(-1) ?? "", args.join(" ")).toContain('"ok":true');
}

test("a bot thread's reply bar shows its sessions and mission at work under it, what waits on the operator first and still, and nothing once all rest (operator decision 2026-12-10) @platform", async ({ page }) => {
  test.setTimeout(240_000);
  await page.setViewportSize({ width: 1280, height: 860 });
  const { daemon, engine, agent } = await startRooms(page, "bot-thread-child-work", true, false, null, true);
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
    // The lines hang on a hairline from the middle of the bot's face, and their words start where `답글 n` does
    // (child-working-10), as a parent's children do in a tree.
    const box = async (selector: string) => (await bar(page).locator(selector).first().boundingBox())!;
    const face = await box("[data-bot-face-with-dot]");
    const rail = await box("[data-desk-thread-children]");
    const replies = await box("[data-desk-thread-replies]");
    const start = await box('[data-desk-thread-child="sessions"] > *');
    expect(Math.abs(rail.x + 0.5 - (face.x + face.width / 2))).toBeLessThan(1.5);
    expect(Math.abs(start.x - replies.x)).toBeLessThan(1.5);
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
    // only by the thread's 내 차례 line), so the bar's dot is not the operator's turn and no line says it is: the session,
    // not at work, leaves the line rather than turn yellow (operator 2026-12-10: the row's two lines say one thing). The
    // case where the thread calls the operator about it is the core's (`child_work_tests`), drawn by the gallery.
    await setAgentState(daemon, other, "blocked");
    await expect(sessions).toHaveAttribute("data-desk-thread-child-count", "1");
    await expect(sessions.locator(`[data-desk-thread-child-session="${other}"]`)).toHaveCount(0);
    await expect(bar(page).locator("[data-desk-thread-child-held]")).toHaveCount(0);
    await expect(bar(page).locator("[data-desk-thread-state]")).not.toHaveAttribute("data-desk-thread-state", "asking");
    await screenshot(page, "bot-thread-child-asks-its-bot");
    await setAgentState(daemon, other, "working");
    await expect(sessions).toHaveAttribute("data-desk-thread-child-count", "2");

    // The live session leads a mission: its line comes first, and the session leaves the sessions line for it.
    // The core reads this machine's projects just after it starts; until then it answers that it is still reading.
    await expect.poll(async () => (await agent!(["mission", "create", "--title", "1.3.1 릴리스"])).out, { timeout: 20_000 }).toContain('"ok":true'); // wait-ok: the core has read this machine's projects
    await mission(agent!, ["mission", "plan", "--json", JSON.stringify({ scope: "pr", nodes: [{ key: "notes", title: "릴리스 노트", kind: "general", criteria: ["노트가 있다"] }] })]);
    await mission(agent!, ["mission", "start"]);
    const shown = JSON.parse((await agent!(["agent", "show", "here"])).out.trim().split("\n").at(-1) ?? "{}") as { value: { id: string } };
    await mission(agent!, ["mission", "node", "notes", "--status", "working", "--agent-id", shown.value.id]);
    const missionLine = bar(page).locator('[data-desk-thread-child="mission"]');
    await expect(missionLine).toHaveAttribute("data-desk-thread-child-moving", "true");
    await expect(missionLine.locator("[data-desk-thread-child-chip]")).toContainText("1.3.1 릴리스");
    await expect(missionLine.locator("[data-desk-thread-child-words]")).toHaveText("릴리스 노트");
    await expect(missionLine.locator("[data-desk-thread-child-counts]")).toHaveText("0/1");
    await expect(sessions).toHaveAttribute("data-desk-thread-child-count", "1");
    await screenshot(page, "bot-thread-child-mission-and-session");

    // The other back at rest: the mission's line alone.
    await setAgentState(daemon, other, "idle");
    await expect(sessions).toHaveCount(0);
    await expect(missionLine).toBeVisible();
    await screenshot(page, "bot-thread-child-mission");

    // The mission asks the operator: its chip and its to-do hold still in the warning colour, and the to-do opens the
    // thread, whose question card takes the answer.
    await mission(agent!, ["mission", "decide", "--line", "시안 고르기", "--option", "A안", "--option", "B안"]);
    await expect(missionLine).toHaveAttribute("data-desk-thread-child-state", "turn");
    await expect(missionLine).not.toHaveAttribute("data-desk-thread-child-moving", "true");
    await expect(missionLine.locator("[data-desk-thread-child-todo]")).toHaveText("· 시안 고르기");
    await screenshot(page, "bot-thread-child-mission-turn");
    await missionLine.locator("[data-desk-thread-child-todo]").click();
    await expect(page.locator('[data-hide-bot-thread="1"]')).toBeVisible();
    await page.locator("[data-desk-thread-close]").click();

    // All ended: no line under the bar. (A mission with no pull request closes straight to done, never waiting on
    // merges, so 머지 대기 is the gallery's and the unit test's.)
    await mission(agent!, ["mission", "decide", "--clear"]);
    await mission(agent!, ["mission", "close", "--as", "cancelled"]);
    await setAgentState(daemon, live, "idle");
    await expect(lines).toHaveCount(0);
    await screenshot(page, "bot-thread-child-done");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

// Operator, thread #94, 2026-12-11: with thread 2 open at the right, a press on thread 1's sessions' line or its mission's
// chip opened the session or the map beside thread 2. A press on a part of a reply bar brings its thread to the right, as
// a press on the bar does, and opens what it names at that thread's left; thread 2 keeps the left it had. The left floats
// over the room's list, so thread 2 open with its left folded is where the operator presses another thread's line.
test("a press on another thread's line under its reply bar brings that thread to the right and opens its session or mission at its left (operator, thread #94, 2026-12-11) @platform", async ({ page }) => {
  test.setTimeout(240_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { daemon, engine, agent } = await startRooms(page, "bot-thread-row-opens", true, true, null, true);
  const [other, live] = engine.panes;
  const shown = (thread: number) => page.locator(`[data-hide-bot-thread="${thread}"]`);
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    await setAgentState(daemon, other, "working");
    await setAgentState(daemon, live, "working");
    const sessions = bar(page).locator('[data-desk-thread-child="sessions"]');
    await expect(sessions).toHaveAttribute("data-desk-thread-child-count", "2");
    await page.locator('[data-desk-thread-open="2"]').click();
    await expect(shown(2)).toBeVisible();

    await sessions.locator(`[data-desk-thread-child-session="${live}"]`).click();
    await expect(shown(1)).toBeVisible();
    await expect(shown(2)).toHaveCount(0);
    await expect(page.locator(`[data-desk-left-session="${live}"]`)).toBeVisible();
    await screenshot(page, "bot-thread-row-session-opens-its-thread");
    // The left floats over the room's list: folded, thread 2's bar takes the press, and its left is as it was left.
    await page.locator("[data-desk-left-strip] [data-desk-panel-close]").click();
    await page.locator('[data-desk-thread-open="2"]').click();
    await expect(shown(2)).toBeVisible();
    await expect(page.locator("[data-desk-left-session]"), "thread 2's left as it was left: folded").toHaveCount(0);

    // The live session leads a mission, whose chip opens its map on thread 1's desk, thread 1 coming to the right.
    await expect.poll(async () => (await agent!(["mission", "create", "--title", "1.3.1 릴리스"])).out, { timeout: 20_000 }).toContain('"ok":true'); // wait-ok: the core has read this machine's projects
    await mission(agent!, ["mission", "plan", "--json", JSON.stringify({ scope: "pr", nodes: [{ key: "notes", title: "릴리스 노트", kind: "general", criteria: ["노트가 있다"] }] })]);
    await mission(agent!, ["mission", "start"]);
    const chip = bar(page).locator('[data-desk-thread-child="mission"] [data-desk-thread-child-chip]');
    await expect(chip).toContainText("1.3.1 릴리스");
    await chip.click();
    await expect(shown(1)).toBeVisible();
    await expect(shown(2)).toHaveCount(0);
    await expect(page.locator("[data-desk-tab-panel] [data-mission-map]")).toBeVisible();
    await screenshot(page, "bot-thread-row-mission-opens-its-thread");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

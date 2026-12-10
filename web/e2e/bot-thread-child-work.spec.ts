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
// first and holds still in the warning colour, a mission that asks shows its to-do, which opens the thread, a mission
// waiting on its merges says so, and once nothing works the lines are gone. Thread 1's two sessions are the stack's two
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

    // The other asks for approval: it comes first, still, its wait in the warning colour.
    await setAgentState(daemon, other, "blocked");
    await expect(sessions).toHaveAttribute("data-desk-thread-child-held", "true");
    await expect(sessions.locator(`[data-desk-thread-child-session="${other}"]`)).toBeVisible();
    await expect(sessions.locator('[data-desk-thread-child-hold="approval"]')).toHaveText("· 승인 기다림");
    await expect(sessions.locator("[data-desk-thread-child-dot]")).toHaveCount(0);
    await expect(sessions.locator("[data-desk-thread-child-name]")).not.toHaveClass(/working-shimmer/);
    await screenshot(page, "bot-thread-child-approval");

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
    await expect(missionLine).toHaveAttribute("data-desk-thread-child-turn", "true");
    await expect(missionLine).not.toHaveAttribute("data-desk-thread-child-moving", "true");
    await expect(missionLine.locator("[data-desk-thread-child-todo]")).toHaveText("시안 고르기");
    await screenshot(page, "bot-thread-child-mission-turn");
    await missionLine.locator("[data-desk-thread-child-todo]").click();
    await expect(page.locator('[data-hide-bot-thread="1"]')).toBeVisible();
    await page.locator("[data-desk-thread-close]").click();

    // Only its merges left: still, saying so, its step counted done.
    await mission(agent!, ["mission", "decide", "--clear"]);
    await mission(agent!, ["mission", "record", "notes", "c1", "--pass", "--evidence", "notes.md", "--summary", "노트 작성"]);
    await mission(agent!, ["mission", "node", "notes", "--status", "done"]);
    await mission(agent!, ["mission", "close", "--as", "merge_wait"]);
    await expect(missionLine.locator("[data-desk-thread-child-words]")).toHaveText("머지 대기");
    await expect(missionLine.locator("[data-desk-thread-child-counts]")).toHaveText("1/1");
    await expect(missionLine).not.toHaveAttribute("data-desk-thread-child-moving", "true");
    await expect(missionLine).not.toHaveAttribute("data-desk-thread-child-turn", "true");
    await screenshot(page, "bot-thread-child-merge-wait");

    // All ended: no line under the bar.
    await mission(agent!, ["mission", "close", "--as", "done"]);
    await setAgentState(daemon, live, "idle");
    await expect(lines).toHaveCount(0);
    await screenshot(page, "bot-thread-child-done");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

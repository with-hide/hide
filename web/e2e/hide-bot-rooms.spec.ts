import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { SPAWNS, startRooms, type AgentRunner } from "./hide-bot-stack";
import { held } from "./chords";
import { chooseTheme, screenshot } from "./wire";

// PRD Hide Bot 2 (Doop drawings ①, ④, ⑦, ⑬, tabs.html) on an isolated engine
// and hided: `+` beside 봇 makes a bot, its settings standing at the room's
// right, whose tile opens its own room, with 개요 at the right saying it has
// gathered nothing (B4, B7, B21; drawing ⑪); and a thread that
// started sessions keeps `답글 n` at the strip's left while its session tabs
// slide under it, the chosen one sliding into sight (B39), gathers what its
// sessions opened on one line under the replies tab (B47), and opens a chip of
// a session it did not start as a quick view whose `‹` steps back to the
// thread, whose `✕` goes to 개요, and Escape does neither (B23, B24). The stack runs no Hide Bot agent: the
// thread and the spawns it made are written into the stack's state before it
// starts, as the core keeps them; both panes run the stand-in agent, and the
// thread's live session opens a file from its own pane as a real agent's
// `hide file open` does.

const room = (page: Page) => page.locator("[data-desk-room]");

test("+ beside 봇 makes a bot whose tile opens its own room, where 개요 says it gathered nothing yet (PRD Hide Bot 2 B4, B7, B21) @platform", async ({ page }) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { engine, daemon } = await startRooms(page, "hide-bot-rooms-make", false);
  try {
    await expect(page.locator("[data-sidebar-bot]")).toHaveCount(1);
    // The `+` opens the new bot's form in a window over the screen in front, the Workspace here, not in a room
    // (operator 2026-12-05, mission-132); Escape closes it with nothing made, and the screen behind stays.
    await page.locator("[data-sidebar-bots-add]").click();
    const window = page.locator("[data-bot-create]");
    await expect(window.locator('[data-bot-settings="create"]')).toBeVisible();
    await expect(page.locator("[data-desk-screen]")).toHaveCount(0);
    await page.keyboard.press("Escape");
    await expect(window).toHaveCount(0);
    await expect(page.locator("[data-sidebar-bot]")).toHaveCount(1);
    await page.locator("[data-sidebar-bots-add]").click();
    await window.locator("[data-bot-settings-name]").fill("Release");
    for (const theme of ["dark", "light"] as const) {
      await chooseTheme(page, theme);
      await screenshot(page, `hide-bot-rooms-settings-${theme}`);
    }
    await window.locator("[data-bot-settings-save]").click();
    await expect(window).toHaveCount(0);

    // The made bot's tile stands beside Hide's, chosen, and its room is in front, named at its head.
    const tiles = page.locator("[data-sidebar-bot]");
    await expect(tiles).toHaveCount(2);
    const made = tiles.nth(1);
    await expect(made).toContainText("Release");
    await expect(page.locator("[data-desk-screen]")).toBeVisible();
    await expect(page.locator("[data-desk-chat-head]")).toContainText("Release");
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
    await expect(page.locator("[data-desk-glance-part]")).toHaveCount(0);
    await expect(page.locator("[data-desk-glance-empty]")).toBeVisible();
    await screenshot(page, "hide-bot-rooms-made");

    // Hide's tile opens Hide's room, whose list the new bot's posts never join.
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(page.locator("[data-desk-chat-head]")).toContainText("Hide");

    // Each bot's room is a place of its own (operator 2026-12-04): the recent chord lands on the room before, by its name.
    // areaCycle.test.ts holds the cycle's rule over a made-up order; only here does the page's visit reach a real core,
    // whose saved order (`place_visit`, a place per bot) the rows are drawn from, through the held chord of this system.
    const recent = held("recent_area_tab");
    for (const key of recent.modifiers) await page.keyboard.down(key);
    await page.keyboard.press(recent.key);
    await expect(page.locator('[data-cycle="places"] [data-cycle-kind="desk"]')).toHaveText([/Hide/, /Release/]);
    for (const key of recent.modifiers) await page.keyboard.up(key);
    await expect(page.locator("[data-desk-chat-head]")).toContainText("Release");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("a thread's session tabs slide under 답글 n, its replies tab gathers the file a session opened, and another session's chip opens as a quick view that steps back (PRD Hide Bot 2 B23, B24, B39, B47) @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1280, height: 860 });
  const { engine, daemon, agent } = await startRooms(page, "hide-bot-rooms-thread", true);
  try {
    const [other] = engine.panes;
    // The live session opens a file as an agent does, while the operator is in Hide Bot's room.
    await page.locator('[data-sidebar-bot="hide"]').click();
    fs.writeFileSync(path.join(engine.root, "fixture", "install-check.md"), "# install check\n");
    const opened = await agent!(["file", "open", "install-check.md"]);
    expect(opened.status, opened.out).toBe(0);

    await page.locator('[data-desk-thread-open="1"]').click();
    const thread = page.locator('[data-hide-bot-thread="1"]');
    await expect(thread).toBeVisible();

    // `답글 n` stands outside the row that slides; every session tab is in it and none is folded away.
    const slide = thread.locator("[data-desk-thread-slide]");
    await expect(slide.locator("[data-desk-thread-tab]")).toHaveCount(SPAWNS);
    await expect(slide.locator('[data-desk-thread-tab="replies"]')).toHaveCount(0);
    await expect(slide).toHaveAttribute("data-desk-thread-slide", "overflow");
    const scrolled = () => slide.evaluate((box) => box.scrollLeft);
    expect(await scrolled()).toBe(0);

    // The replies tab gathers the View the live session opened, on the session tab's own line.
    const shelf = thread.locator("[data-desk-shelf]");
    await expect(shelf).toBeVisible();
    await expect(shelf).toContainText("1");
    await screenshot(page, "hide-bot-rooms-shelf");

    // The last tab, the live session's, chosen, slides into sight whole, and the replies tab has not moved.
    const replies = thread.locator('[data-desk-thread-tab="replies"]');
    const before = await replies.boundingBox();
    const last = slide.locator("[data-desk-thread-tab]").last();
    await last.evaluate((tab) => (tab as HTMLElement).click());
    // The strip slides smoothly: the tab's right edge comes inside the strip's once the slide ends.
    const overhang = async () => {
      const box = (await slide.boundingBox())!;
      const tab = (await last.boundingBox())!;
      return tab.x + tab.width - (box.x + box.width);
    };
    await expect.poll(overhang).toBeLessThanOrEqual(1);
    expect(await scrolled()).toBeGreaterThan(0);
    expect(await replies.boundingBox()).toEqual(before);

    // A chip of a session the thread did not start opens as a quick view, naming the thread it came from.
    await replies.click();
    // The reply's one session chip, drawn with that session's own name.
    await thread.locator("[data-desk-session-chip]").click();
    const crumb = page.locator("[data-desk-quick-crumb]");
    await expect(crumb).toBeVisible();
    await expect(crumb.locator("[data-desk-quick-back]")).toContainText("#1");
    await expect(page.locator(`[data-desk-thread-panel="${other}"]`)).toBeVisible();
    await screenshot(page, "hide-bot-rooms-quick");

    // Escape never steps back or closes (operator decision 2026-12-04): `‹` goes to the thread whose chip opened it,
    // and the thread's `✕` to 개요.
    await page.locator("[data-desk-chat-column] [data-desk-composer-input]").focus();
    await page.keyboard.press("Escape");
    await expect(crumb).toBeVisible();
    await crumb.locator("[data-desk-quick-back]").click();
    await expect(page.locator('[data-hide-bot-thread="1"]')).toBeVisible();
    await expect(crumb).toHaveCount(0);
    await page.keyboard.press("Escape");
    await expect(page.locator('[data-hide-bot-thread="1"]')).toBeVisible();
    await page.locator("[data-desk-thread-close]").click();
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

/** One `hide mission` command run as the thread's live session, which must succeed. */
async function mission(agent: AgentRunner, args: string[]): Promise<void> {
  const ran = await agent(args);
  expect(ran.out.trim().split("\n").at(-1) ?? "", args.join(" ")).toContain('"ok":true');
}

test("a thread's session that leads a mission wears the mission mark on its tab, its chip leads the replies tab's line, and 개요's mission row opens the thread on that tab with the mission beside (PRD Hide Bot 2 B47, B48, B50) @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { daemon, engine, agent } = await startRooms(page, "hide-bot-rooms-mission", true);
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    // The core reads this machine's projects just after it starts; until then it answers that it is still reading.
    await expect.poll(async () => (await agent!(["mission", "create", "--title", "1.3.1 릴리스"])).out, { timeout: 20_000 }).toContain('"ok":true'); // wait-ok: the core has read this machine's projects
    await mission(agent!, ["mission", "plan", "--json", JSON.stringify({ scope: "pr", nodes: [{ key: "notes", title: "릴리스 노트", kind: "general", criteria: ["노트가 있다"] }] })]);
    await mission(agent!, ["mission", "start"]);

    // 개요 lists the mission first, naming the thread that started it.
    const missions = page.locator('[data-desk-glance-part="missions"]');
    await expect(missions).toBeVisible();
    const row = missions.locator("[data-desk-glance-mission]");
    await expect(row).toHaveCount(1);
    await expect(row).toContainText("1.3.1 릴리스");
    await expect(row.locator("[data-desk-glance-thread]")).toContainText("#1");
    await screenshot(page, "hide-bot-rooms-glance-mission");

    // A press on the row opens thread 1 on its Conductor's tab, which wears the mission mark, with the mission map beside.
    await row.click();
    const thread = page.locator('[data-hide-bot-thread="1"]');
    await expect(thread).toBeVisible();
    const conductor = thread.locator("[data-desk-thread-slide] [data-desk-thread-tab]").last();
    await expect(conductor).toHaveAttribute("aria-selected", "true");
    await expect(conductor.locator("[data-desk-thread-tab-mission]")).toBeVisible();
    await expect(page.locator("[data-mission-map]")).toBeVisible();
    await screenshot(page, "hide-bot-rooms-mission-map");

    // The replies tab's row draws the mission as its Conductor's pane head does, its chip named by the mission.
    await thread.locator('[data-desk-thread-tab="replies"]').click();
    await expect(thread.locator("[data-desk-shelf] [data-pane-mission-chip]")).toHaveAttribute("aria-label", /1\.3\.1 릴리스/);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

// Review round 1, O2 (operator 2026-12-04, drawings ⑪ ①② and the approved 개요 by project): thread 1's sessions ran in
// the fixture project, which the core records on the thread, and thread 2 worked nowhere. 개요 stands one part for
// each, a project head's press filters the room's list through the core, the head's chip ✕ lifts it, and `📁 파일`
// lists the project's folder in the Explorer of the room's own desk.
test("filters the room's threads by a project in 개요 through the core and lists that project's folder on the room's desk @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { daemon, engine } = await startRooms(page, "hide-bot-rooms-projects", true, true);
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
    const rows = page.locator("[data-desk-thread-row]");
    await expect(rows).toHaveCount(2);
    // The core records the fixture project on thread 1 once its sessions run there; thread 2 is under 프로젝트 없음.
    const fixture = page.locator("[data-desk-glance-project]:not([data-desk-glance-project='none'])");
    await expect(fixture).toHaveCount(1, { timeout: 20_000 }); // wait-ok: the core's session pass records the fixture project on thread 1 once it has read this machine's projects
    await expect(fixture.locator("[data-desk-glance-recent]")).toHaveAttribute("data-desk-glance-recent", "1");
    await expect(page.locator("[data-desk-glance-project='none'] [data-desk-glance-recent]")).toHaveAttribute("data-desk-glance-recent", "2");
    await screenshot(page, "hide-bot-rooms-projects");

    await fixture.locator("[data-desk-glance-project-filter]").click();
    await expect(rows).toHaveCount(1);
    await expect(rows).toHaveAttribute("data-desk-thread-row", "1");
    await expect(page.locator("[data-desk-head-filter]")).toContainText("fixture");
    await expect(page.locator("[data-desk-glance-project]")).toHaveCount(1);
    await page.locator("[data-desk-head-filter-clear]").click();
    await expect(rows).toHaveCount(2);
    await expect(page.locator("[data-desk-head-filter]")).toHaveCount(0);

    // A file of the project's own, which its folder lists once the Explorer opens there.
    fs.writeFileSync(path.join(engine.root, "fixture", "plan.md"), "# Plan\n");
    await fixture.locator("[data-desk-glance-project-files]").click();
    await expect(page.locator('[data-explorer-row$="/plan.md"]')).toBeVisible();
    await screenshot(page, "hide-bot-rooms-project-files");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

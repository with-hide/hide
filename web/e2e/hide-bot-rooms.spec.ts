import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startRooms, threadMission } from "./hide-bot-stack";
import { chord, held } from "./chords";
import { chooseTheme, screenshot } from "./wire";

// PRD Hide Bot 2 (Doop drawings ①, ④, ⑦, ⑬, tabs.html) on an isolated engine
// and hided: `+` beside 봇 makes a bot, its settings standing at the room's
// right, whose tile opens its own room, with 개요 at the right showing its week as
// a dimmed example and offering `시작 폴더 정하기`, whose pick is its start folder
// at once (B4, B7, B21; drawing ⑪; mission-134 decisions 8, 12); and a thread that
// started sessions keeps `답글 n` at the strip's left while its session tabs
// slide under it, the chosen one sliding into sight (B39), gathers what its
// sessions opened on one line under the replies tab (B47), and opens a session
// its chip names at the room's left, the thread staying at the right, each
// thread keeping what its left showed (operator decision 2026-12-09, thread
// #66); a mission node on the map opens only its summary, whose session line
// and its terminal icon open the worker at the left. The stack runs no Hide Bot agent: the
// thread and the spawns it made are written into the stack's state before it
// starts, as the core keeps them; both panes run the stand-in agent, and the
// thread's live session opens a file from its own pane as a real agent's
// `hide file open` does.


/** Opens thread `number` at the room's right from ⌘K, found by `title`. */
async function openThread(page: Page, title: string, number: number) {
  await page.keyboard.press(chord("search"));
  const palette = page.locator('[data-palette="Search"]');
  await palette.locator("[data-palette-input]").fill(title);
  await palette.locator(`[data-palette-row="thread:${number}"]`).click();
  await expect(page.locator(`[data-hide-bot-thread="${number}"]`)).toBeVisible();
}

test("+ beside 봇 makes a bot whose tile opens its own room, where 개요 shows a dimmed example week and a start folder picked from its menu is saved at once (PRD Hide Bot 2 B4, B7, B21; mission-134) @platform", async ({ page }) => {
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
    await expect(page.locator("[data-room-panel]")).toHaveAttribute("data-room-panel", "overview");
    // A bot that has not worked shows its week as a dimmed example it cannot press (mission-134 decision 12).
    await expect(page.locator('[data-bot-week="example"]')).toBeVisible();
    // With no start folder its 파일 tab says what one does and offers `시작 폴더 정하기` (decision 8; mission-168): its menu
    // lists Hide's projects and `프로젝트 추가…`, and a pick is the bot's start folder at once, as its settings save it.
    await page.locator('[data-room-panel-tab="files"]').click();
    const start = page.locator('[data-desk-glance-start-folder="pick"]');
    await expect(start).toBeVisible();
    await screenshot(page, "hide-bot-rooms-made");
    await start.locator("[data-desk-glance-start-pick]").click();
    const menu = page.locator("[data-desk-glance-start-menu]");
    await expect(menu.locator("[data-desk-glance-start-project]")).toHaveText([/^fixture/]);
    await expect(menu.locator("[data-desk-glance-start-menu-add]")).toBeVisible();
    await menu.locator("[data-desk-glance-start-project]").click();
    await expect(start).toHaveCount(0);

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

// Each thread at the room's right is a place of its own (operator 2026-12-18). areaCycle.test.ts holds the rule over a
// made-up order; only here do the page's visits reach a real core (`place_visit`), which saves them and gives a thread
// opened through its room that room's spot, and come back as the held chord's rows, each release opening its thread.
test("the recent chord walks the threads the operator was in, each a row of its own, and brings each back at the room's right (operator 2026-12-18) @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1280, height: 860 });
  const { engine, daemon } = await startRooms(page, "hide-bot-rooms-recent", true, true);
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    await page.locator('[data-desk-line="1"] [data-desk-line-open]').click();
    await expect(page.locator('[data-hide-bot-thread="1"]')).toBeVisible();
    await openThread(page, "릴리스 노트", 2);
    await openThread(page, "1.3.1 릴리스", 1);
    const stored = () => (JSON.parse(fs.readFileSync(path.join(daemon.stateDir, "core-state.json"), "utf8")) as { recent_places?: unknown[] }).recent_places?.slice(0, 2);
    await expect.poll(stored).toEqual([{ kind: "desk", bot: "hide", thread: 1 }, { kind: "desk", bot: "hide", thread: 2 }]);

    const recent = held("recent_area_tab");
    const walk = async () => { for (const key of recent.modifiers) await page.keyboard.down(key); await page.keyboard.press(recent.key); };
    const release = async () => { for (const key of [...recent.modifiers].reverse()) await page.keyboard.up(key); };
    const rows = page.locator('[data-cycle="places"] [data-cycle-kind="desk"]');
    const highlighted = page.locator('[data-cycle="places"] [aria-selected=true]');
    await walk();
    await expect.poll(() => rows.evaluateAll((all) => all.map((row) => row.getAttribute("data-cycle-row")))).toEqual(["desk:hide:1", "desk:hide:2"]);
    await expect(rows.first()).toContainText("#1 ");
    await expect(highlighted).toHaveAttribute("data-cycle-row", "desk:hide:2");
    await screenshot(page, "hide-bot-rooms-recent-threads");
    await release();
    await expect(page.locator('[data-hide-bot-thread="2"]')).toBeVisible();
    await walk();
    await expect(highlighted).toHaveAttribute("data-cycle-row", "desk:hide:1");
    await release();
    await expect(page.locator('[data-hide-bot-thread="1"]')).toBeVisible();

    // Recent projects and bots: the room in front first, so one chord goes to the project behind it and the next one
    // back to the room, the thread it was left with still at its right.
    const projects = held("recent_project");
    const walkProjects = async () => { for (const key of projects.modifiers) await page.keyboard.down(key); await page.keyboard.press(projects.key); };
    const releaseProjects = async () => { for (const key of [...projects.modifiers].reverse()) await page.keyboard.up(key); };
    const project = page.locator('[data-cycle="projects"] [aria-selected=true]');
    await walkProjects();
    await expect(project).toContainText("fixture");
    await expect(page.locator('[data-cycle="projects"] [data-cycle-row="desk:hide"]')).toContainText("#1 ");
    await screenshot(page, "hide-bot-rooms-recent-projects");
    await releaseProjects();
    await expect(page.locator("[data-workspace-screen]")).toBeVisible();

    // ⌘K goes on with the threads, whose lines an older Hide kept with no time of the operator's own words.
    await page.keyboard.press(chord("search"));
    const recentThreads = page.locator('[data-palette-group="recent"] [data-palette-row^="thread:"]');
    await expect.poll(() => recentThreads.evaluateAll((all) => all.map((row) => row.getAttribute("data-palette-row")))).toEqual(["thread:2", "thread:1"]);
    await screenshot(page, "cmdk-continue-threads");
    await page.keyboard.press("Escape");

    await walkProjects();
    await expect(project).toHaveAttribute("data-cycle-row", "desk:hide");
    await releaseProjects();
    await expect(page.locator('[data-hide-bot-thread="1"]')).toBeVisible();
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("a room with no thread shows its bot's face over four first tasks about the project Hide lists, two to a row and one in a narrow column, and a press carries the example's words after the project's chip (operator 2026-12-09) @platform", async ({ page }) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { engine, daemon } = await startRooms(page, "hide-bot-rooms-empty", false);
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    const empty = page.locator("[data-desk-empty]");
    await expect(empty).toBeVisible();
    // The room's own bot's face, then the first tasks about a project, since the stack registered one.
    await expect(empty.locator('[data-bot-face="hide"]')).toBeVisible();
    await expect(empty).toHaveAttribute("data-desk-empty", "project");
    const examples = empty.locator("[data-desk-example]");
    await expect(examples).toHaveCount(4);
    expect(await examples.evaluateAll((all) => all.map((one) => one.getAttribute("data-desk-example")))).toEqual(["summary", "find_three", "fix", "automation"]);
    const columns = () => empty.locator("ul").evaluate((list) => getComputedStyle(list).gridTemplateColumns.split(" ").length);
    expect(await columns()).toBe(2);
    for (const theme of ["dark", "light"] as const) {
      await chooseTheme(page, theme);
      await screenshot(page, `hide-bot-rooms-empty-${theme}`);
    }
    // Under 512 px of conversation, with the panel folded in a small window, the examples stand one to a row.
    await page.locator("[data-room-panel-fold]").click();
    await page.setViewportSize({ width: 820, height: 900 });
    await expect.poll(columns).toBe(1);
    await screenshot(page, "hide-bot-rooms-empty-narrow");

    // The stack runs no Hide Bot agent, so the room cannot post: a press writes the example's words into the room's
    // box after the project's chip, and starts no thread (DeskScreen.test.tsx holds the post when the agent can take it).
    const automation = empty.locator('[data-desk-example="automation"]');
    const words = (await automation.locator("[data-desk-example-words]").innerText()).trim();
    await automation.click();
    await expect(page.locator("[data-desk-chat-column] [data-desk-composer-input]")).toContainText(words);
    await expect(page.locator("[data-desk-line]")).toHaveCount(0);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("a thread's head is one row whose panel toggle opens the left with the file a session opened in its list, with no session tabs, and a session's chip opens it at the left with the thread staying at the right and coming back with it (PRD Hide Bot 2 B47; operator decisions 2026-12-09) @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1280, height: 860 });
  const { engine, daemon, agent } = await startRooms(page, "hide-bot-rooms-thread", true, true);
  try {
    const [other] = engine.panes;
    // The live session opens a file as an agent does, while the operator is in Hide Bot's room.
    await page.locator('[data-sidebar-bot="hide"]').click();
    fs.writeFileSync(path.join(engine.root, "fixture", "install-check.md"), "# install check\n");
    const opened = await agent!(["file", "open", "install-check.md"]);
    expect(opened.status, opened.out).toBe(0);

    await page.locator('[data-desk-line="1"] [data-desk-line-open]').click();
    const thread = page.locator('[data-hide-bot-thread="1"]');
    await expect(thread).toBeVisible();

    // No session tabs and no views chip: the head is one row, its panel toggle at the left end counting the list's lines
    // and wearing the green dot for the View not looked at yet (operator decision 2026-12-09, thread #66).
    await expect(thread.locator("[data-desk-thread-tab], [role=tablist], [data-desk-views]")).toHaveCount(0);
    await expect(thread.locator("[data-desk-thread-head-row]")).toHaveCount(1);
    const toggle = thread.locator("[data-desk-thread-toggle]");
    await expect(toggle).toHaveAttribute("data-desk-thread-toggle-dot", "look");
    await toggle.click();
    await expect(toggle).toHaveAttribute("data-desk-thread-toggle", "open");
    const list = page.locator("[data-desk-tab-panel] [data-desk-tool-column='list'] [data-thread-list]");
    await expect(list.locator("[data-thread-list-view]")).toHaveText([/install-check\.md/]);
    await screenshot(page, "hide-bot-rooms-shelf");

    // The reply's one session chip opens that session at the room's left on its terminal, which holds the keyboard
    // (operator, thread #94, 2026-12-11); the thread stays at the right.
    await thread.locator("[data-desk-session-chip]").click();
    const left = page.locator(`[data-desk-tab-panel] [data-desk-left-session="${other}"]`);
    const terminal = left.locator(`[data-desk-session-terminal-view="${other}"]`);
    await expect(terminal.locator(".xterm-screen")).toBeVisible();
    await expect(terminal.locator(".xterm-helper-textarea")).toBeFocused();
    await expect(thread).toBeVisible();
    await screenshot(page, "hide-bot-rooms-left-session");

    // ⌘J brings its conversation in its place, its box holding the keyboard, and its terminal back, the thread
    // staying; Escape stays the session's.
    await page.keyboard.press(chord("desk_terminal"));
    await expect(left.locator(`[data-desk-thread-panel="${other}"]`)).toBeVisible();
    await expect(left.locator("[data-desk-composer-input]")).toBeFocused();
    await expect(thread).toBeVisible();
    await page.keyboard.press(chord("desk_terminal"));
    await expect(terminal.locator(".xterm-screen")).toBeVisible();
    await page.keyboard.press(chord("desk_terminal"));
    await expect(left.locator("[data-desk-composer-input]")).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(left).toBeVisible();

    // Thread 2, opened from ⌘K, has nothing at its left; back on thread 1 the session stands there again.
    await openThread(page, "릴리스 노트", 2);
    await expect(page.locator("[data-desk-tab-panel]")).toHaveCount(0);
    await openThread(page, "1.3.1 릴리스", 1);
    await expect(left.locator(`[data-desk-thread-panel="${other}"]`)).toBeVisible();

    // A window too narrow for both: the left takes the room, the thread shrinks to a strip whose ‹ folds the left and
    // brings the thread back (operator decision 2026-12-09, thread #66, frame 2 좁은 창).
    await page.setViewportSize({ width: 700, height: 860 });
    const strip = page.locator("[data-desk-side-strip='true'] [data-desk-thread-strip-back]");
    await expect(strip).toBeVisible();
    // The thread stays mounted under its strip, hidden, as the owner of the list the left draws (review round 1, R1).
    await expect(page.locator('[data-hide-bot-thread="1"]')).toBeHidden();
    await expect(page.locator('[data-desk-side-body="hidden"] [data-hide-bot-thread="1"]')).toHaveCount(1);
    await expect(left).toBeVisible();
    // It takes the window's width less the strip, over the sidebar too.
    expect((await page.locator("[data-desk-tab-panel]").boundingBox())!.width).toBeGreaterThan(600);
    // The list keeps following while the thread is its strip (review round 1, R1): an ended row's × takes it off at once.
    const ended = page.locator("[data-desk-tab-panel] [data-thread-list-clear]").first();
    const cleared = (await ended.getAttribute("data-thread-list-clear"))!;
    await ended.click();
    await expect(page.locator(`[data-desk-tab-panel] [data-thread-list-session="${cleared}"]`)).toHaveCount(0);
    await screenshot(page, "hide-bot-rooms-narrow");
    await strip.click();
    await expect(page.locator("[data-desk-tab-panel]")).toHaveCount(0);
    await expect(page.locator('[data-hide-bot-thread="1"]')).toBeVisible();
    await page.setViewportSize({ width: 1280, height: 860 });
    await page.locator('[data-hide-bot-thread="1"] [data-desk-session-chip]').click();
    await expect(left).toBeVisible();

    // The left's ✕ folds it alone; the thread's ‹ goes back to the 스레드 tab's list.
    await page.locator("[data-desk-left-strip] [data-desk-panel-close]").click();
    await expect(page.locator("[data-desk-tab-panel]")).toHaveCount(0);
    await expect(page.locator('[data-hide-bot-thread="1"]')).toBeVisible();
    await page.locator("[data-desk-thread-back]").click();
    await expect(page.locator("[data-room-panel='threads'] [data-desk-threads-list]")).toBeVisible();
  } finally {
    daemon.stop();
    engine.stop();
  }
});

/** The recent chord of this system, held for `presses` presses and released, the release committing the row it stops on. */
async function recentChord(page: Page, presses = 1, before?: () => Promise<void>): Promise<void> {
  const recent = held("recent_area_tab");
  for (const key of recent.modifiers) await page.keyboard.down(key);
  for (let at = 0; at < presses; at += 1) await page.keyboard.press(recent.key);
  await before?.();
  for (const key of recent.modifiers) await page.keyboard.up(key);
}

test("the recent chord in a thread's left walks the session opened there and the file on its desk, the one used last first, and from the thread's conversation the places, Hide Bot's room one (operator, thread #94, 2026-12-11) @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { engine, daemon, agent } = await startRooms(page, "hide-bot-rooms-ctrl-tab", true);
  try {
    const [other, live] = engine.panes;
    // The pane the keyboard was in before Hide Bot is a place of its own, the one the chord leaves the room for.
    await page.locator(`[data-pane-view="${other}"]`).click();
    await page.locator('[data-sidebar-bot="hide"]').click();
    fs.writeFileSync(path.join(engine.root, "fixture", "install-check.md"), "# install check\n");
    const opened = await agent!(["file", "open", "install-check.md"]);
    expect(opened.status, opened.out).toBe(0);
    await page.locator('[data-desk-line="1"] [data-desk-line-open]').click();
    const thread = page.locator('[data-hide-bot-thread="1"]');
    const box = thread.locator("[data-desk-composer-input]");
    const panel = page.locator("[data-desk-tab-panel]");
    const session = panel.locator(`[data-desk-left-session="${live}"] [data-desk-session-terminal-view="${live}"]`);
    const file = panel.locator('[role="tab"][aria-selected="true"][data-tab-kind="file"]');

    // The session from the thread's list, then the file its agent opened, from the list too.
    await thread.locator("[data-desk-thread-toggle]").click();
    await panel.locator(`[data-thread-list-session="${live}"] [data-slot="row-overlay-button"]`).click();
    await expect(session).toBeVisible();
    await panel.locator("[data-thread-list-view] [data-slot='row-overlay-button']").first().click();
    await expect(file).toHaveAttribute("aria-label", /install-check\.md/);
    await expect(session).toHaveCount(0);

    // Held in the left, the chord walks the left's own items alone, the conversation not among them, and moves nothing
    // until the release; one chord goes back to the session, the next to the file again, the thread standing at the
    // right throughout.
    await recentChord(page, 1, async () => {
      const rows = page.locator('[data-cycle="thread"] [data-cycle-row]');
      await expect(rows).toHaveCount(2);
      expect(await rows.evaluateAll((all) => all.map((one) => one.getAttribute("data-cycle-kind")))).toEqual(["file", "engine"]);
      await expect(rows.nth(1)).toHaveAttribute("aria-selected", "true");
      await expect(file).toBeVisible();
      await screenshot(page, "hide-bot-rooms-ctrl-tab-held");
    });
    await expect(session).toBeVisible();
    await expect(file).toHaveCount(0);
    await recentChord(page);
    await expect(file).toHaveAttribute("aria-label", /install-check\.md/);
    await expect(thread).toBeVisible();

    // In the thread's reply box, the left still open beside it, the chord walks the places, Hide Bot's room among them,
    // and its first press leaves the room for the pane before it.
    await box.click();
    await recentChord(page, 1, async () => {
      await expect(page.locator('[data-cycle="thread"]')).toHaveCount(0);
      await expect(page.locator('[data-cycle="places"] [data-cycle-kind="desk"]')).toHaveCount(1);
      await expect(panel).toBeVisible();
      await screenshot(page, "hide-bot-rooms-ctrl-tab-places");
    });
    await expect(page.locator("[data-desk-screen]")).toHaveCount(0);
    await expect(page.locator(`[data-pane-view="${other}"]`)).toBeVisible();
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("a thread that leads a mission puts its chip in the thread head's row, which opens its map at the left at once, and its line in the thread's list, the mission's line under the thread in the conversation opens the thread with the map beside, and a node pressed on the map opens only its summary, whose session line and its terminal icon open the worker at the left (PRD Hide Bot 2 B47, B50; final.html ⑦; operator decision 2026-12-09) @platform", async ({ page }) => {
  test.setTimeout(180_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const stack = await startRooms(page, "hide-bot-rooms-mission", true);
  const { engine } = stack;
  try {
    await threadMission(stack, "working");
    // 개요 says what the thread's mission does now on its one line, and lists no missions of its own (bot contract B19).
    const going = page.locator('[data-desk-now-group="working"] [data-desk-thread-row="1"]');
    await expect(going).toContainText("Mission 0/1 · 릴리스 노트");
    await expect(page.locator('[data-desk-glance-part="missions"]')).toHaveCount(0);
    await screenshot(page, "hide-bot-rooms-glance-mission");
    const row = page.locator("[data-desk-line='1'] [data-desk-thread-child-chip]");

    // The node's worker is the thread's live session, the agent the stack registered.
    const [, live] = engine.panes;
    // A press on the mission under the thread's line opens thread 1 at the right with the mission map at the left.
    await row.click();
    const thread = page.locator('[data-hide-bot-thread="1"]');
    await expect(thread).toBeVisible();
    await expect(page.locator("[data-desk-tab-panel] [data-mission-map]")).toBeVisible();
    await screenshot(page, "hide-bot-rooms-mission-map");

    // The head's one row draws the mission's chip, named by the mission. With the map closed and the left folded, its
    // press opens the map at the left at once, as the list's mission line does, and that line reads picked (operator,
    // thread #94, 2026-12-11: it only opened the list at its line, the content standing empty).
    const chip = thread.locator("[data-desk-thread-chips] [data-mission-chip]");
    await expect(chip).toHaveAttribute("aria-label", /1\.3\.1 릴리스/);
    await page.keyboard.press(chord("close_tab"));
    await expect(page.locator("[data-desk-tab-panel]")).toHaveCount(0);
    await chip.click();
    await expect(page.locator("[data-desk-tab-panel] [data-mission-map]")).toBeVisible();
    const missionLine = page.locator("[data-desk-tab-panel] [data-thread-list-group='missions'] [data-thread-list-mission]");
    await expect(missionLine).toHaveAttribute("aria-current", "true");
    await screenshot(page, "hide-bot-rooms-mission-chip");

    // A node pressed on the map opens only its summary beside the map; nothing else moves.
    const node = page.locator('[data-desk-tab-panel] [data-mission-map] [data-mission-node="notes"]');
    const summary = page.locator('[data-desk-tab-panel] [data-mission-panel="notes"]');
    await node.click();
    await expect(summary).toBeVisible();
    await expect(page.locator("[data-desk-tab-panel] [data-desk-left]")).toHaveAttribute("data-desk-left", "views");
    await expect(page.locator("[data-desk-left-session]")).toHaveCount(0);
    await expect(thread).toBeVisible();

    // Its session line opens the worker at the left on its conversation, the thread staying at the right, and the list holds it
    // under the mission's line, never again in 작업 (mission-141 decisions D-A, D-B).
    await summary.locator('[data-session-open="work"]').click();
    await expect(page.locator(`[data-desk-tab-panel] [data-desk-left-session="${live}"] [data-desk-thread-panel="${live}"]`)).toBeVisible();
    await expect(thread).toBeVisible();
    await expect(page.locator(`[data-thread-list-group='missions'] [data-thread-list-session="${live}"]`)).toBeVisible();
    await expect(page.locator(`[data-thread-list-group='work'] [data-thread-list-session="${live}"]`)).toHaveCount(0);

    // Back to the map by the thread's line, that line's terminal icon opens the worker at the left on its terminal, never the Workspace.
    await page.locator("[data-desk-thread-back]").click();
    await row.click();
    await expect(thread).toBeVisible();
    await node.click();
    await summary.locator('[data-session-terminal="work"]').click();
    await expect(page.locator(`[data-desk-tab-panel] [data-desk-session-terminal-view="${live}"] .xterm-screen`)).toBeVisible();
    await expect(thread).toBeVisible();
    await expect(page.locator("[data-desk-screen]")).toBeVisible();
  } finally {
    stack.daemon.stop();
    engine.stop();
  }
});

// Review round 1, O2 (operator 2026-12-04, drawings ⑪ ①②; mission-134 decision 2; bot contract B20; mission-168): thread
// 1's sessions ran in the fixture project, which the core records on the thread, and thread 2 worked nowhere. The 스레드
// tab's 거르기 has an item for the project, which picks the core's filter, kept across a reload with the tab it stood on.
test("lists the room's threads in the 스레드 tab by the project each worked in, the core keeping the pick and the tab @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { daemon, engine } = await startRooms(page, "hide-bot-rooms-projects", true, true);
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(page.locator("[data-room-panel]")).toHaveAttribute("data-room-panel", "overview");
    const rows = page.locator("[data-desk-line]");
    await expect(rows).toHaveCount(2);
    await page.locator('[data-room-panel-tab="threads"]').click();
    const listed = page.locator("[data-desk-threads-list] [data-desk-thread-row]");
    await expect(listed).toHaveCount(2);
    // The core records the fixture project on thread 1 once its sessions run there; thread 2 is in none.
    const filter = page.locator("[data-desk-threads-filter]");
    const pick = async (project: string) => {
      await filter.click();
      await page.locator(`[data-desk-threads-filter-menu] [data-desk-threads-project="${project}"]`).click();
    };
    await filter.click();
    const fixture = page.locator("[data-desk-threads-filter-menu] [data-desk-threads-project]").filter({ hasText: "fixture" });
    await expect(fixture).toBeVisible({ timeout: 20_000 }); // wait-ok: the core's session pass records the fixture project on thread 1 once it has read this machine's projects
    await screenshot(page, "hide-bot-rooms-projects");
    await fixture.click();
    await expect(listed).toHaveCount(1);
    await expect(listed).toHaveAttribute("data-desk-thread-row", "1");
    await page.reload();
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(page.locator("[data-room-panel]")).toHaveAttribute("data-room-panel", "threads");
    await expect(listed).toHaveCount(1);
    await pick("none");
    await expect(listed).toHaveAttribute("data-desk-thread-row", "2");
    await pick("all");
    await expect(listed).toHaveCount(2);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

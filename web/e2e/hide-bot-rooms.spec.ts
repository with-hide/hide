import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startRooms, type AgentRunner } from "./hide-bot-stack";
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
// #66); a mission node on the map opens only its summary, whose 대화 and 터미널
// open the worker at the left. The stack runs no Hide Bot agent: the
// thread and the spawns it made are written into the stack's state before it
// starts, as the core keeps them; both panes run the stand-in agent, and the
// thread's live session opens a file from its own pane as a real agent's
// `hide file open` does.

const room = (page: Page) => page.locator("[data-desk-room]");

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
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
    // A bot that has not worked shows its week as a dimmed example it cannot press (mission-134 decision 12).
    await expect(page.locator('[data-bot-week="example"]')).toBeVisible();
    // With no start folder 개요 says what one does and offers `시작 폴더 정하기` (decision 8): its menu lists Hide's
    // projects and `프로젝트 추가…`, and a pick is the bot's start folder at once, as its settings save it.
    const start = page.locator('[data-desk-glance-start-folder="pick"]');
    await expect(start).toBeVisible();
    await screenshot(page, "hide-bot-rooms-made");
    await start.locator("[data-desk-glance-start-pick]").click();
    const menu = page.locator("[data-desk-glance-start-menu]");
    await expect(menu.locator("[data-desk-glance-start-project]")).toHaveText([/^fixture/]);
    await expect(menu.locator("[data-desk-glance-start-menu-add]")).toBeVisible();
    await menu.locator("[data-desk-glance-start-project]").click();
    await expect(start).toHaveCount(0);
    const startRow = page.locator("[data-desk-glance-project]:has([data-desk-glance-project-working])");
    await expect(startRow).toContainText("fixture");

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
    // Under 512 px of conversation, with 개요 folded in a small window, the examples stand one to a row.
    await page.locator("[data-desk-glance-fold]").click();
    await page.setViewportSize({ width: 820, height: 900 });
    await expect.poll(columns).toBe(1);
    await screenshot(page, "hide-bot-rooms-empty-narrow");

    // The stack runs no Hide Bot agent, so the room cannot post: a press writes the example's words into the room's
    // box after the project's chip, and starts no thread (DeskScreen.test.tsx holds the post when the agent can take it).
    const automation = empty.locator('[data-desk-example="automation"]');
    const words = (await automation.locator("[data-desk-example-words]").innerText()).trim();
    await automation.click();
    await expect(page.locator("[data-desk-chat-column] [data-desk-composer-input]")).toContainText(words);
    await expect(page.locator("[data-desk-thread-row]")).toHaveCount(0);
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

    await page.locator('[data-desk-thread-open="1"]').click();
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
    const openThread = async (title: string, number: number) => {
      await page.keyboard.press(chord("search"));
      const palette = page.locator('[data-palette="Search"]');
      await palette.locator("[data-palette-input]").fill(title);
      await palette.locator(`[data-palette-row="thread:${number}"]`).click();
      await expect(page.locator(`[data-hide-bot-thread="${number}"]`)).toBeVisible();
    };
    await openThread("릴리스 노트", 2);
    await expect(page.locator("[data-desk-tab-panel]")).toHaveCount(0);
    await openThread("1.3.1 릴리스", 1);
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
    const ended = page.locator("[data-desk-tab-panel] [data-thread-list-clear]");
    const before = await ended.count();
    expect(before).toBeGreaterThan(0);
    await ended.first().click();
    await expect(ended).toHaveCount(before - 1);
    await screenshot(page, "hide-bot-rooms-narrow");
    await strip.click();
    await expect(page.locator("[data-desk-tab-panel]")).toHaveCount(0);
    await expect(page.locator('[data-hide-bot-thread="1"]')).toBeVisible();
    await page.setViewportSize({ width: 1280, height: 860 });
    await page.locator('[data-hide-bot-thread="1"] [data-desk-session-chip]').click();
    await expect(left).toBeVisible();

    // The left's ✕ folds it alone; the thread's ✕ goes to 개요.
    await page.locator("[data-desk-left-strip] [data-desk-panel-close]").click();
    await expect(page.locator("[data-desk-tab-panel]")).toHaveCount(0);
    await expect(page.locator('[data-hide-bot-thread="1"]')).toBeVisible();
    await page.locator("[data-desk-thread-close]").click();
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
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

test("the recent chord in a thread walks its conversation, the session opened at its left and the file on its desk, the one used last first, and outside the thread the places, Hide Bot's room one (operator decision 2026-12-10) @platform", async ({ page }) => {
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
    await page.locator('[data-desk-thread-open="1"]').click();
    const thread = page.locator('[data-hide-bot-thread="1"]');
    const box = thread.locator("[data-desk-composer-input]");
    const panel = page.locator("[data-desk-tab-panel]");
    const session = panel.locator(`[data-desk-left-session="${live}"] [data-desk-session-terminal-view="${live}"]`);
    const file = panel.locator('[role="tab"][aria-selected="true"][data-tab-kind="file"]');

    // The conversation, then the session from the thread's list, then the file its agent opened, from the list too.
    await box.click();
    await thread.locator("[data-desk-thread-toggle]").click();
    await panel.locator(`[data-thread-list-session="${live}"] [data-slot="row-overlay-button"]`).click();
    await expect(session).toBeVisible();
    await panel.locator("[data-thread-list-view] [data-slot='row-overlay-button']").first().click();
    await expect(file).toHaveAttribute("aria-label", /install-check\.md/);
    await expect(session).toHaveCount(0);

    // One chord goes back to the session, the next to the file again, the thread standing at the right throughout.
    await recentChord(page);
    await expect(session).toBeVisible();
    await expect(file).toHaveCount(0);
    await recentChord(page);
    await expect(file).toHaveAttribute("aria-label", /install-check\.md/);
    await expect(thread).toBeVisible();

    // Held, the chord walks the thread's own items alone and moves nothing until the release; two presses from the
    // file reach the conversation, whose reply box the release gives the keyboard.
    await recentChord(page, 2, async () => {
      const rows = page.locator('[data-cycle="thread"] [data-cycle-row]');
      await expect(rows).toHaveCount(3);
      expect(await rows.evaluateAll((all) => all.map((one) => one.getAttribute("data-cycle-kind")))).toEqual(["file", "engine", "thread"]);
      await expect(rows.nth(2)).toHaveAttribute("aria-selected", "true");
      await expect(file).toBeVisible();
      await screenshot(page, "hide-bot-rooms-ctrl-tab-held");
    });
    await expect(box).toBeFocused();
    await expect(page.locator("[data-cycle]")).toHaveCount(0);
    await expect(file).toBeVisible();

    // The dim over the chat folds the left (pressed at its edge, the left covering its middle), the keyboard going back
    // to the thread's toggle that opened it, still in the thread; in the room's own box, outside every thread, the
    // chord walks the places, Hide Bot's room among them, and its first press leaves the room for the pane before it.
    await page.locator("[data-desk-dim]").click({ position: { x: 20, y: 450 } });
    await expect(panel).toHaveCount(0);
    await page.locator("[data-desk-chat-column] [data-desk-composer-input]").click();
    await recentChord(page, 1, async () => {
      await expect(page.locator('[data-cycle="places"] [data-cycle-kind="desk"]')).toHaveCount(1);
      await screenshot(page, "hide-bot-rooms-ctrl-tab-places");
    });
    await expect(page.locator("[data-desk-screen]")).toHaveCount(0);
    await expect(page.locator(`[data-pane-view="${other}"]`)).toBeVisible();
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

test("a thread's session that leads a mission puts its chip in the thread head's row and its line in the thread's list, 개요's mission row opens the thread with the mission beside, and a node pressed on the map opens only its summary, whose 대화 and 터미널 open the worker at the left (PRD Hide Bot 2 B47, B50; final.html ⑦; operator decision 2026-12-09) @platform", async ({ page }) => {
  test.setTimeout(180_000);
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

    // The node's worker is the thread's live session, the agent the stack registered.
    const [, live] = engine.panes;
    const shown = JSON.parse((await agent!(["agent", "show", "here"])).out.trim().split("\n").at(-1) ?? "{}") as { value: { id: string } };
    const worker = shown.value.id;
    await mission(agent!, ["mission", "node", "notes", "--status", "working", "--agent-id", worker]);

    // A press on the row opens thread 1 at the right with the mission map at the left.
    await row.click();
    const thread = page.locator('[data-hide-bot-thread="1"]');
    await expect(thread).toBeVisible();
    await expect(page.locator("[data-desk-tab-panel] [data-mission-map]")).toBeVisible();
    await screenshot(page, "hide-bot-rooms-mission-map");

    // The head's one row draws the mission's chip, named by the mission; pressed, the list stands at its line (operator
    // decision 2026-12-09, thread #66), the map staying in the left's content.
    const chip = thread.locator("[data-desk-thread-chips] [data-mission-chip]");
    await expect(chip).toHaveAttribute("aria-label", /1\.3\.1 릴리스/);
    await chip.click();
    const missionLine = page.locator("[data-desk-tab-panel] [data-thread-list-group='missions'] [data-thread-list-mission]");
    await expect(missionLine).toBeVisible();
    await expect(page.locator("[data-desk-tab-panel] [data-mission-map]")).toBeVisible();

    // A node pressed on the map opens only its summary beside the map; nothing else moves.
    const node = page.locator('[data-desk-tab-panel] [data-mission-map] [data-mission-node="notes"]');
    const summary = page.locator('[data-desk-tab-panel] [data-mission-panel="notes"]');
    await node.click();
    await expect(summary).toBeVisible();
    await expect(page.locator("[data-desk-tab-panel] [data-desk-left]")).toHaveAttribute("data-desk-left", "views");
    await expect(page.locator("[data-desk-left-session]")).toHaveCount(0);
    await expect(thread).toBeVisible();

    // Its 대화 opens the worker at the left on its conversation, the thread staying at the right, and the list holds it
    // under the mission's line, never again in 작업 (mission-141 decisions D-A, D-B).
    await summary.locator("[data-node-conversation]").click();
    await expect(page.locator(`[data-desk-tab-panel] [data-desk-left-session="${live}"] [data-desk-thread-panel="${live}"]`)).toBeVisible();
    await expect(thread).toBeVisible();
    await expect(page.locator(`[data-thread-list-group='missions'] [data-thread-list-session="${live}"]`)).toBeVisible();
    await expect(page.locator(`[data-thread-list-group='work'] [data-thread-list-session="${live}"]`)).toHaveCount(0);

    // Back to the map by 개요's row, its 터미널 opens the worker at the left on its terminal, never the Workspace.
    await page.locator("[data-desk-thread-close]").click();
    await row.click();
    await expect(thread).toBeVisible();
    await node.click();
    await summary.locator("[data-node-terminal]").click();
    await expect(page.locator(`[data-desk-tab-panel] [data-desk-session-terminal-view="${live}"] .xterm-screen`)).toBeVisible();
    await expect(thread).toBeVisible();
    await expect(page.locator("[data-desk-screen]")).toBeVisible();
  } finally {
    daemon.stop();
    engine.stop();
  }
});

// Review round 1, O2 (operator 2026-12-04, drawings ⑪ ①②; mission-134 decision 2): thread 1's sessions ran in the
// fixture project, which the core records on the thread, and thread 2 worked nowhere. 개요 stands one row for each, a
// row's press filters the room's list through the core, the head's chip ✕ lifts it, and `📁 파일` lists the
// project's folder in the Explorer of the room's own desk.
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
    // One row per project with its thread count (mission-134 decision 2).
    await expect(fixture).toContainText("1 thread");
    await expect(page.locator("[data-desk-glance-project='none']")).toContainText("1 thread");
    await screenshot(page, "hide-bot-rooms-projects");

    // The row's filter is a button the keyboard reaches and presses.
    await fixture.locator("[data-desk-glance-project-filter]").focus();
    await page.keyboard.press("Enter");
    await expect(rows).toHaveCount(1);
    await expect(rows).toHaveAttribute("data-desk-thread-row", "1");
    await expect(page.locator("[data-desk-head-filter]")).toContainText("fixture");
    // Every project's row stays, the filtered one pressed.
    await expect(page.locator("[data-desk-glance-project]")).toHaveCount(2);
    await expect(fixture).toHaveAttribute("data-desk-glance-project-selected", "true");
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

import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { chord } from "./chords";
import { SPAWNS, startRooms, type AgentRunner } from "./hide-bot-stack";
import { screenshot } from "./wire";

// PRD Hide Bot 2 (Doop drawings ①, ④, ⑦, ⑬, tabs.html) on an isolated engine
// and hided: `+` beside 봇 makes a bot whose tile opens its own room, with 개요
// at the right saying it has gathered nothing (B4, B7, B21); and a thread that
// started sessions keeps `답글 n` at the strip's left while its session tabs
// slide under it, the chosen one sliding into sight (B39), gathers what its
// sessions opened on one line under the replies tab (B47), and opens a chip of
// a session it did not start as a quick view whose `‹` and Escape step back to
// the thread, then to 개요 (B23, B24). The stack runs no Hide Bot agent: the
// thread and the spawns it made are written into the stack's state before it
// starts, as the core keeps them; both panes run the stand-in agent, and the
// thread's live session opens a file from its own pane as a real agent's
// `hide file open` does. Each thread keeps its own desk (operator decision
// 2026-12-04): a file opened in one thread stands on its desk only, and coming
// back finds that desk as it was left.

const room = (page: Page) => page.locator("[data-desk-room]");

test("+ beside 봇 makes a bot whose tile opens its own room, where 개요 says it gathered nothing yet (PRD Hide Bot 2 B4, B7, B21) @platform", async ({ page }) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { engine, daemon } = await startRooms(page, "hide-bot-rooms-make", 0);
  try {
    await expect(page.locator("[data-sidebar-bot]")).toHaveCount(1);
    await page.locator("[data-sidebar-bots-add]").click();
    await expect(page.locator("[data-bot-settings]")).toBeVisible();
    await page.locator("[data-bot-settings-name]").fill("Release");
    await page.locator("[data-bot-settings-save]").click();
    await expect(page.locator("[data-bot-settings]")).toHaveCount(0);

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
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("a thread's session tabs slide under 답글 n, its replies tab gathers the file a session opened, and another session's chip opens as a quick view that steps back (PRD Hide Bot 2 B23, B24, B39, B47) @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1280, height: 860 });
  const { engine, daemon, agent } = await startRooms(page, "hide-bot-rooms-thread", 1);
  try {
    const [other] = engine.panes;
    // The live session opens a file as an agent does, while the operator is in Hide Bot's room.
    await page.locator('[data-sidebar-bot="hide"]').click();
    fs.writeFileSync(path.join(engine.root, "fixture", "install-check.md"), "# install check\n");
    const opened = await agent!(["file", "open", "install-check.md"]);
    expect(opened.status, opened.out).toBe(0);

    await page.locator('[data-desk-thread-row="1"]').click();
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

    // Escape steps back once: to the thread whose chip opened it, then to 개요.
    await page.locator("[data-desk-chat-column] [data-desk-composer-input]").focus();
    await page.keyboard.press("Escape");
    await expect(page.locator('[data-hide-bot-thread="1"]')).toBeVisible();
    await expect(crumb).toHaveCount(0);
    await page.keyboard.press("Escape");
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
  const { daemon, engine, agent } = await startRooms(page, "hide-bot-rooms-mission", 1);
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

test("each thread keeps its own desk: a file opened in one stands only on its desk, and coming back finds it folded as it was left (operator decision 2026-12-04) @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  // What the core sends the window, to wait for the desk it puts in front when the window moves to a thread.
  const frames: string[] = [];
  page.on("websocket", (ws) => ws.on("framereceived", (frame) => frames.push(String(frame.payload))));
  const { engine, daemon } = await startRooms(page, "hide-bot-rooms-desks", 2);
  try {
    const folder = path.join(engine.root, "fixture");
    fs.writeFileSync(path.join(folder, "alpha-notes.md"), "# alpha\n");
    fs.writeFileSync(path.join(folder, "beta-notes.md"), "# beta\n");
    const panel = page.locator("[data-desk-tab-panel]");
    const tabs = panel.locator('[role="tab"]');
    /** Opens thread `number` and waits for the core to put its desk in front. */
    const toThread = async (number: number) => {
      const since = frames.length;
      await page.locator(`[data-desk-thread-row="${number}"]`).click();
      await expect(page.locator(`[data-hide-bot-thread="${number}"]`)).toBeVisible();
      await expect.poll(() => frames.slice(since).some((frame) => frame.includes(`"path":"hide:desk/thread/${number}"`))).toBe(true);
    };
    const openFile = async (name: string) => {
      await page.keyboard.press(chord("open_file"));
      const palette = page.locator('[data-palette="Open file"]');
      await palette.locator("[data-palette-input]").fill(name);
      await expect(palette.locator("[data-palette-row]")).toHaveCount(1);
      await page.keyboard.press("Enter");
      await expect(palette).toHaveCount(0);
    };

    await page.locator('[data-sidebar-bot="hide"]').click();
    await toThread(1);
    await openFile("alpha-notes");
    await expect(tabs).toHaveCount(1);
    await expect(tabs).toContainText("alpha-notes.md");
    // ⌘E folds thread 1's desk with its tab kept.
    await page.keyboard.press(chord("toggle_lane"));
    await expect(panel).toHaveCount(0);

    // Thread 2's desk is its own: what it opens stands there alone, and thread 1's tab is not among them.
    await toThread(2);
    await expect(panel).toHaveCount(0);
    await openFile("beta-notes");
    await expect(tabs).toHaveCount(1);
    await expect(tabs).toContainText("beta-notes.md");
    await screenshot(page, "hide-bot-rooms-desk-thread-2");
    await page.keyboard.press(chord("toggle_lane"));
    await expect(panel).toHaveCount(0);

    // Back in thread 1, its desk is folded, as it was left, and holds its own tab only; ⌘E shows it.
    await toThread(1);
    await expect(panel).toHaveCount(0);
    await page.keyboard.press(chord("toggle_lane"));
    await expect(tabs).toHaveCount(1);
    await expect(tabs).toContainText("alpha-notes.md");
    await screenshot(page, "hide-bot-rooms-desk-thread-1");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

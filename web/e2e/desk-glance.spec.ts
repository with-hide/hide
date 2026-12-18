import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { chord } from "./chords";
import { startFixture, type AgentFixture } from "./engine-fixture";
import { setAgentState } from "./fixture-agents";
import { startHided, type Daemon } from "./hided-fixture";
import { enterWorkspace, screenshot } from "./wire";
import { openBesideHideBot } from "./hide-bot-room";
import { startRooms } from "./hide-bot-stack";

// A bot room's right panel (mission-168, Doop frames 1, 17, 20): named tabs, 개요 first, whose parts are what goes on now,
// the next automation and the talk from outside, the week's row at its foot; no part lists files, projects or sessions.
// What the bot's session opens from its conversation stands in 파일, nothing dimmed; ▯ folds the panel, which the core
// keeps across a reload, and the head's unfold brings it back; a session opened from the room stands in 파일 under its
// strip, whose ✕ closes it (Escape does not); the width dragged on the panel's edge is kept for every tab. The list runs
// on Hide's thread 1 and the session it started (`hide-bot-stack.ts`), whose `hide file open` is a real agent's; the rest
// on the family fixture.

type Stack = { page: Page; engine: AgentFixture; daemon: Daemon };

async function startGlance(page: Page, name: string): Promise<Stack> {
  const engine = await startFixture({ family: true });
  const daemon = await startHided(engine, name);
  await page.goto("about:blank");
  await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
  await enterWorkspace(page, "fixture");
  await page.locator("[data-open-settings]").click();
  await page.locator('[data-settings-tab="bots"]').click();
  const use = page.locator("[data-desk-use]");
  if ((await use.getAttribute("data-desk-use")) !== "true") await use.click();
  await expect(use).toHaveAttribute("data-desk-use", "true");
  await page.locator("[data-settings-close]").click();
  await page.locator('[data-sidebar-bot="hide"]').click();
  await expect(page.locator("[data-desk-screen]")).toBeVisible();
  return { page, engine, daemon };
}

const room = (page: Page) => page.locator("[data-desk-room]");
const panel = (page: Page) => page.locator("[data-room-panel]");
/** A tab of the room's panel pressed. */
const tab = (page: Page, name: string) => page.locator(`[data-room-panel-tab="${name}"]`).click();

test("개요 stands what goes on now, the next automation and the talk from outside with the week at its foot, a file the bot's session opens moves nothing, and ⌘E brings 파일 in front @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { engine, daemon, agent } = await startRooms(page, "desk-glance-list", true);
  try {
    const [, live] = engine.panes;
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(panel(page)).toHaveAttribute("data-room-panel", "overview");
    // Bot contract B19, frame 17: the next automation with `＋` though there is none, the talk from outside, then the week
    // at the foot; no files, projects, missions or sessions part and no recent threads.
    const glance = page.locator("[data-desk-glance]");
    await expect(glance.locator("[data-bot-week]").first()).toBeVisible();
    const order = await glance.locator("[data-desk-glance-part], [data-bot-week]").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.deskGlancePart ?? "week"));
    expect(order).toEqual(["automations", "outside", "week"]);
    await expect(glance.locator("[data-desk-glance-automation-new]")).toBeVisible();
    await expect(glance.locator("[data-desk-glance-part='files'], [data-desk-glance-part='projects'], [data-desk-glance-part='sessions']")).toHaveCount(0);
    await screenshot(page, "desk-glance-list");

    // The bot's thread session opens a file: it is that session's, and the room moves nothing, nothing dimmed; where a
    // thread's files stand is the 스레드 and 파일 nodes' (mission-168).
    fs.writeFileSync(path.join(engine.root, "fixture", "notes.md"), "# notes\n");
    const opened = await agent!(["file", "open", "notes.md"]);
    expect(opened.status, opened.out).toBe(0);
    await setAgentState(daemon, live!, "working");
    await expect(panel(page)).toHaveAttribute("data-room-panel", "overview");
    await expect(page.locator("[data-desk-dim]")).toHaveCount(0);
    // ⌘E brings 파일, the conversation's desk, in front on its explorer, saying where a file opens while nothing is open;
    // Escape steps back from nothing there, and 개요 is a tab away.
    await page.keyboard.press(chord("toggle_lane"));
    await expect(panel(page)).toHaveAttribute("data-room-panel", "files");
    await expect(page.locator("aside [data-desk-files-explorer]")).toBeVisible();
    await expect(page.locator("aside [data-desk-panel-empty='pick']")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(panel(page)).toHaveAttribute("data-room-panel", "files");
    await tab(page, "overview");
    await expect(glance).toBeVisible();

    // A bot's room has no edge tab for its folded desk (operator 2026-12-03): the reply chips and 파일 open what it holds.
    await expect(page.locator("[data-desk-opener]")).toHaveCount(0);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("▯ folds the panel so Desk's chat takes the room, the core keeps it folded across a reload, and the room's head unfolds it on its tab @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const { engine, daemon } = await startGlance(page, "desk-glance-fold");
  try {
    const chat = page.locator("[data-desk-chat-column]");
    const narrow = (await chat.boundingBox())!.width;
    await tab(page, "automations");
    await page.locator("[data-room-panel-fold]").click();
    await expect(room(page)).toHaveAttribute("data-desk-room", "closed");
    await expect.poll(async () => (await chat.boundingBox())!.width).toBeGreaterThan(narrow);
    await page.reload();
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(page.locator("[data-desk-screen]")).toBeVisible();
    await expect(room(page)).toHaveAttribute("data-desk-room", "closed");
    await page.locator("[data-room-panel-unfold]").click();
    await expect(panel(page)).toHaveAttribute("data-room-panel", "automations");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

// Operator decisions 2026-12-09 (thread #66) and 2026-12-18 (mockup views-unify ②), mission-168: a session opened from
// the room's conversation stands in 파일, never over the conversation, under its strip.
test("a session opened from the room stands in 파일 under a strip naming it with ✕, Escape folds nothing, and its head keeps ↗ @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const { engine, daemon } = await startGlance(page, "desk-glance-crumb");
  try {
    const [parent] = engine.panes;
    await openBesideHideBot(page, parent!);
    await expect(panel(page)).toHaveAttribute("data-room-panel", "files");
    const strip = page.locator("[data-desk-left-strip]");
    await expect(strip).toContainText("Agent one");
    await expect(strip.locator("[data-desk-glance-back], [data-desk-expand]")).toHaveCount(0);
    await expect(page.locator("[data-desk-dim]")).toHaveCount(0);
    await expect(page.locator("[data-desk-glance-crumb]")).toHaveCount(0);
    await expect(page.locator("[data-desk-session-head] [data-desk-session-close]")).toHaveCount(0);
    await expect(page.locator("[data-desk-session-head] [data-desk-session-own-tab]")).toBeVisible();
    await screenshot(page, "desk-glance-left");

    await page.locator("[data-desk-chat-column] [data-desk-composer-input]").focus();
    await page.keyboard.press("Escape");
    // Escape never closes (operator decision 2026-12-04): the session stays.
    await expect(strip).toBeVisible();
    // 개요 is a tab away, and 파일 brings the session back as it was.
    await tab(page, "overview");
    await expect(strip).toHaveCount(0);
    await tab(page, "files");
    await expect(strip).toContainText("Agent one");
    // Chosen by its tab, 파일 stays on its explorer once the session's ✕ takes it away.
    await strip.locator("[data-desk-panel-close]").click();
    await expect(panel(page)).toHaveAttribute("data-room-panel", "files");
    await expect(page.locator("[data-desk-files-explorer]")).toBeVisible();
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("the width dragged on the panel's edge is kept for every tab, a session opened in 파일 included @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const { engine, daemon } = await startGlance(page, "desk-glance-width");
  try {
    const [parent] = engine.panes;
    const right = page.locator("[data-desk-session-panel]");
    const width = async () => Math.round((await right.boundingBox())!.width);
    await expect(panel(page)).toHaveAttribute("data-room-panel", "overview");
    const before = await width();
    const box = (await page.locator('[data-desk-edge="session"]').boundingBox())!;
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width / 2 - 120, box.y + box.height / 2, { steps: 8 });
    await page.mouse.up();
    await expect.poll(width).toBe(before + 120);
    await openBesideHideBot(page, parent!);
    await expect(room(page)).toHaveAttribute("data-desk-room", "side");
    await expect(right.locator(`[data-desk-left-session="${parent}"]`)).toBeVisible();
    await expect.poll(width).toBe(before + 120);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

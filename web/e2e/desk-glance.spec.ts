import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startFixture, type AgentFixture } from "./engine-fixture";
import { setAgentState } from "./fixture-agents";
import { startHided, type Daemon } from "./hided-fixture";
import { enterWorkspace, screenshot } from "./wire";
import { openBesideHideBot } from "./hide-bot-room";
import { SPAWNS, startRooms } from "./hide-bot-stack";

// 개요 at a bot room's right (PRD Hide Bot 2 D-47, B21, B50, B51; drawing ⑬):
// shown whenever no thread or session is open in the room, listing from the top
// the sessions the bot's threads started under 세션 n, never one the operator
// opened beside the room, and the files they opened under 파일 n with the
// session and when, an ended session behind `› 끝남 n` opened in place; a
// session open beside the bot shows `‹ 개요 › <session>` above it, whose `‹`
// goes back (Escape does not), and its head has no `✕`; the width dragged on 개요's edge
// is the session panel's width too. The lists run on Hide's thread 1 and the
// session it started (`hide-bot-stack.ts`), whose `hide file open` is a real
// agent's; the rest on the family fixture.

type Stack = { page: Page; engine: AgentFixture; daemon: Daemon };

async function startGlance(page: Page, name: string): Promise<Stack> {
  const engine = await startFixture({ family: true });
  const daemon = await startHided(engine, name);
  await page.goto("about:blank");
  await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
  await enterWorkspace(page, "fixture");
  await page.locator("[data-open-settings]").click();
  await page.locator('[data-settings-tab="labs"]').click();
  const use = page.locator("[data-desk-use]");
  if ((await use.getAttribute("data-desk-use")) !== "true") await use.click();
  await expect(use).toHaveAttribute("data-desk-use", "true");
  await page.locator("[data-settings-close]").click();
  await page.locator('[data-sidebar-bot="hide"]').click();
  await expect(page.locator("[data-desk-screen]")).toBeVisible();
  return { page, engine, daemon };
}

const room = (page: Page) => page.locator("[data-desk-room]");

test("개요 lists the session the bot's thread started and the file it opened with its session and time, whose row opens it on the desk and turns it seen, and leaves out a session the operator opened beside it @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { engine, daemon, agent } = await startRooms(page, "desk-glance-list", true);
  try {
    const [other, live] = engine.panes;
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
    // The operator's own session, opened beside the room, is no bot's work, so 개요 never lists it (B21).
    await openBesideHideBot(page, other!);
    await page.locator("[data-desk-glance-back]").click();
    fs.writeFileSync(path.join(engine.root, "fixture", "notes.md"), "# notes\n");
    const opened = await agent!(["file", "open", "notes.md"]);
    expect(opened.status, opened.out).toBe(0);
    await setAgentState(daemon, live!, "working");
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
    // Of the seven sessions the thread started, the one at work is listed and the six that ended wait behind 끝남 6.
    await expect(page.locator('[data-desk-glance-part="sessions"] h3')).toHaveText(`Sessions ${SPAWNS}`);
    await expect(page.locator("[data-desk-glance-session]")).toHaveCount(1);
    await expect(page.locator("[data-desk-glance-session]")).toHaveAttribute("data-desk-glance-session", live!);
    await expect(page.locator('[data-desk-glance-more="sessions"]')).toHaveText(`Ended ${SPAWNS - 1}`);
    await page.locator('[data-desk-glance-more="sessions"]').click();
    await expect(page.locator(`[data-desk-glance-session="${other}"]`)).toHaveCount(0);
    await page.locator('[data-desk-glance-more="sessions"]').click();
    // The file is under 파일 1, naming its session and when it opened it.
    await expect(page.locator('[data-desk-glance-part="files"] h3')).toHaveText("Files 1");
    const file = page.locator("[data-desk-glance-file]");
    await expect(file).toHaveCount(1);
    await expect(file).toContainText("notes.md");
    await expect(file).toHaveAttribute("data-desk-glance-unseen", "true");
    await screenshot(page, "desk-glance-list");

    await file.click();
    await expect(page.locator('[data-desk-tab-panel] [role="tab"][aria-selected="true"]')).toContainText("notes.md");
    await page.keyboard.press("Escape");
    await expect(page.locator("[data-desk-tab-panel]")).toHaveCount(0);
    await expect(file).not.toHaveAttribute("data-desk-glance-unseen", "true");

    // A bot's room has no edge tab for its folded desk (operator 2026-12-03): the reply chips and 개요 open what it holds.
    await expect(page.locator("[data-desk-opener]")).toHaveCount(0);

    // The session's row opens it on its own pane in the Workspace, a thread's session having no tab in the room
    // (final.html ⑥), and the pane's head leads back to the thread that started it by `#1` (final.html ⑤).
    await page.locator(`[data-desk-glance-session="${live}"]`).click();
    const pane = page.locator(`[data-pane-view="${live}"]`);
    await expect(pane).toHaveAttribute("data-focused", "true");
    await pane.locator('[data-pane-thread="1"]').click();
    await expect(page.locator('[data-hide-bot-thread="1"]')).toBeVisible();
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("▯| folds 개요 so Desk's chat takes the room, the core keeps it folded across a reload, and Desk's head unfolds it @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const { engine, daemon } = await startGlance(page, "desk-glance-fold");
  try {
    const chat = page.locator("[data-desk-chat-column]");
    const narrow = (await chat.boundingBox())!.width;
    await page.locator("[data-desk-glance-fold]").click();
    await expect(room(page)).toHaveAttribute("data-desk-room", "closed");
    await expect.poll(async () => (await chat.boundingBox())!.width).toBeGreaterThan(narrow);
    await page.reload();
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(page.locator("[data-desk-screen]")).toBeVisible();
    await expect(room(page)).toHaveAttribute("data-desk-room", "closed");
    await page.locator("[data-desk-glance-unfold]").click();
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("an ended session waits behind the 끝남 count and opens in place, a session at work is listed at once @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { engine, daemon } = await startRooms(page, "desk-glance-ended", true);
  try {
    const [, live] = engine.panes;
    await setAgentState(daemon, live!, "idle");
    await page.locator('[data-sidebar-bot="hide"]').click();
    // At rest every session the thread started has ended its work, so 세션 7 lists none until its line is pressed.
    await expect(page.locator('[data-desk-glance-part="sessions"] h3')).toHaveText(`Sessions ${SPAWNS}`);
    await expect(page.locator("[data-desk-glance-session]")).toHaveCount(0);
    const ended = page.locator('[data-desk-glance-more="sessions"]');
    await expect(ended).toHaveText(`Ended ${SPAWNS}`);
    await ended.click();
    await expect(ended).toHaveAttribute("aria-expanded", "true");
    await expect(page.locator("[data-desk-glance-session]")).toHaveCount(SPAWNS);
    await ended.click();
    await expect(page.locator("[data-desk-glance-session]")).toHaveCount(0);
    // At work the live one comes out from behind the line.
    await setAgentState(daemon, live!, "working");
    await expect(page.locator("[data-desk-glance-session]")).toHaveCount(1);
    await expect(page.locator("[data-desk-glance-session]")).toHaveAttribute("data-desk-glance-session", live!);
    await expect(ended).toHaveText(`Ended ${SPAWNS - 1}`);
    await screenshot(page, "desk-glance-ended");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("a session beside Desk shows the way back to 개요 above it, whose ‹ goes back there while Escape closes nothing, and its head has no ✕ but keeps ↗ @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const { engine, daemon } = await startGlance(page, "desk-glance-crumb");
  try {
    const [parent] = engine.panes;
    await openBesideHideBot(page, parent!);
    const crumb = page.locator("[data-desk-glance-crumb]");
    await expect(crumb).toContainText("Agent one");
    await expect(page.locator("[data-desk-session-head] [data-desk-session-close]")).toHaveCount(0);
    await expect(page.locator("[data-desk-session-head] [data-desk-session-own-tab]")).toBeVisible();
    await screenshot(page, "desk-glance-crumb");

    await crumb.locator("[data-desk-glance-back]").click();
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
    await openBesideHideBot(page, parent!);
    await expect(room(page)).toHaveAttribute("data-desk-room", "session");
    await page.locator("[data-desk-chat-column] [data-desk-composer-input]").focus();
    await page.keyboard.press("Escape");
    // Escape never closes (operator decision 2026-12-04): the session stays beside the room.
    await expect(room(page)).toHaveAttribute("data-desk-room", "session");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("the width dragged on 개요's edge is the width the session beside Desk opens at @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const { engine, daemon } = await startGlance(page, "desk-glance-width");
  try {
    const [parent] = engine.panes;
    const right = page.locator("[data-desk-session-panel]");
    const width = async () => Math.round((await right.boundingBox())!.width);
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
    const before = await width();
    const box = (await page.locator('[data-desk-edge="session"]').boundingBox())!;
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width / 2 - 120, box.y + box.height / 2, { steps: 8 });
    await page.mouse.up();
    await expect.poll(width).toBe(before + 120);
    await openBesideHideBot(page, parent!);
    await expect(room(page)).toHaveAttribute("data-desk-room", "session");
    await expect.poll(width).toBe(before + 120);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

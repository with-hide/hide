import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startFixture, type AgentFixture } from "./engine-fixture";
import { setAgentState } from "./fixture-agents";
import { startHided, type Daemon } from "./hided-fixture";
import { enterWorkspace, screenshot } from "./wire";
import { openBesideHideBot } from "./hide-bot-room";

// 개요 at a bot room's right (PRD Hide Bot 2 D-47, B21, B50, B51; drawing ⑬):
// shown whenever no thread or session is open in the room, listing from the top
// the bot's sessions under 세션 n and the files they opened under 파일 n with the
// session and when, an ended session behind `› 끝남 n` opened in place, and
// `‹ 뷰 n` opening the folded desk; a session open beside the bot shows
// `‹ 개요 › <session>` above it, whose `‹` and Escape go back, and its head has
// no `✕`; the width dragged on 개요's edge is the session panel's width too.
// The family fixture's agents run `hide` from their own panes, so a session's
// file open is a real agent's.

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

test("개요 lists the sessions opened beside Hide Bot and the file one opened with its session and time, whose row opens it on the desk and turns it seen @platform", async ({ page }) => {
  test.setTimeout(150_000);
  const { engine, daemon } = await startGlance(page, "desk-glance-list");
  try {
    const [parent, child] = engine.panes;
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
    await expect(page.locator("[data-desk-glance-empty]")).toBeVisible();

    await openBesideHideBot(page, parent!);
    await openBesideHideBot(page, child!);
    const notes = path.join(engine.root, "fixture", "notes.md");
    fs.writeFileSync(notes, "# notes\n");
    const opened = await engine.runAs(child!)(["file", "open", notes]);
    expect(opened.status, opened.out).toBe(0);

    await setAgentState(daemon, parent!, "working");
    await setAgentState(daemon, child!, "working");
    await page.locator("[data-desk-glance-back]").click();
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
    // Both work, so the newest opened is first under 세션 2; no mission, so no 미션 part.
    await expect(page.locator("[data-desk-glance-part]")).toHaveCount(2);
    await expect(page.locator('[data-desk-glance-part="sessions"] h3')).toHaveText("Sessions 2");
    await expect(page.locator("[data-desk-glance-session]")).toHaveCount(2);
    await expect(page.locator("[data-desk-glance-session]").first()).toHaveAttribute("data-desk-glance-session", child!);
    // The file is under 파일 1, naming its session as the sidebar does and when it opened it.
    await expect(page.locator('[data-desk-glance-part="files"] h3')).toHaveText("Files 1");
    const file = page.locator("[data-desk-glance-file]");
    await expect(file).toHaveCount(1);
    await expect(file).toContainText("notes.md");
    await expect(file.locator("[data-desk-glance-by]")).toContainText("Agent two·");
    await expect(file).toHaveAttribute("data-desk-glance-unseen", "true");
    await screenshot(page, "desk-glance-list");

    await file.click();
    await expect(page.locator('[data-desk-tab-panel] [role="tab"][aria-selected="true"]')).toContainText("notes.md");
    await expect(page.locator("[data-desk-tab-panel]")).toHaveAttribute("data-desk-tab-panel", "beside_session");
    await page.keyboard.press("Escape");
    await expect(page.locator("[data-desk-tab-panel]")).toHaveCount(0);
    await expect(file).not.toHaveAttribute("data-desk-glance-unseen", "true");

    // The desk is folded and holds the file: `‹ 뷰 1` on 개요's left edge opens it there, as ⌘E does.
    const opener = page.locator("[data-desk-opener]");
    await expect(opener).toHaveAttribute("data-desk-opener", "1");
    await opener.locator("[data-desk-opener-button]").click();
    await expect(page.locator("[data-desk-tab-panel]")).toBeVisible();
    await expect(opener).toHaveCount(0);
    await page.keyboard.press("Escape");
    await expect(opener).toBeVisible();

    await page.locator(`[data-desk-glance-session="${parent}"]`).click();
    await expect(page.locator(`[data-desk-thread-panel="${parent}"]`)).toBeVisible();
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
  const { engine, daemon } = await startGlance(page, "desk-glance-ended");
  try {
    const [parent, child] = engine.panes;
    await openBesideHideBot(page, parent!);
    await openBesideHideBot(page, child!);
    await page.locator("[data-desk-glance-back]").click();
    // At rest both have ended, so 세션 2 lists none until its line is pressed.
    await expect(page.locator('[data-desk-glance-part="sessions"] h3')).toHaveText("Sessions 2");
    await expect(page.locator("[data-desk-glance-session]")).toHaveCount(0);
    const ended = page.locator('[data-desk-glance-more="sessions"]');
    await expect(ended).toHaveText("Ended 2");
    await ended.click();
    await expect(ended).toHaveAttribute("aria-expanded", "true");
    await expect(page.locator("[data-desk-glance-session]")).toHaveCount(2);
    await ended.click();
    await expect(page.locator("[data-desk-glance-session]")).toHaveCount(0);
    // One at work comes out from behind the line.
    await setAgentState(daemon, parent!, "working");
    await expect(page.locator("[data-desk-glance-session]")).toHaveCount(1);
    await expect(page.locator("[data-desk-glance-session]")).toHaveAttribute("data-desk-glance-session", parent!);
    await expect(ended).toHaveText("Ended 1");
    await screenshot(page, "desk-glance-ended");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("a session beside Desk shows the way back to 개요 above it, whose ‹ and Escape go back there, and its head has no ✕ but keeps ↗ @platform", async ({ page }) => {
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
    await setAgentState(daemon, parent!, "working");
    await page.locator(`[data-desk-glance-session="${parent}"]`).click();
    await expect(room(page)).toHaveAttribute("data-desk-room", "session");
    await page.locator("[data-desk-chat-column] [data-desk-composer-input]").focus();
    await page.keyboard.press("Escape");
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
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

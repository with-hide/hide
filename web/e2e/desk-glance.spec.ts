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

// 개요 at a bot room's right (PRD Hide Bot 2 D-47, B21, B51; mission-134, drawing `2MhprVVwTe`):
// shown whenever no thread or session is open in the room, its `최근 7일` line on
// top, then the bot's projects, its automations, and the files its threads'
// sessions opened under 파일 n with the session and when; no part lists the
// sessions themselves, which the thread's head and the Workspace hold. A
// session open beside the bot shows `‹ 개요 › <session>` above it, whose `‹`
// goes back (Escape does not), and its head has no `✕`; the width dragged on 개요's edge
// is the session panel's width too. The list runs on Hide's thread 1 and the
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

test("개요 stands the lines of its pages, automations, projects, files and the week in that order, lists the file the bot's session opened with its session and time, whose row opens it on the desk and turns it seen, and lists no session @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { engine, daemon, agent } = await startRooms(page, "desk-glance-list", true);
  try {
    const [, live] = engine.panes;
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
    fs.writeFileSync(path.join(engine.root, "fixture", "notes.md"), "# notes\n");
    const opened = await agent!(["file", "open", "notes.md"]);
    expect(opened.status, opened.out).toBe(0);
    await setAgentState(daemon, live!, "working");
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
    // Bot contract B19: what goes on now, the lines of 모든 스레드 and 외부 대화, the bot's automations with `＋` though it has
    // none, its projects, then the results and the week; no missions or sessions part and no recent threads.
    const glance = page.locator("[data-desk-glance]");
    await expect(glance.locator("[data-bot-week]").first()).toBeVisible();
    const order = await glance.locator("[data-desk-glance-lines], [data-desk-glance-part], [data-bot-week]").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.deskGlancePart ?? (one.hasAttribute("data-bot-week") ? "week" : "lines")));
    expect(order).toEqual(["lines", "automations", "projects", "files", "week"]);
    await expect(glance.locator("[data-desk-glance-automation-new]")).toBeVisible();
    await expect(glance.locator("[data-desk-glance-session], [data-desk-glance-recent], [data-desk-glance-part='sessions']")).toHaveCount(0);
    // The file is under 파일 1, naming its session and when it opened it.
    await expect(page.locator('[data-desk-glance-part="files"] h3')).toHaveText("Files 1");
    const file = page.locator("[data-desk-glance-file]");
    await expect(file).toHaveCount(1);
    await expect(file).toContainText("notes.md");
    await expect(file).toHaveAttribute("data-desk-glance-unseen", "true");
    await screenshot(page, "desk-glance-list");

    await file.click();
    await expect(page.locator('[data-desk-tab-panel] [role="tab"][aria-selected="true"]')).toContainText("notes.md");
    // It stands in 개요's place, nothing dimmed, under `‹ 개요`, which goes back with the tab kept (operator decision
    // 2026-12-17, mockup views-right ⑥).
    await expect(page.locator("aside [data-desk-tab-panel='right']")).toBeVisible();
    await expect(page.locator("[data-desk-dim]")).toHaveCount(0);
    await page.locator("[data-desk-tab-panel='right'] [data-desk-back] [data-desk-glance-back]").click();
    await expect(page.locator("[data-desk-tab-panel]")).toHaveCount(0);
    await expect(glance).toBeVisible();
    await page.keyboard.press(chord("toggle_lane"));
    await expect(page.locator('[data-desk-tab-panel="right"] [role="tab"][aria-selected="true"]')).toContainText("notes.md");
    await page.locator('[data-desk-tab-panel="right"] [role="tab"][aria-selected="true"]').click();
    await page.keyboard.press("Escape");
    await expect(page.locator("[data-desk-tab-panel]")).toHaveCount(0);
    await expect(file).not.toHaveAttribute("data-desk-glance-unseen", "true");

    // A bot's room has no edge tab for its folded desk (operator 2026-12-03): the reply chips and 개요 open what it holds.
    await expect(page.locator("[data-desk-opener]")).toHaveCount(0);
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

// Operator decisions 2026-12-09 (thread #66) and 2026-12-18 (mockup views-unify ②): a session opened from the room's
// conversation stands in 개요's place, never over the conversation, under a strip led by `‹ 개요`.
test("a session opened from the room stands in 개요's place under a strip led by ‹ 개요 naming it with ⤢ and ✕, Escape folds nothing, and its head keeps ↗ @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const { engine, daemon } = await startGlance(page, "desk-glance-crumb");
  try {
    const [parent] = engine.panes;
    await openBesideHideBot(page, parent!);
    const strip = page.locator("[data-desk-left-strip]");
    await expect(strip).toContainText("Agent one");
    await expect(strip.locator("[data-desk-glance-back]")).toBeVisible();
    await expect(page.locator("[data-desk-session-panel] [data-desk-glance]")).toHaveCount(0);
    await expect(page.locator("[data-desk-dim]")).toHaveCount(0);
    await expect(page.locator("[data-desk-glance-crumb]")).toHaveCount(0);
    await expect(page.locator("[data-desk-session-head] [data-desk-session-close]")).toHaveCount(0);
    await expect(page.locator("[data-desk-session-head] [data-desk-session-own-tab]")).toBeVisible();
    await screenshot(page, "desk-glance-left");

    await page.locator("[data-desk-chat-column] [data-desk-composer-input]").focus();
    await page.keyboard.press("Escape");
    // Escape never closes (operator decision 2026-12-04): the session stays.
    await expect(room(page)).toHaveAttribute("data-desk-room", "side");
    await strip.locator("[data-desk-panel-close]").click();
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
    // `‹ 개요` goes back to 개요 as ✕ does.
    await openBesideHideBot(page, parent!);
    await strip.locator("[data-desk-glance-back]").click();
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("the width dragged on 개요's edge is the session's when it opens in 개요's place @platform", async ({ page }) => {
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
    await expect(room(page)).toHaveAttribute("data-desk-room", "side");
    await expect(right.locator(`[data-desk-left-session="${parent}"]`)).toBeVisible();
    await expect.poll(width).toBe(before + 120);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

// mission-135, the core's one notice list drawn by the desktop's screens, on an isolated engine and hided: the
// Missions screen, the pane's mission chip and the 태스크 list read where an item stands from the list the core
// publishes (`navigator.notices`), never from their own reading of the sections. Three holes of the notice map close
// with it: a finished mission that still asks stands in the Missions screen's 내 차례 (②), a mission the operator put
// away leaves that group and the chip's `!` (③), and with Hide Bot off a bot question the operator read leaves 쉬는 중
// (⑤). A unit test cannot see this: the list is the core's, laid on a real snapshot after the real commands and events
// that move it, and a page has to draw what that snapshot says.

import fs from "node:fs";
import path from "node:path";
import { expect, test, type Page } from "@playwright/test";
import type { HideAnswer } from "./agent-pane";
import { withControl } from "./daemon-actions";
import { startFixture, type AgentFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { enterWorkspace, openTaskFolds, screenshot, showTasks } from "./wire";

type Hide = (args: string[]) => Promise<HideAnswer>;

/** One `hide mission` command as the Conductor, which must succeed. */
async function mission(hide: Hide, args: string[]): Promise<void> {
  const ran = await hide(args);
  expect(ran.out.trim().split("\n").at(-1) ?? "", args.join(" ")).toContain('"ok":true');
}

/** The page open on a private hided over `fixture`'s project. A daemon that started is stopped when the page fails to open. */
async function openOn(page: Page, fixture: AgentFixture, label: string): Promise<Daemon> {
  const daemon = await startHided(fixture, label);
  try {
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    return daemon;
  } catch (error) {
    daemon.stop();
    throw error;
  }
}

/** A mission the family fixture's parent agent conducts, started, that asks the operator a decision. */
async function askingMission(fixture: AgentFixture): Promise<Hide> {
  const hide = fixture.runAs(fixture.panes[0]!);
  // The core reads this machine's projects just after it starts; until then it answers that it is still reading.
  await expect.poll(async () => (await hide(["mission", "create", "--title", "알림 목록 확인"])).out, { timeout: 20_000 }).toContain('"ok":true'); // wait-ok: the core has read this machine's projects
  await mission(hide, ["mission", "plan", "--json", JSON.stringify({ scope: "pr", check: "true", nodes: [{ key: "api", title: "API 추가", kind: "change", delivery: "pr", criteria: ["엔드포인트가 응답한다"] }] })]);
  await mission(hide, ["mission", "start"]);
  await mission(hide, ["mission", "decide", "--line", "방식 선택"]);
  return hide;
}

/** Opens the Missions screen's table from the sidebar. */
async function missionsScreen(page: Page): Promise<void> {
  await page.locator("[data-sidebar-missions]").click();
  await expect(page.locator('[data-mission-screen-view="table"]')).toBeVisible();
}

test("a mission put away leaves the Missions screen's 내 차례 and its pane chip's `!` (③)", async ({ page }) => {
  // Two daemon starts or a mission and its commands, past the default budget on a loaded runner.
  test.setTimeout(120_000);
  await page.setViewportSize({ width: 1400, height: 900 });
  const fixture = await startFixture({ family: true });
  let daemon: Daemon | null = null;
  try {
    daemon = await openOn(page, fixture, "notice-list-put-away");
    await askingMission(fixture);
    const chip = page.locator("[data-pane-mission-chip]");
    await expect(chip).toHaveAttribute("data-mission-chip-state", "turn");
    await screenshot(page, "notice-list-put-away-before");

    // The operator puts it away inside the question on its map, which keeps the decision to answer under no 내 차례 head.
    await missionsScreen(page);
    const row = page.locator('[data-mission-row="mission-1"]');
    await expect(row).toHaveAttribute("data-mission-row-group", "turn");
    await row.click();
    const detail = page.locator('[data-mission-screen-detail="mission-1"]');
    await detail.locator('[data-mission-banner="decision"] [data-mission-put-away]').click();
    await expect(detail.locator("[data-mission-turn-head]")).toHaveCount(0);
    await expect(detail.locator('[data-mission-banner="decision"]')).toBeVisible();
    await screenshot(page, "notice-list-put-away-map");

    // The Missions screen lists it among the running ones, and holds no 내 차례 group.
    await missionsScreen(page);
    await expect(row).toHaveAttribute("data-mission-row-group", "running");
    await expect(page.locator('[data-mission-group="turn"]')).toHaveCount(0);
    await screenshot(page, "notice-list-put-away-after");

    // Back on its Conductor, the chip keeps the mission, without its `!`.
    await page.locator(`nav[data-sidebar] [data-pane="${fixture.panes[0]}"] [data-agent-open]`).first().click();
    await expect(chip).toBeVisible();
    await expect(chip).not.toHaveAttribute("data-mission-chip-state", "turn");
  } finally {
    try { daemon?.stop(); } finally { fixture.stop(); }
  }
});

test("a finished mission that still asks the operator stands in the Missions screen's 내 차례 (②)", async ({ page }) => {
  // Two daemon starts or a mission and its commands, past the default budget on a loaded runner.
  test.setTimeout(120_000);
  await page.setViewportSize({ width: 1400, height: 900 });
  const fixture = await startFixture({ family: true });
  let daemon: Daemon | null = null;
  try {
    daemon = await openOn(page, fixture, "notice-list-finished");
    await askingMission(fixture);
    daemon = await daemon.restart((state) => {
      // The mission this candidate wrote, ended with a raise to the operator it still holds on its node, as a mission
      // that closed while a raise waited is kept.
      const file = path.join(state, "missions", "mission-1.json");
      const saved = JSON.parse(fs.readFileSync(file, "utf8"));
      const record = saved.missions[0];
      record.status = "done";
      record.closed_at_unix_ms = Date.now();
      record.nodes[0].attention = { reason: "conductor_failed", key: 1, since_unix_ms: Date.now() };
      fs.writeFileSync(file, JSON.stringify(saved));
    });
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    await missionsScreen(page);
    const row = page.locator('[data-mission-row="mission-1"]');
    await expect(row).toHaveAttribute("data-mission-row-group", "turn");
    await expect(row.locator("[data-mission-row-mark]")).toHaveAttribute("data-mark", "turn");
    await screenshot(page, "notice-list-finished");
    // Its map heads what it asks with 내 차례, as the sidebar's row stands there.
    await row.click();
    await expect(page.locator('[data-mission-screen-detail="mission-1"] [data-mission-turn-head]')).toBeVisible();
  } finally {
    try { daemon?.stop(); } finally { fixture.stop(); }
  }
});

const POSTED = 1_796_000_000_000;

/** Hide Bot switched on, with its one conversation already moved into threads. */
function deskStore(): string {
  return JSON.stringify({
    schema_version: 1,
    selection: { agent: "claude", model: null, effort: null },
    settings: { enabled: true, default_agent: "claude", location: "desk", cap: 8 },
    conversation: { generation: 1, dropped: 0, next_id: 1, items: [] },
    sessions: [],
    choices: [],
    read: true,
    changed_at_ms: 1,
  });
}

/** Thread `number`: the operator's post, the bot's reply and its question card after it, read through `seen`. */
function thread(number: number, question: string, seen: number) {
  const [posted, replied, asked] = [POSTED + number * 100_000, POSTED + number * 100_000 + 60_000, POSTED + number * 100_000 + 61_000];
  const text = `스레드 ${number}`;
  const ask = { item: 3, at_ms: asked, question, choices: ["예", "아니요"] };
  const line = {
    number, opener: { kind: "operator" }, at_ms: posted, last_at_ms: asked, last_reply_at_ms: replied, agent: "claude", text, replies: 1,
    files: 0, attachments: [], preview: { kind: "text", text: "살펴봤어요." }, last_reply: 2, seen, ask,
  };
  const body = {
    schema_version: 1,
    number,
    head: { item: 1, text, mentions: [], attachments: [], at_ms: posted },
    conversation: { generation: 1, dropped: 0, next_id: 4, items: [
      { kind: "reply", id: 2, agent: "claude", text: "살펴봤어요.", at_ms: replied, state: "done", thought_ms: null, mentions: [], missions: [] },
      { kind: "ask", id: 3, question, choices: ask.choices, at_ms: asked },
    ] },
    queued: [],
  };
  return { line, body: JSON.stringify(body) };
}

test("with Hide Bot off, a bot question the operator read leaves the 태스크 list's 쉬는 중 (⑤) @platform", async ({ page }) => {
  // Two daemon starts or a mission and its commands, past the default budget on a loaded runner.
  test.setTimeout(120_000);
  await page.setViewportSize({ width: 1400, height: 900 });
  const engine = await startFixture();
  const first = await startHided(engine, "notice-list-bot-off");
  // Thread 1 asks and no window read it; thread 2's question was read, so it rests.
  const daemon = await first.restart((stateDir) => {
    const threads = path.join(stateDir, "desk", "threads");
    fs.mkdirSync(threads, { recursive: true });
    fs.writeFileSync(path.join(stateDir, "desk", "desk.json"), deskStore());
    const asks = thread(1, "릴리스 노트를 지금 쓸까요?", 1);
    const read = thread(2, "CI 플레이크 이슈를 옮길까요?", 3);
    fs.writeFileSync(path.join(threads, "index.json"), JSON.stringify({ schema_version: 1, next_number: 3, lines: [asks.line, read.line] }));
    fs.writeFileSync(path.join(threads, "1.json"), asks.body);
    fs.writeFileSync(path.join(threads, "2.json"), read.body);
  });
  try {
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    const tasks = await showTasks(page);
    // On, the unread question stands in 내 차례 and the read one rests.
    await expect(tasks.locator('[data-desk-ask="1"]')).not.toHaveAttribute("data-desk-ask-rest", "true");
    await expect(tasks.locator('[data-task-fold="rest"]')).toBeVisible();
    await openTaskFolds(page);
    await expect(tasks.locator('[data-desk-ask="2"]')).toHaveAttribute("data-desk-ask-rest", "true");
    // The bot's tile wears the turn dot of the question no window read.
    await expect(page.locator('[data-sidebar-bot="hide"]')).toHaveAttribute("data-sidebar-bot-dot", "turn");
    await screenshot(page, "notice-list-bot-on");

    // Off, Hide Bot calls no one: neither question stands anywhere in the list, and no bot tile is drawn.
    await withControl(daemon, async (control) => { control.send("desk_settings_set", { enabled: false }); });
    await expect(tasks.locator("[data-desk-ask]")).toHaveCount(0);
    await expect(page.locator("[data-sidebar-bot]")).toHaveCount(0);
    await screenshot(page, "notice-list-bot-off");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

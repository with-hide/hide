// Mission-132: the sidebar numbers every line it draws, and the bots get a
// numbered family of their own. Holding ⌥ numbers a Hide Bot thread's own
// 내 차례 line with the sessions, in drawn order, and ⌥1 on it does what
// pressing it does, opening the thread; holding ⌥⇧ (Ctrl+Alt+Shift on Windows
// and Linux) numbers the bot tiles, and ⌥⇧2 opens the second bot's room, with
// the bot section folded too. A private engine, hided and Electron app, whose
// Hide Bot state is written before its daemon starts, since the stack runs no
// Hide Bot agent; Hide AI's read of the thread's reply is the one its file keeps.

import { expect, type ElectronApplication, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import "../../web/src/host";
import { enterWorkspace, screenshot } from "../../web/e2e/wire";
import { held } from "../../web/e2e/chords";
import { hostLog, launchShell, startStack, test, type Stack } from "./fixture";

const POSTED = 1_796_000_000_000;
const QUESTION = "주간 노트에도 옮겨 둘까요?";

let stack: Stack;
let app: ElectronApplication | null = null;

/** Hide Bot on, Hide and 리뷰 봇, and thread 1 of Hide whose last reply Hide AI read as a question no window read. */
function seedDesk(stateDir: string): void {
  const threads = path.join(stateDir, "desk", "threads");
  fs.mkdirSync(threads, { recursive: true });
  fs.writeFileSync(path.join(stateDir, "desk", "desk.json"), JSON.stringify({
    schema_version: 1,
    selection: { agent: "claude", model: null, effort: null },
    settings: { enabled: true, default_agent: "claude", location: "desk", cap: 8, permission: "allow_all" },
    conversation: { generation: 1, dropped: 0, next_id: 1, items: [] },
    sessions: [], choices: [], read: true, changed_at_ms: 1,
  }));
  const bot = (id: string, name: string, at: number) => ({ id, name, agent: "claude", selection: { agent: "claude", model: null, effort: null }, memory: false, at_ms: at });
  fs.writeFileSync(path.join(stateDir, "desk", "bots.json"), JSON.stringify({ schema_version: 1, next_id: 2, bots: [bot("hide", "Hide", 1), bot("b1", "리뷰 봇", 2)] }));
  const text = "어제 머지된 PR 요약해 줘";
  const replied = POSTED + 60_000;
  fs.writeFileSync(path.join(threads, "index.json"), JSON.stringify({
    schema_version: 1,
    next_number: 2,
    lines: [{
      number: 1, opener: { kind: "operator" }, at_ms: POSTED, last_at_ms: replied, last_reply_at_ms: replied, agent: "claude", text, replies: 1, files: 0,
      preview: { kind: "text", text: "어제 머지된 PR은 6개예요." }, last_reply: 2, seen: 1, verdict: { reply: 2, line: QUESTION },
    }],
  }));
  fs.writeFileSync(path.join(threads, "1.json"), JSON.stringify({
    schema_version: 1,
    number: 1,
    head: { item: 1, text, mentions: [], attachments: [], at_ms: POSTED },
    conversation: { generation: 1, dropped: 0, next_id: 3, items: [
      { kind: "reply", id: 2, agent: "claude", text: `어제 머지된 PR은 6개예요.\n\n${QUESTION}`, at_ms: replied, state: "done", thought_ms: null, mentions: [], missions: [] },
    ] },
    queued: [],
  }));
}

test.beforeEach(async () => {
  stack = await startStack("bot-digits", { prepare: (_, run) => seedDesk(run.env.HIDE_STATE_DIR!) });
});

test.afterEach(async () => {
  const info = test.info();
  if (info.status !== info.expectedStatus) console.log(hostLog(stack.run.env).map((line) => JSON.stringify(line)).join("\n"));
  await app?.close().catch(() => undefined);
  app = null;
  stack.stop();
});

/** Holds a numbered family's modifiers, runs `body`, and lets go of them. */
async function holding(page: Page, id: "select_agent_1" | "select_bot_1", body: () => Promise<void>): Promise<void> {
  const { modifiers } = held(id, "electron");
  for (const key of modifiers) await page.keyboard.down(key);
  try { await body(); } finally { for (const key of [...modifiers].reverse()) await page.keyboard.up(key); }
}

/** Presses a numbered family's chord for `digit`. */
async function press(page: Page, id: "select_agent_1" | "select_bot_1", digit: number): Promise<void> {
  const { modifiers } = held(id, "electron");
  await page.keyboard.press([...modifiers, `Digit${digit}`].join("+"));
}

test("⌥ numbers a bot thread's 내 차례 line with the sessions and ⌥1 opens its thread; ⌥⇧ numbers the bots and ⌥⇧2 opens the second, folded too", async () => {
  const launched = await launchShell(stack.run.env);
  app = launched.app;
  const page: Page = launched.page;
  await enterWorkspace(page, "fixture");
  const ask = page.locator('[data-desk-ask="1"]');
  await expect(ask).toBeVisible({ timeout: 30_000 }); // wait-ok: the restarted core reading the seeded thread as an ask
  const panes = page.locator("nav[data-sidebar] li[data-pane]");
  await expect(panes).toHaveCount(2);
  await page.locator("[data-pane-view] .xterm-helper-textarea").first().focus();

  // The thread's line stands first in 내 차례 and carries 1, the sessions under the checkout 2 and 3.
  await holding(page, "select_agent_1", async () => {
    await expect(ask.locator("[data-keycap]")).toHaveText("1");
    await expect(panes.locator("[data-keycap]")).toHaveText(["2", "3"]);
    await expect(page.locator("[data-sidebar-bots] [data-keycap]")).toHaveCount(0);
    await screenshot(page, "bot-digits-alt-hold");
  });
  await expect(page.locator("[data-keycap]")).toHaveCount(0);
  await press(page, "select_agent_1", 1);
  await expect(page.locator('[data-hide-bot-thread="1"]')).toBeVisible();
  await expect(page.locator("[data-desk-head-bot]")).toHaveAttribute("data-desk-head-bot", "hide");

  // ⌥⇧ numbers the tiles in their order and nothing else, and moves no tile; ⌥⇧2 opens 리뷰 봇's room.
  const tiles = page.locator("[data-sidebar-bot]");
  const places = () => tiles.evaluateAll((items) => items.map((item) => { const box = item.getBoundingClientRect(); return [box.x, box.y, box.width, box.height].map(Math.round).join(","); }));
  const before = await places();
  await holding(page, "select_bot_1", async () => {
    await expect(page.locator("[data-sidebar-bots] [data-keycap]")).toHaveCount(2);
    expect(await places()).toEqual(before);
    await expect(page.locator('[data-sidebar-bot="hide"] [data-keycap]')).toHaveText("1");
    await expect(page.locator('[data-sidebar-bot="b1"] [data-keycap]')).toHaveText("2");
    await expect(page.locator("[data-keycap]")).toHaveCount(2);
    await screenshot(page, "bot-digits-bots-hold");
  });
  await press(page, "select_bot_1", 2);
  await expect(page.locator("[data-desk-head-bot]")).toHaveAttribute("data-desk-head-bot", "b1");

  // Folded, the section shows no tile and ⌥⇧1 still opens Hide's room. The press lands on the head's word: its Beta chip
  // presses nothing (PRD external-connections B45).
  await page.locator("[data-sidebar-bots-fold]").click({ position: { x: 4, y: 4 } });
  await expect(page.locator("[data-sidebar-bot]")).toHaveCount(0);
  await press(page, "select_bot_1", 1);
  await expect(page.locator("[data-desk-head-bot]")).toHaveAttribute("data-desk-head-bot", "hide");
});

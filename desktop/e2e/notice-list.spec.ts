// mission-135: the desktop app draws the core's one notice list (`navigator.notices`). With Hide Bot on, a bot's
// question no window read stands in the 태스크 list's 내 차례 and one the operator read rests in 쉬는 중; switched off,
// Hide Bot calls no one and neither stands there (notice map hole ⑤). A private engine, hided and Electron app, whose
// Hide Bot state is written before its daemon starts, since the stack runs no Hide Bot agent.

import { expect, type ElectronApplication, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import "../../web/src/host";
import { withControl } from "../../web/e2e/daemon-actions";
import { enterWorkspace, openTaskFolds, screenshot, showTasks } from "../../web/e2e/wire";
import { hostLog, launchShell, startStack, test, type Stack } from "./fixture";

const POSTED = 1_796_000_000_000;

let stack: Stack;
let app: ElectronApplication | null = null;

/** Thread `number` of Hide: the operator's post, the bot's reply and its question card after it, read through `seen`. */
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

/** Hide Bot on; thread 1 asks and no window read it, thread 2's question was read. */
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
  const asks = thread(1, "릴리스 노트를 지금 쓸까요?", 1);
  const read = thread(2, "CI 플레이크 이슈를 옮길까요?", 3);
  fs.writeFileSync(path.join(threads, "index.json"), JSON.stringify({ schema_version: 1, next_number: 3, lines: [asks.line, read.line] }));
  fs.writeFileSync(path.join(threads, "1.json"), asks.body);
  fs.writeFileSync(path.join(threads, "2.json"), read.body);
}

test.beforeEach(async () => {
  stack = await startStack("notice-list", { prepare: (_, run) => seedDesk(run.env.HIDE_STATE_DIR!) });
});

test.afterEach(async () => {
  const info = test.info();
  if (info.status !== info.expectedStatus) console.log(hostLog(stack.run.env).map((line) => JSON.stringify(line)).join("\n"));
  await app?.close().catch(() => undefined);
  app = null;
  stack.stop();
});

test("with Hide Bot off, a bot's question leaves the 태스크 list's 내 차례 and 쉬는 중", async () => {
  const launched = await launchShell(stack.run.env);
  app = launched.app;
  const page: Page = launched.page;
  await enterWorkspace(page, "fixture");
  const tasks = await showTasks(page);
  // On, the unread question stands in 내 차례 and the read one rests.
  const asks = tasks.locator('[data-desk-ask="1"]');
  await expect(asks).toBeVisible({ timeout: 30_000 }); // wait-ok: the restarted core reading the seeded threads
  await expect(asks).not.toHaveAttribute("data-desk-ask-rest", "true");
  await openTaskFolds(page);
  await expect(tasks.locator('[data-desk-ask="2"]')).toHaveAttribute("data-desk-ask-rest", "true");
  await screenshot(page, "notice-list-desktop-bot-on");

  // Off, as Settings › 봇's switch sends it.
  await withControl(stack.daemon, async (control) => { control.send("desk_settings_set", { enabled: false }); });
  await expect(tasks.locator("[data-desk-ask]")).toHaveCount(0);
  await screenshot(page, "notice-list-desktop-bot-off");
});

import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startFixture } from "./engine-fixture";
import { startHided } from "./hided-fixture";
import { enterWorkspace } from "./wire";

// mission-132 thread-rules (final.html 4): a Hide Bot thread's question follows the session rule. Read, it leaves
// 내 차례 and stands as the thread's `확인할 것` tray behind its input box until it is answered or folded with ×,
// which rests the thread and can be undone. The thread is written into the stack's own state before it starts, since
// the stack runs no Hide Bot agent: its bot asked with its card (`hide thread ask`) and no window has read it.
// A unit test cannot see this: the read is the core's look at the thread a real page says it shows (`window_thread`),
// the 내 차례 line and the tray are two projections of that one read, and the tray's place is measured against the
// drawn box; a core test proves the rule, and this proves a page's open reaches it and draws both.

const POSTED = 1_796_000_000_000;
const REPLIED = POSTED + 60_000;
const ASKED = REPLIED + 1_000;
const QUESTION = "CI 플레이크 이슈를 비공개 저장소로 옮길지 결정해 주세요";

/** Hide Bot switched on, with its one conversation already moved into threads. */
function deskStore(): string {
  return JSON.stringify({
    schema_version: 1,
    selection: { agent: "claude", model: null, effort: null },
    settings: { enabled: true, default_agent: "claude", location: "desk", cap: 8, permission: "allow_all" },
    conversation: { generation: 1, dropped: 0, next_id: 1, items: [] },
    sessions: [],
    choices: [],
    read: true,
    changed_at_ms: 1,
  });
}

/** Thread 1: the operator's post, the bot's reply and its question card after it, none of them read. */
function threadFiles(): { index: string; body: string } {
  const text = "먼저 볼 이슈 골라 줘";
  const ask = { item: 3, at_ms: ASKED, question: QUESTION, choices: ["옮기기", "그대로 두기"] };
  const index = {
    schema_version: 1,
    next_number: 2,
    lines: [{
      number: 1, opener: { kind: "operator" }, at_ms: POSTED, last_at_ms: ASKED, last_reply_at_ms: REPLIED, agent: "claude", text, replies: 1,
      files: 0, attachments: [], preview: { kind: "text", text: "이슈 네 건을 봤어요." }, last_reply: 2, seen: 1, ask,
    }],
  };
  const body = {
    schema_version: 1,
    number: 1,
    head: { item: 1, text, mentions: [], attachments: [], at_ms: POSTED },
    conversation: { generation: 1, dropped: 0, next_id: 4, items: [
      { kind: "reply", id: 2, agent: "claude", text: "이슈 네 건을 봤어요.", at_ms: REPLIED, state: "done", thought_ms: null, mentions: [], missions: [] },
      { kind: "ask", id: 3, question: QUESTION, choices: ask.choices, at_ms: ASKED },
    ] },
    queued: [],
  };
  return { index: JSON.stringify(index), body: JSON.stringify(body) };
}

test("a bot thread's question read leaves 내 차례 and stands behind its input box until folded, which rests the thread and can be undone @platform", async ({ page }) => {
  // Two daemon starts before the first look, as hide-bot-sidebar.spec.ts: the fixture engine's project, then a
  // restart over the seeded thread files the core reads at start.
  test.setTimeout(120_000);
  const engine = await startFixture();
  const first = await startHided(engine, "bot-thread-asks");
  const daemon = await first.restart((stateDir) => {
    const threads = path.join(stateDir, "desk", "threads");
    fs.mkdirSync(threads, { recursive: true });
    fs.writeFileSync(path.join(stateDir, "desk", "desk.json"), deskStore());
    const { index, body } = threadFiles();
    fs.writeFileSync(path.join(threads, "index.json"), index);
    fs.writeFileSync(path.join(threads, "1.json"), body);
  });
  try {
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");

    // Unread, the bot's question stands in 내 차례.
    const line = page.locator('[data-desk-ask="1"]');
    await expect(line).toHaveAttribute("data-desk-ask-kind", "bot");

    // Opened, it is read: it leaves 내 차례 and stands over the thread's input box, as wide as the box and tucked under it.
    await page.locator('[data-desk-ask-open="1"]').click();
    const thread = page.locator('[data-hide-bot-thread="1"]');
    await expect(thread.locator('[data-desk-ask-card="waiting"]')).toBeVisible();
    await expect(line).toHaveCount(0);
    const tray = thread.locator("[data-desk-thread-asks]");
    await expect(tray.locator("[data-desk-thread-ask-words]")).toHaveText(QUESTION);
    const [shown, box] = [(await tray.boundingBox())!, (await thread.locator("[data-desk-composer-frame]").boundingBox())!];
    expect([Math.round(shown.x), Math.round(shown.width)]).toEqual([Math.round(box.x), Math.round(box.width)]);
    expect(shown.y + shown.height).toBeGreaterThan(box.y);
    expect(shown.y + shown.height).toBeLessThan(box.y + box.height);
    // The row's reply bar wears the turn mark while it asks, and the faint ring at rest.
    const asking = page.locator('[data-desk-thread-row="1"] [data-desk-thread-bar] [data-desk-thread-state="asking"]');
    await expect(asking).toBeVisible();

    // × folds it: struck through with 되돌리기 while the thread stays open, and the thread asks nothing.
    await tray.locator("[data-desk-thread-ask-dismiss]").click();
    await expect(tray.locator("[data-desk-thread-ask-row]")).toHaveAttribute("data-dismissed", "true");
    await expect(asking).toHaveCount(0);

    // 되돌리기 opens it again, still read: the thread asks again and 내 차례 stays empty.
    await tray.locator("[data-desk-thread-ask-undo]").click();
    await expect(tray.locator("[data-desk-thread-ask-row]")).not.toHaveAttribute("data-dismissed", /.*/);
    await expect(asking).toBeVisible();
    await expect(line).toHaveCount(0);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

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
// A different minute, still part of the same message, so hovering can show the card's own time.
const ASKED = REPLIED + 60_000;
const QUESTION = "CI 플레이크 이슈를 비공개 저장소로 옮길지 결정해 주세요";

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

const CHOICES = ["옮기기", "그대로 두기"];

/** Thread 1: the operator's post, the bot's reply and its question card after it, none of them read. */
function threadFiles(): { index: string; body: string } {
  return thread(3, 2, [
    { kind: "reply", id: 2, agent: "claude", text: "이슈 네 건을 봤어요.", at_ms: REPLIED, state: "done", thought_ms: null, mentions: [], missions: [] },
    { kind: "ask", id: 3, question: QUESTION, choices: CHOICES, at_ms: ASKED },
  ]);
}

/** Thread 1 as the core keeps it, with `items` after its first post, the question `asked` the waiting card, and `last` the newest reply. */
function thread(asked: number, last: number, items: readonly object[]): { index: string; body: string } {
  const text = "먼저 볼 이슈 골라 줘";
  const ask = { item: asked, at_ms: ASKED, question: QUESTION, choices: CHOICES };
  const replies = items.filter((item) => (item as { kind: string }).kind === "reply").length;
  const index = {
    schema_version: 1,
    next_number: 2,
    lines: [{
      number: 1, opener: { kind: "operator" }, at_ms: POSTED, last_at_ms: ASKED, last_reply_at_ms: REPLIED, agent: "claude", text, replies,
      files: 0, attachments: [], preview: { kind: "text", text: "이슈 네 건을 봤어요." }, last_reply: last, seen: 1, ask,
    }],
  };
  const body = {
    schema_version: 1,
    number: 1,
    head: { item: 1, text, mentions: [], attachments: [], at_ms: POSTED },
    conversation: { generation: 1, dropped: 0, next_id: Math.max(...items.map((item) => (item as { id: number }).id)) + 1, items },
    queued: [],
  };
  return { index: JSON.stringify(index), body: JSON.stringify(body) };
}

/** A stack whose state holds Hide Bot and thread 1 as `files` writes it, the core reading them at its start. */
async function seeded(files: { index: string; body: string }) {
  // Two daemon starts before the first look, as hide-bot-sidebar.spec.ts: the fixture engine's project, then a
  // restart over the seeded thread files the core reads at start.
  const engine = await startFixture();
  const first = await startHided(engine, "bot-thread-asks");
  const daemon = await first.restart((stateDir) => {
    const threads = path.join(stateDir, "desk", "threads");
    fs.mkdirSync(threads, { recursive: true });
    fs.writeFileSync(path.join(stateDir, "desk", "desk.json"), deskStore());
    fs.writeFileSync(path.join(threads, "index.json"), files.index);
    fs.writeFileSync(path.join(threads, "1.json"), files.body);
  });
  return { engine, daemon };
}

test("a bot thread's question read leaves 내 차례 and stands behind its input box until folded, which rests the thread and can be undone @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const { engine, daemon } = await seeded(threadFiles());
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
    // One question is its own row, as a session's is, with no head over it (mission-135 tray-hierarchy).
    await expect(tray.locator("[data-tray-head]")).toHaveCount(0);
    const [shown, box] = [(await tray.boundingBox())!, (await thread.locator("[data-desk-composer-frame]").boundingBox())!];
    expect([Math.round(shown.x), Math.round(shown.width)]).toEqual([Math.round(box.x), Math.round(box.width)]);
    expect(shown.y + shown.height).toBeGreaterThan(box.y);
    expect(shown.y + shown.height).toBeLessThan(box.y + box.height);
    // Its line in the conversation says it asks, and nothing of it at rest.
    const asking = page.locator('[data-desk-line="1"][data-desk-line-state="asking"]');
    await expect(asking).toBeVisible();

    // The card's × folds it in the core, as the tray's × does, so the fold stands on every screen and after a restart:
    // the thread asks nothing and its tray is empty. Returning to the thread keeps it folded, and 다시 보기 opens it
    // again, asking again and still read.
    const cardRow = thread.locator("[data-desk-message-grouped]").filter({ has: page.locator("[data-desk-ask-card]") });
    await cardRow.hover();
    await expect(cardRow.locator("time")).toBeVisible();
    await thread.locator("[data-desk-ask-collapse]").click();
    await expect(thread.locator("[data-desk-ask-reopen]")).toBeVisible();
    await cardRow.hover();
    await expect(cardRow.locator("time")).toHaveCount(0);
    await expect(thread.locator("[data-desk-message-head] time").last()).toBeVisible();
    await expect(tray.locator("[data-desk-thread-ask-words]")).toHaveCount(0);
    await expect(asking).toHaveCount(0);
    await thread.locator("[data-desk-thread-back]").click();
    await page.locator('[data-desk-line="1"] [data-desk-line-open]').click();
    await thread.locator("[data-desk-ask-reopen]").click();
    await expect(thread.locator("[data-desk-ask-question]")).toHaveText(QUESTION);
    await expect(tray.locator("[data-desk-thread-ask-words]")).toHaveText(QUESTION);
    await expect(asking).toBeVisible();
    await expect(line).toHaveCount(0);

    // The tray's × folds it: struck through with 되돌리기 while the thread stays open, and the thread asks nothing.
    await tray.locator("[data-desk-thread-ask-dismiss]").click();
    await expect(tray.locator("[data-desk-thread-ask-row]")).toHaveAttribute("data-dismissed", "true");
    await expect(asking).toHaveCount(0);

    // 되돌리기 opens it again, still read: the thread asks again and 내 차례 stays empty.
    await tray.locator("[data-desk-thread-ask-undo]").click();
    await expect(tray.locator("[data-desk-thread-ask-row]")).not.toHaveAttribute("data-dismissed", /.*/);
    await expect(asking).toBeVisible();
    await expect(line).toHaveCount(0);

    // Folded, the question is put away: a message from the box goes as it is and the card stays folded.
    await thread.locator("[data-desk-ask-collapse]").click();
    await expect(thread.locator("[data-desk-ask-reopen]")).toBeVisible();
    const input = thread.locator("[data-desk-composer-input]");
    await input.fill("다른 얘기예요");
    await input.press("Enter");
    await expect(thread.getByText("다른 얘기예요", { exact: true })).toBeVisible();
    await expect(thread.locator('[data-desk-ask-card="folded"]')).toBeVisible();

    // Opened again, the box's reply answers it.
    await thread.locator("[data-desk-ask-reopen]").click();
    await expect(thread.locator("[data-desk-ask-question]")).toHaveText(QUESTION);
    await input.fill("그대로 두세요");
    await input.press("Enter");
    await expect(thread.locator('[data-desk-ask-card="answered"]')).toBeVisible();
    // This stack has no agent to run the reply. That separate block can still call for attention.
    await expect(thread.getByText("그대로 두세요", { exact: true })).toBeVisible();
    await expect(tray.locator("[data-desk-thread-ask-words]", { hasText: QUESTION })).toHaveCount(0);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

// The bot asks with `hide thread ask` while it answers, so its card is an item inside that reply's lines (every thread
// the core keeps is written so) and is drawn as one of the reply's rows, not as a row of its own. Pressed, the tray
// brings the first reply after the last operator message to the middle, where the material to review begins.
// Screen tests can observe the requested item; only a real page can prove that the embedded card stays intact while
// the body is centered and its highlight fades together with the tray's.
test("a bot thread's embedded question tray brings the current turn's body to the middle and lights it @platform", async ({ page }) => {
  test.setTimeout(120_000);
  // Long replies over and under the embedded card open the thread at its foot, with room to center the body; under
  // it, enough that the card stays out of view at the foot of the half-room panel (mission-168), wider than the old side.
  const replies = (from: number, at: number, count = 6) => Array.from({ length: count }, (_, step) => ({
    kind: "reply", id: from + step, agent: "claude", text: `${from + step}번 정리: ${"이슈를 다시 읽고 근거를 붙였어요. ".repeat(12)}`, at_ms: at + 1_000 * step, state: "done", thought_ms: null, mentions: [], missions: [],
  }));
  const { engine, daemon } = await seeded(thread(8, 15, [
    ...replies(2, REPLIED - 20_000, 2),
    { kind: "user", id: 4, text: "각 이슈의 근거도 확인해 줘.", at_ms: REPLIED - 15_000, mentions: [] },
    ...replies(5, REPLIED - 10_000, 3),
    { kind: "ask", id: 8, question: QUESTION, choices: CHOICES, at_ms: ASKED },
    { kind: "reply", id: 9, agent: "claude", text: "이슈 네 건을 봤어요.", at_ms: REPLIED, state: "done", thought_ms: null, mentions: [], missions: [], lines: [{ kind: "item", at: 0, id: 8 }] },
    ...replies(10, ASKED + 1_000, 12),
  ]));
  try {
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    await page.locator('[data-desk-ask-open="1"]').click();
    const thread = page.locator('[data-hide-bot-thread="1"]');
    const card = thread.locator('[data-desk-ask-card="waiting"]');
    const scroller = thread.locator("[data-desk-thread-scroll]");
    const body = scroller.locator('[data-scroll-anchor="5"]');
    const cardRow = scroller.locator("[data-scroll-anchor]").filter({ has: page.locator('[data-desk-ask-card="waiting"]') });
    await expect(card).toHaveCount(1);
    await expect(card).not.toBeInViewport();
    await expect(body).not.toBeInViewport();

    const pressed = thread.locator("[data-desk-thread-asks] [data-desk-thread-ask-row]");
    await thread.locator("[data-desk-thread-asks] [data-desk-thread-ask]").click();
    // Reply 5 starts this turn's body; replies 2 and 3 belong to the previous turn, and the card is inside reply 9.
    // The body and the same tray row light together, without highlighting the later question card.
    await expect(body).toHaveAttribute("data-desk-quoted", "true");
    await expect(pressed).toHaveAttribute("data-lit", "true");
    await expect(body).toBeInViewport();
    await expect(cardRow).not.toHaveAttribute("data-desk-quoted", /.*/);
    await page.screenshot({ path: test.info().outputPath("bot-question-body-lit.png") });
    const [box, shown] = [(await scroller.boundingBox())!, (await body.boundingBox())!];
    expect(Math.abs(shown.y + shown.height / 2 - (box.y + box.height / 2))).toBeLessThan(box.height / 4);
    // The fill fades back and leaves both rows as any other.
    await expect(body).not.toHaveAttribute("data-desk-quoted", /.*/);
    await expect(pressed).not.toHaveAttribute("data-lit", /.*/);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

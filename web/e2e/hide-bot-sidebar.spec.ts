import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startFixture } from "./engine-fixture";
import { startHided } from "./hided-fixture";
import { enterWorkspace } from "./wire";

// PRD hide-bot-threads B10, B53, B54 (Doop frame ⑦): a Hide Bot thread whose
// last reply no window has read puts a dot on the sidebar's Hide Bot row, and
// a reply Hide AI read as a question raises the thread's own 내 차례 line, the
// Hide face, its first post, and the question as its second line. Pressing the
// line from a Workspace opens Hide Bot with that thread's replies tab at the
// right, and reading them there takes both the dot and the line away. The
// thread is written into the stack's own state before it starts, since the
// stack runs no Hide Bot agent; Hide AI's read is the one the thread's file
// keeps.

const POSTED = 1_796_000_000_000;
const REPLIED = POSTED + 60_000;
const QUESTION = "주간 노트에도 옮겨 둘까요?";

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

/** A one-pixel PNG, the picture the post below carries, staged under the name Hide gives a sent file. */
const PICTURE = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==", "base64");
const PICTURE_NAME = "0b0e6c1a-3f0a-4b8e-9d2c-5a7e1f2b3c4d-0-shot.png";

/**
 * Thread 1: the operator's post and one reply, read by Hide AI as ending on a question, which no window has read.
 * The verdict is in the form an earlier build wrote, with no `question`, which reads as a question. With `files`,
 * the post carried a picture and a PDF, which its line keeps for its row.
 */
function threadFiles(stateDir: string, files = false): { index: string; body: string } {
  const text = "어제 머지된 PR 요약해 줘";
  const attachments = files ? [
    { name: "shot.png", bytes: PICTURE.length, path: path.join(stateDir, "desk-attachments", PICTURE_NAME) },
    { name: "계약서.pdf", bytes: 2048, path: path.join(stateDir, "desk-attachments", "0b0e6c1a-3f0a-4b8e-9d2c-5a7e1f2b3c4d-1-계약서.pdf") },
  ] : [];
  const index = {
    schema_version: 1,
    next_number: 2,
    lines: [{
      number: 1, opener: { kind: "operator" }, at_ms: POSTED, last_at_ms: REPLIED, last_reply_at_ms: REPLIED, agent: "claude", text, replies: 1,
      files: attachments.length, attachments,
      preview: { kind: "text", text: "어제 머지된 PR은 6개예요." }, last_reply: 2, seen: 1, verdict: { reply: 2, line: QUESTION },
    }],
  };
  const body = {
    schema_version: 1,
    number: 1,
    head: { item: 1, text, mentions: [], attachments, at_ms: POSTED },
    conversation: { generation: 1, dropped: 0, next_id: 3, items: [
      { kind: "reply", id: 2, agent: "claude", text: `어제 머지된 PR은 6개예요.\n\n${QUESTION}`, at_ms: REPLIED, state: "done", thought_ms: null, mentions: [], missions: [] },
    ] },
    queued: [],
  };
  return { index: JSON.stringify(index), body: JSON.stringify(body) };
}

test("a thread's unread question dots the Hide Bot row and stands in 내 차례, whose press opens its replies and reading them takes both away @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const engine = await startFixture();
  const first = await startHided(engine, "hide-bot-sidebar");
  const daemon = await first.restart((stateDir) => {
    const threads = path.join(stateDir, "desk", "threads");
    fs.mkdirSync(threads, { recursive: true });
    fs.writeFileSync(path.join(stateDir, "desk", "desk.json"), deskStore());
    const { index, body } = threadFiles(stateDir);
    fs.writeFileSync(path.join(threads, "index.json"), index);
    fs.writeFileSync(path.join(threads, "1.json"), body);
  });
  try {
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");

    // The Hide tile carries its dot alone, orange while its question stands in 내 차례 with the Hide face (PRD Hide Bot 2 B2).
    const row = page.locator('[data-sidebar-bot="hide"]');
    await expect(row).toHaveAttribute("data-sidebar-bot-dot", "turn");
    await expect(row).toContainText("Hide");
    const ask = page.locator('[data-desk-ask="1"]');
    await expect(ask).toHaveAttribute("data-desk-ask-kind", "question");
    await expect(ask.locator("[data-hide-bot-face]")).toBeVisible();
    await expect(ask).toContainText("어제 머지된 PR 요약해 줘");
    // A session row's three lines (mission-132 ②): the question on line two, the bot that asks where a project stands.
    await expect(ask.locator("[data-session-row-detail] [data-desk-ask-line]")).toHaveText(QUESTION);
    await expect(ask.locator("[data-session-row-foot] [data-desk-ask-bot]")).toHaveText("Hide");

    // Its press opens Hide Bot on the thread's replies tab, from the Workspace.
    await page.locator('[data-desk-ask-open="1"]').click();
    await expect(page.locator("[data-desk-screen]")).toBeVisible();
    const thread = page.locator('[data-hide-bot-thread="1"]');
    await expect(thread).toBeVisible();
    await expect(thread.locator("[data-desk-thread-scroll]")).toContainText(QUESTION);
    await expect(page.locator('[data-desk-thread-row="1"]')).toHaveAttribute("data-desk-thread-selected", "true");

    // Read there, the dot and the 내 차례 line go.
    await expect(row).not.toHaveAttribute("data-sidebar-bot-dot");
    await expect(ask).toHaveCount(0);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

// PRD hide-bot-threads D-30, D-31, B7, B8, B10 (mockups row-polish-v2 U1, row-files F1): the thread's row reads Hide
// AI's line as its last reply after the agent's mark, carries an unread question's warning dot, and shows
// the post's picture, read back from the core's machine as a conversation reads it, and its PDF by name. The post's
// words can be dragged over and copied and only the reply bar opens the thread, by the keyboard too (operator
// 2026-12-04), which needs a browser: hit testing and a real selection. Opening the
// thread reads it: the dot goes in the same moment the 내 차례 line does, the question stays, and the first
// post's files stand in the thread's head while the post is folded.
test("a thread's row shows Hide AI's line, its dot and files, lets its words be copied, opens from its reply bar alone, and reading it takes the dot away @platform", async ({ page }) => {
  // Two daemon starts before the first look, as the test above: the fixture engine's project, then a restart over the
  // seeded thread files the core reads at start; with the picture's read back over the core's sent-file channel, more
  // than the default 30 s budget on a slow lane's cold start. Locally the whole test takes about 7 s.
  test.setTimeout(120_000);
  const engine = await startFixture();
  const first = await startHided(engine, "hide-bot-rows");
  const daemon = await first.restart((stateDir) => {
    const threads = path.join(stateDir, "desk", "threads");
    fs.mkdirSync(threads, { recursive: true });
    fs.mkdirSync(path.join(stateDir, "desk-attachments"), { recursive: true });
    fs.writeFileSync(path.join(stateDir, "desk-attachments", PICTURE_NAME), PICTURE);
    fs.writeFileSync(path.join(stateDir, "desk", "desk.json"), deskStore());
    const { index, body } = threadFiles(stateDir, true);
    fs.writeFileSync(path.join(threads, "index.json"), index);
    fs.writeFileSync(path.join(threads, "1.json"), body);
  });
  try {
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");

    // Hide Bot's room with no thread open: the row is unread and asks.
    await page.locator('[data-sidebar-bot="hide"]').click();
    const row = page.locator('[data-desk-thread-row="1"]');
    // The left edge carries unread alone. The reply bar's face carries both the turn dot and the replying agent's logo.
    await expect(row).toHaveAttribute("data-desk-thread-unread", "true");
    await expect(row.locator('[data-desk-thread-dot="unread"]')).toBeVisible();
    await expect(row.locator('[data-desk-thread-bar] [data-desk-thread-state="asking"]')).toBeVisible();
    const line = row.locator("[data-desk-thread-preview]");
    await expect(line).toHaveAttribute("data-desk-thread-preview", "summary");
    await expect(line).toHaveText(QUESTION);
    await expect(row.locator("[data-desk-thread-bar] [data-bot-face-with-dot] [data-agent-mark='claude']")).toBeVisible();
    await expect(row.locator("[data-desk-thread-bar] time")).toHaveAttribute("datetime", new Date(REPLIED).toISOString());
    // `답글 n · 09:53` holds together, and Hide AI's line follows it (operator 2026-12-05).
    await expect(row.locator("[data-desk-thread-bar] :has(> [data-desk-thread-replies] ~ time) + [data-desk-thread-preview]")).toHaveText(QUESTION);
    const files = row.locator('[data-desk-thread-files="2"]');
    await expect(files.locator('[data-desk-attachment-kind="image"] img')).toBeVisible();
    await expect(files.locator('[data-desk-attachment-kind="file"]')).toContainText("계약서.pdf");

    // Operator 2026-12-04: the row's words are there to select and copy. A drag over them, and a press on them, the
    // time, the PDF's tile or the row's empty space, opens nothing; only the reply bar does.
    const words = row.locator("[data-desk-thread-text]");
    const box = (await words.boundingBox())!;
    await page.mouse.move(box.x + 1, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width - 1, box.y + box.height / 2, { steps: 5 });
    await page.mouse.up();
    await page.context().grantPermissions(["clipboard-read", "clipboard-write"], { origin: daemon.origin });
    await page.keyboard.press("ControlOrMeta+c");
    await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe("어제 머지된 PR 요약해 줘");
    await words.click();
    await row.locator("time").first().click();
    await files.locator('[data-desk-attachment-kind="file"]').click();
    await files.locator("[data-desk-attachment-open]").click();
    await expect(page.locator("[data-image-preview]")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.locator("[data-image-preview]")).toHaveCount(0);
    await row.click({ position: { x: (await row.boundingBox())!.width - 8, y: 8 } });
    await expect(page.locator('[data-hide-bot-thread="1"]')).toHaveCount(0);
    await expect(row).toHaveAttribute("data-desk-thread-unread", "true");

    // Opened by the keyboard on its reply bar, its replies are read: the dot goes with the 내 차례 line, the question stays.
    await row.locator("[data-desk-thread-bar] button[data-desk-thread-open='1']").press("Enter");
    await expect(page.locator('[data-hide-bot-thread="1"] [data-desk-thread-scroll]')).toContainText(QUESTION);
    await expect(page.locator('[data-desk-ask="1"]')).toHaveCount(0);
    await expect(row).not.toHaveAttribute("data-desk-thread-unread", /.*/);
    await expect(row.locator("[data-desk-thread-dot]")).toHaveCount(0);
    await expect(row.locator('[data-desk-thread-state="asking"]')).toBeVisible();

    // No line over the tabs names the agent (Doop page `봇 스레드 위쪽 정리 (12-04)`, frame ⑦; the reply box's agent bar
    // does, which DeskScreen.test.tsx holds); the first post stands whole with its files at the head of the replies.
    await expect(page.locator('[data-hide-bot-thread="1"] [data-desk-thread-top]')).toBeVisible();
    await expect(page.locator('[data-hide-bot-thread="1"] [data-desk-thread-top]')).not.toContainText("Claude");
    await expect(page.locator('[data-desk-thread-first] [data-desk-attachment]')).toHaveCount(2);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

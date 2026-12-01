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

/** Thread 1: the operator's post and one reply, read by Hide AI as ending on a question, which no window has read. */
function threadFiles(): { index: string; body: string } {
  const text = "어제 머지된 PR 요약해 줘";
  const index = {
    schema_version: 1,
    next_number: 2,
    lines: [{
      number: 1, opener: { kind: "operator" }, at_ms: POSTED, last_at_ms: POSTED + 60_000, agent: "claude", text, replies: 1,
      preview: { kind: "text", text: "어제 머지된 PR은 6개예요." }, last_reply: 2, seen: 1, verdict: { reply: 2, line: QUESTION },
    }],
  };
  const body = {
    schema_version: 1,
    number: 1,
    head: { item: 1, text, mentions: [], attachments: [], at_ms: POSTED },
    conversation: { generation: 1, dropped: 0, next_id: 3, items: [
      { kind: "reply", id: 2, agent: "claude", text: `어제 머지된 PR은 6개예요.\n\n${QUESTION}`, at_ms: POSTED + 60_000, state: "done", thought_ms: null, mentions: [], missions: [] },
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
    const { index, body } = threadFiles();
    fs.writeFileSync(path.join(threads, "index.json"), index);
    fs.writeFileSync(path.join(threads, "1.json"), body);
  });
  try {
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");

    // The row carries the dot alone; the question stands in 내 차례 with the Hide face.
    const row = page.locator("[data-desk-sidebar-row]");
    await expect(row.locator("[data-desk-sidebar-unread]")).toBeVisible();
    await expect(row).toContainText("Hide Bot");
    const ask = page.locator('[data-desk-ask="1"]');
    await expect(ask).toHaveAttribute("data-desk-ask-kind", "question");
    await expect(ask.locator("[data-hide-bot-face]")).toBeVisible();
    await expect(ask).toContainText("어제 머지된 PR 요약해 줘");
    await expect(ask.locator("[data-desk-ask-line]")).toHaveText(QUESTION);

    // Its press opens Hide Bot on the thread's replies tab, from the Workspace.
    await page.locator('[data-desk-ask-open="1"]').click();
    await expect(page.locator("[data-desk-screen]")).toBeVisible();
    const thread = page.locator('[data-hide-bot-thread="1"]');
    await expect(thread).toBeVisible();
    await expect(thread.locator("[data-desk-thread-scroll]")).toContainText(QUESTION);
    await expect(page.locator('[data-desk-thread-row="1"]')).toHaveAttribute("data-desk-thread-selected", "true");

    // Read there, the dot and the 내 차례 line go.
    await expect(row.locator("[data-desk-sidebar-unread]")).toHaveCount(0);
    await expect(ask).toHaveCount(0);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

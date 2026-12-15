import { expect, test } from "@playwright/test";
import { chord } from "./chords";
import { startRooms, threadOf, type ThreadFiles } from "./hide-bot-stack";
import { screenshot } from "./wire";

// mission-132 `find` on an isolated engine and hided: ⌘F in a Hide Bot thread's replies opens the find bar a session's
// conversation opens, searches the thread's whole saved record, and brings a reply on a page the window has not read
// yet into view, lit; ⌘F in the room finds a post older than the listed ones the same way, by a word past what its row
// holds, and shows the post whole with the word lit. No Hide Bot agent runs:
// the threads are written into the stack's state before it starts, as the core keeps them.

/** Threads past the room's newest 50, so its oldest post is not listed, and replies past a page's 100. */
const THREADS = 60;
const REPLIES = 1200;
/** The oldest post, whose word stands past the 1 KiB its row holds. */
const LONG = `오래된 점검 글 ${"x".repeat(1100)} PORT`;

function files(): ThreadFiles {
  const made = Array.from({ length: THREADS }, (_, at) => threadOf(at + 1, at === 0 ? LONG : `글 ${at + 1}`, "답", [], []));
  // The row holds the post's first 1 KiB, as the core cuts it (`LINE_TEXT_BYTES`); the thread's file holds it whole.
  Object.assign(made[0]!.line as object, { text: Buffer.from(LONG).subarray(0, 1024).toString(), text_cut: true });
  // The newest thread's replies: its oldest names the port, past the newest page the window reads first.
  const newest = made.at(-1)!;
  const body = newest.body as { conversation: { next_id: number; items: unknown[] } };
  const line = newest.line as { replies: number; last_reply: number; seen: number };
  const at = 1_796_000_000_000;
  body.conversation.items = Array.from({ length: REPLIES }, (_, index) => ({
    kind: "reply", id: index + 2, agent: "claude", text: index === 0 ? "예전 답: 포트는 PORT 8080이에요." : `다른 답 ${index}`,
    at_ms: at + index, state: "done", thought_ms: null, mentions: [], missions: [],
  }));
  body.conversation.next_id = REPLIES + 2;
  // The oldest 800 were written in eight parts. All other threads still
  // have the version-one body an upgrade opens without converting it.
  const parts = { thread: THREADS, files: {} as Record<string, string> };
  const pages = new Map<number, Record<number, number>>();
  for (let number = 1; number <= 8; number++) {
    const items = body.conversation.items.splice(0, 100) as { id: number }[];
    parts.files[`${number}.json`] = JSON.stringify({ thread: THREADS, number, items });
    for (const { id } of items) {
      const key = Math.floor(id / 512);
      if (!pages.has(key)) pages.set(key, {});
      pages.get(key)![id] = number;
    }
  }
  for (const [key, ids] of pages) {
    parts.files[`ids-${key}.json`] = JSON.stringify(ids);
    parts.files[`copy-${key}.json`] = JSON.stringify(ids);
  }
  Object.assign(body, { schema_version: 2 });
  Object.assign(body.conversation, { archive: { parts: 8, replies: 800, first_user: null, last_reply_part: 8, pins: [] } });
  parts.files["recovery.json"] = JSON.stringify({ ...body, conversation: { ...body.conversation, items: [] } });
  Object.assign(line, { replies: REPLIES, last_reply: REPLIES + 1, seen: REPLIES + 1 });
  return { parts, index: JSON.stringify({ schema_version: 1, next_number: THREADS + 1, lines: made.map((one) => one.line) }), bodies: made.map((one) => JSON.stringify(one.body)) };
}

test("⌘F in a bot thread finds a reply the window has not read and brings it into view, and in the room an older post (mission-132 find) @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { engine, daemon } = await startRooms(page, "hide-bot-find", false, false, files());
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(page.locator("[data-desk-screen]")).toBeVisible();
    await page.locator(`[data-desk-thread-open='${THREADS}']`).click();
    const side = page.locator('[data-desk-find-scope="side"]');
    await expect(side.locator(`[data-hide-bot-thread='${THREADS}']`)).toBeVisible();
    // The window holds the newest page alone: the old reply is not drawn.
    await expect(side.getByText("예전 답")).toHaveCount(0);

    await side.locator("[data-desk-composer-input]").click();
    await page.keyboard.press(chord("find_in_pane"));
    const bar = page.locator(`[data-find-bar="thread:${THREADS}"]`);
    await expect(bar.locator("input")).toBeFocused();
    await expect(bar.locator("input")).toHaveAttribute("data-find-conversation", "true");
    await page.keyboard.type("port");
    await page.keyboard.press("Enter");
    await expect(bar.locator("[data-find-count]")).toHaveText("1/1");
    const lit = side.locator("[data-desk-found] [data-markdown-lit]");
    await expect(lit).toHaveText("PORT");
    await expect(lit).toBeInViewport();
    await screenshot(page, "hide-bot-find-thread");
    await page.keyboard.press("Escape");
    await expect(bar).toHaveCount(0);
    await expect(side.locator("[data-desk-composer-input]")).toBeFocused();
    await expect(side.locator("[data-markdown-lit]")).toHaveCount(0);

    // Move all the way back to today and up to the very first reply
    // again, past both the old cap and the boundary of the live tail.
    const scroll = side.locator("[data-desk-thread-scroll]");
    const replies = side.locator('[data-desk-reply="done"]');
    for (let index = 199; index < REPLIES; index += 100) {
      await scroll.evaluate((box) => { box.scrollTop = box.scrollHeight; });
      await expect(replies.last()).toContainText(`다른 답 ${index}`);
      expect(await replies.count()).toBeLessThanOrEqual(200);
    }
    await expect(side.getByText("예전 답")).toHaveCount(0);
    for (let index = REPLIES - 300; index >= 0; index -= 100) {
      await scroll.hover();
      await page.mouse.wheel(0, -1_000_000);
      await expect(replies.first()).toContainText(index ? `다른 답 ${index}` : "PORT 8080");
      expect(await replies.count()).toBeLessThanOrEqual(200);
    }
    await expect(side.locator("[data-desk-thread-earlier]")).toHaveCount(0);
    await page.mouse.wheel(0, -1_000_000);
    await expect(side.getByText("예전 답")).toBeInViewport();
    await screenshot(page, "hide-bot-first-reply");

    // The room's own box: the room's posts, the oldest one past the 50 listed read back to.
    const room = page.locator('[data-desk-find-scope="room"]');
    await expect(room.locator("[data-desk-thread-row='1']")).toHaveCount(0);
    await room.locator("[data-desk-composer-input]").click();
    await page.keyboard.press(chord("find_in_pane"));
    const roomBar = page.locator('[data-find-bar="room:hide"]');
    await expect(roomBar.locator("input")).toBeFocused();
    await page.keyboard.type("PoRt");
    await page.keyboard.press("Enter");
    await expect(roomBar.locator("[data-find-count]")).toHaveText("1/1");
    const post = room.locator("[data-desk-thread-row='1'][data-desk-found]");
    await expect(post).toBeInViewport();
    await expect(post.locator("[data-desk-thread-text]")).toHaveAttribute("data-desk-thread-text", "whole");
    await expect(post.locator("[data-markdown-lit]")).toHaveText("PORT");
    await screenshot(page, "hide-bot-find-room");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

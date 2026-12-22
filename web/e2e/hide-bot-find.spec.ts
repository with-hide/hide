import { expect, test } from "@playwright/test";
import { chord } from "./chords";
import { startRooms, threadOf, type ThreadFiles } from "./hide-bot-stack";
import { screenshot } from "./wire";

// mission-132 `find` on an isolated engine and hided: ⌘F in a Hide Bot thread's replies opens the find bar a session's
// conversation opens, searches the thread's whole saved record, and brings a reply on a page the window has not read
// yet into view, lit; ⌘F in the conversation finds a message older than the page the window read the same way,
// and shows it whole with the word lit. No Hide Bot agent runs:
// the threads are written into the stack's state before it starts, as the core keeps them.

/** Posts past a page's 100, each a message of the bot's conversation, so its oldest is not read yet, and replies past a page's 100. */
const THREADS = 120;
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

test("⌘F in a bot thread finds a reply the window has not read and brings it into view, and in the conversation an older message (mission-132 find) @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { engine, daemon } = await startRooms(page, "hide-bot-find", false, false, files());
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(page.locator("[data-desk-screen]")).toBeVisible();
    await page.locator(`[data-desk-line='${THREADS}'] [data-desk-line-open]`).click();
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
    // Of the messages held only the ones near the view are drawn; a page that joined leaves the one read in view, past the edge.
    const held = async () => expect(Number(await side.locator("[data-desk-chat]").getAttribute("data-desk-chat"))).toBeLessThanOrEqual(200);
    const reply = (index: number) => side.getByText(index ? `다른 답 ${index}` : "PORT 8080", { exact: index > 0 });
    for (let index = 99; index < REPLIES; index += 100) {
      await scroll.evaluate((box) => { box.scrollTop = box.scrollHeight; });
      await expect(reply(index)).toBeInViewport();
      if (index < REPLIES - 1) await expect.poll(() => scroll.evaluate((box) => box.scrollHeight - box.scrollTop - box.clientHeight)).toBeGreaterThan(1_000);
      await held();
    }
    await expect(side.getByText("예전 답")).toHaveCount(0);
    for (let index = REPLIES - 200; index >= 0; index -= 100) {
      await scroll.hover();
      await page.mouse.wheel(0, -1_000_000);
      await expect(reply(index)).toBeInViewport();
      if (index > 0) await expect.poll(() => scroll.evaluate((box) => box.scrollTop)).toBeGreaterThan(1_000);
      await held();
    }
    await expect(side.locator("[data-desk-thread-earlier]")).toHaveCount(0);
    await page.mouse.wheel(0, -1_000_000);
    await expect(side.getByText("예전 답")).toBeInViewport();
    await screenshot(page, "hide-bot-first-reply");

    // The conversation's own box: its messages, the oldest one past the page read back to.
    const room = page.locator('[data-desk-find-scope="room"]');
    await expect(room.getByText("오래된 점검 글")).toHaveCount(0);
    await room.locator("[data-desk-composer-input]").click();
    await page.keyboard.press(chord("find_in_pane"));
    const roomBar = room.locator("[data-find-bar]");
    await expect(roomBar.locator("input")).toBeFocused();
    await page.keyboard.type("PoRt");
    await page.keyboard.press("Enter");
    await expect(roomBar.locator("[data-find-count]")).toHaveText("1/1");
    const post = room.locator("[data-desk-found]");
    await expect(post).toBeInViewport();
    await expect(post).toContainText("오래된 점검 글");
    await expect(post.locator("[data-markdown-lit]")).toHaveText("PORT");
    await screenshot(page, "hide-bot-find-room");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

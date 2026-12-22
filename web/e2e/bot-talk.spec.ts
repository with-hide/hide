import { expect, test, type Locator, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import type { DeskSection } from "../src/snapshot";
import { deskCall } from "./bot-calls";
import { prepareBotSeat } from "./bot-seat";
import { startFixture } from "./engine-fixture";
import { threadOf, type Stack } from "./hide-bot-stack";
import { connectControl, useControl } from "./hided-control.mjs";
import { startHided } from "./hided-fixture";
import { enterWorkspace, screenshot } from "./wire";

// A bot's lasting conversation on an isolated engine and hided (contract B1, B5, B6, B21, B22): the posts Hide kept
// before it are its messages, each thread's line under the one it started from. What the operator types is the first
// promise: while the core opens a thread under a message and takes it away again, the box keeps the keyboard, the
// syllable being composed, the caret and the scroll, and nothing opens at the right. The bot's agent is the stand-in seat
// (`bot-seat.ts`), which answers each turn; the threads come through the core's own calls, as the bot's do.

/** Posts enough to scroll, each a request in the conversation. */
const POSTS = 24;

/**
 * Hide Bot on with its stand-in seat ready, and `POSTS` posts Hide kept before the conversation, which the restarted core
 * moves into it, each its own thread's line under its message.
 */
async function startTalk(page: Page, name: string): Promise<Stack> {
  const engine = await startFixture({ agents: false });
  let daemon = await startHided(engine, name, undefined, {}, true);
  try {
    daemon = (await prepareBotSeat(engine, daemon)).daemon;
    const made = Array.from({ length: POSTS }, (_, at) => threadOf(at + 1, `요청 ${at + 1}: 지난 영상 반응을 정리해 줘`, `${at + 1}번째 정리를 끝냈어요.`, [], []));
    daemon = await daemon.restart((stateDir) => {
      const threads = path.join(stateDir, "desk", "threads");
      fs.writeFileSync(path.join(threads, "index.json"), JSON.stringify({ schema_version: 1, next_number: POSTS + 1, lines: made.map((one) => one.line) }));
      made.forEach((one, at) => fs.writeFileSync(path.join(threads, `${at + 1}.json`), JSON.stringify(one.body)));
    });
    await useControl(await connectControl({ ...daemon, clientKind: "web" }), (control) =>
      control.until((_, { desk }) => (desk as DeskSection | null)?.agents.some((agent) => agent.id === "claude" && agent.state === "ready"), "bot seat ready after the restart"));
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    return { page, engine, daemon, agent: null };
  } catch (error) {
    daemon.stop();
    engine.stop();
    throw error;
  }
}

/** What the operator sees of the box and around it: the words, who holds the keyboard, the caret, the place read and the right side. */
async function held(page: Page, box: Locator, scroll: Locator) {
  return {
    words: await box.innerText(),
    focused: await box.evaluate((element) => document.activeElement === element),
    caret: await box.evaluate((element) => {
      const at = document.getSelection();
      return at && element.contains(at.anchorNode) ? `${at.anchorNode?.textContent}@${at.anchorOffset}` : null;
    }),
    // What is read there: the first message in view and how far it stands from the top; a line coming in above it moves nothing in view.
    scroll: await scroll.evaluate((element) => {
      const top = element.getBoundingClientRect().top;
      const shown = [...element.querySelectorAll<HTMLElement>("[data-scroll-anchor]")].find((one) => one.getBoundingClientRect().bottom > top);
      return shown ? `${shown.dataset.scrollAnchor}@${Math.round(shown.getBoundingClientRect().top - top)}` : null;
    }),
    // The panel's tab in front at the room's right (mission-168), or none while it is folded.
    right: await page.evaluate(() => document.querySelector("[data-room-panel]")?.getAttribute("data-room-panel") ?? null),
  };
}

test("typing in the conversation keeps the keyboard, a syllable being composed, the caret and the scroll while a thread opens under a message and goes again (contract B5, B21, B22) @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const stack = await startTalk(page, "bot-talk-typing");
  const { engine, daemon } = stack;
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    const room = page.locator('[data-desk-find-scope="room"]');
    await expect(room.locator(`[data-desk-line='${POSTS}']`)).toBeVisible();
    const conversation = Number(await room.getAttribute("data-desk-conversation"));
    expect(conversation).toBeGreaterThan(POSTS);
    const scroll = room.locator("[data-desk-chat-scroll]");
    // The operator reads back up a little, then writes, the last syllable still being composed.
    await scroll.hover();
    await page.mouse.wheel(0, -600);
    await expect.poll(() => scroll.evaluate((element) => element.scrollHeight - element.scrollTop - element.clientHeight)).toBeGreaterThan(300);
    const box = room.locator("[data-desk-composer-input]");
    await box.click();
    await page.keyboard.type("사람들이 제일 ");
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Input.imeSetComposition", { text: "궁", selectionStart: 1, selectionEnd: 1 });
    const before = await held(page, box, scroll);
    expect(before).toMatchObject({ words: "사람들이 제일 궁", focused: true, right: "overview" });

    // A thread opens under the message right above the ones in view, its line coming in there.
    const item = await scroll.evaluate((element) => {
      const top = element.getBoundingClientRect().top;
      const above = [...element.querySelectorAll<HTMLElement>("[data-scroll-anchor]:has([data-desk-line])")].filter((one) => one.getBoundingClientRect().bottom <= top);
      return Number(above.at(-1)!.dataset.scrollAnchor);
    });
    const message = room.locator(`[data-scroll-anchor="${item}"]`);
    const opened = await deskCall(stack, { send: { bot: "hide", start: { conversation, item }, text: "이 질문만 따로 봐 줘", mentions: [], intent: "bot-talk-typing" } });
    const thread = Number(opened.thread);
    // An edited draft first asks whether its lost send arrived. No text or files: the core can only return the
    // thread it made for that intent or refuse the empty message. Neither call may add a line or start another turn.
    const receipt = (intent: string) => deskCall(stack, { send: { bot: "hide", start: { conversation, item }, text: "", mentions: [], intent } });
    expect(await receipt("bot-talk-typing")).toEqual({ thread });
    await expect(receipt("bot-talk-never-sent")).rejects.toThrow(/: message_size$/);
    await expect(message.locator("[data-desk-line]")).toHaveCount(2);
    await expect(message.locator(`[data-desk-line='${thread}']`)).toBeVisible();
    expect(await held(page, box, scroll)).toEqual(before);
    await screenshot(page, "bot-talk-typing-opened");

    // It goes again: its line leaves, and still nothing the operator holds moves.
    await deskCall(stack, { delete: { thread } });
    await expect(room.locator(`[data-desk-line='${thread}']`)).toHaveCount(0);
    expect(await held(page, box, scroll)).toEqual(before);

    // The syllable ends as the input method ends it, and the next one goes on after it: the words are the box's.
    await cdp.send("Input.insertText", { text: "궁" });
    await cdp.detach();
    await page.keyboard.type("금한 게 뭐야?");
    await expect(box).toHaveText("사람들이 제일 궁금한 게 뭐야?");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("a thread pressed on its line opens at the right with the conversation's box dimmed at its size, a message's 스레드 열기 starts one not sent yet, and a narrow window shows one side at a time (drawings 01, 03, 06, 07, 13) @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { engine, daemon } = await startTalk(page, "bot-talk-sides");
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    const room = page.locator('[data-desk-find-scope="room"]');
    const centre = room.locator("[data-desk-composer-input]");
    await expect(centre).toBeFocused();
    await screenshot(page, "bot-talk-01");
    await page.keyboard.type("그리고 영상 길이는 8분 안쪽으로");

    // A line pressed: its thread at the right with the keyboard, the conversation's box whole beside it, dimmed, with its words.
    const line = room.locator(`[data-desk-line='${POSTS}']`);
    await line.locator("[data-desk-line-open]").click();
    const side = page.locator(`[data-hide-bot-thread='${POSTS}']`);
    await expect(side.locator("[data-desk-composer-input]")).toBeFocused();
    await expect(line.locator("[data-desk-line-open]")).toHaveAttribute("aria-current", "true");
    await expect(room.locator("[data-desk-composer-dimmed]")).toHaveCount(1);
    await expect(centre).toHaveText("그리고 영상 길이는 8분 안쪽으로");
    await expect(page.locator("[data-desk-composer-send]")).toHaveCount(2);
    const heights = async () => Promise.all([room, side].map(async (at) => (await at.locator("[data-desk-composer]").boundingBox())?.height));
    const dimmedHeights = await heights();
    await screenshot(page, "bot-talk-03");
    await page.keyboard.type("실제 사례로 가자");

    // The dimmed box pressed off its words: they take the caret at their end, and the thread's box dims, neither box resized.
    await room.locator("[data-desk-composer-to]").click();
    await expect(centre).toBeFocused();
    await page.keyboard.type("!");
    await expect(centre).toHaveText("그리고 영상 길이는 8분 안쪽으로!");
    await expect(side.locator("[data-desk-composer-dimmed] [data-desk-composer-input]")).toHaveText("실제 사례로 가자");
    expect(await heights()).toEqual(dimmedHeights);
    await screenshot(page, "bot-talk-04");

    // 스레드 열기 on a message: an empty new thread at the right; words in it leave a dashed line under the message.
    const message = room.locator("[data-scroll-anchor]").filter({ has: page.locator(`[data-desk-line='${POSTS - 1}']`) });
    await message.hover();
    await message.locator("[data-desk-post-tool='start']").click();
    const start = page.locator("[data-hide-bot-start]");
    await expect(start.locator("[data-desk-composer-input]")).toBeFocused();
    await expect(start.locator("[data-desk-origin-words]")).toContainText(`요청 ${POSTS - 1}`);
    await page.keyboard.type("제목 세 개만 뽑아 줘");
    await expect(message.locator("[data-desk-line-draft] [data-desk-line-words]")).toContainText("제목 세 개만 뽑아 줘");
    await screenshot(page, "bot-talk-07");
    await start.locator("[data-desk-thread-back]").click();
    await expect(start).toHaveCount(0);
    await expect(message.locator("[data-desk-line-draft]")).toBeVisible();

    // A narrow window: the panel stands over the conversation alone, and its ✕ brings the conversation back as it was.
    await line.locator("[data-desk-line-open]").click();
    await page.setViewportSize({ width: 900, height: 900 });
    await expect(side.locator("[data-desk-composer-input]")).toBeVisible();
    await expect(room.locator("[data-desk-composer-frame]")).toHaveCount(0);
    await screenshot(page, "bot-talk-13");
    await expect(page.locator("[data-room-panel-fold]")).toHaveAttribute("data-room-panel-fold", "close");
    await page.locator("[data-room-panel-fold]").click();
    await expect(centre).toHaveText("그리고 영상 길이는 8분 안쪽으로!");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

// Operator report 2026-12-18: a post that starts with a long quote held its quote's head on one line, which widened the
// post past the conversation, so the conversation scrolled sideways and a sideways swipe cut every line's start off. No
// item of a conversation is wider than its column: a quoted post in the bot's conversation and in a thread leaves each
// conversation with nothing to scroll sideways.
test("a post that starts with a long quote stays inside the conversation's column, in the bot's conversation and in a thread @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1200, height: 900 });
  const stack = await startTalk(page, "bot-talk-quote-width");
  const { engine, daemon } = stack;
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    const room = page.locator('[data-desk-find-scope="room"]');
    await expect(room.locator(`[data-desk-line='${POSTS}']`)).toBeVisible();
    const head = "나 세금 때문에 지금 절세할 수 있는 거 올해 것 좀 찾아볼래? 내 사업자 지금 꽤나 소득이 높아서 낮출 수 있는 건 다 하려고 매입도 하나 하려고";
    const quoted = (item: number, words: string) => `> [${head}](#item-${item})\n> ${head}\n\n${words}`;
    await deskCall(stack, { send: { bot: "hide", source: "conversation", text: quoted(1, "이거 다시 봐 줘"), mentions: [], intent: "bot-talk-quote-centre" } });
    await deskCall(stack, { send: { thread: POSTS, text: quoted(1, "이 답도 다시 봐 줘"), mentions: [], intent: "bot-talk-quote-thread" } });
    await expect(room.locator("[data-desk-quote]")).toHaveCount(1);
    await room.locator(`[data-desk-line='${POSTS}'] [data-desk-line-open]`).click();
    const side = page.locator(`[data-hide-bot-thread='${POSTS}']`);
    await expect(side.locator("[data-desk-quote]")).toHaveCount(1);
    const sideways = (scroll: Locator) => scroll.evaluate((element) => element.scrollWidth - element.clientWidth);
    await expect.poll(() => sideways(room.locator("[data-desk-chat-scroll]"))).toBe(0);
    await expect.poll(() => sideways(side.locator("[data-desk-thread-scroll]"))).toBe(0);
    await screenshot(page, "bot-talk-quote-width");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

// Doop 16 and 18 (mission-168): my words stand at the right as a bubble no wider than 72% of the conversation, a message
// past seven lines shows six with 더 보기 and ends unfolded with 접기, measured in the window's own font, its tools float
// over the bubble with 스레드 열기 first, and the line of a thread started from it hangs from the bubble's right.
test("my message is a bubble at the right that folds past seven lines, its tools over it and its thread's line hanging from its right @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1200, height: 900 });
  const stack = await startTalk(page, "bot-talk-bubbles");
  const { engine, daemon } = stack;
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    const room = page.locator('[data-desk-find-scope="room"]');
    await expect(room.locator(`[data-desk-line='${POSTS}']`)).toBeVisible();
    // Its first line alone is wider than the column, so the bubble meets its 72% cap and wraps there.
    const head = "다음 영상 구성 정리해 줘. 아래가 지금까지 정한 거야. 처음 10초는 알림 온 폰 화면으로 시작하고, 본론은 6분 안쪽으로, 자동화 하나 만드는 걸 처음부터 끝까지 보여 준다.";
    const plan = [head, ...Array.from({ length: 12 }, (_, at) => `${at + 1}. 구성 ${at + 1}번째 줄`)].join("\n");
    await deskCall(stack, { send: { bot: "hide", source: "conversation", text: plan, mentions: [], intent: "bot-talk-bubbles" } });
    const column = (await room.locator("[data-desk-chat]").first().boundingBox())!;
    const long = room.locator("[data-desk-message-mine]").filter({ hasText: "12. 구성" });
    const bubble = long.locator("[data-desk-user-words='mine']");
    await expect(bubble).toBeVisible();
    const box = (await bubble.boundingBox())!;
    // The column's messages stand inside its 16 px insets; the bubble reaches 72% of that width and no further.
    expect(box.width).toBeLessThanOrEqual((column.width - 32) * 0.72 + 1);
    expect(box.width).toBeGreaterThan((column.width - 32) * 0.6);
    expect(Math.abs(column.x + column.width - (box.x + box.width) - 16)).toBeLessThanOrEqual(2);
    // Six lines show, the seventh is cut off under the fade; unfolded every line stands, and 접기 folds it again.
    const fold = long.locator("[data-folded-words]");
    await expect(fold).toHaveAttribute("data-folded-words", "folded");
    await expect(long.getByText("1. 구성 1번째 줄")).toBeInViewport();
    const lines = await bubble.evaluate((words) => {
      const shown = words.querySelector("[data-folded-words] > div")!.getBoundingClientRect().height;
      return shown / Number.parseFloat(getComputedStyle(words).lineHeight);
    });
    expect(Math.round(lines)).toBe(6);
    await long.locator("[data-folded-words-toggle='more']").click();
    await expect(fold).toHaveAttribute("data-folded-words", "open");
    await expect(long.locator("[data-folded-words-toggle='less']")).toBeVisible();
    await long.locator("[data-folded-words-toggle='less']").click();
    await expect(fold).toHaveAttribute("data-folded-words", "folded");

    // The last post Hide kept, with its thread: the tools stand over its bubble, 스레드 열기 first, and the line hangs from its right.
    const first = room.locator("[data-desk-message-mine]").filter({ has: page.locator(`[data-desk-line='${POSTS}']`) });
    await first.scrollIntoViewIfNeeded();
    await first.locator("[data-desk-user-words='mine']").hover();
    const tools = first.locator("[data-desk-post-tools='bubble']");
    await expect(tools).toBeVisible();
    await expect(tools.locator("[data-desk-post-tool]").first()).toHaveAttribute("data-desk-post-tool", "start");
    const line = first.locator(`[data-desk-line='${POSTS}']`);
    await expect(line).toHaveAttribute("data-desk-line-side", "right");
    // One read of the three, since the conversation moves as the bot answers.
    const at = await first.evaluate((message) => {
      const box = (selector: string) => message.querySelector(selector)!.getBoundingClientRect();
      const words = box("[data-desk-user-words='mine']");
      const over = box("[data-desk-post-tools='bubble']");
      const hung = box("[data-desk-line]");
      return { toolsAbove: words.top - over.bottom, toolsRight: over.right - words.right, lineRight: hung.right - words.right, lineBelow: hung.top - words.bottom };
    });
    expect(at.toolsAbove).toBeGreaterThanOrEqual(-1);
    expect(Math.abs(at.toolsRight)).toBeLessThanOrEqual(2);
    expect(Math.abs(at.lineRight)).toBeLessThanOrEqual(2);
    expect(at.lineBelow).toBeGreaterThanOrEqual(-1);
    await screenshot(page, "bot-talk-bubbles");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

// Operator report 2026-12-18: the send button's hint, its two ways to send on one line, was a bare 16 px bubble whose
// words spilled out over the conversation's edge and the right side, since `max-w-none` is a cap of 0 here. The bubble
// holds its words whole, so each way stands on the bubble's own background.
test("the send button's hint holds both ways to send inside its bubble @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const stack = await startTalk(page, "bot-talk-send-hint");
  const { engine, daemon } = stack;
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    const room = page.locator('[data-desk-find-scope="room"]');
    await room.locator("[data-desk-composer-input]").click();
    await page.keyboard.type("세금 관련해서 알아볼래?");
    await room.locator("[data-desk-composer-send]").hover();
    const ways = page.locator("[data-desk-composer-ways]");
    await expect(ways).toBeAttached();
    const fits = () => ways.evaluate((words) => {
      const bubble = words.closest("[data-slot=tooltip-content]")!.getBoundingClientRect();
      const drawn = words.getBoundingClientRect();
      return drawn.width > 0 && drawn.left >= bubble.left && drawn.right <= bubble.right;
    });
    await expect.poll(fits).toBe(true);
    await screenshot(page, "bot-talk-send-hint");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

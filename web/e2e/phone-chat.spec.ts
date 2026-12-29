// A session's conversation and a bot's as one chat app on the built phone page, against a fake computer behind the relay
// (docs/ui-behavior/phone-app.md, The phone app; mission-184): the head in two lines with the rest under its title, my words at the right in both,
// the way back to the end, `확인할 것` and the cards over the box on one line until they are pressed, and nothing that moves when a message
// comes while older ones are read.

import { expect, type Locator, type Page } from "@playwright/test";
import { atRest, fromEnd, pairRelay, relayTest as test, saying } from "./phone-relay-fixture";
import { unchangedForFrames } from "./wait";
import { screenshot } from "./wire";
import { openHead } from "./phone-head";

const PHONE = { width: 393, height: 852 };
test.use({ viewport: PHONE, deviceScaleFactor: 2, locale: "ko-KR", hasTouch: true, isMobile: true });

/** Forty messages in turn, mine odd, which fill several screens. */
const spoken = () => Array.from({ length: 40 }, (_, index) => ({
  id: index + 1, who: index % 2 === 0 ? ("you" as const) : ("agent" as const), truncated: false, at_ms: Date.now() - (60 - index) * 60_000,
  text: index % 2 === 0 ? `${index + 1}번째 부탁이에요.` : `${index + 1}번째 답이에요. 살펴보고 고친 다음 테스트까지 돌려 봤어요. 바뀐 동작은 없어요.`,
}));

const box = async (part: Locator) => (await part.boundingBox())!;

/** Opens a screen from its row and waits until it has slid in, so what is measured on it stands in its place. */
async function enter(page: Page, row: string) {
  await page.locator(row).first().tap();
  await atRest(page);
}

/** A finger pulls the conversation down by `by`, back to older messages: what the reader does, not a move of the page's own. */
async function readUp(scroller: Locator, by: number) {
  await scroller.evaluate((element, distance) => {
    element.dispatchEvent(new WheelEvent("wheel", { deltaY: -distance, bubbles: true }));
    element.scrollTop -= distance;
  }, by);
  await expect.poll(() => fromEnd(scroller)).toBeGreaterThan(300);
}

/** The way back to the end shows once the end is out of sight, takes the reader there, and goes. */
async function comesBack(page: Page, scroller: Locator) {
  const down = page.locator("[data-thread-latest]");
  await expect(down).toBeVisible();
  const at = await box(down);
  expect([at.width, at.height]).toEqual([44, 44]);
  await down.tap();
  // At once: nothing scrolls past on the way (operator, 2026-12-28).
  expect(await fromEnd(scroller)).toBe(0);
  await expect(down).toHaveCount(0);
}

test("a session's head is two lines with the way to its terminal at its right and the rest under its title, and its talk reads as a chat (c1)", async ({ page, relay }) => {
  relay.state.conductor = relay.state.missionAsk = true;
  relay.state.spoken = spoken();
  await pairRelay(page, relay);
  await enter(page, '[data-phone-agent$="|pane-one"]');
  const head = page.locator("[data-phone-detail] header");
  const [title, line, terminal] = [head.locator("[data-phone-head-title]"), head.locator("[data-phone-head-line]"), head.locator('[data-phone-view="terminal"]')];
  await expect(line).toContainText("내 차례");
  expect((await box(terminal)).x).toBeGreaterThan((await box(title)).x + (await box(title)).width);
  // Two lines and their room, whatever the agent belongs to.
  expect((await box(head)).height).toBeLessThan(90);
  expect((await box(line)).height).toBeLessThan(28);
  await screenshot(page, "phone-chat-session");

  // My words stand at the right, 16 px from the edge, and the agent's at the left, as a bot's conversation has them.
  const mine = await box(page.locator('[data-desk-message="me"] [data-desk-thread-words]').last());
  const answer = await box(page.locator('[data-desk-message="agent"] [data-desk-thread-line="agent"]').last());
  expect([Math.round(PHONE.width - mine.x - mine.width), mine.x > PHONE.width * 0.28, answer.x < 20]).toEqual([16, true, true]);

  await terminal.tap();
  await expect(page.locator("[data-phone-scrollback]")).toBeVisible();
  await head.locator('[data-phone-view="conversation"]').tap();
  await expect(page.locator("[data-phone-conversation]")).toBeVisible();

  const sheet = await openHead(page);
  await expect(sheet.locator('[data-phone-head-mission="mission-one"]')).toBeVisible();
  await screenshot(page, "phone-chat-session-head");
});

test("a message that comes under a finger moves neither the words under it nor the scroll, and stands at the end once the finger left", async ({ page, relay }) => {
  relay.state.spoken = spoken();
  await pairRelay(page, relay);
  await enter(page, '[data-phone-agent$="|pane-one"]');
  const scroller = page.locator("[data-desk-thread-conversation]");
  await expect(saying(page, "40번째 답이에요.")).toBeInViewport();
  const input = await page.context().newCDPSession(page);
  const touch = (type: "touchStart" | "touchMove" | "touchEnd", y?: number) => input.send("Input.dispatchTouchEvent", { type, touchPoints: y === undefined ? [] : [{ x: 200, y, id: 0 }] });
  await touch("touchStart", 300);
  for (let y = 320; y <= 600; y += 20) await touch("touchMove", y);
  await expect.poll(() => fromEnd(scroller)).toBeGreaterThan(200);
  // The finger holds still, and the page has caught up with it.
  await unchangedForFrames(page, () => fromEnd(scroller));
  const words = saying(page, "36번째 답이에요.");
  const [stood, scrolled] = [(await box(words)).y, await fromEnd(scroller)];
  await relay.tell({ type: "conversation", device_id: "test-device", pane_id: "pane-one", state: "ok", mode: "append", before: null, messages: [{ id: 41, who: "you", text: "41번째 부탁이에요.", truncated: false, at_ms: Date.now() }] } as never);
  await expect(saying(page, "41번째 부탁이에요.")).toBeAttached();
  await expect.poll(async () => Math.abs((await box(words)).y - stood)).toBeLessThan(1);
  expect(await fromEnd(scroller)).toBe(scrolled);
  await touch("touchEnd");
  // The scroll at rest, what came joins it and the words read stand where they stood.
  await expect.poll(() => fromEnd(scroller)).toBeGreaterThan(scrolled + 40);
  await expect.poll(async () => Math.abs((await box(words)).y - stood)).toBeLessThan(1);
  await comesBack(page, scroller);
  await expect(saying(page, "41번째 부탁이에요.")).toBeInViewport({ ratio: 1 });
});

test("reading further up a session keeps its place as a message comes, and one press goes back to the end (c2)", async ({ page, relay }) => {
  relay.state.spoken = spoken();
  await pairRelay(page, relay);
  await enter(page, '[data-phone-agent$="|pane-one"]');
  const scroller = page.locator("[data-desk-thread-conversation]");
  await expect(saying(page, "40번째 답이에요.")).toBeInViewport();
  await expect(page.locator("[data-thread-latest]")).toHaveCount(0);
  await readUp(scroller, 900);
  await expect(page.locator("[data-thread-latest]")).toBeVisible();
  const read = scroller.locator("[data-thread-row]").filter({ hasText: "번째 답이에요" }).nth(1);
  const [words, before] = [await read.textContent(), await box(read)];
  await relay.tell({ type: "conversation", device_id: "test-device", pane_id: "pane-one", state: "ok", mode: "append", before: null, messages: [{ id: 41, who: "agent", text: "41번째 답이에요. 방금 왔어요.", truncated: false, at_ms: Date.now() }] } as never);
  await expect.poll(() => scroller.evaluate((element) => element.scrollHeight)).toBeGreaterThan(0);
  await expect(page.locator("[data-phone-conversation]")).toHaveAttribute("data-phone-conversation", "41");
  // Within the half pixel a browser rounds a scroll to.
  await expect.poll(async () => Math.abs((await box(scroller.locator("[data-thread-row]").filter({ hasText: words! }))).y - before.y)).toBeLessThan(1);
  await screenshot(page, "phone-chat-reading-up");
  await comesBack(page, scroller);
  await expect(saying(page, "41번째 답이에요.")).toBeInViewport();
});

/** Waits until nothing that stands over the box still moves. */
const still = (page: Page) => page.waitForFunction(() => { const place = [...document.querySelectorAll("[data-phone-over-box]")].at(-1)!; return place.getAnimations({ subtree: true }).every((one) => (one.effect?.getComputedTiming().iterations ?? 1) === Infinity); });

// What a component test cannot see: the room the lines take, the talk held at its end while they move, and the browser's focus.
test("a session's cards are one line with the talk at its end over them, with the keyboard or without, a press opens them and keeps the keyboard, and they stay open as it goes (D2)", async ({ page, relay }) => {
  relay.state.spoken = spoken();
  relay.state.tray = relay.state.answer = true;
  await pairRelay(page, relay);
  await enter(page, '[data-phone-agent$="|pane-one"]');
  const [last, tray, field] = [saying(page, "40번째 답이에요."), page.locator("[data-phone-over-box] [data-desk-thread-asks]"), page.locator("[data-phone-reply]")];
  await expect(tray).toBeVisible();
  await expect(last).toBeInViewport();
  expect((await box(tray)).height).toBeLessThanOrEqual(46);
  await expect(tray.locator("[data-tray-folded-ask]")).toContainText("릴리즈 노트에 새 단축키도 넣을까요?");
  await screenshot(page, "phone-chat-session-folded");
  await field.tap();
  await page.setViewportSize({ width: PHONE.width, height: 480 });
  await still(page);
  expect((await box(tray)).height).toBeLessThanOrEqual(46);
  for (const part of [last, tray, field]) await expect(part).toBeInViewport({ ratio: 1 });
  await screenshot(page, "phone-chat-session-keyboard");

  await tray.locator("[data-tray-unfold]").tap();
  await still(page);
  const whole = (await box(tray)).height;
  expect(whole).toBeGreaterThan(46);
  await expect(field).toBeFocused();
  await expect(last).toBeInViewport();
  // Back to the words, it folds; opened again, the keyboard going leaves it open, the talk at its end.
  await field.tap();
  await still(page);
  expect((await box(tray)).height).toBeLessThanOrEqual(46);
  await tray.locator("[data-tray-unfold]").tap();
  await field.evaluate((element: HTMLElement) => element.blur());
  await page.setViewportSize(PHONE);
  await still(page);
  // With the room the keyboard had, all of it shows.
  expect((await box(tray)).height).toBeGreaterThanOrEqual(whole);
  await expect(last).toBeInViewport({ ratio: 1 });
  await screenshot(page, "phone-chat-session-open");
});

test("a bot's 확인할 것 is one line until it is pressed, with the keyboard or without, the talk at its end over it (c2, D2)", async ({ page, relay }) => {
  relay.state.bots = relay.state.botRoom = relay.state.botTalk = relay.state.askFold = relay.state.checks = true;
  relay.state.interfaceLanguage = "ko";
  await pairRelay(page, relay);
  await enter(page, '[data-phone-bot="hide"] button');
  const scroller = page.locator('[data-phone-bot-room="hide"] > div.overflow-auto');
  const [last, checks, line, field] = [page.locator('[data-desk-message-hold="29"]').first(), page.locator("[data-desk-checks]"), page.locator("[data-desk-checks] [data-tray-unfold]"), page.locator('[data-phone-bot-input="bot:hide"]')];
  await expect(last).toBeInViewport();
  await expect(checks.locator("[data-tray-folded-ask]")).toContainText("다크 모드도 찍을까요?");
  expect((await box(checks)).height).toBeLessThanOrEqual(46);
  await screenshot(page, "phone-chat-bot-folded");

  // The talk goes with the list as it opens, its last line over it.
  await line.tap();
  await expect(page.locator("[data-desk-checks-head]")).toHaveAttribute("aria-label", "확인할 것 4");
  await expect(page.locator("[data-desk-check-question]")).toHaveText("다크 모드도 찍을까요?");
  await page.waitForFunction(() => document.querySelector("[data-desk-checks-list]")!.getAnimations().length === 0);
  await expect(last).toBeInViewport({ ratio: 1 });
  await screenshot(page, "phone-chat-bot-open");
  expect((await box(checks)).height).toBeLessThan(PHONE.height * 0.4);
  // Back to the words it is one line again, and stays so under the keyboard and after it.
  await field.tap();
  await page.setViewportSize({ width: PHONE.width, height: 480 });
  await still(page);
  expect((await box(checks)).height).toBeLessThanOrEqual(46);
  await expect(checks).toContainText("다크 모드도 찍을까요?");
  for (const part of [last, field]) await expect(part).toBeInViewport({ ratio: 1 });
  await screenshot(page, "phone-chat-bot-keyboard");

  await field.evaluate((element: HTMLElement) => element.blur());
  await page.setViewportSize(PHONE);
  await still(page);
  expect((await box(checks)).height).toBeLessThanOrEqual(46);
  await line.tap();
  await expect(page.locator("[data-desk-check-question]")).toBeVisible();
  await page.locator("[data-desk-checks-head]").tap();
  await expect(page.locator("[data-desk-checks-list]")).toHaveCount(0);
  await readUp(scroller, 900);
  await comesBack(page, scroller);
  await expect(last).toBeInViewport();
});

const LONG = Array.from({ length: 6 }, (_, at) => `${at + 1}줄째 답이에요`).join("\n");

// The keyboard and a long answer leave little: what stands over the box gives way first, and the talk keeps its last line in view.
// Reviewed at 480 px with the list open, where two lines of an answer had left no talk at all.
for (const width of [393, 360]) {
  test(`at ${width} by 480 a long answer shrinks what stands over a bot's box, never the talk to nothing (c3)`, async ({ page, relay }) => {
    relay.state.bots = relay.state.botRoom = relay.state.botTalk = relay.state.askFold = relay.state.checks = true;
    relay.state.interfaceLanguage = "ko";
    await page.setViewportSize({ width, height: PHONE.height });
    await pairRelay(page, relay);
    await enter(page, '[data-phone-bot="hide"] button');
    const scroller = page.locator('[data-phone-bot-room="hide"] > div.overflow-auto');
    const [last, checks, field, bar, write] = [page.locator('[data-desk-message-hold="29"] p, [data-desk-message-hold="29"] .cm-line').last(), page.locator("[data-desk-checks]"), page.locator('[data-phone-bot-input="bot:hide"]'), page.locator('[data-phone-bot-box="bot:hide"] [data-desk-agent-bar]'), page.locator('[data-desk-check-act="write"]')];
    await page.setViewportSize({ width, height: 480 });
    await field.tap();
    await page.locator("[data-tray-unfold]").tap();
    for (const words of ["한 줄", LONG]) {
      await field.fill(words);
      await expect.poll(async () => (await box(scroller)).height).toBeGreaterThanOrEqual(140);
      expect((await box(checks)).height).toBeGreaterThanOrEqual(44);
      for (const part of [last, bar]) await expect(part).toBeInViewport({ ratio: 1 });
    }
    await screenshot(page, `phone-chat-480-long-${width}`);

    // Answering a question puts it over the words under the same press's cursor, and the list goes back to its one line for them.
    await field.fill("");
    await write.scrollIntoViewIfNeeded();
    await write.tap();
    await expect(page.locator("[data-desk-checks-list]")).toHaveCount(0);
    await expect(field).toBeFocused();
    await field.fill(LONG);
    for (const part of [last, bar]) await expect(part).toBeInViewport({ ratio: 1 });
    await screenshot(page, `phone-chat-480-answering-${width}`);

    // A reader further up stays where they read as the list opens, an answer starts and the words grow.
    await field.fill("");
    await page.locator("[data-tray-unfold]").tap();
    await readUp(scroller, 700);
    const place = () => scroller.evaluate((element) => {
      const top = element.getBoundingClientRect().top;
      return Math.round([...element.querySelectorAll("[data-scroll-anchor]")].map((row) => row.getBoundingClientRect()).find((row) => row.bottom > top)!.top - top);
    });
    // The list has opened and the scroll is at rest.
    await unchangedForFrames(page, place);
    const read = await place();
    await write.scrollIntoViewIfNeeded();
    await write.tap();
    await field.fill(LONG);
    await expect.poll(async () => Math.abs((await place()) - read)).toBeLessThanOrEqual(1);
  });

  test(`at ${width} by 480 a long answer to a session's or a thread's question keeps the last line and the box in view (c3)`, async ({ page, relay }) => {
    relay.state.spoken = spoken();
    relay.state.tray = relay.state.answer = true;
    relay.state.bots = relay.state.botRoom = true;
    await page.setViewportSize({ width, height: PHONE.height });
    await pairRelay(page, relay);
    await enter(page, '[data-phone-agent$="|pane-one"]');
    const answer = page.locator("[data-desk-thread-ask-answer]");
    const written = async (last: Locator, field: Locator, foot: Locator) => {
      await page.setViewportSize({ width, height: 480 });
      await answer.tap();
      await expect(field).toBeFocused();
      await field.fill(LONG);
      for (const part of [last, foot]) await expect(part).toBeInViewport({ ratio: 1 });
      await page.setViewportSize({ width, height: PHONE.height });
    };
    await written(saying(page, "40번째 답이에요."), page.locator("[data-phone-reply]"), page.locator("[data-phone-send]"));
    await page.locator('[data-phone-back="true"]').tap();
    await enter(page, '[data-phone-bot="hide"] button');
    await page.locator('[data-phone-bot-room="hide"] [data-desk-line="42"] [data-desk-line-open]').tap();
    await written(page.getByText("끝나면 여기 알려 드릴게요."), page.locator('[data-phone-bot-input="thread:42"]'), page.locator('[data-phone-bot-box="thread:42"] [data-desk-agent-bar]'));
  });
}

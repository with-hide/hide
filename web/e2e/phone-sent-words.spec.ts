// Words sent from the phone over a link a second there and back (docs/ui-behavior/phone-app/reply.md, Words on their way;
// mission-186), on the built phone page against a fake computer behind the relay, watched frame by frame: they stand in the
// conversation at the press, and the computer's own record takes their place with none missing, none twice and nothing moved.

import { expect, type Page } from "@playwright/test";
import { atRest, pairRelay, relayTest as test, saying } from "./phone-relay-fixture";
import { screenshot } from "./wire";

test.use({ viewport: { width: 393, height: 852 }, deviceScaleFactor: 2, locale: "ko-KR", hasTouch: true, isMobile: true });

const ONE_WAY_MS = 500;
type Frame = { at: number; field: string; words: { left: number; top: number; right: number; bottom: number; ring: string | null }[] };

/**
 * Records every frame from now on as it was painted: what `field` holds and where the messages that say `words` stand. The press is
 * time 0. A look that finds the page changed since its frame began sees a page not painted yet, and is left out.
 */
const watch = (page: Page, field: string, words: string) => page.evaluate(([input, said]) => {
  const frames: Frame[] = [];
  let pressed = Number.NaN;
  document.addEventListener("submit", () => { pressed = performance.now(); }, { capture: true, once: true });
  const messages = () => [...document.querySelectorAll<HTMLElement>("[data-desk-thread-words], [data-desk-user-words]")].filter((one) => one.textContent === said);
  const ring = (one: HTMLElement) => one.closest('[data-desk-thread-line="user"], [data-desk-item="user"]')!.querySelector<HTMLElement>("[data-sending]")?.dataset.sending ?? null;
  const drawn = () => JSON.stringify([document.querySelector<HTMLTextAreaElement>(input!)!.value, messages().map(ring)]);
  const { port1: painted, port2: frame } = new MessageChannel();
  painted.onmessage = ({ data }) => {
    if (data === drawn()) frames.push({ at: performance.now() - pressed, field: document.querySelector<HTMLTextAreaElement>(input!)!.value, words: messages().map((one) => {
      const { left, top, right, bottom } = one.getBoundingClientRect();
      return { left, top, right, bottom, ring: ring(one) };
    }) });
    next();
  };
  const next = () => requestAnimationFrame(() => frame.postMessage(drawn()));
  next();
  Object.assign(window, { sentFrames: frames });
}, [field, words]);
const frames = (page: Page) => page.evaluate(() => (window as unknown as { sentFrames: Frame[] }).sentFrames.filter((one) => one.at >= 0));

/** The whole of one message's way: at the press, taken, and shown by the computer. */
async function followed(page: Page, field: string, words: string, taken: () => Promise<unknown>): Promise<void> {
  await page.locator(field).fill(words);
  await watch(page, field, words);
  await page.locator(field).evaluate((element) => (element as HTMLTextAreaElement).form!.requestSubmit());
  await taken();
  // The computer's own stands for a dozen frames, so one that moves late is seen too.
  const own = async () => { const seen = await frames(page); return seen.length - seen.findLastIndex(({ words: held }) => held.length !== 1 || held[0]!.ring !== null) - 1; };
  await expect.poll(own).toBeGreaterThan(12);
  const all = await frames(page);
  const first = all.findIndex((one) => one.field === "" && one.words.length === 1);
  expect(all[first]!.at).toBeLessThan(100);
  const after = all.slice(first);
  expect(new Set(after.map((one) => one.words.length))).toEqual(new Set([1]));
  expect(new Set(after.map((one) => one.field))).toEqual(new Set([""]));
  // On its way, taken, and the computer's own, in that order, none of it moved.
  const seen = after.map(({ words: [one] }) => `${one!.ring} ${[one!.left, one!.top, one!.right, one!.bottom].map(Math.round).join(" ")}`);
  const place = seen.at(-1)!.replace("null ", "");
  expect(seen.filter((one, at) => one !== seen[at - 1])).toEqual([`true ${place}`, `false ${place}`, `null ${place}`]);
}

const LONG = "좋아요, 간단한 쪽으로 해 주세요. 끝나면 테스트까지 돌려 보고 PR도 올려 주면 좋겠어요.";

// Only a browser lays out the preview beside the arrow, sending ring and paused actions at the phone's text size.
test("a long reply leaves the folded queue and its controls on one line on a narrow phone", async ({ page, relay }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  relay.state.interfaceLanguage = "ko";
  relay.state.answer = relay.state.queue = true;
  // Leave the reply unacknowledged so the sending ring stays up until the queue frame.
  relay.state.onReply = async () => undefined;
  await pairRelay(page, relay);
  await page.locator('[data-phone-agent$="|pane-one"]').first().tap();
  await atRest(page);
  const line = (id: number, text: string) => ({ id, text, files: [], sending: false });
  const frame = { type: "queue", device_id: "test-device", pane_id: "pane-one" } as const;
  const first = line(1, LONG);
  await relay.tell({ ...frame, queue: { state: "waiting", lines: [first], max: 8, full: false } });
  const queue = page.locator("[data-phone-queue]");
  const fold = queue.locator("[data-phone-queue-fold]");
  await expect(fold).toHaveAttribute("aria-expanded", "false");
  const words = "다음단계도확인해주세요".repeat(12);
  await page.locator("[data-phone-reply]").fill(words);
  await page.locator("[data-phone-send]").tap();
  await expect(fold).toHaveAccessibleName(new RegExp(words));
  await expect(fold.locator("svg")).toBeInViewport({ ratio: 1 });
  await expect(queue.getByRole("img", { name: "보내는 중" })).toBeInViewport({ ratio: 1 });
  const fits = () => queue.evaluate((box) => box.scrollWidth <= box.clientWidth && box.clientHeight === 44);
  expect(await fits()).toBe(true);
  expect(await fold.getByText(words).evaluate((preview) => preview.scrollWidth > preview.clientWidth && getComputedStyle(preview).textOverflow === "ellipsis")).toBe(true);

  await expect.poll(() => relay.appliedInputs).toEqual([words]);
  await relay.tell({ ...frame, queue: { state: "paused", lines: [first, line(2, words)], max: 8, full: false } });
  await expect(queue.getByRole("button", { name: "모두 지우기" })).toBeInViewport({ ratio: 1 });
  await expect(queue.getByRole("button", { name: "이어 보내기" })).toBeInViewport({ ratio: 1 });
  expect(await fits()).toBe(true);
  expect(await fold.getByText(/^멈춤.*2$/).evaluate((head) => head.scrollWidth <= head.clientWidth)).toBe(true);
  await fold.tap();
  await expect(fold).toHaveAttribute("aria-expanded", "true");
  await expect(queue.locator('[data-phone-queue-line="2"]')).toContainText(words);
});

test("words to an agent stand in its conversation at the press and the record takes their place (c1)", async ({ page, relay }) => {
  const spoken = Array.from({ length: 24 }, (_, at) => ({ id: at + 1, who: at % 2 === 0 ? ("you" as const) : ("agent" as const), text: `${at + 1}번째 말이에요. 조금 길게 적어 두 줄이 되게 해요.`, truncated: false, at_ms: Date.now() - (60 - at) * 60_000 }));
  relay.state.spoken = spoken;
  relay.state.answer = true;
  const record = (text: string) => ({ type: "conversation" as const, device_id: "test-device", pane_id: "pane-one", state: "ok" as const, mode: "append" as const, messages: [{ id: 30, who: "you" as const, text, truncated: false, at_ms: Date.now() }], before: null });
  relay.state.onReply = async (reply, say) => {
    await say({ type: "input_result", request_id: reply.request_id, ok: true, reason: null });
    setTimeout(() => void say(record(reply.text)), 300);
  };
  await pairRelay(page, relay);
  await page.locator('[data-phone-agent$="|pane-one"]').first().tap();
  await atRest(page);
  await expect(saying(page, "24번째 말이에요.")).toBeInViewport();
  relay.state.linkMs = ONE_WAY_MS;
  await followed(page, "[data-phone-reply]", LONG, async () => {
    await expect(page.locator('[data-sending="true"]')).toBeVisible();
    await screenshot(page, "phone-sent-words-session");
  });
});

test("words to a bot stand in its conversation at the press and its page takes their place (c1)", async ({ page, relay }) => {
  relay.state.bots = relay.state.botRoom = relay.state.botTalk = true;
  await pairRelay(page, relay);
  await page.locator('[data-phone-bot="hide"] button').first().tap();
  await atRest(page);
  await expect(page.locator('[data-desk-message-hold="29"]').first()).toBeInViewport();
  relay.state.linkMs = ONE_WAY_MS;
  await followed(page, '[data-phone-bot-input="bot:hide"]', LONG, async () => {
    await expect(page.locator('[data-sending="true"]')).toBeVisible();
    await screenshot(page, "phone-sent-words-bot");
  });
});

test("a new thread's first words stay where they stood as the thread is made and its page is read (c1)", async ({ page, relay }) => {
  relay.state.bots = relay.state.botRoom = relay.state.botTalk = true;
  await pairRelay(page, relay);
  await page.locator('[data-phone-bot="hide"] button').first().tap();
  await atRest(page);
  await page.evaluate(() => {
    for (const type of ["pointerdown", "contextmenu", "touchend"]) document.querySelector('[data-desk-message-hold="29"]')!.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true }));
  });
  await page.locator('[data-phone-message-action="start"]').tap();
  await atRest(page);
  await expect(page.locator("[data-phone-bot-start]")).toBeVisible();
  relay.state.linkMs = ONE_WAY_MS;
  // The box goes with its words from the new thread's page to the one made.
  await followed(page, '[data-phone-bot-input="start:40:29"], [data-phone-bot-input="thread:50"]', LONG, () => expect(page.locator('[data-sending="true"]')).toBeVisible());
  await expect(page.locator('[data-phone-bot-thread="50"]')).toBeVisible();
});

for (const [who, row, field] of [["an agent's", '[data-phone-agent$="|pane-one"]', "[data-phone-reply]"], ["a bot's", '[data-phone-bot="hide"] button', '[data-phone-bot-input="bot:hide"]']] as const) {
  test(`words said while ${who} conversation is still read stand where its end will be (c1)`, async ({ page, relay }) => {
    relay.state.bots = relay.state.botRoom = relay.state.botTalk = relay.state.answer = true;
    relay.state.spoken = Array.from({ length: 24 }, (_, at) => ({ id: at + 1, who: at % 2 === 0 ? ("you" as const) : ("agent" as const), text: `${at + 1}번째 말이에요.`, truncated: false, at_ms: Date.now() - (60 - at) * 60_000 }));
    // The words are never shown by the record here: what moves is only the page coming in over them.
    relay.state.onReply = (reply, say) => say({ type: "input_result", request_id: reply.request_id, ok: true, reason: null });
    await pairRelay(page, relay);
    relay.state.linkMs = ONE_WAY_MS;
    await page.locator(row).first().tap();
    await atRest(page);
    await page.locator(field).fill(LONG);
    await watch(page, field, LONG);
    await page.locator(field).evaluate((element) => (element as HTMLTextAreaElement).form!.requestSubmit());
    await expect(page.locator('[data-sending="true"]')).toBeVisible();
    await expect(saying(page, who === "a bot's" ? "29번째 답이에요." : "24번째 말이에요.")).toBeInViewport();
    const seen = (await frames(page)).filter((one) => one.field === "" && one.words.length === 1);
    expect(seen.length).toBeGreaterThan(5);
    // The heights over it may end on half a pixel, which a list scrolls by whole ones.
    const tops = seen.map((one) => one.words[0]!.top);
    expect(Math.max(...tops) - Math.min(...tops)).toBeLessThan(1);
  });
}

test("three messages sent quickly reach the computer in their order, and one it refuses comes back before what was written since (c2)", async ({ page, relay }) => {
  relay.state.answer = true;
  await pairRelay(page, relay);
  await page.locator('[data-phone-agent$="|pane-one"]').first().tap();
  await atRest(page);
  const field = page.locator("[data-phone-reply]");
  relay.state.linkMs = 150;
  for (const words of ["하나", "둘", "셋"]) {
    await field.fill(words);
    await page.locator("[data-phone-send]").tap();
  }
  await expect.poll(() => relay.appliedInputs).toEqual(["하나", "둘", "셋"]);
  await expect(page.locator('[data-sending="true"]')).toHaveCount(0);
  relay.state.onReply = (reply, say) => say({ type: "input_result", request_id: reply.request_id, ok: false, reason: "asleep" });
  await field.fill("넷");
  await page.locator("[data-phone-send]").tap();
  await field.fill("쓰던 말");
  await expect(page.locator("[data-phone-input-error]")).toBeVisible();
  await expect(field).toHaveValue("넷\n쓰던 말");
  await expect(page.locator("[data-desk-thread-words]", { hasText: "넷" })).toHaveCount(0);
});

test("a message put in a bot's waiting line brings a reader further up back to the end, where it stands (c3)", async ({ page, relay }) => {
  relay.state.bots = relay.state.botRoom = relay.state.botTalk = true;
  await pairRelay(page, relay);
  await page.locator('[data-phone-bot="hide"] button').first().tap();
  await atRest(page);
  const [field, scroller] = [page.locator('[data-phone-bot-input="bot:hide"]'), page.locator('[data-phone-bot-room="hide"] > div.overflow-auto')];
  relay.state.linkMs = ONE_WAY_MS;
  await field.fill("먼저 이거요");
  await page.locator("[data-phone-bot-send]").tap();
  await scroller.evaluate((element) => {
    element.dispatchEvent(new WheelEvent("wheel", { deltaY: -900, bubbles: true }));
    element.scrollTop -= 900;
  });
  await expect(page.locator("[data-desk-user-words]", { hasText: "먼저 이거요" })).not.toBeInViewport();
  await field.fill("다음은 이거요");
  await page.locator("[data-phone-bot-send]").tap();
  await expect(page.locator("[data-phone-bot-queued-sent]")).toBeInViewport({ ratio: 1 });
});

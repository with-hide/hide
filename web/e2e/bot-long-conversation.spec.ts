import { expect, test, type Locator, type Page } from "@playwright/test";
import { startRooms, threadOf, type Stack, type ThreadFiles } from "./hide-bot-stack";

// A long Hide Bot conversation draws only the messages near its viewport, as a session's conversation does (mission-180
// bot-visible, issue 3101): what the operator reads, selects, unfolds or goes to must not tell. Chromium lays the messages
// out here, so their heights are the real ones: replies of every length with code, a post that folds, a post that quotes.
// The thread is written into the stack's state before it starts, as the core keeps it; no Hide Bot agent runs.

const LAST = 240;
/** The page's post the last one quotes, far above the view, and the one that folds, right above the last. */
const QUOTED = 156;
const FOLDED = LAST - 2;

const words = (id: number) => [
  ...Array.from({ length: 1 + (id % 5) }, (_, line) => `${id}번 답의 ${line + 1}번째 줄: \`reader.rs\`의 세션과 미션을 **정리해서** 알려 드려요.`),
  ...(id % 3 === 0 ? ["```rust\nfn next(&mut self) -> Option<Page> {\n    self.pages.pop_front()\n}\n```"] : []),
].join("\n\n");

/** Thread 1: its first post is item 1, a post at every even item and a reply at every odd one. */
function files(): ThreadFiles {
  const made = threadOf(1, "긴 이야기를 시작하자", "답", [], []) as { line: Record<string, unknown>; body: { conversation: { next_id: number; items: unknown[] } } };
  const post = (id: number) => (id === LAST ? `> [나](#item-${QUOTED})\n> ${QUOTED}번 질문이에요\n\n이걸 다시 봐 줘`
    : id === FOLDED ? Array.from({ length: 30 }, (_, line) => `접히는 글 ${line + 1}`).join("\n") : `${id}번 질문이에요`);
  made.body.conversation.items = Array.from({ length: LAST - 1 }, (_, at) => at + 2).map((id) => (id % 2 === 0
    ? { kind: "user", id, text: post(id), at_ms: 1_796_000_000_000 + id * 1000, mentions: [] }
    : { kind: "reply", id, agent: "claude", text: words(id), at_ms: 1_796_000_000_000 + id * 1000, state: "done", thought_ms: null, mentions: [], missions: [] }));
  made.body.conversation.next_id = LAST + 1;
  Object.assign(made.line, { replies: LAST - 1, last_reply: LAST - 1, seen: LAST });
  return { index: JSON.stringify({ schema_version: 1, next_number: 2, lines: [made.line] }), bodies: [JSON.stringify(made.body)] };
}

/** The thread open at the room's right on its foot. */
async function openLong(page: Page, name: string): Promise<{ stack: Stack; box: Locator }> {
  await page.setViewportSize({ width: 1440, height: 900 });
  const stack = await startRooms(page, name, false, false, files());
  await page.locator('[data-sidebar-bot="hide"]').click();
  await page.locator("[data-desk-line='1'] [data-desk-line-open]").click();
  const box = page.locator("[data-hide-bot-thread='1'] [data-desk-thread-scroll]");
  await expect(message(box, LAST)).toBeInViewport();
  return { stack, box };
}

const message = (box: Locator, item: number) => box.locator(`li[data-scroll-anchor="${item}"]`);
const footDistance = (box: Locator) => box.evaluate((element) => Math.round(element.scrollHeight - element.scrollTop - element.clientHeight));

/** The messages in view with how far each stands from the box's top, and whether any of the box between them is empty. */
const inView = (box: Locator) => box.evaluate(async (element) => {
  // Two frames on, a wheel's scroll was drawn and what it drew was measured.
  await new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done())));
  const top = element.getBoundingClientRect().top;
  const all = [...element.querySelectorAll<HTMLElement>("li[data-index]")].map((one) => ({ item: one.dataset.scrollAnchor!, from: one.getBoundingClientRect().top - top, to: one.getBoundingClientRect().bottom - top }));
  const shown = all.filter((one) => one.to > 0 && one.from < element.clientHeight);
  const holes = shown.slice(1).filter((one, at) => Math.abs(one.from - shown[at]!.to) > 1.5).length;
  return { drawn: all.length, holes, covered: shown.length > 0 && shown[0]!.from <= 0 && shown.at(-1)!.to >= element.clientHeight - 16, at: Object.fromEntries(shown.map((one) => [one.item, Math.round(one.from)])) };
});

/** Waits until message `item` stands where it was brought: it is brought to the middle again while the ones around it are measured. */
const still = (box: Locator, item: number) => message(box, item).evaluate(async (row) => {
  for (let same = 0, last = Number.NaN; same < 6; ) {
    await new Promise<void>((done) => requestAnimationFrame(() => done()));
    const top = row.getBoundingClientRect().top;
    same = top === last ? same + 1 : 0;
    last = top;
  }
});

/** Wheels `box` by `delta` and answers once it moved. */
async function wheel(page: Page, box: Locator, delta: number) {
  const before = await box.evaluate((element) => element.scrollTop);
  await box.hover();
  await page.mouse.wheel(0, delta);
  await expect.poll(() => box.evaluate((element) => element.scrollTop)).not.toBe(before);
}

test("a long bot conversation draws the messages near the view, and reading up it moves by the wheel alone, past the page read in above @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const { stack, box } = await openLong(page, "bot-long-reading");
  try {
    const held = box.locator("[data-desk-chat]");
    await expect(held).toHaveAttribute("data-desk-chat", "100");
    await expect.poll(() => footDistance(box)).toBeLessThanOrEqual(1);
    expect((await inView(box)).drawn).toBeLessThan(40);

    // One small move up leaves the foot, though the messages it draws above are measured taller than they were taken to be.
    await wheel(page, box, -24);
    for (let k = 0; k < 24; k += 1) {
      const before = await inView(box);
      expect(before, "no part of the view is empty").toMatchObject({ holes: 0, covered: true });
      await wheel(page, box, -300);
      const after = await inView(box);
      const both = Object.keys(before.at).filter((item) => item in after.at);
      expect(both.length).toBeGreaterThan(0);
      for (const item of both) expect(Math.abs(after.at[item]! - before.at[item]! - 300), `message ${item} moved by the wheel alone`).toBeLessThanOrEqual(2);
    }

    // At the page's top the one before it is read in, and the message being read stays where it stands.
    await wheel(page, box, -1_000_000);
    await expect(held).toHaveAttribute("data-desk-chat", "200");
    const joined = await inView(box);
    expect(joined).toMatchObject({ holes: 0 });
    expect(joined.drawn).toBeLessThan(40);
    expect(Object.keys(joined.at)).toContain(String(LAST - 99));
  } finally {
    stack.daemon.stop();
    stack.engine.stop();
  }
});

test("a long bot conversation goes to a quoted message it had not drawn, keeps a post unfolded out of view, and copies a selection whole @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const { stack, box } = await openLong(page, "bot-long-presses");
  try {
    // A post unfolded stays so once it left the view and came back.
    const fold = message(box, FOLDED).locator("[data-folded-words]");
    await message(box, FOLDED).locator("[data-folded-words-toggle='more']").click();
    await expect(fold).toHaveAttribute("data-folded-words", "open");

    // The quote's press brings the message it names to the middle, lit.
    await expect(message(box, QUOTED)).toHaveCount(0);
    await box.evaluate((element) => { element.scrollTop = element.scrollHeight; });
    await message(box, LAST).locator("[data-desk-quote] button, button[data-desk-quote]").first().click();
    await expect(message(box, QUOTED)).toBeInViewport();
    await expect(message(box, QUOTED)).toHaveAttribute("data-desk-quoted", "true");

    await still(box, QUOTED);

    // A drag from that message down to the last one selects every message between, drawn before or not.
    const from = (await message(box, QUOTED).getByText(`${QUOTED}번 질문이에요`).boundingBox())!;
    await page.mouse.move(from.x + 1, from.y + from.height / 2);
    await page.mouse.down();
    await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2, { steps: 4 });
    await box.evaluate((element) => { element.scrollTop = element.scrollHeight; });
    await expect(fold).toHaveAttribute("data-folded-words", "open");
    await still(box, LAST);
    const to = (await message(box, LAST).getByText("이걸 다시 봐 줘").boundingBox())!;
    await page.mouse.move(to.x + to.width - 1, to.y + to.height / 2, { steps: 4 });
    await page.mouse.up();
    const between = Array.from({ length: LAST - QUOTED - 3 }, (_, at) => QUOTED + 1 + at);
    await expect.poll(async () => {
      const copied = await page.evaluate(() => document.getSelection()!.toString());
      return between.filter((id) => !copied.includes(id % 2 === 0 ? `${id}번 질문이에요` : `${id}번 답의 1번째 줄`));
    }).toEqual([]);
  } finally {
    stack.daemon.stop();
    stack.engine.stop();
  }
});

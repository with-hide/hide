// A conversation opens on the copy the phone kept of it (mission-186), on the built app over its real storage and page moves: what a
// component test cannot see is that the words come in with the page, over a link slower than the page's own move and with none, that
// the place being read stays while what came since joins, and what the phone's disk holds.
import { expect, type Page } from "@playwright/test";
import { atRest, keptOnDisk, pairRelay, relayTest as test } from "./phone-relay-fixture";
import { screenshot } from "./wire";

test.use({ viewport: { width: 393, height: 852 }, locale: "ko-KR", hasTouch: true, isMobile: true });

const LINE = "[data-conversation-new-words]";
/** Presses `row` and says whether `words` are drawn before the page it opens has come to rest. */
const opensOn = async (page: Page, row: string, words: string): Promise<void> => {
  await expect(page.locator(row)).toBeVisible();
  await page.evaluate((text) => {
    const seen = window as unknown as { cameIn?: boolean };
    seen.cameIn = undefined;
    const look = () => {
      const moving = document.querySelector("[data-phone-moving]") !== null;
      if (seen.cameIn === undefined && document.querySelector("[data-phone-detail], [data-phone-bot-room]")?.textContent?.includes(text)) seen.cameIn = moving;
      else if (seen.cameIn === undefined) requestAnimationFrame(look);
    };
    requestAnimationFrame(look);
  }, words);
  await page.locator(row).tap();
  await expect.poll(() => page.evaluate(() => (window as unknown as { cameIn?: boolean }).cameIn), "the words come in while the page still moves").toBe(true);
};
const back = async (page: Page) => { await atRest(page); await page.locator("[data-phone-back]").last().tap(); await atRest(page); };

/**
 * Where the message `words` stands once it is still. A row scrolled into view is measured a frame after it is drawn, and on a phone the
 * scroll is not moved for it while the page scrolls, so the reader's own scroll goes on by as much a moment later.
 */
const standsAt = (page: Page, words: string): Promise<number> => page.getByText(words, { exact: false }).first().evaluate((element) => new Promise<number>((resolve) => {
  let [top, since] = [Number.NaN, 0];
  const look = (now: number) => {
    const at = element.getBoundingClientRect().top;
    if (at !== top) [top, since] = [at, now];
    if (now - since > 250) resolve(at);
    else requestAnimationFrame(look);
  };
  requestAnimationFrame(look);
}));

test("a session opens on its last words over a slow link and with none, and what came since joins under its line", async ({ page, relay }) => {
  Object.assign(relay.state, { threadMessages: 60, session: "one" });
  await pairRelay(page, relay);
  const row = '[data-phone-agent="test-device|pane-one"]';
  await page.locator(row).tap();
  await expect(page.getByText("Message 60")).toBeVisible();
  await back(page);
  await expect.poll(async () => (await keptOnDisk(page)).looks).toBeGreaterThan(0);
  for (const secret of ["Message 60", "pane-one", relay.credential]) expect((await keptOnDisk(page)).words).not.toContain(secret);

  // Three messages meanwhile, over a round trip of one second.
  relay.state.threadMessages = 63;
  relay.state.linkMs = 500;
  await opensOn(page, row, "Message 60");
  const dot = page.locator("[data-phone-detail] [data-phone-link-dot]");
  await expect(dot).toBeVisible();
  // Read up from the end before the answer, which now takes longer: the place stays under the finger as the rest joins below.
  relay.state.linkMs = 2_000;
  const scroller = page.locator("[data-desk-thread-conversation]");
  await atRest(page);
  await scroller.evaluate((box) => { box.dispatchEvent(new WheelEvent("wheel", { deltaY: -400 })); box.scrollTop -= 400; });
  const before = await standsAt(page, "Message 56");
  await expect(dot, "the computer has not answered yet").toBeVisible();
  await expect(dot).toHaveCount(0);
  await expect(page.locator(LINE)).toHaveCount(1);
  expect(Math.abs((await standsAt(page, "Message 56")) - before)).toBeLessThanOrEqual(1);
  await page.locator("[data-conversation-latest], [data-thread-latest]").first().tap();
  await expect(page.getByText("Message 63")).toBeInViewport({ ratio: 1 });
  const [line, last, first] = await Promise.all([page.locator(LINE), page.getByText("Message 60"), page.getByText("Message 61")].map(async (one) => (await one.boundingBox())!.y));
  expect(last! < line! && line! < first!, "the line stands between what was seen and what came").toBe(true);
  await screenshot(page, "phone-new-words");

  // Seen now, and the computer goes out of reach: it opens again on what was last on screen, with no line.
  await back(page);
  relay.state.linkMs = 0;
  relay.state.offline = true;
  relay.disconnect();
  await opensOn(page, row, "Message 63");
  await expect(page.getByText("Message 63")).toBeInViewport({ ratio: 1 });
  await expect(page.locator(LINE)).toHaveCount(0);
  await screenshot(page, "phone-kept-talk-offline");

  // The app closed and opened again with no link, too.
  await page.goto("about:blank");
  await page.goto(relay.origin + "/");
  await opensOn(page, row, "Message 63");

  // Another session runs in the pane once the computer is back.
  relay.state.session = "two";
  relay.state.threadMessages = 0;
  relay.state.spoken = [{ id: 1, who: "agent", text: "Another conversation", truncated: false, at_ms: 1 }];
  relay.state.offline = false;
  await expect(page.getByText("Another conversation")).toBeVisible();
  await expect(page.getByText("Message 63")).toHaveCount(0);

  // The pairing goes, and with it every word.
  relay.state.refusal = "revoked";
  relay.disconnect();
  await expect(page.locator('[data-phone-guidance="revoked"]')).toBeVisible();
  await expect.poll(async () => (await keptOnDisk(page)).looks).toBe(0);
});

test("a bot's conversation opens on its last words the same way", async ({ page, relay }) => {
  Object.assign(relay.state, { bots: true, botRoom: true, botTalk: true });
  await pairRelay(page, relay);
  const row = '[data-phone-bot="hide"] button';
  await page.locator(row).tap();
  await expect(page.getByText("29번째 답이에요", { exact: false }).last()).toBeVisible();
  await back(page);
  await relay.say({ kind: "user", id: 30, text: "내가 데스크톱에서 한 말", at_ms: Date.now(), mentions: [], files: [] });
  await relay.say({ kind: "reply", id: 31, agent: "claude", text: "자리를 비운 사이에 한 답", at_ms: Date.now(), state: "done", sessions: [], missions: [] });
  relay.state.linkMs = 500;
  await opensOn(page, row, "29번째 답이에요");
  await expect(page.getByText("자리를 비운 사이에 한 답")).toBeVisible();
  const [mine, line, answer] = await Promise.all([page.getByText("내가 데스크톱에서 한 말"), page.locator(LINE), page.getByText("자리를 비운 사이에 한 답")].map(async (one) => (await one.boundingBox())!.y));
  expect(mine! < line! && line! < answer!, "the operator's own words are above it").toBe(true);
  await screenshot(page, "phone-new-words-bot");
  await back(page);
  await opensOn(page, row, "자리를 비운 사이에 한 답");
  await expect(page.locator("[data-phone-bot-room] [data-phone-link-dot]")).toHaveCount(0);
  await expect(page.locator(LINE)).toHaveCount(0);
});

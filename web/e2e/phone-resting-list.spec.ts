// 쉬는 중 on the phone (operator 2026-12-22), on the built app over its real page loads and scroller: a component test sees neither the
// place a long list was read at once another screen has stood over it, nor a fold kept through a load of the page.
import { expect, type Locator, type Page } from "@playwright/test";
import { pairRelay, relayTest, startPhoneRelay } from "./phone-relay-fixture";
import { quietFor } from "./wait";

/** A phone paired with a MacBook of 67 resting agents, which it is open on, and a Mac mini of 40. */
const test = relayTest.extend<{ mini: Awaited<ReturnType<typeof startPhoneRelay>> }>({
  mini: [async ({ page, relay }, use) => {
    const mini = await startPhoneRelay();
    relay.relayEndpoints.set(mini.pairing.room, mini.wsUrl);
    Object.assign(mini.state, { deviceConnect: true, macName: "Mac mini", pane: "pane-two", resting: 40 });
    Object.assign(relay.state, { deviceConnect: true, macName: "MacBook", resting: 67 });
    try {
      await pairRelay(page, mini, relay.origin);
      await pairRelay(page, relay);
      // The one-time hint over the list would leave between two readings of it.
      await page.locator("[data-phone-install-hint] button").tap();
      await use(mini);
    } finally { await page.goto("about:blank"); await mini.stop(); }
  }, { auto: true }],
});
test.use({ viewport: { width: 393, height: 852 }, locale: "ko-KR", hasTouch: true, isMobile: true });

const resting = (page: Page) => page.locator('[data-phone-group="seen"] [data-phone-agent]');
const task = (page: Page, name: string) => page.getByRole("button", { name: new RegExp(`${name},`) });
const top = (row: Locator) => row.evaluate((node) => Math.round(node.getBoundingClientRect().top));

async function choose(page: Page, computer: string): Promise<void> {
  await page.locator("[data-phone-device-fold-toggle]").tap();
  await page.locator(`[data-phone-computer-choice="${computer}"]`).tap();
}

/** Opens `row` from the middle of the list, comes back and finds it where it was read. */
async function comeBack(page: Page, row: Locator): Promise<void> {
  await row.evaluate((node) => node.scrollIntoView({ block: "center" }));
  const read = await top(row);
  await row.tap();
  await expect(page.locator("[data-phone-detail]")).toBeVisible();
  await page.locator("[data-phone-back]").tap();
  await expect.poll(() => top(row)).toBe(read);
}

test("a session opened far down a list comes back to the row it was opened from", async ({ page, mini }) => {
  await expect(resting(page)).toHaveCount(107);
  await comeBack(page, task(page, "MacBook 41"));
  // Near the top, where this computer's rows alone already reach the place and the other's then come in over it.
  await comeBack(page, task(page, "MacBook 5"));
  await comeBack(page, task(page, "MacBook 10"));
  await comeBack(page, task(page, "Mac mini 8"));
  // A row of the other computer turns the page to that computer; the list come back to is the same one.
  await comeBack(page, task(page, "Mac mini 21"));
  await choose(page, mini.pairing.room);
  await expect(resting(page)).toHaveCount(40);
  await comeBack(page, task(page, "Mac mini 31"));
  // Still that computer's list alone.
  await expect(resting(page)).toHaveCount(40);
});

test("once folded or cut short under the reader, the list stands where it is and only the person moves it", async ({ page, relay }) => {
  await expect(resting(page)).toHaveCount(107);
  const scrolled = () => page.evaluate(() => Math.round(document.scrollingElement!.scrollTop));
  await page.evaluate(() => window.scrollTo(0, 300));
  await expect.poll(scrolled).toBe(300);
  await page.locator('[data-phone-fold="resting"]').tap();
  await expect(resting(page)).toHaveCount(0);
  const cut = await scrolled();
  expect(cut, "the short list no longer reaches 300").toBeLessThan(300);
  // Agents move up into 작업 중 with nobody touching the screen.
  relay.state.workers = 12;
  relay.disconnect();
  await expect(page.locator('[data-phone-group="working"] [data-phone-agent]')).toHaveCount(12);
  expect(await scrolled()).toBe(cut);
  // A scroll no finger made, such as a tap on the phone's status bar.
  await page.evaluate(() => window.scrollTo(0, 200));
  await page.evaluate(() => window.scrollTo(0, 0));
  await quietFor(page, 300, "nothing brings the list back down");
  expect(await scrolled()).toBe(0);
});

test("쉬는 중 stands open, and once folded stays folded on another screen, on one computer's list and through a load", async ({ page, mini }) => {
  // The sleeping ones stand among them, with nothing pressed.
  await expect(resting(page)).toHaveCount(107);
  const fold = page.locator('[data-phone-fold="resting"]');
  await fold.tap();
  await expect(resting(page)).toHaveCount(0);
  await page.locator('[data-phone-tab="missions"]').tap();
  await page.locator('[data-phone-tab="agents"]').tap();
  await expect(fold).toHaveAttribute("aria-expanded", "false");
  await page.reload();
  await expect(page.locator('[data-phone-group="seen"] [data-phone-group-count]')).toHaveText("107");
  await expect(resting(page)).toHaveCount(0);
  await choose(page, mini.pairing.room);
  await expect(page.locator('[data-phone-group="seen"] [data-phone-group-count]')).toHaveText("40");
  await expect(resting(page)).toHaveCount(0);
  await fold.tap();
  await expect(resting(page)).toHaveCount(40);
});

test("a computer that let the phone go leads the list, taken off by one press and paired again by the other", async ({ page, mini }) => {
  mini.state.refusal = "revoked";
  mini.disconnect();
  const line = page.locator(`[data-phone-let-go-host="${mini.pairing.room}"]`);
  await expect(line).toContainText("Mac mini");
  await expect(line).toContainText("연결 해제됨");
  // The computer that is left shows its own list whole, and the line is on the first screen over it.
  await expect(resting(page)).toHaveCount(67);
  await expect(line).toBeInViewport();
  await line.getByRole("button", { name: "다시 연결" }).tap();
  await expect(page).toHaveURL(/\?add=1/);
  await page.goBack();
  await line.getByRole("button", { name: "기기 지우기" }).tap();
  await expect(line).toHaveCount(0);
  await page.reload();
  await expect(resting(page)).toHaveCount(67);
  await expect(line).toHaveCount(0);
});

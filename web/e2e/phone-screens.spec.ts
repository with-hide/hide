// The phone's screens as mission-131 laid them out, on the built phone app against fake computers behind the relay
// (`phone-relay-fixture.ts`): the app opens straight on every computer's list when two are saved, its bar is 알림 · 에이전트 ·
// 미션 · PR, the bots of every computer lead the 에이전트 tab with their computer's letters, one of another computer opening its
// room there, and the device choice is one line that folds open (c1); 알림 holds 내 차례 and 읽을 것 and alone carries a number, 에이전트 the rest, and a row's time counts from the moment the
// desktop's row does (c2); a screen's head is the desktop pane head's three rows, and back, the page's or the system's, returns to
// where a screen was opened from (c3).

import { expect, type Locator, type Page } from "@playwright/test";
import { pairRelay, relayTest as test, startPhoneRelay } from "./phone-relay-fixture";
import { screenshot } from "./wire";

test.use({ viewport: { width: 390, height: 844 }, locale: "en-US", hasTouch: true, isMobile: true });

type Relay = Awaited<ReturnType<typeof startPhoneRelay>>;

/** What the Android app does on the system back (`ShellActivity.pressPageBack`): it presses the page's own visible back. */
async function systemBack(page: Page): Promise<void> {
  const pressed = await page.evaluate(() => {
    const dialog = [...document.querySelectorAll('[role="dialog"][data-state="open"]')].pop();
    const back = (dialog || document).querySelector<HTMLButtonElement>("button[data-phone-back]:not(:disabled)");
    if (!back || !back.getClientRects().length) return false;
    (document.activeElement as HTMLElement | null)?.blur();
    back.click();
    return true;
  });
  expect(pressed).toBe(true);
}

const tabs = (page: Page) => page.locator("[data-phone-tab]");
const onTab = (page: Page, tab: string) => expect(page.locator(`[data-phone-tab="${tab}"]`)).toHaveAttribute("aria-current", "page");
const top = async (locator: Locator) => (await locator.boundingBox())!.y;

/** A second fake computer, reached through the first one's relay routes, named apart from it. */
async function twoComputers(relay: Relay): Promise<Relay> {
  const second = await startPhoneRelay();
  relay.relayEndpoints.set(second.pairing.room, second.wsUrl);
  relay.state.macName = "MacBook";
  second.state.macName = "Mac mini";
  second.state.pane = "pane-two";
  for (const one of [relay, second]) one.state.deviceConnect = true;
  return second;
}

test("with two computers the app opens on every computer's 알림, its bar, every computer's bots atop 에이전트 and the device line folding open (c1)", async ({ page, relay }) => {
  const second = await twoComputers(relay);
  // The computer opened last is the door: it has one agent at work. Hide Bot is on on both, each with its own Hide bot.
  second.state.working = true;
  for (const one of [relay, second]) one.state.bots = true;
  try {
    await pairRelay(page, relay);
    await pairRelay(page, second, relay.origin);
    // Opened again from its icon, the app goes straight to 모든 기기 on 알림, without the list of computers first.
    await page.goto(`${relay.origin}/`);
    const fold = page.locator("[data-phone-device-fold-toggle]");
    await expect(fold).toHaveAttribute("data-phone-device-fold-toggle", "all");
    await expect(fold).toHaveText(/All devices\s*·\s*2/);
    await onTab(page, "attention");
    // Both computers' 내 차례, each row led by its computer's device-rail letters before the project.
    const asks = page.locator('[data-phone-group="needs_you"] [data-phone-computer]');
    await expect(asks).toHaveCount(2);
    await expect(page.locator('[data-phone-group="needs_you"] [data-phone-computer="MacBook"]')).toHaveText("MB");
    await expect(page.locator('[data-phone-group="needs_you"] [data-phone-computer="Mac mini"]')).toHaveText("Mm");
    // The bar has four places, Hide Bot on or off (mission-131, operator decision 2026-12-06).
    await expect(tabs(page)).toHaveCount(4);
    expect(await tabs(page).evaluateAll((all) => all.map((tab) => tab.getAttribute("data-phone-tab")))).toEqual(["attention", "agents", "missions", "prs"]);
    await screenshot(page, "phone-screens-attention");

    // 에이전트: the bots of both computers lead it in one section, each tile with its computer's letters under its name, and no 자동화 line.
    await page.locator('[data-phone-tab="agents"]').tap();
    const bots = page.locator("[data-phone-bot-section]");
    await expect(bots).toBeVisible();
    expect(await top(bots)).toBeLessThan(await top(page.locator("[data-phone-group]").first()));
    await expect(bots.locator("[data-phone-bot]")).toHaveCount(2);
    await expect(bots.locator(`[data-phone-bot-host="${relay.pairing.room}"] [data-phone-computer]`)).toHaveText("MB");
    await expect(bots.locator("[data-phone-bot]:not([data-phone-bot-host]) [data-phone-computer]")).toHaveText("Mm");
    await expect(page.locator("[data-phone-automations-line]")).toHaveCount(0);
    await expect(page.locator('[data-phone-agent="test-device|pane-two-work"]')).toBeVisible();
    await screenshot(page, "phone-screens-agents-bots");

    // The device line folds open in place into 모든 기기, each computer by its letters and name, and 기기 추가.
    await fold.tap();
    const choices = page.locator("[data-phone-computer-choice]");
    await expect(choices).toHaveCount(3);
    await expect(choices.locator("[data-phone-computer-name]")).toHaveText(["MacBook", "Mac mini"]);
    expect(await choices.locator("[data-device-tile-letters]").evaluateAll((all) => all.map((tile) => tile.getAttribute("data-device-tile-letters")))).toEqual(["MB", "Mm"]);
    await expect(page.locator("[data-phone-add]")).toBeVisible();
    await screenshot(page, "phone-screens-agents-fold");
    await fold.tap();

    // The other computer's Hide opens its room on that computer, as its rows open there.
    await bots.locator(`[data-phone-bot-host="${relay.pairing.room}"] [data-slot="row-overlay-button"]`).tap();
    await expect(page.locator('[data-phone-bot-room="hide"]')).toBeVisible();
    await expect.poll(() => new URL(page.url()).searchParams.get("host")).toBe(relay.pairing.room);

    // The same address loaded from the start page, as a cold start or a shared link opens it, reaches the bundle with its bot.
    await page.goto("about:blank");
    await page.goto(`${relay.origin}/?host=${second.pairing.room}&bot=hide`);
    await expect(page).toHaveURL(new RegExp(`/p/\\d+/\\?host=${second.pairing.room}&bot=hide$`));
    await expect(page.locator('[data-phone-bot-room="hide"]')).toBeVisible();
  } finally {
    await second.stop();
  }
});

test("with Hide Bot on one computer's bots lead the 에이전트 tab without its letters, and the bar keeps its four places (c1)", async ({ page, relay }) => {
  relay.state.bots = true;
  await pairRelay(page, relay);
  expect(await tabs(page).evaluateAll((all) => all.map((tab) => tab.getAttribute("data-phone-tab")))).toEqual(["attention", "agents", "missions", "prs"]);
  await page.locator('[data-phone-tab="agents"]').tap();
  const bots = page.locator("[data-phone-bot-section]");
  await expect(bots.locator('[data-phone-bot="hide"]')).toBeVisible();
  await expect(bots.locator("[data-phone-computer]")).toHaveCount(0);
});

test("알림 holds 내 차례 alone with the bar's one number, 에이전트 the working agent, and a row counts from its question (c2)", async ({ page, relay }) => {
  relay.state.working = true;
  // The agent asked five minutes ago; its prompt was three hours ago. The desktop's row counts from the question.
  relay.state.requestSince = Date.now() - 5 * 60_000;
  await pairRelay(page, relay);
  const asking = page.locator('[data-phone-row="test-device|pane-one"]');
  const working = page.locator('[data-phone-row="test-device|pane-one-work"]');
  await onTab(page, "attention");
  await expect(asking).toBeVisible();
  await expect(asking).toContainText("5m");
  await expect(asking).not.toContainText("3h");
  await expect(working).toHaveCount(0);
  // The mission waiting on the operator counts in its own group, not on the bar.
  await expect(page.locator('[data-phone-tab="attention"]')).toHaveAttribute("data-phone-tab-count", "1");
  for (const tab of ["agents", "missions", "prs"]) await expect(page.locator(`[data-phone-tab="${tab}"]`)).not.toHaveAttribute("data-phone-tab-count");
  await page.locator('[data-phone-tab="agents"]').tap();
  await expect(working).toBeVisible();
  await expect(asking).toHaveCount(0);
  await expect(page.locator('[data-phone-group="needs_you"]')).toHaveCount(0);
});

test("a screen's head is the pane head's three rows, and back returns to where a screen was opened from (c3)", async ({ page, relay }) => {
  relay.state.conductor = true;
  relay.state.missionAsk = true;
  relay.state.bots = true;
  await pairRelay(page, relay);

  // The session screen: back, status, logo and title on one line; project and the mission chip; then its tabs, full width.
  await page.locator('[data-phone-group="needs_you"] [data-phone-agent="test-device|pane-one"]').tap();
  const detail = page.locator('[data-phone-detail="test-device|pane-one"]');
  await expect(detail).toBeVisible();
  const back = detail.locator('[data-phone-back="true"]');
  const title = detail.locator("[data-phone-head-title]");
  const line = detail.locator("[data-phone-head-line]");
  const views = detail.locator("[data-phone-views]");
  const chip = line.locator('[data-phone-detail-mission="mission-one"]');
  await expect(chip).toBeVisible();
  const [backBox, leadBox, titleBox, lineBox, viewsBox] = await Promise.all([back, detail.locator("[data-phone-head-lead]"), title, line, views].map(async (part) => (await part.boundingBox())!));
  expect(Math.abs(backBox.y + backBox.height / 2 - (titleBox.y + titleBox.height / 2))).toBeLessThan(4);
  expect(backBox.x).toBeLessThan(leadBox.x);
  expect(leadBox.x).toBeLessThan(titleBox.x);
  expect(lineBox.y).toBeGreaterThanOrEqual(titleBox.y + titleBox.height - 1);
  expect(viewsBox.y).toBeGreaterThanOrEqual(lineBox.y + lineBox.height - 1);
  expect(viewsBox.width).toBeGreaterThan(390 * 0.8);
  await screenshot(page, "phone-screens-session");

  // A mission opened from the session's chip: the system back returns to the session, then the session's back to 알림.
  await chip.tap();
  await expect(page.locator('[data-phone-back="missions"]')).toBeVisible();
  await systemBack(page);
  await expect(detail).toBeVisible();
  await systemBack(page);
  await expect(detail).toHaveCount(0);
  await onTab(page, "attention");

  // The mission's own line on 알림 opens its page on the missions tab; its back returns to 알림.
  await page.locator('[data-phone-group="needs_you"] [data-phone-mission="mission-one"]').tap();
  await page.locator('[data-phone-back="missions"]').tap();
  await onTab(page, "attention");

  // A bot's tile on 에이전트 opens its room; back returns to 에이전트.
  await page.locator('[data-phone-tab="agents"]').tap();
  await page.locator('[data-phone-bot="hide"] [data-slot="row-overlay-button"]').tap();
  await expect(page.locator('[data-phone-bot-room="hide"]')).toBeVisible();
  await systemBack(page);
  await onTab(page, "agents");
});

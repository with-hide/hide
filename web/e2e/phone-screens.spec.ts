// The phone's screens as mission-131 laid them out, on the built phone app against fake computers behind the relay
// (`phone-relay-fixture.ts`): the app opens straight on every computer's list when two are saved, its bar is 에이전트 · 미션 · PR
// (mission-135 merged 알림 into 에이전트), the bots of every computer lead the 에이전트 tab with their computer's letters, one of
// another computer opening its room there, and the device choice is the sheet the title opens (c1); 에이전트 is one list in the
// desktop's order and alone carries 내 차례's number, and a row's time counts from the moment the desktop's row does (c2); a screen's head is two lines beside its
// back button, and back, the page's or the system's, returns to where a screen was opened from (c3); and how a sheet moves (mission-184).

import { expect, type Locator, type Page } from "@playwright/test";
import { atRest, pairRelay, relayTest as test, startPhoneRelay } from "./phone-relay-fixture";
import { screenshot } from "./wire";
import { PHONE_PROTOCOL } from "../src/mobile/phoneVersion";
import { pressHeadRow } from "./phone-head";

test.use({ viewport: { width: 390, height: 844 }, locale: "en-US", hasTouch: true, isMobile: true });

type Relay = Awaited<ReturnType<typeof startPhoneRelay>>;

/** What the Android app's system back comes to with no menu open (`appBack.ts`): the visible back of the screen on view, never of one that is leaving. */
async function systemBack(page: Page): Promise<void> {
  const pressed = await page.evaluate(() => {
    const dialog = [...document.querySelectorAll('[role="dialog"][data-state="open"]')].pop();
    const back = [...(dialog || document).querySelectorAll<HTMLButtonElement>("button[data-phone-back]:not(:disabled)")].filter((one) => one.getClientRects().length > 0 && !one.closest("[inert]")).at(-1);
    if (!back) return false;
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

test("with two computers the app opens on every computer's 에이전트, its bar, every computer's bots atop it and the device sheet its title opens (c1)", async ({ page, relay }) => {
  const second = await twoComputers(relay);
  // The computer opened last is the door: it has one agent at work. Hide Bot is on on both, each with its own Hide bot.
  second.state.working = true;
  for (const one of [relay, second]) one.state.bots = true;
  try {
    await pairRelay(page, relay);
    await pairRelay(page, second, relay.origin);
    // Opened again from its icon, the app goes straight to 모든 기기 on 에이전트, without the list of computers first.
    await page.goto(`${relay.origin}/`);
    const title = page.locator("[data-phone-host-picker]");
    await expect(title).toHaveAttribute("data-phone-host-picker", "all");
    await expect(title).toHaveText("All devices");
    await onTab(page, "agents");
    // Both computers' 내 차례, each row led by its computer's device-rail letters before the project.
    const asks = page.locator('[data-phone-group="needs_you"] [data-phone-computer]');
    await expect(asks).toHaveCount(2);
    await expect(page.locator('[data-phone-group="needs_you"] [data-phone-computer="MacBook"]')).toHaveText("MB");
    await expect(page.locator('[data-phone-group="needs_you"] [data-phone-computer="Mac mini"]')).toHaveText("Mm");
    // The bar has three places, Hide Bot on or off (mission-135, operator decision 2026-12-07).
    await expect(tabs(page)).toHaveCount(3);
    expect(await tabs(page).evaluateAll((all) => all.map((tab) => tab.getAttribute("data-phone-tab")))).toEqual(["agents", "missions", "prs"]);

    // The bots of both computers lead the same list in one row, each tile with its computer's letters under its name, and no 자동화 line.
    const bots = page.locator("[data-phone-bot-section]");
    await expect(bots).toBeVisible();
    expect(await top(bots)).toBeLessThan(await top(page.locator("[data-phone-group]").first()));
    await expect(bots.locator("[data-phone-bot]")).toHaveCount(2);
    await expect(bots.locator(`[data-phone-bot-host="${relay.pairing.room}"] [data-phone-computer]`)).toHaveText("MB");
    await expect(bots.locator("[data-phone-bot]:not([data-phone-bot-host]) [data-phone-computer]")).toHaveText("Mm");
    await expect(page.locator("[data-phone-automations-line]")).toHaveCount(0);
    await expect(page.locator('[data-phone-agent="test-device|pane-two-work"]')).toBeVisible();
    await screenshot(page, "phone-screens-agents-bots");

    // The title opens 모든 기기, checked, each computer by its letters and name, 기기 추가 and Settings.
    await title.tap();
    const choices = page.locator("[data-phone-device-sheet] [data-phone-computer-choice]");
    await expect(choices).toHaveCount(3);
    await expect(choices.locator("[data-phone-computer-name]")).toHaveText(["All devices", "MacBook", "Mac mini"]);
    await expect(page.locator('[data-phone-computer-choice="all"]')).toHaveAttribute("aria-pressed", "true");
    expect(await choices.locator("[data-device-tile-letters]").evaluateAll((all) => all.map((tile) => tile.getAttribute("data-device-tile-letters")))).toEqual(["MB", "Mm"]);
    await expect(page.locator("[data-phone-add]")).toBeVisible();
    await screenshot(page, "phone-screens-device-sheet");
    await page.locator('[data-slot="sheet-close"]').press("Enter");
    await expect(page.locator("[data-phone-device-sheet]")).toHaveCount(0);

    // The other computer's Hide opens its room on that computer, as its rows open there.
    await bots.locator(`[data-phone-bot-host="${relay.pairing.room}"] button`).tap();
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

test("with Hide Bot on one computer's bots lead the 에이전트 tab without its letters, and the bar keeps its three places (c1)", async ({ page, relay }) => {
  relay.state.bots = true;
  await pairRelay(page, relay);
  expect(await tabs(page).evaluateAll((all) => all.map((tab) => tab.getAttribute("data-phone-tab")))).toEqual(["agents", "missions", "prs"]);
  const bots = page.locator("[data-phone-bot-section]");
  await expect(bots.locator('[data-phone-bot="hide"]')).toBeVisible();
  await expect(bots.locator("[data-phone-computer]")).toHaveCount(0);
});

test("에이전트 holds 내 차례 above the working agent in one list with the bar's one number, and a row counts from its question (c2)", async ({ page, relay }) => {
  relay.state.working = true;
  // The agent asked five minutes ago; its prompt was three hours ago. The desktop's row counts from the question.
  relay.state.requestSince = Date.now() - 5 * 60_000;
  await pairRelay(page, relay);
  const asking = page.locator('[data-phone-row="test-device|pane-one"]');
  const working = page.locator('[data-phone-row="test-device|pane-one-work"]');
  await onTab(page, "agents");
  await expect(asking).toBeVisible();
  await expect(asking).toContainText("5m");
  await expect(asking).not.toContainText("3h");
  // One list in the desktop's order: 내 차례 first, the working agent under it.
  await expect(page.locator('[data-phone-group="needs_you"] [data-phone-row="test-device|pane-one"]')).toBeVisible();
  await expect(page.locator('[data-phone-group="working"] [data-phone-row="test-device|pane-one-work"]')).toBeVisible();
  expect(await top(asking)).toBeLessThan(await top(working));
  // The bar's one number is 내 차례's, on 에이전트 alone.
  await expect(page.locator('[data-phone-tab="agents"]')).toHaveAttribute("data-phone-tab-count", "1");
  for (const tab of ["missions", "prs"]) await expect(page.locator(`[data-phone-tab="${tab}"]`)).not.toHaveAttribute("data-phone-tab-count");
});

test("a session's head is two lines, the way to its terminal at the title's right, and back returns to where a screen was opened from (c3)", async ({ page, relay }) => {
  relay.state.conductor = true;
  relay.state.missionAsk = true;
  relay.state.bots = true;
  await pairRelay(page, relay);

  // The session screen: back, status, logo and title, the state under them, and the way to its terminal at the right of both.
  await page.locator('[data-phone-group="needs_you"] [data-phone-agent="test-device|pane-one"]').tap();
  const detail = page.locator('[data-phone-detail="test-device|pane-one"]');
  await expect(detail).toBeVisible();
  const back = detail.locator('[data-phone-back="true"]');
  const title = detail.locator("[data-phone-head-title]");
  const line = detail.locator("[data-phone-head-line]");
  const views = detail.locator('[data-phone-view="terminal"]');
  await expect(line).toBeVisible();
  await atRest(page);
  const [backBox, leadBox, titleBox, lineBox, viewsBox] = await Promise.all([back, detail.locator("[data-phone-head-lead]"), title, line, views].map(async (part) => (await part.boundingBox())!));
  expect(Math.abs(lineBox.x - leadBox.x)).toBeLessThan(1);
  expect(backBox.x).toBeLessThan(leadBox.x);
  expect(leadBox.x).toBeLessThan(titleBox.x);
  expect(lineBox.y).toBeGreaterThanOrEqual(titleBox.y + titleBox.height - 1);
  expect(viewsBox.x).toBeGreaterThan(titleBox.x + titleBox.width - 1);
  // Back and that press stand beside the two lines together.
  const middle = (titleBox.y + lineBox.y + lineBox.height) / 2;
  for (const press of [backBox, viewsBox]) expect(Math.abs(press.y + press.height / 2 - middle)).toBeLessThan(4);
  await screenshot(page, "phone-screens-session");

  // A mission opened from the session's title: the system back returns to the session, then the session's back to 에이전트.
  await pressHeadRow(page, '[data-phone-head-mission="mission-one"]');
  await expect(page.locator('[data-phone-back="missions"]')).toBeVisible();
  await systemBack(page);
  await expect(detail).toBeVisible();
  await systemBack(page);
  await expect(detail).toHaveCount(0);
  await onTab(page, "agents");

  // The mission's own line on 에이전트 opens its page on the missions tab; its back returns to 에이전트.
  await page.locator('[data-phone-group="needs_you"] [data-phone-mission="mission-one"]').tap();
  await page.locator('[data-phone-back="missions"]').tap();
  await onTab(page, "agents");

  // A bot's tile on 에이전트 opens its room; back returns to 에이전트.
  await page.locator('[data-phone-bot="hide"] button').tap();
  await expect(page.locator('[data-phone-bot-room="hide"]')).toBeVisible();
  await systemBack(page);
  await onTab(page, "agents");
});

// What a component test cannot see of a sheet and the reply field (mission-184): the sheet's own animation, which Radix waits for as it
// closes, the finger's pull on the page the browser scrolls, and the focus a browser moves on a press.
test("a sheet comes up from the bottom, scrolls its list, goes down under a pull, and a press on send keeps the cursor", async ({ page, relay }) => {
  await page.setViewportSize({ width: 393, height: 480 });
  await page.goto(`${relay.origin}/p/${PHONE_PROTOCOL}/?demo=1`);
  await page.locator('[data-phone-tab="prs"]').tap();
  await page.locator("[data-phone-pr]").first().tap();
  await page.locator('[data-phone-pr-delegate]').first().tap();
  const sheet = page.locator('[data-slot="sheet-content"]');
  const moving = () => sheet.evaluate((element) => element.getAnimations().map((one) => (one as CSSAnimation).animationName));
  expect(await moving()).toEqual(["sheet-rise"]);
  await expect.poll(moving).toEqual([]);
  const top = async () => Math.round((await sheet.boundingBox())!.y);
  // As tall as it may be: a finger's height of the page is left over it.
  expect(await top()).toBe(44);
  const touch = await page.context().newCDPSession(page);
  const swipe = async (from: number, to: number, check: () => Promise<void>) => {
    const at = (y: number) => [{ x: 40, y }];
    await touch.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: at(from) });
    for (let step = 1; step <= 10; step += 1) await touch.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: at(from + ((to - from) * step) / 10) });
    await check();
    await touch.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  };
  const list = () => sheet.locator('[data-slot="sheet-body"]').evaluate((element) => element.scrollTop);
  await swipe(110, 70, async () => { await expect.poll(list).toBeGreaterThan(10); });
  // Scrolled down, a pull is the list's; at the list's top it is the sheet's.
  await swipe(70, 80, async () => { expect(await top()).toBe(44); });
  await sheet.locator('[data-slot="sheet-body"]').evaluate((element) => { element.scrollTop = 0; });
  await swipe(70, 400, async () => { await expect.poll(top).toBeGreaterThan(300); });
  await expect(sheet).toHaveAttribute("data-state", "closed");
  await expect(sheet).toHaveCount(0);

  await page.goto(`${relay.origin}/p/${PHONE_PROTOCOL}/?demo=1`);
  await page.locator('[data-phone-agent="local|a1"]').tap();
  await expect(page.locator("[data-phone-conversation]")).toBeVisible();
  const reply = page.locator("[data-phone-reply]");
  await reply.tap();
  await reply.fill("이대로 올려 주세요");
  await page.locator("[data-phone-send]").tap();
  await expect(reply).toHaveValue("");
  await expect(reply).toBeFocused();
});

// The ring is the browser's own answer to a script's focus, and where a press lands is layout: a component test has neither (mission-184,
// the joint check's 1 and 4). A tap there opens the sheet as the iPhone's web view tells it, whose tap puts the focus on no button, since
// Playwright's own ends in a mouse press; the ring stood on the title from then on.
test("a finger that closes a sheet leaves no ring on its button and a key does, and the small chip and cells take a press a finger tall", async ({ page, relay }) => {
  await page.goto(`${relay.origin}/p/${PHONE_PROTOCOL}/?demo=1`);
  const picker = page.locator("[data-phone-host-picker]");
  const sheet = page.locator('[data-slot="sheet-content"]');
  const ring = () => picker.evaluate((element) => getComputedStyle(element).boxShadow);
  const none = await ring();
  await picker.evaluate((element) => {
    element.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, pointerType: "touch", isPrimary: true }));
    (element as HTMLElement).click();
  });
  await expect(sheet).toHaveAttribute("data-state", "open");
  await page.touchscreen.tap(200, 40);
  await expect(sheet).toHaveCount(0);
  await expect(picker).toBeFocused();
  expect(await ring()).toBe(none);
  await page.keyboard.press("Enter");
  await expect(sheet).toHaveAttribute("data-state", "open");
  await page.keyboard.press("Escape");
  await expect(sheet).toHaveCount(0);
  await expect(picker).toBeFocused();
  await expect.poll(ring).not.toBe(none);

  /** Taps `part` 5 px over or under what is drawn of it: 32 px drawn and 6 more on each side are a finger's 44. */
  const tapPast = async (part: Locator, side: "over" | "under") => {
    const box = (await part.boundingBox())!;
    expect(box.height).toBe(32);
    await page.touchscreen.tap(box.x + box.width / 2, side === "over" ? box.y - 5 : box.y + box.height + 5);
  };
  const chip = page.locator("[data-phone-start-agent]");
  const side = page.locator("[data-phone-sheet-side]");
  await page.locator("[data-phone-start]").tap();
  for (const past of ["over", "under"] as const) {
    await expect.poll(() => sheet.evaluate((element) => element.getAnimations({ subtree: true }).length)).toBe(0);
    await tapPast(chip, past);
    await expect(side).toHaveAttribute("data-phone-sheet-side", "page");
    await page.locator("[data-phone-sheet-back]").tap();
    await expect(side).toHaveAttribute("data-phone-sheet-side", "words");
  }
  await page.keyboard.press("Escape");
  await expect(sheet).toHaveCount(0);
  await page.locator('[data-phone-agent="local|a1"]').tap();
  await atRest(page);
  const cell = (view: string) => page.locator(`[data-phone-view="${view}"]`);
  await cell("terminal").tap();
  await expect(cell("conversation")).toBeVisible();
  await cell("conversation").tap();
  await expect(cell("terminal")).toBeVisible();
});

// A sheet turned halfway (mission-184, the review's F1 to F3): it once jumped to its place first, and one opened again as it went was
// closed by the very press that opened it, or stood where a finger had left it. The motion is slowed so each turn falls inside it.
test("a sheet closed as it rises or opened again as it goes turns where it stands, and stays as the last press left it", async ({ page, relay }) => {
  await page.goto(`${relay.origin}/p/${PHONE_PROTOCOL}/?demo=1`);
  await page.locator('[data-phone-tab="prs"]').tap();
  await page.locator("[data-phone-pr]").first().tap();
  await page.evaluate(() => document.documentElement.style.setProperty("--motion-sheet", "3"));
  const opener = page.locator("[data-phone-pr-delegate]").first();
  const sheet = page.locator('[data-slot="sheet-content"]');
  await opener.tap();
  await expect(sheet).toHaveAttribute("data-state", "open");
  /** Turns the sheet once it is on its way, and says how far it stood from its last frame on the frame after. */
  const turn = (press: string, past: number) => page.evaluate(async ([selector, share]) => {
    const element = document.querySelector<HTMLElement>('[data-slot="sheet-content"]')!;
    const frame = () => new Promise((done) => requestAnimationFrame(done));
    const down = () => new DOMMatrixReadOnly(getComputedStyle(element).transform).m42 / element.offsetHeight;
    while (element.dataset.state === "open" ? down() > (share as number) : down() < (share as number)) await frame();
    const before = down();
    document.querySelector<HTMLElement>(selector as string)!.click();
    await frame();
    await frame();
    return Math.abs(down() - before);
  }, [press, past] as const);
  expect(await turn('[data-slot="sheet-close"]', 0.5)).toBeLessThan(0.15);
  await expect(sheet).toHaveAttribute("data-state", "closed");
  expect(await turn("[data-phone-pr-delegate]", 0.6)).toBeLessThan(0.15);
  await expect(sheet).toHaveAttribute("data-state", "open");

  // Pulled closed, then opened by a finger's own press on what stands under it as it goes.
  await page.evaluate(() => document.documentElement.style.setProperty("--motion-sheet", "1"));
  const down = () => sheet.evaluate((element) => Math.round(new DOMMatrixReadOnly(getComputedStyle(element).transform).m42));
  await expect.poll(down).toBe(0);
  const grip = (await sheet.locator('[data-slot="sheet-grip"]').boundingBox())!;
  await page.mouse.move(200, grip.y + 10);
  await page.mouse.down();
  await page.mouse.move(200, grip.y + 400, { steps: 5 });
  await page.mouse.up();
  await expect(sheet).toHaveAttribute("data-state", "closed");
  await opener.tap();
  await expect(sheet).toHaveAttribute("data-state", "open");
  await expect.poll(down).toBe(0);
  await expect(sheet).toHaveAttribute("data-state", "open");
  await expect(sheet).not.toHaveAttribute("data-pulled");

  // The device sheet's opener is the sheet's own trigger and the start sheet's is not; each opens again under a finger as its sheet goes.
  await page.goto(`${relay.origin}/p/${PHONE_PROTOCOL}/?demo=1`);
  await page.evaluate(() => document.documentElement.style.setProperty("--motion-sheet", "1"));
  for (const own of ["[data-phone-host-picker]", "[data-phone-start]"]) {
    await page.locator(own).tap();
    await expect.poll(down).toBe(0);
    await sheet.locator('[data-slot="sheet-close"]').press("Enter");
    await expect(sheet).toHaveAttribute("data-state", "closed");
    await page.locator(own).tap();
    await expect.poll(down).toBe(0);
    await expect(sheet).toHaveAttribute("data-state", "open");
    await sheet.locator('[data-slot="sheet-close"]').press("Enter");
    await expect(sheet).toHaveCount(0);
  }
});

// A class in the page proves neither (mission-184): the look is the `press` variant's, a coarse pointer's alone, and what the app selects
// is the cascade's to say.
test("a finger lights a row and dims a button while it is down, and the app selects no name but selects what was said", async ({ page, relay }) => {
  await page.goto(`${relay.origin}/p/${PHONE_PROTOCOL}/?demo=1`);
  /** The look of `selector` before a press, under it and once it is let go of elsewhere. The press is a mouse's on a page whose pointer is
   * coarse: a synthetic touch makes nothing `:active` in a headless browser. */
  const under = async (selector: string, property: "backgroundColor" | "opacity") => {
    const at = page.locator(selector).first();
    const look = () => at.evaluate((element, name) => getComputedStyle(element)[name], property);
    const before = await look();
    const box = (await at.boundingBox())!;
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    await expect.poll(look).not.toBe(before);
    const down = await look();
    await page.mouse.move(box.x + box.width / 2, 2);
    await page.mouse.up();
    await expect.poll(look).toBe(before);
    return [before, down];
  };
  await under('[data-phone-tab="missions"]', "backgroundColor");
  await page.locator('[data-phone-tab="prs"]').tap();
  await page.locator("[data-phone-pr]").first().tap();
  await atRest(page);
  expect(await under("[data-phone-pr-merge]", "opacity")).toEqual(["1", "0.55"]);

  await page.reload();
  await page.evaluate(() => { document.documentElement.dataset.appHost = "true"; });
  const selects = (selector: string) => page.locator(selector).first().evaluate((element) => {
    getSelection()!.selectAllChildren(element);
    return getSelection()!.toString().trim() !== "";
  });
  expect(await selects("header h1")).toBe(false);
  expect(await selects("[data-phone-section-head], [data-phone-group] h2")).toBe(false);
  await page.locator('[data-phone-agent="local|a1"]').tap();
  expect(await selects('[data-desk-thread-line="user"] p')).toBe(true);
});

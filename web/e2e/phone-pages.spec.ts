// How one phone screen passes over another (mission-184), on the built page's own sample computer: what a component test cannot see is
// the browser's animation, a finger's real touches against the page's scroll, and the scroll of a screen that was hidden. In the apps
// a finger from the left edge goes back; a browser keeps its own swipe.
import { expect, type Page } from "@playwright/test";
import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import { PHONE_PROTOCOL } from "../src/mobile/phoneVersion";
import { serveAppHost } from "./phone-app-host";
import { servePhoneDist } from "./loopback-relay.ts";
import { atRest, pairRelay, relayTest as test } from "./phone-relay-fixture";

test.use({ viewport: { width: 390, height: 600 }, locale: "en-US", hasTouch: true, isMobile: true });

const DEMO = `/p/${PHONE_PROTOCOL}/?demo=1`;
const AGENT = '[data-phone-agent="local|a1"]';
const onView = (page: Page, selector = "") => page.locator(`[data-phone-page="top"] ${selector}`);
const listTop = (page: Page) => page.locator('[data-phone-page-key="list:agents"] [data-phone-scroller]').evaluate((element) => element.scrollTop);

/** Reads the list down to 180 px, and lets the page hear of the scroll as it does under a finger. */
const scrollList = (page: Page) => page.evaluate(() => {
  const list = document.querySelector('[data-phone-page="top"] [data-phone-scroller]')!;
  const heard = new Promise<void>((done) => list.addEventListener("scroll", () => done(), { once: true }));
  list.scrollTo(0, 180);
  return heard;
});

/** Opens the sample computer in the app; `calls` are what the page asks of it. */
async function openApp(page: Page): Promise<() => Promise<string[]>> {
  await serveAppHost(page);
  await page.addInitScript(() => {
    const calls: string[] = [];
    Object.assign(window, { appCalls: calls, Capacitor: {
      getPlatform: () => "android",
      isPluginAvailable: () => false,
      PluginHeaders: [{ name: "HideApp", methods: [{ name: "back" }, { name: "tapFelt" }] }],
      nativePromise: async (_plugin: string, method: string, options?: { can?: boolean }) => { calls.push(method === "back" ? `back:${options?.can}` : method); return {}; },
      addListener: () => ({ remove: () => undefined }),
    } });
  });
  await page.goto(`https://localhost${DEMO}`);
  await expect(onView(page, AGENT)).toBeVisible();
  return () => page.evaluate(() => (window as unknown as { appCalls: string[] }).appCalls.filter((call) => call.startsWith("back:")));
}

/** Where the screens stand, as shares of the width: the one in front and the one behind it. */
const stands = (page: Page) => page.evaluate(() => {
  const share = (role: string) => {
    const element = document.querySelector<HTMLElement>(`[data-phone-page="${role}"]`);
    return element ? new DOMMatrixReadOnly(getComputedStyle(element).transform).m41 / element.offsetWidth : null;
  };
  return { front: share("leaving") ?? share("top"), back: document.querySelector('[data-phone-page="leaving"]') ? share("top") : share("under") };
});

/** Presses `selector` and says where the two screens stood on every frame until they came to rest. */
const framesOf = (page: Page, selector: string) => page.evaluate(async (press) => {
  const frames: { front: number; back: number; shown: boolean }[] = [];
  document.querySelector<HTMLElement>(`[data-phone-page="top"] ${press}`)!.click();
  const frame = () => new Promise((done) => requestAnimationFrame(done));
  await frame();
  const x = (element: HTMLElement) => new DOMMatrixReadOnly(getComputedStyle(element).transform).m41 / element.offsetWidth;
  while (document.querySelector("[data-phone-moving]")) {
    const leaving = document.querySelector<HTMLElement>('[data-phone-page="leaving"]');
    const top = document.querySelector<HTMLElement>('[data-phone-page="top"]')!;
    const [front, back] = leaving ? [leaving, top] : [top, document.querySelector<HTMLElement>('[data-phone-page="under"]')!];
    frames.push({ front: x(front), back: x(back), shown: [front, back].every((one) => one.querySelector("main")!.getClientRects().length > 0) });
    await frame();
  }
  return frames;
}, selector);

const nextFrame = (page: Page) => page.evaluate(() => new Promise<void>((done) => requestAnimationFrame(() => done())));

/** A finger down at the first point and along the rest, `check` run before it is let go. */
async function finger(page: Page, points: [number, number][], check: () => Promise<void> = async () => undefined): Promise<void> {
  const [first, ...rest] = points;
  if (page.context().browser()!.browserType().name() === "chromium") {
    const touch = await page.context().newCDPSession(page);
    const at = ([x, y]: [number, number]) => [{ x, y }];
    await touch.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: at(first!) });
    for (const point of rest) { await touch.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: at(point) }); await nextFrame(page); }
    await check();
    await touch.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    return;
  }
  // Only Chromium takes touches from outside; elsewhere the page is handed the pointer's events.
  const tell = (type: string, [x, y]: [number, number]) => page.evaluate(([type, x, y]) => {
    (document.elementFromPoint(x as number, y as number) ?? document.body).dispatchEvent(new PointerEvent(type as string, { bubbles: true, cancelable: true, pointerId: 1, isPrimary: true, pointerType: "touch", button: 0, clientX: x as number, clientY: y as number }));
  }, [type, x, y] as const);
  await page.evaluate(() => { document.documentElement.setPointerCapture = () => undefined; });
  await tell("pointerdown", first!);
  for (const point of rest) { await tell("pointermove", point); await nextFrame(page); }
  await check();
  await tell("pointerup", points.at(-1)!);
}
/** From the left edge to `to` px, slowly enough that letting go there is no fling. */
const fromEdge = (to: number): [number, number][] => [[4, 300], ...Array.from({ length: 12 }, (_, step): [number, number] => [4 + ((to - 4) * (step + 1)) / 12, 300]), ...Array.from({ length: 10 }, (): [number, number] => [to, 300])];

test("a screen slides in over its list and off it again, and the list stands where it was read", async ({ page }) => {
  await openApp(page);
  await scrollList(page);

  const came = await framesOf(page, AGENT);
  expect(came.length).toBeGreaterThan(5);
  expect(came[0]!.front).toBeGreaterThan(0.6);
  expect(came.at(-1)!.front).toBeLessThan(0.05);
  expect(came.at(-1)!.back).toBeCloseTo(-0.28, 1);
  expect(came.every((frame, index) => index === 0 || frame.front <= came[index - 1]!.front + 0.001)).toBe(true);
  // Both are drawn on every one of them, never a blank screen beside the one that moves.
  expect(came.every((frame) => frame.shown)).toBe(true);
  // At rest the covered one is no longer drawn.
  await expect(page.locator('[data-phone-page="under"] main')).toBeHidden();
  await expect(onView(page, "[data-phone-conversation]")).toBeVisible();

  const went = await framesOf(page, "[data-phone-back]");
  expect(went.at(-1)!.front).toBeGreaterThan(0.95);
  expect(Math.abs(went.at(-1)!.back)).toBeLessThan(0.05);
  expect(went.every((frame) => frame.shown)).toBe(true);
  expect(await listTop(page)).toBe(180);
  await expect(page.locator("[data-phone-page]")).toHaveCount(1);
});

test("a finger from the edge takes the screen with it, gives it back before the middle and goes back past it", async ({ page }) => {
  await openApp(page);
  await scrollList(page);
  await onView(page, AGENT).tap();
  await atRest(page);
  await onView(page, "[data-phone-reply]").fill("one more thing");

  await finger(page, fromEdge(140), async () => {
    const { front, back } = await stands(page);
    expect(front).toBeCloseTo(136 / 390, 1);
    expect(back).toBeCloseTo((136 / 390 - 1) * 0.28, 1);
    // What is under is the list as it was left, before anyone went there.
    await expect(page.locator(`[data-phone-page="under"] ${AGENT}`)).toBeVisible();
    expect(await listTop(page)).toBe(180);
  });
  await expect(page.locator('[data-phone-page="under"] main')).toBeHidden();
  expect((await stands(page)).front).toBe(0);
  await expect(onView(page, "[data-phone-detail]")).toBeVisible();
  await expect(onView(page, "[data-phone-reply]")).toHaveValue("one more thing");

  await finger(page, fromEdge(260));
  await expect(onView(page, AGENT)).toBeVisible();
  await expect(page.locator("[data-phone-page]")).toHaveCount(1);
  expect(await listTop(page)).toBe(180);
  // A finger that starts inside the page moves nothing.
  await onView(page, AGENT).tap();
  await atRest(page);
  await finger(page, [[120, 300], [200, 300], [330, 300]], async () => { expect((await stands(page)).front).toBe(0); });
  await expect(onView(page, "[data-phone-detail]")).toBeVisible();
});

test("a thumb that scrolls from the left edge scrolls, on a list and on a page over it, though it slips to the right first", async ({ page }) => {
  // Only a real touch is given to the browser's own scroll.
  test.skip(page.context().browser()!.browserType().name() !== "chromium", "touches from outside are Chromium's alone");
  await page.setViewportSize({ width: 390, height: 360 });
  await openApp(page);
  const thumb = (x: number): [number, number][] => [[x, 300], [x + 6, 297], ...Array.from({ length: 12 }, (_, step): [number, number] => [x + 8, 280 - step * 18])];
  await finger(page, thumb(10));
  await expect.poll(() => listTop(page)).toBeGreaterThan(60);
  await page.setViewportSize({ width: 390, height: 600 });
  await page.locator('[data-phone-tab="missions"]').tap();
  await onView(page, '[data-phone-mission="mission-release"]').tap();
  await atRest(page);
  const steps = page.locator('[data-phone-page-key="mission:mission-release"] main > div.overflow-auto');
  const rested = await steps.evaluateHandle((element) => ({ done: new Promise<void>((done) => element.addEventListener("scrollend", () => done(), { once: true })) }));
  await finger(page, thumb(24), async () => { expect((await stands(page)).front).toBe(0); });
  await expect.poll(() => steps.evaluate((element) => element.scrollTop)).toBeGreaterThan(60);

  // A swipe across that starts a little downward still goes back, and the browser scrolls nothing for it on the way. It begins once the
  // list has come to rest: a finger put down on one that coasts is the browser's.
  await rested.evaluate(({ done }) => done);
  const read = await steps.evaluate((element) => element.scrollTop);
  const across: [number, number][] = [[4, 300], [10, 303], ...Array.from({ length: 14 }, (_, step): [number, number] => [28 + step * 18, 306 + step * 4])];
  await finger(page, across, async () => {
    expect((await stands(page)).front).toBeGreaterThan(0.5);
    expect(await steps.evaluate((element) => element.scrollTop)).toBe(read);
  });
  await expect(page.locator('[data-phone-tab="missions"]')).toBeVisible();
});

test("a mission gone back to shows the steps or the map it was left on, where it was read", async ({ page }) => {
  await openApp(page);
  await page.locator('[data-phone-tab="missions"]').tap();
  await onView(page, '[data-phone-mission="mission-release"]').tap();
  await atRest(page);
  /** Opens the Conductor over the mission and goes back to it. */
  const thereAndBack = async () => {
    await onView(page, "[data-phone-mission-chat]").tap();
    await expect(onView(page, "[data-phone-detail]")).toBeVisible();
    await atRest(page);
    await onView(page, "[data-phone-back]").tap();
    await atRest(page);
  };
  const steps = page.locator('[data-phone-page-key="mission:mission-release"] main > div.overflow-auto');
  expect(await steps.evaluate((element) => { element.scrollTop = 40; return element.scrollTop; })).toBe(40);
  await thereAndBack();
  expect(await steps.evaluate((element) => element.scrollTop)).toBe(40);

  await onView(page, "[data-phone-mission-map-toggle]").tap();
  const map = page.locator("[data-phone-mission-map] div.overflow-auto");
  await expect(map.locator("[data-mission-node]").first()).toBeVisible();
  const read = await map.evaluate((element) => { element.scrollTop = 60; return element.scrollTop; });
  expect(read).toBeGreaterThan(0);
  await thereAndBack();
  expect(await map.evaluate((element) => element.scrollTop)).toBe(read);
});

test("going back closes an open sheet, then the page, then leaves the app, which is told before each", async ({ page }) => {
  const calls = await openApp(page);
  const back = () => page.evaluate(() => (window as unknown as { hidePhoneBack: () => boolean }).hidePhoneBack());
  await expect.poll(calls).toEqual(["back:false"]);
  await page.locator('[data-phone-tab="prs"]').tap();
  await onView(page, "[data-phone-pr]").first().tap();
  await expect.poll(calls).toEqual(["back:false", "back:true"]);
  await onView(page, "[data-phone-pr-delegate]").first().tap();
  const sheet = page.locator('[data-slot="sheet-content"]');
  await expect(sheet).toHaveAttribute("data-state", "open");
  expect(await back()).toBe(true);
  await expect(sheet).toHaveCount(0);
  await expect(onView(page, "[data-phone-pr-delegate]").first()).toBeVisible();
  // A finger from the edge closes a sheet too, and the page under it stays where it is.
  await onView(page, "[data-phone-pr-delegate]").first().tap();
  await expect(sheet).toHaveAttribute("data-state", "open");
  await finger(page, fromEdge(260), async () => { expect((await stands(page)).front).toBe(0); });
  await expect(sheet).toHaveCount(0);
  await expect(onView(page, "[data-phone-pr-delegate]").first()).toBeVisible();
  expect(await back()).toBe(true);
  await expect(page.locator('[data-phone-tab="prs"]')).toBeVisible();
  await expect.poll(calls).toEqual(["back:false", "back:true", "back:false"]);
  expect(await back()).toBe(false);
  // A sheet turned to a page of its own, who starts or a list, turns back first.
  await page.locator('[data-phone-tab="agents"]').tap();
  await onView(page, "[data-phone-start]").tap();
  await sheet.locator("[data-phone-start-agent]").tap();
  await expect(sheet.locator("[data-phone-agent-page]")).toBeInViewport();
  expect(await back()).toBe(true);
  await expect(sheet.locator("[data-phone-start-agent]")).toBeInViewport();
  await sheet.locator("[data-phone-start-project]").tap();
  await expect(sheet.locator("[data-phone-start-search]")).toBeInViewport();
  expect(await back()).toBe(true);
  await expect(sheet.locator("[data-phone-start-project]")).toBeInViewport();
  await expect(sheet).toHaveAttribute("data-state", "open");
  expect(await back()).toBe(true);
  await expect(sheet).toHaveCount(0);
});

test("a second press on a list's own tab, and a tap on the iPhone's status bar, take it to its top", async ({ page }) => {
  await openApp(page);
  await scrollList(page);
  await page.locator('[data-phone-tab="agents"]').tap();
  await expect.poll(() => listTop(page)).toBe(0);
  await scrollList(page);
  await page.evaluate(() => window.dispatchEvent(new Event("statusTap")));
  await expect.poll(() => listTop(page)).toBe(0);
});

test("a browser keeps its own back swipe: a finger from the edge moves nothing there", async ({ page }) => {
  const server: Server = createServer(servePhoneDist);
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  try {
    await page.goto(`http://127.0.0.1:${(server.address() as AddressInfo).port}${DEMO}`);
    await onView(page, AGENT).tap();
    await atRest(page);
    await finger(page, fromEdge(300), async () => { expect((await stands(page)).front).toBe(0); });
    await expect(onView(page, "[data-phone-detail]")).toBeVisible();
  } finally { await page.goto("about:blank"); server.closeAllConnections(); await new Promise<void>((resolve) => server.close(() => resolve())); }
});

// The computer numbers a conversation anew each time it is opened, so what was read in it is found again by its words (`rejoined`).
test("a conversation read back in stands where it was read after a mission opened from it, while the agent went on", async ({ page, relay }) => {
  relay.state.conductor = true;
  relay.state.threadMessages = 60;
  await pairRelay(page, relay);
  await onView(page, '[data-phone-agent="test-device|pane-one"]').tap();
  await expect(onView(page, "[data-phone-conversation]")).toContainText("Message 60");
  await atRest(page);
  /** The message at the conversation's top edge and how far from it, once both have stood still for ten frames; `by` px further up first. */
  const reading = (by = 0) => page.evaluate(async (by) => {
    const rows = () => [...document.querySelectorAll<HTMLElement>('[data-phone-page="top"] [data-scroll-anchor]')];
    let box = rows()[0]!.parentElement!;
    while (!/auto|scroll/.test(getComputedStyle(box).overflowY)) box = box.parentElement!;
    if (by > 0) {
      // As a finger does: the conversation lets go of its end on the move, not on the scroll.
      box.dispatchEvent(new WheelEvent("wheel", { deltaY: -by, bubbles: true }));
      box.scrollTop -= by;
    }
    const at = () => {
      const edge = box.getBoundingClientRect().top;
      const row = rows().find((one) => one.getBoundingClientRect().bottom > edge)!;
      return `${/Message \d+/.exec(row.textContent!)?.[0]} ${Math.round(row.getBoundingClientRect().top - edge)}`;
    };
    let last = at();
    for (let still = 0; still < 10; still += 1) {
      await new Promise((done) => requestAnimationFrame(done));
      if (at() !== last) { last = at(); still = -1; }
    }
    return last;
  }, by);
  // Read back past the page it opened with, into the one before it.
  let read = await reading();
  for (let up = 0; up < 12 && Number(/\d+/.exec(read)![0]) > 24; up += 1) read = await reading(400);
  expect(Number(/\d+/.exec(read)![0])).toBeLessThanOrEqual(24);
  await onView(page, "[data-phone-detail-mission]").tap();
  await atRest(page);
  relay.state.threadMessages = 64;
  await onView(page, "[data-phone-back]").tap();
  await atRest(page);
  await expect.poll(() => relay.received.filter((message) => message.type === "open").length).toBe(2);
  // What was said meanwhile has come, and nothing moved.
  await expect(onView(page, "[data-phone-conversation]")).toHaveAttribute("data-phone-conversation", "64");
  expect(await reading()).toBe(read);
});

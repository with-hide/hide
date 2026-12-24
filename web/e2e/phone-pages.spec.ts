// How one phone screen passes over another (mission-184), on the built page's own sample computer: what a component test cannot see is
// the browser's animation, a finger's real touches against the page's scroll, and the scroll of a screen that was hidden. In the apps
// a finger from the left edge goes back; a browser keeps its own swipe.
import { expect, test, type Page } from "@playwright/test";
import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import { PHONE_PROTOCOL } from "../src/mobile/phoneVersion";
import { serveAppHost } from "./phone-app-host";
import { servePhoneDist } from "./loopback-relay.ts";

test.use({ viewport: { width: 390, height: 600 }, locale: "en-US", hasTouch: true, isMobile: true });

const DEMO = `/p/${PHONE_PROTOCOL}/?demo=1`;
const AGENT = '[data-phone-agent="local|a1"]';
const onView = (page: Page, selector = "") => page.locator(`[data-phone-page="top"] ${selector}`);
const listTop = (page: Page) => page.locator('[data-phone-page-key="list:agents"] [data-phone-scroller]').evaluate((element) => element.scrollTop);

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

/** A finger down at the first point and along the rest, `check` run before it is let go. */
async function finger(page: Page, points: [number, number][], check: () => Promise<void> = async () => undefined): Promise<void> {
  const [first, ...rest] = points;
  if (page.context().browser()!.browserType().name() === "chromium") {
    const touch = await page.context().newCDPSession(page);
    const at = ([x, y]: [number, number]) => [{ x, y }];
    await touch.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: at(first!) });
    for (const point of rest) { await touch.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: at(point) }); await page.waitForTimeout(16); }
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
  for (const point of rest) { await tell("pointermove", point); await page.waitForTimeout(16); }
  await check();
  await tell("pointerup", points.at(-1)!);
}
/** From the left edge to `to` px, slowly enough that letting go there is no fling. */
const fromEdge = (to: number): [number, number][] => [[4, 300], ...Array.from({ length: 12 }, (_, step): [number, number] => [4 + ((to - 4) * (step + 1)) / 12, 300]), ...Array.from({ length: 10 }, (): [number, number] => [to, 300])];

test("a screen slides in over its list and off it again, and the list stands where it was read", async ({ page }) => {
  await openApp(page);
  await page.evaluate(() => document.querySelector('[data-phone-page="top"] [data-phone-scroller]')!.scrollTo(0, 180));
  await expect.poll(() => listTop(page)).toBe(180);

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
  await page.evaluate(() => document.querySelector('[data-phone-page="top"] [data-phone-scroller]')!.scrollTo(0, 180));
  await onView(page, AGENT).tap();
  await expect(page.locator("[data-phone-moving]")).toHaveCount(0);
  await onView(page, "[data-phone-reply]").fill("one more thing");
  const page1 = await onView(page).getAttribute("data-phone-page-key");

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
  expect(await onView(page).getAttribute("data-phone-page-key")).toBe(page1);
  await expect(onView(page, "[data-phone-reply]")).toHaveValue("one more thing");

  await finger(page, fromEdge(260));
  await expect(onView(page, AGENT)).toBeVisible();
  await expect(page.locator("[data-phone-page]")).toHaveCount(1);
  expect(await listTop(page)).toBe(180);
  // A finger that starts inside the page moves nothing.
  await onView(page, AGENT).tap();
  await expect(page.locator("[data-phone-moving]")).toHaveCount(0);
  await finger(page, [[120, 300], [200, 300], [330, 300]], async () => { expect((await stands(page)).front).toBe(0); });
  await expect(onView(page, "[data-phone-detail]")).toBeVisible();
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
});

test("a second press on a list's own tab, and a tap on the iPhone's status bar, take it to its top", async ({ page }) => {
  await openApp(page);
  const scroll = () => page.evaluate(() => document.querySelector('[data-phone-page="top"] [data-phone-scroller]')!.scrollTo(0, 180));
  await scroll();
  await expect.poll(() => listTop(page)).toBe(180);
  await page.locator('[data-phone-tab="agents"]').tap();
  await expect.poll(() => listTop(page)).toBe(0);
  await scroll();
  await expect.poll(() => listTop(page)).toBe(180);
  await page.evaluate(() => window.dispatchEvent(new Event("statusTap")));
  await expect.poll(() => listTop(page)).toBe(0);
});

test("a browser keeps its own back swipe: a finger from the edge moves nothing there", async ({ page }) => {
  const server: Server = createServer(servePhoneDist);
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  try {
    await page.goto(`http://127.0.0.1:${(server.address() as AddressInfo).port}${DEMO}`);
    await onView(page, AGENT).tap();
    await expect(page.locator("[data-phone-moving]")).toHaveCount(0);
    await finger(page, fromEdge(300), async () => { expect((await stands(page)).front).toBe(0); });
    await expect(onView(page, "[data-phone-detail]")).toBeVisible();
  } finally { await page.goto("about:blank"); server.closeAllConnections(); await new Promise<void>((resolve) => server.close(() => resolve())); }
});

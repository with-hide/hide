// A phone paired with a fixture daemon the way every phone pairs (mission-127): the desktop's Add device › Phone shows the
// relay QR, and an iPhone-sized page opens its address on the built phone app, whose relay socket goes to a loopback relay.
// The daemon must run with that relay's `env`.
import { devices, expect, type Browser, type BrowserContext, type Locator, type Page } from "@playwright/test";
import { routeToRelay, type LoopbackRelay } from "./loopback-relay";
import { closePhoneQr, openPhoneGroup, openPhoneQr } from "./phone-settings";
import type { Daemon } from "./hided-fixture";

/**
 * Pairs a new iPhone 13 page with the daemon over `relay`; the caller closes the returned context. `prepare` runs on the
 * context before its page opens (an init script, a route); `viewport` gives the page another phone's screen.
 */
export async function pairPhone(browser: Browser, daemon: Daemon, relay: LoopbackRelay, options: { locale?: string; viewport?: { width: number; height: number }; prepare?: (context: BrowserContext) => Promise<void> } = {}): Promise<{ context: BrowserContext; phone: Page }> {
  const settings = await browser.newPage();
  const context = await browser.newContext({ ...devices["iPhone 13"], ...(options.viewport ? { viewport: options.viewport } : {}), locale: options.locale ?? "en-US", colorScheme: "dark" });
  try {
    await routeToRelay(context, relay);
    await options.prepare?.(context);
    await settings.goto(`${daemon.origin}/#token=${daemon.token}`);
    await expect(settings.locator("[data-sidebar-overview]")).toBeVisible();
    await openPhoneGroup(settings);
    const address = await openPhoneQr(settings);
    const phone = await context.newPage();
    await phone.goto(`${relay.origin}/${new URL(address).hash}`);
    await connectButton(phone).tap();
    await expect(phone.locator('[data-phone-connected="true"]')).toBeVisible();
    // The code was spent: the window closed itself as the phone joined the list.
    await expect(settings.locator("[data-mobile-pair-dialog]")).toHaveCount(0);
    return { context, phone };
  } catch (error) {
    await context.close();
    throw error;
  } finally {
    if (await settings.locator("[data-mobile-pair-dialog]").count()) await closePhoneQr(settings);
    await settings.close();
  }
}

/** The pairing page's Connect, by its name in the page's language (English or Korean here), as a person finds it. */
export function connectButton(page: Page): Locator {
  return page.getByRole("button", { name: /^(Connect|연결)$/ });
}

/**
 * Keeps every message the phone's socket hands the app, in the clear, on each page of `context`: the session is encrypted
 * end to end, so a spec reads what the phone was told where the page has it (a browser API replaced, as
 * phone-push-platform.ts does), never off the wire. Read them with `phoneFrames`.
 */
export async function recordPhoneFrames(context: BrowserContext): Promise<void> {
  await context.addInitScript(() => {
    const frames: string[] = [];
    Object.assign(window, { phoneFrames: frames });
    const Original = window.MessageEvent as new (type: string, init?: MessageEventInit) => MessageEvent;
    window.MessageEvent = class extends Original {
      constructor(type: string, init?: MessageEventInit) {
        super(type, init);
        if (typeof init?.data === "string" && init.data.startsWith("{")) frames.push(init.data);
      }
    } as unknown as typeof MessageEvent;
  });
}

/**
 * The phone list's row of the agent in `pane`, as a person finds it: 내 차례 and 읽을 것 stand on the 알림 tab and the rest on the
 * 에이전트 tab (mission-131), so the caller names the tab its row's group is on and that tab is opened first; a task at rest stands
 * in 쉬는 중, which comes folded as the desktop 태스크 list folds it (mission-131 list-rules), so its fold is opened when the row is
 * behind it.
 */
export async function phoneRow(phone: Page, pane: string, tab: "attention" | "agents"): Promise<Locator> {
  const row = phone.locator(`[data-phone-agent$="|${pane}"]`);
  const fold = phone.locator('[data-phone-fold="group:seen"]');
  const place = phone.locator(`[data-phone-tab="${tab}"]`);
  if ((await place.getAttribute("aria-current")) !== "page") await place.tap();
  // The list is drawn: the row, or the fold it rests behind, as a tap on the row waited for before.
  await row.or(fold).first().waitFor();
  if ((await row.count()) === 0) await fold.tap();
  await expect(row).toBeVisible();
  return row;
}

/** What the phone was told on this page so far, oldest first (`recordPhoneFrames`). */
export function phoneFrames(phone: Page): Promise<string[]> {
  return phone.evaluate(() => [...(window as unknown as { phoneFrames: string[] }).phoneFrames]);
}

/** Forgets what the phone was told so far on this page. */
export async function forgetPhoneFrames(phone: Page): Promise<void> {
  await phone.evaluate(() => { (window as unknown as { phoneFrames: string[] }).phoneFrames.length = 0; });
}

/** The computer's name a relay QR carries, which the phone's pairing page shows. */
export function qrName(address: string): string {
  return (JSON.parse(Buffer.from(new URL(address).hash.slice("#pair=".length), "base64url").toString("utf8")) as { name: string }).name;
}

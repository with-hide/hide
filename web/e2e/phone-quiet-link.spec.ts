// The phone app's connection told quietly (mission-177), on the built app over its real page loads, relay session and storage: what a
// component test cannot see is what flashes between two pages and between two sockets, so every state drawn on the way is recorded.
import { expect, type Page } from "@playwright/test";
import { keptOnDisk, pairRelay, relayTest as test } from "./phone-relay-fixture";
import { screenshot } from "./wire";

test.use({ viewport: { width: 393, height: 852 }, locale: "ko-KR", hasTouch: true, isMobile: true });

/** What says the connection on any screen: the start page's owl, a list still on its way, the line of a lasting loss, the dot,
 * and a detail on its terminal. */
const SAYS = { owl: "[data-brand-owl]", waiting: "[data-phone-list-state]", line: "[data-phone-unreachable]", dot: "[data-phone-link-dot]", list: "[data-phone-agent]", terminal: "[data-phone-scrollback]" };

/** Records each of `SAYS` the moment it is drawn, over every page this one loads, in the order they came. */
async function watchStates(page: Page): Promise<string[]> {
  const seen: string[] = [];
  await page.exposeFunction("phoneSaid", (word: string) => { seen.push(word); });
  await page.addInitScript((says) => {
    const drawn = new Set<string>();
    const look = () => {
      for (const [word, selector] of Object.entries(says)) {
        const here = document.querySelector(selector) !== null;
        if (here && !drawn.has(word)) (window as unknown as { phoneSaid: (word: string) => void }).phoneSaid(word);
        if (here) drawn.add(word); else drawn.delete(word);
      }
    };
    new MutationObserver(look).observe(document, { childList: true, subtree: true });
  }, SAYS);
  return seen;
}

test("the app opens on its last list with a dot alone, and the computer's answer changes a row in place", async ({ page, relay }) => {
  const seen = await watchStates(page);
  await pairRelay(page, relay);
  await expect.poll(async () => (await keptOnDisk(page)).lists).toBeGreaterThanOrEqual(3);
  const { words } = await keptOnDisk(page);
  for (const secret of ["Review the mobile connection", "Ready for your reply", "Ship the release", "pane-one", relay.credential]) expect(words).not.toContain(secret);

  // The computer is slow to answer, so what stands meanwhile is only what the phone kept.
  relay.state.offline = true;
  await page.goto("about:blank");
  seen.length = 0;
  await page.goto(relay.origin + "/");
  const row = page.locator('[data-phone-agent="test-device|pane-one"]');
  await expect(row).toBeVisible();
  await expect(page.locator("header [data-phone-link-dot]")).toBeVisible();
  await screenshot(page, "phone-quiet-launch");
  await row.evaluate((node) => { (node as unknown as { drawnFrom: string }).drawnFrom = "kept"; });
  relay.state.requestSince = Date.now() - 60_000;
  relay.state.offline = false;
  await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
  await expect(page.locator("[data-phone-link-dot]")).toHaveCount(0);
  expect(await row.evaluate((node) => (node as unknown as { drawnFrom?: string }).drawnFrom)).toBe("kept");
  expect(new Set(seen), "nothing but the list and the dot on the way").toEqual(new Set(["list", "dot"]));

  // The computer lets this phone go: its last list goes with the pairing.
  relay.state.refusal = "revoked";
  relay.disconnect();
  await expect(page.locator('[data-phone-guidance="revoked"]')).toBeVisible();
  await expect.poll(async () => (await keptOnDisk(page)).lists).toBe(0);
});

test("a computer that answers late moves no row of the last list", async ({ page, relay }) => {
  // The hint to add a machine and what this phone kept of a View come under the list, and the line of a loss that lasts comes and goes.
  relay.state.machines = [{ machine: "mini-node", name: "Mac mini" }];
  relay.state.macName = "맥북 프로";
  relay.state.look = { id: "v-report", kind: "doc", name: "report.md", mode: "markdown", bytes: Buffer.from("# Kept report\n") };
  await pairRelay(page, relay);
  await page.locator('[data-phone-agent$="|pane-one"]').tap();
  await page.locator('[data-phone-view="looks"]').tap();
  await page.locator('[data-phone-look="v-report"]').tap();
  await expect.poll(async () => { const { looks, lists } = await keptOnDisk(page); return looks === 2 && lists >= 3; }).toBe(true);
  relay.state.offline = true;
  // Every place the row is painted at once the page has its font, whose first line at a size may be a pixel lower than the stand-in's;
  // with larger text than the page has by itself (1.25).
  await page.addInitScript(() => {
    new MutationObserver((_, seen) => {
      if (!document.head) return;
      seen.disconnect();
      document.head.append(Object.assign(document.createElement("style"), { textContent: ":root { --interface-scale: 1.5 !important; }" }));
    }).observe(document, { childList: true, subtree: true });
    const places: number[] = [];
    Object.assign(window, { rowPlaces: places });
    const look = () => {
      const row = document.querySelector('[data-phone-agent$="|pane-one"]');
      const at = row && Math.round(row.getBoundingClientRect().y * 10) / 10;
      if (at !== null && document.fonts.status === "loaded" && places.at(-1) !== at) places.push(at);
      requestAnimationFrame(look);
    };
    requestAnimationFrame(look);
  });
  await page.clock.install();
  await page.goto("about:blank");
  await page.goto(relay.origin + "/");
  await expect(page.locator('[data-phone-agent$="|pane-one"]')).toBeVisible();
  await expect(page.locator("[data-phone-add-hint]")).toBeAttached();
  await page.clock.fastForward(5_000);
  await expect(page.locator("[data-phone-unreachable]")).toBeVisible();
  await expect(page.locator("[data-phone-kept-looks]")).toBeVisible();
  // The line stands clear of the first thing under it, a group's title, whose own box starts where its words do.
  const box = async (selector: string) => (await page.locator(selector).first().boundingBox())!;
  const line = await box("[data-phone-unreachable]");
  expect(line.y + line.height).toBeLessThanOrEqual((await box("[data-phone-group] h2")).y);
  await screenshot(page, "phone-quiet-late");
  relay.state.offline = false;
  await page.clock.fastForward(15_000);
  await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
  await expect(page.locator("[data-phone-kept-looks]")).toHaveCount(0);
  await expect(page.locator("[data-phone-unreachable]")).toHaveCount(0);
  // Two frames on, a place the answer moved the row to has been painted and read.
  expect(await page.evaluate(() => new Promise<number[]>((resolve) => { requestAnimationFrame(() => requestAnimationFrame(() => resolve((window as unknown as { rowPlaces: number[] }).rowPlaces))); }))).toHaveLength(1);
});

test("a kept row pressed before the computer answers opens on its conversation, which fills in under the reply being written", async ({ page, relay }) => {
  const seen = await watchStates(page);
  relay.state.answer = true;
  await pairRelay(page, relay);
  await expect.poll(async () => (await keptOnDisk(page)).lists).toBeGreaterThanOrEqual(3);
  relay.state.offline = true;
  await page.clock.install();
  await page.goto("about:blank");
  seen.length = 0;
  await page.goto(relay.origin + "/");
  await page.locator('[data-phone-agent="test-device|pane-one"]').tap();
  await expect(page.locator('[data-phone-view="conversation"]')).toHaveAttribute("data-state", "active");
  await expect(page.locator("[data-desk-thread-reading]")).toBeVisible();
  const reply = page.locator("[data-phone-reply]");
  await reply.fill("half a reply");
  await reply.evaluate((field: HTMLTextAreaElement) => { field.setSelectionRange(4, 4); (field as unknown as { begun: boolean }).begun = true; });
  await screenshot(page, "phone-quiet-kept-row");
  // It answers later than the dot stands alone: the line of a lasting loss comes, and what is written stays under its keyboard.
  await page.clock.fastForward(5_000);
  await expect(page.locator("[data-phone-unreachable]")).toBeVisible();
  relay.state.offline = false;
  await page.clock.fastForward(15_000);
  await expect(page.getByText("The encrypted connection is ready.", { exact: true })).toBeVisible();
  await expect(reply).toBeFocused();
  await expect(reply).toHaveValue("half a reply");
  // The field it was begun in, with its caret: another one in its place closes the phone's keyboard.
  expect(await reply.evaluate((field: HTMLTextAreaElement) => [(field as unknown as { begun?: boolean }).begun, field.selectionStart])).toEqual([true, 4]);
  expect(seen, "never the terminal on the way").not.toContain("terminal");
});

test("a drop that ends at once draws a dot and no line, on the list and over a conversation's keyboard", async ({ page, relay }) => {
  const seen = await watchStates(page);
  relay.state.macName = "맥북 프로";
  await pairRelay(page, relay);
  // The dot's place beside the title takes no room from a name that fits.
  expect(await page.locator("[data-phone-host-picker] .truncate").evaluate((name) => name.scrollWidth - name.clientWidth)).toBe(0);
  const again = async () => {
    const greeted = relay.received.filter((frame) => frame.client_kind === "phone").length;
    seen.length = 0;
    relay.disconnect();
    await expect.poll(() => relay.received.filter((frame) => frame.client_kind === "phone").length).toBe(greeted + 1);
    await expect(page.locator("[data-phone-link-dot]")).toHaveCount(0);
    expect(seen).toEqual(["dot"]);
  };
  await again();
  await page.locator('[data-phone-agent="test-device|pane-one"]').tap();
  const reply = page.locator("[data-phone-reply]");
  await reply.fill("half a reply");
  await reply.focus();
  await again();
  // The field was never switched off, which on a phone would have closed the keyboard under the words.
  await expect(reply).toBeFocused();
  await expect(reply).toHaveValue("half a reply");
});

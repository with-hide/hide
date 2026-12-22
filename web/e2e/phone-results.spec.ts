// An agent's results on the built phone app (mission-177), in a real browser, for what a component test cannot see: a PDF's pages
// drawn by its reader under the app's own content policy, the reader's place kept across the viewer, and what the phone keeps of a
// View on its disk, opened again in a page that never reached the computer and gone with the pairing.
import { expect, type Page } from "@playwright/test";
import { pairRelay, relayTest as test } from "./phone-relay-fixture";
import { PHONE_PROTOCOL } from "../src/mobile/phoneVersion";
import { unchangedForFrames } from "./wait";
import { screenshot } from "./wire";

test.use({ viewport: { width: 393, height: 852 }, locale: "ko-KR", hasTouch: true, isMobile: true });

/** The pixels a drawn page holds: some darker than paper, so an empty canvas does not pass. */
const inked = (page: Page, at: number) => page.locator(`[data-pdf-page="${at}"] canvas`).evaluate((canvas) => {
  const { width, height } = canvas as HTMLCanvasElement;
  const { data } = (canvas as HTMLCanvasElement).getContext("2d")!.getImageData(0, 0, width, height);
  let dark = 0;
  for (let pixel = 0; pixel < data.length; pixel += 4) if (data[pixel]! < 128) dark += 1;
  return dark;
});

test("a turn's results open from its words in one viewer, page through a PDF and an HTML page, and go back to the same place", async ({ page, relay }) => {
  await page.goto(`${relay.origin}/p/${PHONE_PROTOCOL}/?demo=1`);
  await page.locator('[data-phone-agent="local|a2"]').tap();
  await page.locator('[data-phone-view="conversation"]').tap();
  const rows = page.locator("[data-phone-turn-look]");
  await expect(rows).toHaveCount(3);
  await screenshot(page, "phone-results-turn");
  const box = page.locator("[data-desk-thread-conversation]");
  // Short of its end, so the place it returns to is the reader's and not the foot every conversation opens at.
  await page.setViewportSize({ width: 393, height: 520 });
  await box.hover();
  await page.mouse.wheel(0, -60);
  const fromEnd = () => box.evaluate((element) => element.scrollHeight - element.clientHeight - element.scrollTop);
  await expect.poll(fromEnd).toBeGreaterThan(30);
  // The wheel's glide has come to rest.
  await unchangedForFrames(page, fromEnd);
  // From the conversation's own top: what is seen by then may change the lines around it.
  const place = async () => (await rows.first().boundingBox())!.y - (await box.boundingBox())!.y;
  const before = await place();

  // The first row stands whole in view, so the tap scrolls nothing.
  await rows.first().tap();
  const pager = page.locator("[data-phone-look-pager]");
  await expect(pager).toHaveAttribute("data-phone-look-pager", "1/4");
  await page.locator('[data-phone-look-page="next"]').tap();
  await expect(page.locator('[data-phone-look-state="image"]')).toBeVisible();
  await page.locator('[data-phone-look-page="next"]').tap();
  await expect(page.locator("[data-phone-viewing]")).toHaveAttribute("data-phone-viewing", "checkout-quote.pdf");
  await expect(page.locator("[data-pdf-page]")).toHaveCount(3);
  await expect.poll(() => inked(page, 1)).toBeGreaterThan(200);
  // Each page is the screen's width, and the head follows the page in the middle of the screen.
  const sheet = (await page.locator('[data-pdf-page="1"]').boundingBox())!;
  expect(sheet.width).toBeGreaterThan(393 - 40);
  await expect(page.locator("[data-phone-look-pdf-page]")).toHaveAttribute("data-phone-look-pdf-page", "1");
  await page.locator('[data-phone-look-state="pdf"]').evaluate((element) => { element.scrollTop = element.scrollHeight; });
  await expect(page.locator("[data-phone-look-pdf-page]")).toHaveAttribute("data-phone-look-pdf-page", "3");
  await expect.poll(() => inked(page, 3)).toBeGreaterThan(50);
  await screenshot(page, "phone-results-pdf");

  // Two fingers apart zoom around the point between them, and never smaller than the width it opened at.
  const input = await page.context().newCDPSession(page);
  const touch = (type: "touchStart" | "touchMove" | "touchEnd", spread: number | null) => input.send("Input.dispatchTouchEvent", { type, touchPoints: spread === null ? [] : [-1, 1].map((side, id) => ({ x: 196 + side * spread, y: 260, id })) });
  const zoom = async () => Number(await page.locator('[data-phone-look-state="pdf"]').getAttribute("data-phone-look-zoom"));
  await touch("touchStart", 40);
  for (const spread of [50, 60, 80]) await touch("touchMove", spread);
  await touch("touchEnd", null);
  await expect.poll(zoom).toBeGreaterThan(1.5);
  await touch("touchStart", 80);
  for (const spread of [60, 40, 20]) await touch("touchMove", spread);
  await touch("touchEnd", null);
  await expect.poll(zoom).toBe(1);

  await page.locator('[data-phone-back="conversation"]').tap();
  await expect(rows.first()).toBeVisible();
  await expect.poll(async () => Math.abs((await place()) - before)).toBeLessThan(3);
});

test("a change opens with the agent's own file unfolded and in view at the end of a list longer than the screen", async ({ page, relay }) => {
  const picture = (at: number) => ({ path: `assets/menu/menu-${at}.png`, status: "modified" as const, added: null, removed: null, binary: true });
  const code = (path: string) => ({ path, status: "modified" as const, added: 30, removed: 0, binary: false });
  const files = [...Array.from({ length: 20 }, (_, at) => picture(at + 1)), code("src/checkout/cart.ts"), code("src/checkout/discount.ts")];
  const hunks = `@@ -1,0 +1,30 @@\n${Array.from({ length: 30 }, (_, at) => `+  line ${at + 1}\n`).join("")}`;
  relay.state.look = { id: "v-diff", kind: "changes", name: "discount.ts", changes: { files, opened: 21, count: 22, added: 60, removed: 0 }, hunks };
  await pairRelay(page, relay);
  await page.locator('[data-phone-agent$="|pane-one"]').tap();
  await page.locator('[data-phone-view="looks"]').tap();
  await page.locator('[data-phone-look="v-diff"]').tap();
  const file = (path: string) => page.locator(`[data-phone-look-file="${path}"]`);
  await expect(file("src/checkout/discount.ts").locator('[data-phone-look-line="added"]')).toHaveCount(30);
  await expect(file("src/checkout/cart.ts").locator("[data-phone-look-fold]")).toHaveAttribute("aria-expanded", "false");
  // Its name stands at the top of the list with its lines under it, which it could not before they came.
  const top = async (path: string) => (await file(path).boundingBox())!.y - (await page.locator('[data-phone-look-state="changes"]').boundingBox())!.y;
  await expect.poll(async () => Math.abs(await top("src/checkout/discount.ts"))).toBeLessThan(3);
  await expect(page.locator("[data-phone-viewing] h1")).toHaveText("바뀐 코드 · discount.ts");
  await screenshot(page, "phone-results-opened-file");

  // Opened again on another file: the copy this phone kept stands first, and the newer list's own file takes over from it.
  relay.state.look = { ...relay.state.look, changes: { files, opened: 20, count: 22, added: 60, removed: 0 }, hunks };
  await page.locator('[data-phone-back="looks"]').tap();
  await page.locator('[data-phone-look="v-diff"]').tap();
  await expect(file("src/checkout/cart.ts").locator('[data-phone-look-line="added"]')).toHaveCount(30);
  await expect(file("src/checkout/discount.ts").locator("[data-phone-look-fold]")).toHaveAttribute("aria-expanded", "false");
  await expect.poll(async () => Math.abs(await top("src/checkout/cart.ts"))).toBeLessThan(3);
});

/** Every word of the phone's own copies on disk, so one left in the clear anywhere is found. */
const onDisk = (page: Page) => page.evaluate(async () => {
  const database = await new Promise<IDBDatabase>((resolve, reject) => { const open = indexedDB.open("hide-phone-looks"); open.onsuccess = () => resolve(open.result); open.onerror = () => reject(open.error); });
  const names = [...database.objectStoreNames];
  const rows = (await Promise.all(names.map((name) => new Promise<unknown[]>((resolve) => { const read = database.transaction(name).objectStore(name).getAll(); read.onsuccess = () => resolve(read.result); })))).flat();
  database.close();
  const words = (value: unknown): string => value instanceof ArrayBuffer || value instanceof Uint8Array ? new TextDecoder("latin1").decode(value) : value && typeof value === "object" ? Object.values(value).map(words).join("\n") : String(value);
  return { rows: rows.length, words: words(rows) };
});

test("a View looked at opens again in a page that cannot reach the computer, is unreadable on disk, and goes with the pairing", async ({ page, relay }) => {
  relay.state.look = { id: "v-report", kind: "doc", name: "report-name.md", mode: "markdown", bytes: Buffer.from("# Kept report\n\nprivate-words-of-the-report\n") };
  await pairRelay(page, relay);
  await page.locator('[data-phone-agent$="|pane-one"]').tap();
  await page.locator('[data-phone-view="looks"]').tap();
  await page.locator('[data-phone-look="v-report"]').tap();
  await expect(page.locator('[data-phone-look-state="markdown"]')).toContainText("private-words-of-the-report");
  await expect.poll(async () => (await onDisk(page)).rows).toBe(2);
  const { words } = await onDisk(page);
  for (const secret of ["private-words", "report-name", "v-report", "pane-one", relay.credential]) expect(words).not.toContain(secret);

  // The computer goes to sleep and the app is opened anew: no list comes, and the View is still here.
  relay.state.offline = true;
  relay.disconnect();
  await page.reload();
  const kept = page.locator("[data-phone-kept-looks]");
  await expect(kept).toBeVisible();
  await kept.locator('[data-phone-look="v-report"]').tap();
  await expect(page.locator("[data-phone-kept-look]")).toContainText("private-words-of-the-report");
  await expect(page.locator("[data-phone-look-copy]")).toContainText("전에 받은 내용");
  await screenshot(page, "phone-results-kept");

  // It wakes, and lets this phone go: the copy goes with the pairing.
  relay.state.offline = false;
  relay.state.refusal = "revoked";
  await expect.poll(async () => (await onDisk(page)).rows).toBe(0);
});

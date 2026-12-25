import { expect, type Page } from "@playwright/test";
import qrcode from "qrcode-generator";
import { screenshot } from "./wire";
import { atRest, LOOK_CHUNK, NEWER_STARTS, openSettings, pairRelay, relayTest, startPhoneRelay } from "./phone-relay-fixture";
import { serveAppHost } from "./phone-app-host";
import { installBrowserPush } from "./phone-push-platform";
import { PHONE_PROTOCOL } from "../src/mobile/phoneVersion";
import { openHead, openLooks } from "./phone-head";
const test = relayTest;
test.use({ viewport: { width: 390, height: 844 }, locale: "en-US" });

test.describe("narrow heads", () => {
  test.use({ viewport: { width: 320, height: 700 }, hasTouch: true, isMobile: true });

  // UI_BEHAVIOR.md, The phone app: the detail's title and the line under it, and what a press on them opens, stay in the screen on
  // a narrow phone (I-17), and a View's head keeps its name, what it is and its pages inside the screen however long the name (I-65).
  test("a detail's head, what its title opens and a View's head stay inside a 320-wide screen without overlapping", async ({ page, relay }) => {
    await page.goto(`${relay.origin}/p/${PHONE_PROTOCOL}/?demo=1`);
    await page.locator('[data-phone-agent="local|a1"]').tap();
    const title = page.locator("[data-phone-detail] header h1").first();
    const line = page.locator("[data-phone-detail] [data-phone-head-line]");
    await expect(title).toBeVisible();
    await expect(line).toBeVisible();
    await atRest(page);
    // Two lines on the narrowest phone, both short of the way to the terminal at their right.
    const other = (await page.locator('[data-phone-view="terminal"]').boundingBox())!;
    for (const part of [title, line]) { const box = (await part.boundingBox())!; expect(box.x + box.width).toBeLessThanOrEqual(other.x); }
    expect((await line.boundingBox())!.height).toBeLessThan(28);
    // What its title opens is whole inside the screen.
    const sheet = await openHead(page);
    for (const row of await sheet.locator("h2, [data-slot=row-button]").all()) { const box = (await row.boundingBox())!; expect([box.x >= 0, box.x + box.width <= 320]).toEqual([true, true]); }
    await page.keyboard.press("Escape");
    await expect(sheet).toHaveCount(0);
    const spill = () => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    expect(await spill()).toBeLessThanOrEqual(0);
    // The operator's words are a bubble at the right, as in a bot's conversation, with no face, name or time (mission-184).
    const mine = (await page.locator('[data-desk-thread-line="user"] p').first().boundingBox())!;
    await expect(page.locator('[data-desk-message="me"] [data-desk-message-head]')).toHaveCount(0);
    // At the message's own 16 px inset, with no second padding round the list.
    expect(Math.abs(320 - 16 - mine.x - mine.width)).toBeLessThanOrEqual(1);
    expect(mine.width).toBeLessThanOrEqual(320 * 0.72);

    await page.locator('[data-phone-back="true"]').tap();
    await page.locator('[data-phone-agent="local|a2"]').tap();
    await openLooks(page);
    await page.locator("[data-phone-look]").first().tap();
    const head = page.locator("[data-phone-viewing]");
    await expect(head).toBeVisible();
    await expect(head.locator("[data-phone-look-pager]")).toBeVisible();
    for (const part of await head.locator("h1, [data-phone-head-line], [data-phone-look-pager]").all()) {
      const box = (await part.boundingBox())!;
      expect(box.x + box.width).toBeLessThanOrEqual(320);
    }
    expect(await spill()).toBeLessThanOrEqual(0);
  });
});

test.describe("a mission's page", () => {
  // Low enough that the mission's steps are longer than the screen.
  test.use({ viewport: { width: 360, height: 420 }, hasTouch: true, isMobile: true });

  /** Eight steps, six of them side by side. */
  const step = (key: string, after: string[], over: Record<string, unknown> = {}) => ({ key, title: `Step ${key}`, kind: "change", depends_on: after, status: "working", blocked: null, delivery: "pr", pr: null, pr_state: null, base_pr: null, stage: null, attention: null, landing: null, agent_runtime: "running", worker_agent: "claude", agent: null, escalation: null, ...over });
  const missions = (over: Record<string, unknown>) => ({ type: "missions", failed: false, items: [{
    id: "mission-one", title: "Ship the release", device_id: "test-device", device_label: null, status: "running", decision: null, question: null, answer: null, answer_failed: null, landing_order: [], created_at_unix_ms: 1, started_at_unix_ms: 1, closed_at_unix_ms: null, stale: false,
    conductor: { present: true, takes_answers: true, name: "Conductor", agent_kind: "claude", agent: null },
    nodes: [step("a", []), ...["b", "c", "d", "e", "f", "g"].map((key) => step(key, ["a"])), step("h", ["b", "c", "d", "e", "f", "g"], { status: "planned" })], ...over,
  }] }) as unknown as Parameters<Awaited<ReturnType<typeof startPhoneRelay>>["tell"]>[0];
  const QUESTION = { decision: "Sign the build?", question: { key: 2, why: null, options: ["Sign it", "Wait"], recommend: 1, node: "b", asked_at_unix_ms: 1 } };

  // A question that comes over the steps is laid out over what is read, and a WebKit holds nothing in place by itself, so only a real
  // scroller shows whether the page does (`useStillUnder`); the head's own place is the browser's too.
  test("scrolls as one from its large title to its last step, and a question that comes while the steps are read moves none and is one press away", async ({ page, relay }) => {
    await pair(page, relay);
    await relay.tell(missions({}));
    await page.locator('[data-phone-tab="missions"]').click();
    await page.locator('[data-phone-mission="mission-one"]').click();
    await atRest(page);
    const scroller = page.locator('[data-phone-page="top"] > [data-phone-scroller]');
    const small = page.locator("[data-phone-head-small]");
    await expect(small).toHaveAttribute("data-phone-head-small", "false");
    const asked = missions(QUESTION);
    // The first step half under the bar is read too: a card that comes over it and goes moves none.
    const second = page.locator('[data-phone-step="b"]');
    await scroller.evaluate((element) => { element.scrollTop += element.querySelector("[data-phone-mission-steps]")!.getBoundingClientRect().top - element.querySelector("header")!.getBoundingClientRect().bottom + 10; });
    const near = (await second.boundingBox())!.y;
    /** How far it stands from there, once the frame that draws the change is over. */
    const moved = () => expect.poll(async () => Math.abs((await second.boundingBox())!.y - near));
    await relay.tell(asked);
    await expect(page.locator("[data-phone-question]")).toHaveCount(1);
    await moved().toBeLessThan(1);
    await relay.tell(missions({}));
    await expect(page.locator("[data-phone-question]")).toHaveCount(0);
    await moved().toBeLessThan(1);
    const last = page.locator('[data-phone-step="h"]');
    await last.scrollIntoViewIfNeeded();
    // The title went up with the page; the bar that stayed says it.
    await expect(small).toHaveAttribute("data-phone-head-small", "true");
    await expect(small).toBeInViewport();
    await expect(page.locator("[data-phone-head-asks]")).toHaveCount(0);
    expect(await scroller.evaluate((element) => element.scrollWidth - element.clientWidth)).toBe(0);

    const at = async () => (await last.boundingBox())!.y;
    const read = await at();
    await relay.tell(asked);
    const asks = page.locator("[data-phone-head-asks]");
    await expect(asks).toBeVisible();
    await expect(page.locator("[data-phone-question]")).not.toBeInViewport();
    await expect.poll(async () => Math.abs(await at() - read)).toBeLessThan(1);
    await asks.tap();
    await expect(page.locator("[data-phone-question]")).toBeInViewport();
    await expect.poll(() => scroller.evaluate((element) => element.scrollTop)).toBe(0);
  });

  // An Android's browser scrolls a field it made room for up to the page's top, under the bar and past the question it answers. No
  // headless browser has that keyboard, so the test makes both moves in its place: the page made shorter, and the scroll.
  test("the field of a written answer stands whole over the keyboard with the question in sight, until a finger scrolls the page, and again from a press on it", async ({ page, relay }) => {
    await page.setViewportSize({ width: 360, height: 780 });
    await pair(page, relay);
    await relay.tell(missions(QUESTION));
    await page.locator('[data-phone-tab="missions"]').click();
    await page.locator('[data-phone-mission="mission-one"]').click();
    await atRest(page);
    await page.locator("[data-phone-answer-own]").tap();
    const field = page.locator("[data-phone-answer-input]");
    await expect(field).toBeFocused();
    await page.setViewportSize({ width: 360, height: 420 });
    const scroller = page.locator('[data-phone-page="top"] > [data-phone-scroller]');
    const under = () => scroller.evaluate((element) => { element.scrollTop += element.querySelector("[data-phone-answer-input]")!.getBoundingClientRect().top; return element.scrollTop; });
    /** The field between the bar and the page's foot, and the question over it. */
    const seen = () => expect.poll(() => scroller.evaluate((element) => {
      const at = (selector: string) => element.querySelector(selector)!.getBoundingClientRect();
      return at("[data-phone-answer-input]").bottom <= innerHeight && at("[data-phone-question]").bottom > at("header").bottom;
    }));
    await under();
    await seen().toBe(true);
    // The page is the person's again from the first touch.
    await scroller.dispatchEvent("touchstart");
    const left = await under();
    await expect.poll(() => scroller.evaluate((element) => element.scrollTop)).toBe(left);
    await seen().toBe(false);
    // A keyboard put away and called back by a press on the field, which kept the cursor all along.
    await page.setViewportSize({ width: 360, height: 780 });
    await scroller.evaluate((element) => { element.scrollTop = 0; });
    // The press is over before the keyboard rises: Chromium tells of it after the finger's own events.
    const pressed = await field.evaluateHandle((element) => ({ done: new Promise<void>((done) => element.addEventListener("click", () => done(), { once: true })) }));
    // Pressed where it stands: a locator's own press would scroll the page to it first.
    const at = (await field.boundingBox())!;
    await page.touchscreen.tap(at.x + at.width / 2, at.y + at.height / 2);
    await pressed.evaluate(({ done }) => done);
    await page.setViewportSize({ width: 360, height: 420 });
    await under();
    await seen().toBe(true);
  });
});

const pair = pairRelay;

test("QR clears its secret, pairs over Noise and uses the shared conversation, terminal and reply UI", async ({ page, relay }) => {
  // A camera/link can return to a root page that is already open (same-document navigation).
  await page.goto(relay.origin + "/");
  await expect(page.getByRole("heading", { name: "Connect your computer" })).toBeVisible();
  await page.goto(relay.origin + "/" + new URL(relay.qr).hash);
  await expect(page.getByRole("heading", { name: relay.pairing.name, exact: true })).toBeVisible();
  await expect(page).not.toHaveURL(/#pair=/);
  await expect(page.locator('img[src="x"]')).toHaveCount(0);
  await page.getByRole("button", { name: "Connect", exact: true }).click();
  await expect(page).toHaveURL(new RegExp(`/p/${PHONE_PROTOCOL}/\\?host=`));
  await expect(page.locator('[data-phone-agent="test-device|pane-one"]')).toBeVisible();
  await expect(page.locator("[data-phone-install-hint]")).toBeVisible();
  await page.locator('[data-phone-agent="test-device|pane-one"]').click();
  await expect(page.getByText("The encrypted connection is ready.", { exact: true })).toBeVisible();
  await page.locator('[data-phone-view="terminal"]').click();
  await expect(page.getByText("terminal output from device", { exact: true })).toBeVisible();
  await page.locator("[data-phone-reply]").fill("Proceed once");
  await page.locator("[data-phone-send]").click();
  await expect(page.locator("[data-phone-reply]")).toHaveValue("");
  await page.locator('[data-phone-key="enter"]').click();
  await expect.poll(() => relay.received.filter((frame) => frame.type === "input").length).toBe(2);
  expect(relay.received.filter((frame) => frame.type === "input")).toMatchObject([{ text: "Proceed once" }, { key: "enter" }]);
  expect(relay.plaintext.every((frame) => JSON.parse(frame).type === "phone")).toBe(true);
  expect(relay.plaintext.join("")).not.toContain(relay.pairing.code);
  expect(relay.plaintext.join("")).not.toContain(relay.credential);
  expect(relay.errors).toEqual([]);
});

test("host picker reports counts, reconnects without repeating a reply and routes a push link to its agent", async ({ page, relay }) => {
  await pair(page, relay);
  await page.getByRole("button", { name: relay.pairing.name, exact: true }).click();
  await expect(page.locator('[data-phone-counts="1:2"]')).toBeVisible();
  await expect(page.getByRole("button", { name: "Add device" })).toBeVisible();
  await page.keyboard.press("Escape");
  await page.locator('[data-phone-agent="test-device|pane-one"]').click();
  await expect(page.getByText("The encrypted connection is ready.", { exact: true })).toBeVisible();
  await page.clock.install();
  relay.state.dropInputReply = true;
  await page.locator("[data-phone-reply]").fill("Apply this reply once");
  await page.locator("[data-phone-send]").click();
  await expect.poll(() => relay.received.filter((frame) => frame.type === "input").length).toBe(1);
  // The loss is a dot beside the title first, then a line that says it is being reached, then that it is off or asleep.
  await expect(page.locator("header [data-phone-link-dot]")).toBeVisible();
  await expect(page.locator("[data-phone-unreachable]")).toHaveCount(0);
  await page.clock.fastForward(5_000);
  await expect(page.locator("[data-phone-unreachable]")).toContainText(`Reconnecting to ${relay.pairing.name}`);
  await page.clock.fastForward(25_000);
  await expect(page.locator("[data-phone-unreachable]")).toContainText("Hide turned off or is asleep");
  await expect(page.locator("[data-phone-unreachable]")).not.toContainText("Tailscale");
  relay.state.offline = false;
  await page.clock.fastForward(15_000);
  await expect(page.locator("[data-phone-reply]")).toBeEnabled();
  await expect(page.locator("[data-phone-unreachable]")).toHaveCount(0);
  expect(relay.appliedInputs).toEqual(["Apply this reply once"]);
  await page.goto(`${relay.origin}/?host=${relay.pairing.room}&open=test-device%7Cpane-one`);
  await expect(page.locator('[data-phone-detail="test-device|pane-one"]')).toBeVisible();
  expect(relay.received.filter((frame) => frame.type === "input")).toMatchObject([{ text: "Apply this reply once" }]);
  expect(relay.appliedInputs).toEqual(["Apply this reply once"]);
});

// UI_BEHAVIOR.md, The phone app: another computer of the bundle's own version takes the open one's place on this page. A page load
// would lose the marker the test leaves on `window`, which only a browser across the real relay and Noise sessions can show.
test("choosing another computer of the same version swaps it in place, and Back returns to the first", async ({ page, relay }) => {
  const second = await startPhoneRelay();
  relay.relayEndpoints.set(second.pairing.room, second.wsUrl);
  relay.state.macName = "MacBook";
  second.state.macName = "Mac mini";
  second.state.pane = "pane-two";
  try {
    await pair(page, relay);
    await page.goto(relay.origin + "/" + new URL(second.qr).hash);
    await page.getByRole("button", { name: "Connect", exact: true }).click();
    await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
    await expect(page.locator("[data-phone-host-picker]")).toContainText("Mac mini");
    await page.evaluate(() => { (window as Window & { samePage?: boolean }).samePage = true; });
    const samePage = () => page.evaluate(() => (window as Window & { samePage?: boolean }).samePage === true);
    await page.locator("[data-phone-host-picker]").click();
    await page.locator("[data-phone-host]", { hasText: "MacBook" }).click();
    await expect(page).toHaveURL(new RegExp(`/p/${PHONE_PROTOCOL}/\\?host=${relay.pairing.room}$`));
    await expect(page.locator("[data-phone-host-picker]")).toContainText("MacBook");
    await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
    await expect(page.locator('[data-phone-agent="test-device|pane-one"]')).toBeVisible();
    await expect(page.locator('[data-phone-agent="test-device|pane-two"]')).toHaveCount(0);
    await expect(page.locator('[data-phone-tabs="agents"]')).toBeVisible();
    expect(await samePage()).toBe(true);
    // Back is the page the second computer was paired on, whose address still says it was a pairing.
    await page.goBack();
    await expect(page).toHaveURL(new RegExp(`/p/${PHONE_PROTOCOL}/\\?host=${second.pairing.room}(&|$)`));
    await expect(page.locator("[data-phone-host-picker]")).toContainText("Mac mini");
    await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
    await expect(page.locator('[data-phone-agent="test-device|pane-two"]')).toBeVisible();
    expect(await samePage()).toBe(true);
    expect(relay.errors).toEqual([]);
    expect(second.errors).toEqual([]);
  } finally { await page.goto("about:blank"); await second.stop(); }
});

for (const surface of ["root", "picker"]) {
  test(`the ${surface} refuses a saved device's changed protocol before Noise or authentication`, async ({ page, relay }) => {
    const second = await startPhoneRelay();
    relay.relayEndpoints.set(second.pairing.room, second.wsUrl);
    try {
      await pair(page, relay);
      await page.goto("about:blank");
      relay.state.protocol = 9;
      relay.received.length = relay.plaintext.length = relay.wire.binaryFrames = 0;
      if (surface === "root") await page.goto(relay.origin + "/?list=1");
      else {
        await page.goto(relay.origin + "/" + new URL(second.qr).hash);
        await page.getByRole("button", { name: "Connect", exact: true }).click();
        await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
        await page.getByRole("button", { name: second.pairing.name, exact: true }).click();
      }
      await expect.poll(() => relay.plaintext.length).toBeGreaterThan(0);
      await expect(page.getByText(`Phone app ${PHONE_PROTOCOL} · Computer 9`, { exact: true })).toBeVisible();
      expect(relay.wire.binaryFrames).toBe(0);
      expect(relay.received).toEqual([]);
      await page.getByRole("button", { name: new RegExp(`Phone app ${PHONE_PROTOCOL} · Computer 9`) }).click();
      await expect(page.getByRole("heading", { name: "Update Hide on this computer" })).toBeVisible();
      expect(relay.wire.binaryFrames).toBe(0);
      expect(relay.received).toEqual([]);
    } finally { await page.goto("about:blank"); await second.stop(); }
  });
}

test("unsupported device shows both protocol versions and lets the user choose another", async ({ page, relay }) => {
  relay.state.protocol = 9;
  await page.goto(relay.origin + "/" + new URL(relay.qr).hash);
  await page.getByRole("button", { name: "Connect", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Update Hide on this computer" })).toBeVisible();
  await expect(page.getByText("Phone app", { exact: true })).toBeVisible();
  await expect(page.getByText("Computer", { exact: true })).toBeVisible();
  await expect(page.getByText("9", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Choose another computer" }).click();
  await expect(page.getByRole("heading", { name: "Connect your computer" })).toBeVisible();
});

// Opening the app with one saved computer goes straight to it, so the device list must still be reachable and stay put
// once chosen: the loader's decision and the bundle's way back cross a page load, which no unit test sees.
test("one saved device opens at launch, and Choose another computer keeps the list", async ({ page, relay }) => {
  await pair(page, relay);
  await page.goto("about:blank");
  await page.goto(relay.origin + "/");
  await expect(page).toHaveURL(new RegExp(`/p/${PHONE_PROTOCOL}/\\?host=${relay.pairing.room}`));
  await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
  // What an address asks of its computer reaches the bundle: here, a mission.
  await page.goto("about:blank");
  await page.goto(`${relay.origin}/?host=${relay.pairing.room}&mission=m1`);
  await expect(page).toHaveURL(new RegExp(`/p/${PHONE_PROTOCOL}/\\?host=${relay.pairing.room}&mission=m1$`));
  // A device the app cannot open: its screen's way back is the list, which does not open the device again.
  relay.state.protocol = 9;
  await page.goto("about:blank");
  await page.goto(relay.origin + "/");
  await expect(page.getByRole("heading", { name: "Update Hide on this computer" })).toBeVisible();
  await page.getByRole("button", { name: "Choose another computer" }).click();
  await expect(page).toHaveURL(relay.origin + "/?list=1");
  await expect(page.getByRole("heading", { name: "Computers", exact: true })).toBeVisible();
  await expect(page.locator("[data-phone-host]")).toContainText(relay.pairing.name);
  await expect(page.locator("[data-phone-add]")).toBeVisible();
  await expect(page.locator("[data-phone-demo-entry]")).toBeVisible();
  await expect(page).toHaveURL(relay.origin + "/?list=1");
});

// Opening a saved computer costs one relay connection: the start page opens the bundle at the protocol the computer was last seen at,
// and the bundle's own join checks it. A computer that moved hands its new number back once, with no second ask and no reload loop.
// An e2e because the start page and the bundle are two page loads whose relay connections only a real browser load counts.
test("a saved computer opens on one relay connection, and a moved protocol comes back from that join once", async ({ page, relay }) => {
  await pair(page, relay);
  const joins = () => relay.plaintext.filter((text) => (JSON.parse(text) as { type?: string }).type === "phone").length;
  await page.goto("about:blank");
  relay.plaintext.length = 0;
  await page.goto(relay.origin + "/");
  await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
  expect(joins()).toBe(1);
  // The computer now speaks a protocol this app carries no bundle for: its one join says so and the update screen stays.
  relay.state.protocol = 9;
  await page.goto("about:blank");
  relay.plaintext.length = 0;
  await page.goto(relay.origin + "/");
  await expect(page.getByRole("heading", { name: "Update Hide on this computer" })).toBeVisible();
  // The handed-back number answered that load only; the address is the computer's again.
  await expect(page).toHaveURL(new RegExp(`/\\?host=${relay.pairing.room}$`));
  expect(joins()).toBe(1);
});

for (const [reason, copy] of [["code_expired", "expired"], ["phone_limit", "4"]]) {
  test(`pairing refusal ${reason} uses the existing guidance`, async ({ page, relay }) => {
    relay.state.refusal = reason!;
    await page.goto(relay.origin + "/" + new URL(relay.qr).hash);
    await page.getByRole("button", { name: "Connect", exact: true }).click();
    await expect(page.locator("[data-phone-guidance]")).toContainText(copy!);
  });
}

// A Safari tab's workers have no push; the revoked device's cleanup must not read as a storage failure.
test("a revoked device stays listed as disconnected, never dials again and pairs anew", async ({ page, relay }) => {
  await page.addInitScript(() => { Object.defineProperty(ServiceWorkerRegistration.prototype, "pushManager", { configurable: true, get: () => undefined }); });
  await pair(page, relay);
  relay.state.refusal = "revoked";
  await page.reload();
  await expect(page.locator('[data-phone-guidance="revoked"]')).toContainText("revoked");
  await expect(page.getByText("Your computers couldn't be saved", { exact: false })).toHaveCount(0);
  const hosts = () => page.evaluate(() => JSON.parse(localStorage.getItem("hide.phone.hosts.v1") ?? "[]") as { room: string; name: string; credential: string | null }[]);
  await expect.poll(hosts).toEqual([expect.objectContaining({ room: relay.pairing.room, name: relay.pairing.name, credential: null })]);
  await page.getByRole("button", { name: "Choose another computer" }).click();
  const row = page.locator(`[data-phone-host-revoked="${relay.pairing.room}"]`);
  await expect(row).toContainText(relay.pairing.name);
  await expect(row).toContainText("Disconnected");
  await expect(row).toContainText("Unused for 7 days, or disconnected on this computer");
  // 컴퓨터 지우기 is the row's menu (a long press, or a right-click), not a button on it.
  await expect(row.getByRole("button", { name: "Remove computer" })).toHaveCount(0);
  await row.click({ button: "right" });
  await expect(page.getByRole("menuitem", { name: "Remove computer" })).toBeVisible();
  await page.keyboard.press("Escape");
  // A link to the device shows the refusal without dialing it.
  relay.plaintext.length = 0;
  await page.goto(`${relay.origin}/p/${PHONE_PROTOCOL}/?host=${relay.pairing.room}`);
  await expect(page.locator('[data-phone-guidance="revoked"]')).toBeVisible();
  expect(relay.plaintext).toEqual([]);
  await page.goto(relay.origin + "/");
  await row.getByRole("button", { name: "Reconnect" }).click();
  // 다시 연결 opens 컴퓨터 추가, the add page every 기기 추가 opens.
  await expect(page).toHaveURL(relay.origin + "/?add=1");
  await expect(page.getByRole("heading", { name: "Add a computer" })).toBeVisible();
  relay.state.refusal = "";
  await pair(page, relay);
  await expect.poll(hosts).toEqual([expect.objectContaining({ room: relay.pairing.room, credential: relay.credential })]);
  await page.goto(relay.origin + "/?list=1");
  await expect(page.locator("[data-phone-host-revoked]")).toHaveCount(0);
});

test("the device list marks a device that refuses its status check as disconnected", async ({ page, relay }) => {
  const second = await startPhoneRelay();
  relay.relayEndpoints.set(second.pairing.room, second.wsUrl);
  try {
    await pair(page, relay);
    await page.goto("about:blank");
    await page.goto(relay.origin + "/" + new URL(second.qr).hash);
    await page.getByRole("button", { name: "Connect", exact: true }).click();
    await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
    relay.state.refusal = "revoked";
    await page.getByRole("button", { name: second.pairing.name, exact: true }).click();
    await expect(page.locator(`[data-phone-host-revoked="${relay.pairing.room}"]`)).toContainText("Disconnected");
    // The list of computers, asked for (`list`) since the app opens straight on the one it can reach (mission-131), watches the
    // live device to its counts and never dials the revoked one.
    relay.plaintext.length = 0;
    await page.goto(relay.origin + "/?list=1");
    await expect(page.locator('[data-phone-counts="1:2"]')).toBeVisible();
    await expect(page.locator(`[data-phone-host-revoked="${relay.pairing.room}"]`)).toBeVisible();
    expect(relay.plaintext).toEqual([]);
  } finally { await page.goto("about:blank"); await second.stop(); }
});

test("the in-app link scanner adds a device and CSP refuses external scripts", async ({ page, relay }) => {
  await page.goto(relay.origin);
  // No computer yet: the first screen's big button opens the browser's add page, whose pasted link is one row under the scan.
  await page.getByRole("button", { name: "Scan QR code", exact: true }).click();
  await page.getByRole("button", { name: "Paste QR link", exact: true }).click();
  await page.getByRole("textbox", { name: "Paste QR link" }).fill(relay.qr);
  await page.getByRole("button", { name: "Connect", exact: true }).click();
  await expect(page.getByRole("heading", { name: relay.pairing.name, exact: true })).toBeVisible();
  const blocked = await page.evaluate(() => new Promise<boolean>((resolve) => {
    document.addEventListener("securitypolicyviolation", (event) => resolve(event.blockedURI === "https://example.com/external.js"), { once: true });
    const script = document.createElement("script"); script.src = "https://example.com/external.js"; document.head.append(script);
  }));
  expect(blocked).toBe(true);
  await expect(page.locator("script[src^='https://']")).toHaveCount(1); // Only the rejected test script.
});

/** The browser's camera shows `text` as a QR where the scanner's frame is, as a person aims it; the track is kept to check it ends. */
async function aimCameraAt(page: Page, text: string) {
  const qr = qrcode(0, "M"); qr.addData(text); qr.make();
  const matrix = Array.from({ length: qr.getModuleCount() }, (_, row) =>
    Array.from({ length: qr.getModuleCount() }, (_, column) => qr.isDark(row, column)));
  await page.addInitScript((cells) => {
    navigator.mediaDevices.getUserMedia = async () => {
      const canvas = document.createElement("canvas");
      canvas.width = canvas.height = 1920;
      const context = canvas.getContext("2d")!;
      const left = 960 - ((cells.length + 8) * 4) / 2;
      context.fillStyle = "white"; context.fillRect(0, 0, canvas.width, canvas.height);
      context.fillStyle = "black";
      cells.forEach((row, y) => row.forEach((dark, x) => { if (dark) context.fillRect(left + (x + 4) * 4, left + (y + 4) * 4, 4, 4); }));
      const stream = canvas.captureStream(4);
      (window as unknown as { cameraTrack: MediaStreamTrack }).cameraTrack = stream.getVideoTracks()[0]!;
      return stream;
    };
  }, matrix);
}

test("the in-app camera decodes a QR inside its frame and releases its video track", async ({ page, relay }) => {
  await aimCameraAt(page, relay.qr);
  await page.goto(`${relay.origin}/?add=1`);
  await page.getByRole("button", { name: "Scan QR code", exact: true }).click();
  await expect(page.getByRole("heading", { name: relay.pairing.name, exact: true })).toBeVisible();
  await expect(page.locator("video")).toHaveCount(0);
  expect(await page.evaluate(() => (window as unknown as { cameraTrack: MediaStreamTrack }).cameraTrack.readyState)).toBe("ended");
});

test("a code that is not a Hide QR closes the camera with why and 다시 스캔, and an older Hide's QR asks for an update", async ({ page, relay }) => {
  // The QR a Mac on Tailscale showed before one QR served every phone: its own address and the /m/ page.
  const cases = [
    ["https://mac.tail1234.ts.net/m/#pair=eyJ2IjoxLCJlbmRwb2ludCI6Imh0dHBzOi8vbWFjIiwiY29kZSI6ImMwZGUifQ", "oldHideQr", "This QR is from an older Hide."],
    ["WIFI:S:home;T:WPA;P:secret;;", "notHideQr", "This isn't a Hide QR."],
  ] as const;
  for (const [code, why, words] of cases) {
    await aimCameraAt(page, code);
    await page.goto(`${relay.origin}/?add=1`);
    await page.getByRole("button", { name: "Scan QR code", exact: true }).click();
    const notice = page.locator(`[data-phone-scan-error="${why}"]`);
    await expect(notice).toContainText(words);
    await expect(page.locator("video")).toHaveCount(0);
    expect(await page.evaluate(() => (window as unknown as { cameraTrack: MediaStreamTrack }).cameraTrack.readyState)).toBe("ended");
    await expect(page.locator("[data-phone-scan]")).toHaveText("Scan again");
  }
  // 다시 스캔 opens the camera again, and a Hide QR then connects.
  await aimCameraAt(page, relay.qr);
  await page.reload();
  await page.getByRole("button", { name: "Scan QR code", exact: true }).click();
  await expect(page.getByRole("heading", { name: relay.pairing.name, exact: true })).toBeVisible();
});

test("the detail keeps its newest line above the keyboard, unless the reader scrolled up", async ({ page, relay }) => {
  relay.state.rows = Array.from({ length: 120 }, (_, index) => `row ${index + 1}`).join("\n");
  await pair(page, relay);
  await page.locator('[data-phone-agent="test-device|pane-one"]').click();
  await page.locator('[data-phone-view="terminal"]').click();
  const newest = page.getByText("row 120", { exact: true });
  await expect(newest).toBeInViewport();
  // The keyboard takes the lower part of the screen, as the app's web view and a browser's visual viewport both shrink.
  await page.setViewportSize({ width: 390, height: 480 });
  await expect(newest).toBeInViewport();
  await expect(page.locator("[data-phone-reply]")).toBeInViewport();
  // Someone reading older rows keeps their place when the keyboard comes up.
  await page.setViewportSize({ width: 390, height: 844 });
  await page.locator("[data-phone-scrollback]").evaluate((element) => { element.scrollTop = 0; element.dispatchEvent(new Event("scroll")); });
  await page.setViewportSize({ width: 390, height: 480 });
  await expect(page.getByText("row 1", { exact: true })).toBeInViewport();
  await expect(newest).not.toBeInViewport();
});

test("start and wake use the same encrypted command path", async ({ page, relay }) => {
  relay.state.sleeping = true;
  await pair(page, relay);
  await page.locator('[data-phone-agent="test-device|pane-one"]').click();
  await page.locator('[data-phone-wake="wake"]').click();
  await expect(page.locator("[data-phone-sleep]")).toHaveCount(0);
  await page.locator("[data-phone-back]").click();
  await page.locator("[data-phone-start]").click();
  // The computer is one from before its lists, its efforts and a start's files: a bare default, no effort to send and no `+`.
  await expect(page.locator("[data-phone-start-agent]")).toHaveText("Default");
  await expect(page.locator("[data-phone-start-sheet] [data-phone-attach]")).toHaveCount(0);
  await page.locator("[data-phone-start-text]").fill("Start the next task");
  await page.locator("[data-phone-start-submit]").click();
  await expect(page.locator("[data-phone-start-sheet]")).toHaveCount(0);
  expect(relay.received.filter((frame) => frame.type === "wake_agent")).toHaveLength(1);
  const started = relay.received.filter((frame) => frame.type === "start_agent");
  expect(started).toMatchObject([{ text: "Start the next task", target: "checkout-one", kind: "claude" }]);
  expect(started[0]).not.toHaveProperty("effort");
  expect(started[0]).not.toHaveProperty("stages");
});

test.describe("the start sheet", () => {
  test.use({ hasTouch: true, isMobile: true });

  // docs/ui-behavior/phone-app.md, the start sheet: the project list and who starts slide over the words in the same sheet, the
  // words keep the keyboard as they come back, and the model, the effort and the files chosen are what the start names.
  test("turns to its lists and to who starts inside the sheet, and sends the effort and the files picked", async ({ page, relay }) => {
    relay.state.starts = { ...NEWER_STARTS, targets: [{ id: "checkout-one", device_id: "test-device", place: "project · main", device_label: null, connected: true, files: true }] };
    relay.state.attachments = true;
    await pair(page, relay);
    await page.locator("[data-phone-start]").tap();
    const text = page.locator("[data-phone-start-text]");
    const agent = page.locator("[data-phone-start-agent]");
    const side = page.locator("[data-phone-sheet-side]");
    const back = page.locator("[data-phone-sheet-back]");
    await expect(agent).toHaveText("Opus 5.6· xhigh");
    await text.fill("Start the next task");
    await agent.tap();
    await expect(side).toHaveAttribute("data-phone-sheet-side", "page");
    await expect(page.locator("[data-phone-start-model-option]")).toHaveText(["Default · Opus 5.6", "Opus 5.6", "Sonnet 5.6"]);
    await page.locator('[data-phone-start-model-option="sonnet"]').tap();
    await expect(page.locator('[data-phone-start-effort-option="high"]')).toHaveAttribute("aria-checked", "true");
    await page.locator('[data-phone-start-effort-option="max"]').tap();
    // Every choice in reach of the page, and none of them past the screen's edge.
    await expect(page.locator('[data-phone-start-effort-option="max"]')).toBeInViewport({ ratio: 1 });
    await back.tap();
    await expect(text).toBeFocused();
    await expect(agent).toHaveText("Sonnet 5.6· max");

    await page.locator("[data-phone-start-project]").tap();
    await expect(side).toHaveAttribute("data-phone-sheet-side", "page");
    await expect(page.locator("[data-phone-start-list] [data-phone-start-option]")).toBeInViewport();
    await expect(page.locator('[data-slot="sheet-content"]')).toHaveCount(1);
    await back.tap();
    await expect(side).toHaveAttribute("data-phone-sheet-side", "words");
    await expect(text).toBeFocused();
    await expect(text).toHaveValue("Start the next task");

    const picker = page.waitForEvent("filechooser");
    await page.locator("[data-phone-start-sheet] [data-phone-attach]").tap();
    await (await picker).setFiles({ name: "sheet.csv", mimeType: "text/csv", buffer: Buffer.from("total,1\n") });
    await expect(page.locator('[data-phone-start-sheet] [data-phone-attached="ready"]')).toHaveCount(1);

    await page.locator("[data-phone-start-submit]").tap();
    await expect(page.locator("[data-phone-start-sheet]")).toHaveCount(0);
    expect(relay.received.filter((frame) => frame.type === "start_agent")).toMatchObject([{ kind: "claude", model: "sonnet", effort: "max", stages: [relay.received.find((frame) => frame.type === "attach_begin")!.stage] }]);
  });
});

test("an HTML file is drawn in the bundle's sandboxed look frame, running its script in an origin of its own", async ({ page, relay }) => {
  relay.state.html = `<!doctype html><html><head><meta charset="utf-8"><style>h1 { color: rgb(67, 56, 202) }</style></head><body>
<h1 id="title">알림 설정 목업</h1><img id="img" src="data:image/gif;base64,R0lGODlhAQABAIAAAP///wAAACH5BAEAAAAALAAAAAABAAEAAAICRAEAOw==">
<p id="script">not run</p><p id="storage">?</p><p id="parent">?</p>
<script>document.getElementById("script").textContent = "script ran";
try { localStorage.length; document.getElementById("storage").textContent = "storage open"; } catch { document.getElementById("storage").textContent = "storage refused"; }
try { parent.document.title; document.getElementById("parent").textContent = "parent reachable"; } catch { document.getElementById("parent").textContent = "parent isolated"; }</script></body></html>`;
  await pair(page, relay);
  await page.locator('[data-phone-agent="test-device|pane-one"]').click();
  await openLooks(page);
  await expect(page.locator('[data-phone-look="v-html"]')).toContainText("HTML page");
  await page.locator('[data-phone-look="v-html"]').click();
  const frame = page.frameLocator("[data-phone-look-html]");
  await expect(frame.locator("#title")).toHaveText("알림 설정 목업");
  await expect(frame.locator("#title")).toHaveCSS("color", "rgb(67, 56, 202)");
  await expect(frame.locator("#script")).toHaveText("script ran");
  await expect(frame.locator("#storage")).toHaveText("storage refused");
  await expect(frame.locator("#parent")).toHaveText("parent isolated");
  expect(await frame.locator("#img").evaluate((image: HTMLImageElement) => image.naturalWidth)).toBe(1);
  // The bundle's frame sits beside its page.
  await expect(page.locator("[data-phone-look-html]")).toHaveAttribute("src", "look-frame.html");
  expect(page.frames().map((child) => new URL(child.url(), relay.origin).pathname)).toContain(`/p/${PHONE_PROTOCOL}/look-frame.html`);
  expect(relay.received.filter((frame) => frame.type === "look_seen")).toMatchObject([{ view_id: "v-html" }]);
});

/** An uncompressed 24-bit BMP of `width` x `height` noise, so its size is its pixels and it spans many chunks. */
function noiseBmp(width: number, height: number): Buffer {
  const row = Math.ceil((width * 3) / 4) * 4;
  const bmp = Buffer.alloc(54 + row * height);
  bmp.write("BM", 0, "latin1");
  bmp.writeUInt32LE(bmp.length, 2);
  bmp.writeUInt32LE(54, 10);
  bmp.writeUInt32LE(40, 14);
  bmp.writeInt32LE(width, 18);
  bmp.writeInt32LE(height, 22);
  bmp.writeUInt16LE(1, 26);
  bmp.writeUInt16LE(24, 28);
  bmp.writeUInt32LE(row * height, 34);
  let seed = 7;
  for (let at = 54; at < bmp.length; at++) bmp[at] = seed = (seed * 1103515245 + 12345) & 0xff;
  return bmp;
}

test("a large image arrives in many chunks, each confirmed in order, and draws whole", async ({ page, relay }) => {
  const bytes = noiseBmp(320, 300);
  const chunks = Math.ceil(bytes.length / LOOK_CHUNK);
  expect(chunks).toBeGreaterThan(3);
  relay.state.look = { id: "v-image", kind: "image", name: "screen.bmp", mode: "image", bytes };
  await pair(page, relay);
  await page.locator('[data-phone-agent="test-device|pane-one"]').click();
  await openLooks(page);
  await page.locator('[data-phone-look="v-image"]').click();
  const image = page.locator('[data-phone-look-state="image"] img');
  await expect(image).toBeVisible();
  await expect.poll(() => image.evaluate((element: HTMLImageElement) => [element.naturalWidth, element.naturalHeight])).toEqual([320, 300]);
  // The phone confirmed every chunk, in order, which is what lets a computer send the next.
  expect(relay.received.filter((frame) => frame.type === "look_ack").map((frame) => frame.seq)).toEqual([...Array(chunks).keys()]);
});

for (const [state, title] of [
  ["not_found", "This file isn't here now"],
  ["outside_roots", "This file can't be shown on the phone"],
  ["grant_expired", "Hide can't open this file anymore"],
  ["file_replaced", "This file was replaced"],
] as const) {
  test(`a file the computer answers ${state} shows its reason and nothing to retry`, async ({ page, relay }) => {
    relay.state.look = { id: "v-doc", kind: "doc", name: "release-notes-draft.md", result: state };
    await pair(page, relay);
    await page.locator('[data-phone-agent="test-device|pane-one"]').click();
    await openLooks(page);
    await page.locator('[data-phone-look="v-doc"]').click();
    await expect(page.locator(`[data-phone-look-state="${state}"]`)).toContainText(title);
    await expect(page.locator("[data-phone-look-retry]")).toHaveCount(0);
  });
}

for (const [reason, words] of [["window_elsewhere", "It's on another computer's screen"], ["not_drawn", "Show this page on the Mac once to see it here"]] as const) {
  test(`a page the computer cannot take a picture of, ${reason}, shows its address and why`, async ({ page, relay }) => {
    relay.state.look = { id: "v-page", kind: "page", name: "landing", result: "page", url: "http://localhost:5173/", reason };
    await pair(page, relay);
    await page.locator('[data-phone-agent="test-device|pane-one"]').click();
    await openLooks(page);
    await page.locator('[data-phone-look="v-page"]').click();
    const body = page.locator('[data-phone-look-state="page"]');
    await expect(body.locator("[data-phone-look-address]")).toHaveText("http://localhost:5173/");
    await expect(body.getByRole("status")).toHaveText(words);
    await expect(page.locator("[data-phone-look-refresh]")).toBeEnabled();
    await page.screenshot({ path: test.info().outputPath(`page-${reason}.png`) });
  });
}

// Reload, worker scopes and encrypted reconnect cross boundaries a component test cannot observe.
test("the phone keeps receiving Off across reload and reconnect, and On registers again", async ({ page, relay }) => {
  // The older computer's global off must not own this phone's receiving choice.
  relay.state.push = false;
  await page.addInitScript(() => {
    Object.defineProperty(Notification, "permission", { configurable: true, get: () => localStorage.getItem("fixture.permission") ?? "default" });
    Notification.requestPermission = async () => { localStorage.setItem("fixture.permission", "granted"); return "granted"; };
    const subscription = () => ({
      options: { applicationServerKey: new Uint8Array(JSON.parse(localStorage.getItem("fixture.subscription")!) as number[]).buffer, userVisibleOnly: true },
      toJSON: () => ({ endpoint: "https://push.example/subscription", keys: { p256dh: "public", auth: "secret" } }),
      unsubscribe: async () => { localStorage.removeItem("fixture.subscription"); return true; },
    }) as PushSubscription;
    PushManager.prototype.getSubscription = async () => localStorage.getItem("fixture.subscription") ? subscription() : null;
    PushManager.prototype.subscribe = async (options) => {
      const key = options!.applicationServerKey as BufferSource;
      const bytes = ArrayBuffer.isView(key) ? new Uint8Array(key.buffer, key.byteOffset, key.byteLength) : new Uint8Array(key);
      localStorage.setItem("fixture.subscription", JSON.stringify([...bytes])); return subscription();
    };
  });
  await pair(page, relay);
  await openSettings(page);
  const receive = page.getByRole("switch", { name: "Receive notifications", exact: true });
  await receive.click();
  await expect(receive).toHaveAttribute("aria-checked", "true");
  await screenshot(page, "phone-receiving-on-en");
  for (const [language, label] of [["ko", "알림 받기"], ["zh-CN", "接收通知"], ["ja", "通知を受け取る"], ["en", "Receive notifications"]]) {
    await page.locator('[data-phone-setting="language"]').click();
    await page.locator(`[data-phone-language-option="${language}"]`).click();
    await expect(page.getByRole("switch", { name: label, exact: true })).toHaveAttribute("aria-checked", "true");
    await screenshot(page, `phone-receiving-on-${language}`);
  }
  const subscriptions = () => relay.received.filter((frame) => frame.type === "push_subscription").length;
  const off = () => relay.received.filter((frame) => frame.type === "push_permission" && frame.state === "denied").length;
  await expect.poll(subscriptions).toBe(1);
  const scopes = () => page.evaluate(async () => (await navigator.serviceWorker.getRegistrations()).map((worker) => new URL(worker.scope).pathname).sort());
  await expect.poll(scopes).toEqual(["/", `/push/${relay.pairing.room}/`]);
  await receive.click();
  await expect(page.locator('[data-phone-notifications="off"]')).toBeVisible();
  await screenshot(page, "phone-receiving-off-en");
  await expect.poll(off).toBe(1);
  expect(await page.evaluate(() => localStorage.getItem("fixture.subscription"))).toBeNull();
  await page.reload();
  await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
  await expect.poll(off).toBe(2);
  expect(subscriptions()).toBe(1);
  relay.disconnect();
  await expect.poll(off).toBe(3);
  expect(subscriptions()).toBe(1);
  await openSettings(page);
  await expect(receive).toHaveAttribute("aria-checked", "false");
  await receive.click();
  await expect.poll(subscriptions).toBe(2);
  await expect(receive).toHaveAttribute("aria-checked", "true");
  await page.locator('[data-phone-settings-section="computers"] [data-phone-host]').click({ button: "right" });
  await page.getByRole("menuitem", { name: "Remove computer" }).click();
  await page.getByRole("button", { name: "Remove computer", exact: true }).click();
  await expect(page).toHaveURL(relay.origin + "/");
  await expect(page.getByRole("heading", { name: "Connect your computer" })).toBeVisible();
  await expect.poll(scopes).toEqual(["/"]);
});

for (const cleanup of [true, false]) test(`turning receiving Off handles late subscription cleanup ${cleanup ? "success" : "failure"}`, async ({ page, relay }) => {
  await page.addInitScript((succeeds) => {
    Object.defineProperty(Notification, "permission", { configurable: true, get: () => "granted" });
    let subscription: PushSubscription | null = null;
    PushManager.prototype.getSubscription = async () => subscription;
    PushManager.prototype.subscribe = (options) => {
      const key = options!.applicationServerKey as BufferSource;
      const bytes = ArrayBuffer.isView(key) ? new Uint8Array(key.buffer, key.byteOffset, key.byteLength) : new Uint8Array(key);
      const applicationServerKey = bytes.slice().buffer;
      return new Promise((resolve) => {
        Object.assign(window, { finishSubscription: () => { subscription = {
          options: { applicationServerKey, userVisibleOnly: true },
          toJSON: () => ({ endpoint: "https://push.example/late", keys: { p256dh: "public", auth: "secret" } }),
          unsubscribe: async () => { localStorage.setItem("fixture.late-unsubscribed", "true"); if (succeeds) subscription = null; return succeeds; },
        } as PushSubscription; resolve(subscription); } });
      });
    };
  }, cleanup);
  await pair(page, relay);
  await expect.poll(() => page.evaluate(() => "finishSubscription" in window)).toBe(true);
  await openSettings(page);
  const receive = page.getByRole("switch", { name: "Receive notifications", exact: true });
  await expect(receive).toHaveAttribute("aria-checked", "true");
  await receive.click();
  await expect(page.locator('[data-phone-notifications="stopping"]')).toBeVisible();
  await page.evaluate(() => (window as unknown as { finishSubscription: () => void }).finishSubscription());
  await expect.poll(() => page.evaluate(() => localStorage.getItem("fixture.late-unsubscribed"))).toBe("true");
  expect(relay.received.filter((frame) => frame.type === "push_subscription")).toHaveLength(0);
  await expect(receive).toHaveAttribute("aria-checked", String(!cleanup));
  if (!cleanup) await expect(page.locator('[data-phone-notifications="failed"] [role="alert"]')).toContainText("Try again");
});

// PRD Hide Bot 2 B37: a computer rings a line that is no agent's only on a phone that said it opens one. A phone subscribed
// before it said so gives its subscription again as it is, once a connection, so it says so with no new permission ask.
test("an already subscribed phone gives its subscription again once a connection, saying what it opens", async ({ page, relay }) => {
  await installBrowserPush(page);
  await pair(page, relay);
  const subscriptions = () => relay.received.filter((frame) => frame.type === "push_subscription");
  await expect.poll(() => subscriptions().length).toBe(1);
  expect(subscriptions()[0]).toMatchObject({ opens: ["own", "list"] });
  await page.reload();
  await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
  await expect.poll(() => subscriptions().length).toBe(2);
  // The same subscription, not a new one; that a later sync on the same connection gives nothing more is
  // `reconnecting reconciles a subscription after unchanged`.
  expect(subscriptions()[1]).toMatchObject({ subscription: subscriptions()[0]!.subscription, opens: ["own", "list"] });
});

test("a receiving choice that cannot be saved survives visibility and Settings remount", async ({ page, relay }) => {
  await installBrowserPush(page);
  await pair(page, relay);
  await expect.poll(() => relay.state.notifications).toBe("on");
  await page.evaluate(() => { localStorage.setItem("hide.phone.web-push", "on"); localStorage.setItem("fixture.storage-fail", "true"); });
  await openSettings(page);
  const receive = page.getByRole("switch", { name: "Receive notifications", exact: true });
  await receive.click();
  await expect(page.locator('[data-phone-notifications="off"]')).toContainText("Could not save on this phone");
  const registrations = relay.received.filter((frame) => frame.type === "push_subscription").length;
  await page.evaluate(() => { document.dispatchEvent(new Event("visibilitychange")); window.dispatchEvent(new StorageEvent("storage")); });
  await page.locator('[data-phone-back="settings"]').click();
  await openSettings(page);
  await expect(receive).toHaveAttribute("aria-checked", "false");
  await expect.poll(() => relay.received.filter((frame) => frame.type === "push_permission" && frame.state === "denied").length).toBeGreaterThan(1);
  expect(relay.received.filter((frame) => frame.type === "push_subscription")).toHaveLength(registrations);
});

test("receiving Off retries an inactive computer's failed cleanup after reload", async ({ page, relay }) => {
  const second = await startPhoneRelay(); relay.relayEndpoints.set(second.pairing.room, second.wsUrl);
  try {
    await installBrowserPush(page);
    await pair(page, relay);
    await expect.poll(() => relay.state.notifications).toBe("on");
    await pair(page, { ...second, origin: relay.origin });
    await expect.poll(() => second.state.notifications).toBe("on");
    const scope = `/push/${relay.pairing.room}/`;
    await page.evaluate((scope) => localStorage.setItem("fixture.cleanup-refuse", scope), scope);
    await openSettings(page);
    const receive = page.getByRole("switch", { name: "Receive notifications", exact: true });
    await receive.click();
    await expect(page.locator('[data-phone-notifications="failed"] [role="alert"]')).toContainText("Try again");
    expect(await page.evaluate((room) => localStorage.getItem(`fixture.push:/push/${room}/`), second.pairing.room)).toBeNull();
    await page.reload();
    await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
    await openSettings(page);
    await expect.poll(() => page.evaluate((scope) => Number(localStorage.getItem(`fixture.cleanup:${scope}`)), scope)).toBeGreaterThan(1);
    await expect(page.locator('[data-phone-notifications="failed"] [role="alert"]')).toContainText("Try again");
    await page.evaluate(() => localStorage.removeItem("fixture.cleanup-refuse"));
    await receive.click();
    await expect(receive).toHaveAttribute("aria-checked", "false");
    expect(await page.evaluate((scope) => localStorage.getItem(`fixture.push:${scope}`), scope)).toBeNull();
    expect(relay.state.notifications).toBe("on"); // Inactive computer was never told Off; its endpoint had to be removed here.
    expect(second.received.filter((frame) => frame.type === "push_permission" && frame.state === "denied").length).toBeGreaterThan(1);
  } finally { await page.goto("about:blank"); await second.stop(); }
});

test("receiving On restores the inactive computer even when its saved state is on", async ({ page, relay }) => {
  const second = await startPhoneRelay(); relay.relayEndpoints.set(second.pairing.room, second.wsUrl);
  try {
    await installBrowserPush(page);
    await pair(page, relay);
    await expect.poll(() => relay.state.notifications).toBe("on");
    await pair(page, { ...second, origin: relay.origin });
    await expect.poll(() => second.state.notifications).toBe("on");
    await openSettings(page);
    const receive = page.getByRole("switch", { name: "Receive notifications", exact: true });
    await receive.click();
    await expect(receive).toHaveAttribute("aria-checked", "false");
    await receive.click();
    await expect.poll(() => second.state.notifications).toBe("on");
    expect(relay.state.notifications).toBe("on");
    expect(await page.evaluate((room) => localStorage.getItem(`fixture.push:/push/${room}/`), relay.pairing.room)).toBeNull();
    await page.goto(`${relay.origin}/p/${PHONE_PROTOCOL}/?host=${relay.pairing.room}`);
    await expect.poll(() => relay.received.filter((frame) => frame.type === "push_subscription").length).toBe(2);
    expect(await page.evaluate((room) => localStorage.getItem(`fixture.push:/push/${room}/`), relay.pairing.room)).not.toBeNull();
  } finally { await page.goto("about:blank"); await second.stop(); }
});

test("Off cleanup is shared across reconnects and finishes before a newer On", async ({ page, relay }) => {
  await installBrowserPush(page);
  await pair(page, relay);
  await expect.poll(() => relay.state.notifications).toBe("on");
  const scope = `/push/${relay.pairing.room}/`;
  await page.evaluate((scope) => localStorage.setItem("fixture.cleanup-hold", scope), scope);
  await openSettings(page);
  const receive = page.getByRole("switch", { name: "Receive notifications", exact: true });
  await receive.click();
  await expect(page.locator('[data-phone-notifications="stopping"]')).toBeVisible();
  await expect.poll(() => page.evaluate(() => "finishCleanup" in window)).toBe(true);
  relay.disconnect();
  await expect.poll(() => relay.received.filter((frame) => frame.type === "push_permission" && frame.state === "denied").length).toBe(2);
  await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
  await expect(receive).toBeDisabled();
  expect(await page.evaluate((scope) => localStorage.getItem(`fixture.cleanup:${scope}`), scope)).toBe("1");
  await page.evaluate(() => (window as unknown as { finishCleanup: (ok: boolean) => void }).finishCleanup(false));
  await expect(page.locator('[data-phone-notifications="failed"] [role="alert"]')).toContainText("Try again");
  await page.evaluate(() => localStorage.removeItem("fixture.cleanup-hold"));
  await receive.click();
  await expect(receive).toHaveAttribute("aria-checked", "false");
  await receive.click();
  await expect.poll(() => relay.received.filter((frame) => frame.type === "push_subscription").length).toBe(2);
  expect(await page.evaluate((scope) => localStorage.getItem(`fixture.push:${scope}`), scope)).not.toBeNull();
});

for (const reason of ["unchanged", "gone", "key_changed"]) test(`reconnecting reconciles a subscription after ${reason}`, async ({ page, relay }) => {
  await installBrowserPush(page);
  await pair(page, relay);
  await expect.poll(() => relay.state.notifications).toBe("on");
  const before = relay.received.find((frame) => frame.type === "push_subscription")!.subscription;
  if (reason === "gone") relay.state.notifications = "unasked";
  else if (reason === "key_changed") await page.evaluate((room) => {
    const key = `fixture.push:/push/${room}/`;
    const saved = JSON.parse(localStorage.getItem(key)!) as { key: number[] };
    saved.key[1] ^= 1; localStorage.setItem(key, JSON.stringify(saved));
  }, relay.pairing.room);
  const connections = relay.received.filter((frame) => frame.client_kind === "phone").length;
  relay.disconnect();
  await expect.poll(() => relay.received.filter((frame) => frame.client_kind === "phone").length).toBeGreaterThan(connections);
  if (reason === "unchanged") {
    await openSettings(page);
    await expect(page.getByRole("switch", { name: "Receive notifications", exact: true })).toHaveAttribute("aria-checked", "true");
    expect(await page.evaluate((room) => localStorage.getItem(`fixture.cleanup:/push/${room}/`), relay.pairing.room)).toBeNull();
    // No new subscription: the same one is given again once on the new connection, saying what this phone opens.
    const given = relay.received.filter((frame) => frame.type === "push_subscription");
    expect(given).toHaveLength(2);
    expect(given[1]).toMatchObject({ subscription: before, opens: ["own", "list"] });
    return;
  }
  await expect.poll(() => relay.received.filter((frame) => frame.type === "push_subscription").length).toBe(2);
  const after = relay.received.filter((frame) => frame.type === "push_subscription").at(-1)!.subscription;
  expect(after).not.toEqual(before);
  expect(await page.evaluate((room) => localStorage.getItem(`fixture.cleanup:/push/${room}/`), relay.pairing.room)).toBe("1");
});

for (const permission of ["denied", "unsupported"]) {
  test(`hosted notification ${permission} retains its one-line guidance`, async ({ page, relay }) => {
    relay.state.push = true;
    await page.addInitScript((answer) => {
      if (answer === "unsupported") { Reflect.deleteProperty(window, "PushManager"); Reflect.deleteProperty(window, "Notification"); }
      else Object.defineProperty(Notification, "permission", { configurable: true, get: () => "denied" });
    }, permission);
    await pair(page, relay);
    await openSettings(page);
    await expect(page.locator(`[data-phone-notifications="${permission === "denied" ? "denied" : "install_first"}"]`)).toBeVisible();
  });
}

test("one browser keeps two devices and switches its live list through the header", async ({ page, relay }) => {
  const second = await startPhoneRelay();
  relay.relayEndpoints.set(second.pairing.room, second.wsUrl);
  try {
    await pair(page, relay);
    await page.goto("about:blank");
    await page.goto(relay.origin + "/" + new URL(second.qr).hash);
    await page.getByRole("button", { name: "Connect", exact: true }).click();
    await expect(page).toHaveURL(new RegExp(second.pairing.room));
    await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
    await page.getByRole("button", { name: second.pairing.name, exact: true }).click();
    await expect(page.locator('[data-phone-counts="1:2"]')).toHaveCount(2);
    await page.locator("[data-phone-device-sheet] [data-phone-host]").first().click();
    await expect(page).toHaveURL(new RegExp(`/p/${PHONE_PROTOCOL}/\\?host=${relay.pairing.room}`));
    await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
  } finally { await page.goto("about:blank"); await second.stop(); }
});

// The add page once came up in English on a phone whose app spoke Korean: the start page has no Mac to ask, so it speaks the language
// the last Mac chose, which only a page load from the app to the start page shows. 기기 추가 asks what is added first; a reached
// device opened over SSH wears the desktop's SSH mark, which the Mac's frame names (`link`).
test("기기 추가 asks first, in the language the Mac chose, and a device reached over SSH wears its mark", async ({ page, relay }) => {
  relay.state.interfaceLanguage = "ko";
  relay.state.reached = true;
  await pair(page, relay);
  const head = page.getByRole("button", { name: `${relay.pairing.name} + Mac mini`, exact: true });
  await head.click();
  const sheet = page.getByRole("dialog", { name: "기기" });
  await expect(sheet.locator('[data-phone-device-row="mini"] [data-phone-device-link="ssh"]')).toHaveText("SSH");
  await expect(sheet.locator('[data-phone-host-viewing="true"]')).toContainText("지금 보는 중");
  // 컴퓨터 지우기 is the row's menu, which opens above the sheet it sits in and closes without touching the row.
  await sheet.locator('[data-phone-host-viewing="true"]').click({ button: "right" });
  await expect(page.getByRole("menuitem", { name: "컴퓨터 지우기" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menuitem", { name: "컴퓨터 지우기" })).toHaveCount(0);
  await expect(sheet).toBeVisible();
  await sheet.getByRole("button", { name: "기기 추가" }).click();
  await expect(page).toHaveURL(relay.origin + "/?add=1");
  // 기기 추가 is 컴퓨터 추가 at once, with no choice first: the computer's path in step 1 and SSH as one line under the scan.
  await expect(page.getByRole("heading", { name: "컴퓨터 추가" })).toBeVisible();
  await expect(page.locator("ol > li").first()).toContainText("설정\u00a0› 기기\u00a0› 기기 추가\u00a0› 폰");
  await expect(page.locator("[data-phone-add-server]")).toHaveText("SSH 서버는 컴퓨터의 Hide에서 추가하면 그 컴퓨터 밑에 저절로 보여요.");
  await page.locator("[data-phone-add-back]").click();
  await expect(page).toHaveURL(relay.origin + "/?list=1");
  await expect(page.locator("[data-phone-add]")).toHaveText("기기 추가");
});

// Approved B1: the QR names the device, and the device picker is a labelled
// sheet in the phone's language. The hostile name remains an escaping fixture.
test.describe("Korean phone screens", () => {
  test.use({ locale: "ko-KR" });
  test("QR and device sheet keep all actions and counts in Korean", async ({ page, relay }) => {
    await page.goto(relay.origin + "/" + new URL(relay.qr).hash);
    await expect(page.getByRole("heading", { name: relay.pairing.name, exact: true })).toBeVisible();
    await expect(page.getByText("에이전트를 보고 답할 수 있어요.", { exact: true })).toBeVisible();
    await page.getByRole("button", { name: "연결", exact: true }).click();
    await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
    const trigger = page.getByRole("button", { name: relay.pairing.name, exact: true });
    await trigger.click();
    const sheet = page.getByRole("dialog", { name: "기기" });
    await expect(sheet).toBeVisible();
    await expect(sheet.locator('[data-phone-counts="1:2"]').getByText("내 차례 1", { exact: true })).toBeVisible();
    await expect(sheet.locator('[data-phone-counts="1:2"]').getByText("작업 중 2", { exact: true })).toBeVisible();
    await expect(sheet.getByRole("button", { name: "기기 추가" })).toBeVisible();
    // Its close is a screen reader's: it takes the keyboard, and draws nothing.
    await sheet.getByRole("button", { name: "닫기", exact: true }).press("Enter");
    await expect(sheet).toHaveCount(0);
    await expect(trigger).toBeFocused();
  });
});

test("the missions tab lists a mission, and its answer reaches the device as one request that a refusal does not lose", async ({ page, relay }) => {
  // The core's notice list holds the mission that asks, which stands it in the tab's 내 차례 (mission-135).
  relay.state.missionAsk = true;
  await pair(page, relay);
  // Only 에이전트 carries a number on the bar (mission-135); the mission waiting on the operator says so in its group.
  await expect(page.locator('[data-phone-tab="missions"]')).not.toHaveAttribute("data-phone-tab-count");
  await page.locator('[data-phone-tab="missions"]').click();
  await expect(page.locator('[data-phone-mission-group="turn"] [data-phone-mission="mission-one"]')).toContainText("Ship the release");
  await expect(page.locator("[data-phone-tabs]")).toBeVisible();
  await page.locator('[data-phone-mission="mission-one"]').click();
  await expect(page.locator("[data-phone-tabs]")).toBeHidden();
  await expect(page.locator("[data-phone-question]")).toHaveText("Sign the build?");

  // A refusal comes back in words, the written answer stays, and the same press goes again.
  relay.state.refuseMission = "gone";
  await page.locator("[data-phone-answer-own]").click();
  await expect(page.locator("[data-phone-answer-input]")).toBeFocused();
  await page.locator("[data-phone-answer-input]").fill("sign it after lunch");
  await page.locator("[data-phone-answer-send]").click();
  await expect(page.locator("[data-phone-answer-error]")).toContainText("no longer open");
  await expect(page.locator("[data-phone-answer-input]")).toHaveValue("sign it after lunch");

  relay.state.refuseMission = "";
  // A press only marks the choice; 답하기 sends it (PRD mission-human-gate B19).
  await expect(page.locator("[data-phone-ask-send]")).toBeDisabled();
  await page.locator('[data-phone-ask-choice="1"]').click();
  await expect(page.locator('[data-phone-ask-choice="1"]')).toHaveAttribute("aria-checked", "true");
  await page.locator("[data-phone-ask-send]").click();
  await expect(page.locator("[data-phone-decision]")).toHaveAttribute("data-phone-decision", "sending");
  const answers = () => relay.received.filter((frame) => frame.type === "answer_mission");
  await expect.poll(() => answers().length).toBe(2);
  expect(answers()).toMatchObject([{ mission: "mission-one", key: 2, text: "sign it after lunch" }, { mission: "mission-one", key: 2, option: 1 }]);
  expect(answers()[0]!.request_id).not.toBe(answers()[1]!.request_id);
});

// mission-135: the phone stands its own lines where the core's notice list does, as the desktop draws them.
test("a finished mission that still asks stands in the Missions tab's 내 차례", async ({ page, relay }) => {
  relay.state.finished = true;
  await pair(page, relay);
  await page.locator('[data-phone-tab="missions"]').click();
  await expect(page.locator('[data-phone-mission-group="turn"] [data-phone-mission="mission-one"]')).toContainText("Ship the release");
  await expect(page.locator('[data-phone-mission-group="closed"] [data-phone-mission="mission-one"]')).toHaveCount(0);
});

test("a read bot question rests in 쉬는 중, and a thread's unread reply is one line of 읽을 것 until read, never counted in 내 차례", async ({ page, relay }) => {
  relay.state.bots = true;
  relay.state.botRead = true;
  relay.state.botReply = true;
  await pair(page, relay);
  const reply = page.locator('[data-phone-group="done"] [data-phone-bot-read="6"]');
  await expect(reply).toContainText("Summarise the release notes");
  await expect(page.locator('[data-phone-bot-read]')).toHaveCount(1);
  // 내 차례 counts the agent alone: the reply is to read, not the operator's turn.
  await expect(page.locator('[data-phone-tab="agents"]')).toHaveAttribute("data-phone-tab-count", "1");
  const rest = page.locator('[data-phone-group="seen"] [data-phone-bot-ask="desk:5:9"]');
  await expect(rest).toHaveAttribute("data-phone-bot-ask-rest", "true");
  await expect(rest).toContainText("Make a new key?");
  // Read on the computer, the core takes the reply off its list and the line leaves.
  relay.state.botReply = false;
  relay.disconnect();
  await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
  await expect(page.locator('[data-phone-bot-read]')).toHaveCount(0);
  await expect(page.locator('[data-phone-tab="agents"]')).toHaveAttribute("data-phone-tab-count", "1");
});

test.describe("the Android app's notifications", () => {
  // The page as the Android app serves it: the phone bundle at Capacitor's `https://localhost` origin, with a stand-in of
  // Capacitor's bridge in place of the app (its `HidePush` answers as `HidePushPlugin` does: Google's token, named by its
  // service, and no environment). Pairing goes through the app's own link hand-off (`HideApp.takeLink`); the connection,
  // the Noise session and the device are the fixture's real ones.
  const REGISTRATION = { token: "c".repeat(26) + ":APA91b" + "d".repeat(120), p256dh: "P".repeat(87), auth: "A".repeat(22) };

  /** Opens the app on the computer, then its settings unless `list`; `shows` the computers whose notices the stand-in says it shows. */
  async function openAndroidApp(page: Page, relay: Awaited<ReturnType<typeof startPhoneRelay>>, { list = false, shows = [] as string[] } = {}) {
    await serveAppHost(page);
    await page.addInitScript(({ link, registration, shows }) => {
      const read = (key: string) => JSON.parse(localStorage.getItem(key) ?? "{}") as Record<string, { noiseKey: string; credential?: string }>;
      const granted = () => localStorage.getItem("fixture.permission") === "granted";
      const answer = () => ({ found: true, service: "fcm", ...registration });
      const native: Record<string, (options: Record<string, string>) => unknown> = {
        "HideApp.info": () => ({ version: "1.0.0", build: "1" }),
        "HideApp.takeLink": () => {
          if (sessionStorage.getItem("fixture.link-taken")) return {};
          sessionStorage.setItem("fixture.link-taken", "true");
          return { link };
        },
        "HideApp.appearance": () => ({}),
        "HideKeychain.save": ({ room, noiseKey, credential }) => {
          localStorage.setItem("fixture.keychain", JSON.stringify({ ...read("fixture.keychain"), [room]: { noiseKey, ...(credential ? { credential } : {}) } }));
          return {};
        },
        "HideKeychain.read": ({ room }) => { const item = read("fixture.keychain")[room]; return item ? { found: true, ...item } : { found: false }; },
        "HideKeychain.list": () => ({ rooms: Object.keys(read("fixture.keychain")) }),
        "HidePush.state": () => ({ permission: granted() ? "granted" : "unknown" }),
        "HidePush.enable": () => { localStorage.setItem("fixture.permission", "granted"); return answer(); },
        "HidePush.registration": () => granted() ? answer() : { found: false },
        "HidePush.forget": () => ({}),
        "HidePush.takeOpen": () => ({}),
        // No notification is shown in this page's stand-in, so there is nothing to close; the icon number it is given is kept.
        "HidePush.notices": () => ({ rooms: shows, delivered: [] }),
        "HidePush.settle": ({ count }) => { if (count !== undefined) localStorage.setItem("fixture.icon", String(count)); return { closed: 0 }; },
      };
      Object.assign(window, { Capacitor: {
        getPlatform: () => "android",
        isPluginAvailable: (name: string) => ["HideApp", "HideKeychain", "HideScanner", "HidePush"].includes(name),
        nativePromise: async (plugin: string, method: string, options: Record<string, string> = {}) => {
          const call = native[`${plugin}.${method}`];
          if (!call) throw Object.assign(new Error(`${plugin}.${method}`), { code: "unimplemented" });
          return call(options);
        },
        addListener: () => ({ remove: () => undefined }),
      } });
    }, { link: relay.qr, registration: REGISTRATION, shows });
    await page.goto("https://localhost/");
    await page.getByRole("button", { name: "Connect", exact: true }).click();
    await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
    expect(await page.evaluate(() => window.location.origin)).toBe("https://localhost");
    if (list) return null;
    await openSettings(page);
    return page.getByRole("switch", { name: "Receive notifications", exact: true });
  }

  // mission-135: the 에이전트 tab and the app's icon show the one count the computer's core makes of 내 차례, past what any frame or
  // the list itself carries, so with many items the two still say the same number.
  test("the 에이전트 tab and the app's icon show the core's one count of 내 차례 with many items", async ({ page, relay }) => {
    relay.state.missionAsk = true;
    relay.state.pastFrame = 30;
    relay.state.pastList = 12;
    relay.state.macName = "MacBook Pro";
    await openAndroidApp(page, relay, { list: true, shows: [relay.pairing.room] });
    await expect(page.locator('[data-phone-tab="agents"]')).toHaveAttribute("data-phone-tab-count", "44");
    await expect.poll(() => page.evaluate(() => localStorage.getItem("fixture.icon"))).toBe("44");
    // The rows it can draw stand in 내 차례: the agent and the mission; its head counts all 44 as the tab does, and one dim line at
    // its end says how many more the computer holds (operator decision 2026-12-07).
    await expect(page.locator('[data-phone-group="needs_you"] [data-phone-agent="test-device|pane-one"]')).toBeVisible();
    await expect(page.locator('[data-phone-group="needs_you"] [data-phone-mission="mission-one"]')).toBeVisible();
    await expect(page.locator('[data-phone-group="needs_you"] [data-phone-group-count]')).toHaveAttribute("data-phone-group-count", "44");
    await expect(page.locator('[data-phone-group="needs_you"] [data-phone-turn-beyond]')).toHaveText("42 more on MacBook Pro");
  });

  const registrations = (relay: Awaited<ReturnType<typeof startPhoneRelay>>) => relay.received.filter((frame) => String(frame.type).endsWith("_registration"));
  const sessions = (relay: Awaited<ReturnType<typeof startPhoneRelay>>) => relay.received.filter((frame) => frame.client_kind === "phone").length;

  test("the switch gives the computer Google's token and the phone's key, and reads on", async ({ page, relay }) => {
    const receive = await openAndroidApp(page, relay);
    await expect(page.locator('[data-phone-notifications="off"]')).toBeVisible();
    await receive.click();
    await expect.poll(() => registrations(relay)).toEqual([{ type: "fcm_registration", token: REGISTRATION.token, key: { p256dh: REGISTRATION.p256dh, auth: REGISTRATION.auth }, opens: ["own", "list", "notice_state"] }]);
    await expect(page.locator('[data-phone-notifications="on"]')).toBeVisible();
    await expect(receive).toHaveAttribute("aria-checked", "true");
  });

  test("a computer that refuses the registration is marked outdated and the session goes on", async ({ page, relay }) => {
    relay.state.refuseAppRegistration = true;
    const receive = await openAndroidApp(page, relay);
    await receive.click();
    await expect.poll(() => registrations(relay).map((frame) => frame.type)).toEqual(["fcm_registration"]);
    await expect(page.locator("[data-phone-notifications]")).toContainText("Update Hide on the computer");
    // The same session: the agents list is still live, and the phone never joined again.
    await page.locator('[data-phone-back="settings"]').click();
    await expect(page.locator('[data-phone-connected="true"]')).toBeVisible();
    expect(sessions(relay)).toBe(1);
  });
});

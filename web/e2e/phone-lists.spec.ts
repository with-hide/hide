// The phone's three lists as mission-184 laid them out, on the built phone app against fake computers behind the relay
// (`phone-relay-fixture.ts`): `+` on each list's bar, a person's turn done from the list of every computer, and rows that slide to their
// new place in the list's own scroller while nothing that comes late moves them. What only the page's layout shows is read as it is drawn.
import { expect, type Page } from "@playwright/test";
import { pairRelay, relayTest as test, SIGN_IN_AT, startPhoneRelay } from "./phone-relay-fixture";
import { unchangedForFrames } from "./wait";
import { screenshot } from "./wire";

test.use({ viewport: { width: 393, height: 852 }, locale: "en-US", hasTouch: true, isMobile: true });

/** Where the row of `pane` is drawn, frame by frame from now until it has stood still for ten: its distinct places. */
async function followed(page: Page, pane: string, change: () => Promise<unknown>): Promise<number[]> {
  await page.evaluate((name) => {
    const places: number[] = [];
    let still = 0;
    const done = new Promise<number[]>((resolve) => {
      const look = () => {
        const row = document.querySelector(`[data-phone-agent$="|${name}"]`);
        const at = row && Math.round(row.getBoundingClientRect().top);
        if (at !== null && places.at(-1) !== at) { places.push(at); still = 0; } else still += 1;
        if (places.length > 1 && still >= 10) resolve(places); else requestAnimationFrame(look);
      };
      // Its place before the change is read now, not in a frame the change could come before.
      look();
    });
    Object.assign(window, { rowPlaces: done });
  }, pane);
  await change();
  return page.evaluate(() => (window as unknown as { rowPlaces: Promise<number[]> }).rowPlaces);
}

for (const tab of ["agents", "missions", "prs"]) {
  test(`+ on the ${tab} list starts an agent, whose row comes into the agents' list where the person left it`, async ({ page, relay }) => {
    // More at work than a screen holds, read further down than the new row comes in.
    relay.state.workers = 20;
    relay.state.started = "pane-new";
    await pairRelay(page, relay);
    relay.state.started = null;
    await relay.announce();
    const list = page.locator('[data-phone-page-key="list:agents"] [data-phone-scroller]');
    const place = () => list.evaluate((box) => box.scrollTop);
    await list.evaluate((box) => box.scrollTo(0, 700));
    const read = await place();
    expect(read).toBeGreaterThan(300);
    await page.locator(`[data-phone-tab="${tab}"]`).tap();
    await page.locator("[data-phone-start]").tap();
    await page.locator("[data-phone-start-text]").fill("Start the next task");
    relay.state.started = "pane-new";
    await page.locator("[data-phone-start-submit]").tap();
    await expect(page.locator('[data-phone-tab="agents"]')).toHaveAttribute("aria-current", "page");
    const row = page.locator('[data-phone-group="working"] [data-phone-agent$="|pane-new"]');
    await expect(row).toBeAttached();
    await expect(page.locator("[data-phone-start-sheet]")).toHaveCount(0);
    await expect(page.locator("[data-phone-detail]")).toHaveCount(0);
    // It goes nowhere for the row (operator, 2026-12-28), but by what keeps the rows being read in place as one joins over them.
    await unchangedForFrames(page, place);
    expect(Math.abs((await place()) - read)).toBeLessThan(100);
  });
}

// H6: on main the row of 모든 기기 said the sign-in and had neither press.
test("a sign-in on either computer is done from 모든 기기, and Done reaches the row's own computer", async ({ page, relay }) => {
  const second = await startPhoneRelay();
  relay.relayEndpoints.set(second.pairing.room, second.wsUrl);
  Object.assign(relay.state, { macName: "MacBook", deviceConnect: true, signIn: true });
  Object.assign(second.state, { macName: "Mac mini", deviceConnect: true, signIn: true, pane: "pane-two" });
  try {
    await pairRelay(page, relay);
    await pairRelay(page, second, relay.origin);
    await page.goto(`${relay.origin}/`);
    for (const [pane, own, other] of [["pane-one", relay, second], ["pane-two", second, relay]] as const) {
      const turn = page.locator(`[data-phone-gathered] [data-phone-human-turn="${pane}.1"]`);
      const place = turn.locator("[data-phone-human-place]");
      await expect(place).toContainText(SIGN_IN_AT);
      const line = await place.evaluate((node) => ({ height: node.getBoundingClientRect().height, line: Number.parseFloat(getComputedStyle(node).lineHeight) }));
      expect(line.height, "the address keeps to one line").toBeLessThan(line.line * 1.5);
      await expect(turn.locator("[data-human-turn-copy]")).toBeInViewport({ ratio: 1 });
      if (pane === "pane-one") await screenshot(page, "phone-lists-sign-in");
      const asked = () => [own, other].map((one) => one.received.filter((frame) => frame.type === "human_turn_done").map((frame) => frame.declaration));
      const before = asked();
      await turn.locator("[data-phone-human-done]").tap();
      await expect(turn).toHaveCount(0);
      expect(asked()).toEqual([[...before[0]!, `${pane}.1`], before[1]]);
      // Nothing opened: the person is still on the list of both.
      await expect(page.locator('[data-phone-host-picker="all"]')).toBeVisible();
    }
  } finally {
    await second.stop();
  }
});

test("a row whose agent asks slides up to 내 차례 in a scrolled list, and one that asks no more slides back", async ({ page, relay }) => {
  relay.state.workers = 12;
  await pairRelay(page, relay);
  await page.locator("[data-phone-install-hint] button").tap();
  const row = page.locator('[data-phone-agent$="|pane-one-work-3"]');
  await expect(row).toBeVisible();
  await page.locator("[data-phone-scroller]").evaluate((box) => box.scrollTo(0, 40));
  const slides = async (group: string, asking: number | null) => {
    const places = await followed(page, "pane-one-work-3", async () => { relay.state.askingWorker = asking; await relay.announce(); });
    await expect(page.locator(`[data-phone-group="${group}"] [data-phone-agent$="|pane-one-work-3"]`)).toBeVisible();
    // Every place it is drawn at lies between where it stood and where it now stands, and there are some.
    const [from, to] = [places[0]!, places.at(-1)!];
    expect(Math.abs(from - to)).toBeGreaterThan(100);
    expect(places.length).toBeGreaterThan(4);
    for (const at of places) expect(at).toBeGreaterThanOrEqual(Math.min(from, to) - 1);
    for (const at of places) expect(at).toBeLessThanOrEqual(Math.max(from, to) + 1);
    return places;
  };
  await slides("needs_you", 3);
  await slides("working", null);
  await page.emulateMedia({ reducedMotion: "reduce" });
  expect(await followed(page, "pane-one-work-3", async () => { relay.state.askingWorker = 3; await relay.announce(); }), "at once under reduced motion").toHaveLength(2);
});

test("no row draws an empty third line, and a hint that comes late moves none", async ({ page, relay }) => {
  relay.state.working = true;
  await pairRelay(page, relay);
  const feet = await page.locator("[data-session-row-foot]").evaluateAll((all) => all.map((foot) => [foot.childNodes.length > 0, foot.getBoundingClientRect().height > 0]));
  expect(feet.length).toBeGreaterThan(0);
  for (const [holds, drawn] of feet) expect(drawn).toBe(holds);
  const tops = () => page.locator("[data-phone-agent]").evaluateAll((all) => all.map((row) => row.getBoundingClientRect().top));
  const before = await tops();
  relay.state.machines = [{ machine: "mini-node", name: "Mac mini" }];
  relay.disconnect();
  await expect(page.locator("[data-phone-add-hint]")).toBeAttached();
  expect(await tops()).toEqual(before);
});

test("the device sheet keeps a computer's name whole, its counts going under it where both do not fit", async ({ page, relay }) => {
  relay.state.macName = "The studio's MacBook Pro";
  await pairRelay(page, relay);
  await page.locator("[data-phone-host-picker]").tap();
  const row = page.locator("[data-phone-device-sheet] [data-phone-host]");
  const counts = row.locator('[data-phone-counts="1:2"]');
  await expect(counts).toBeVisible();
  const name = row.locator("[data-phone-computer-name]");
  const cut = () => name.evaluate((node) => node.scrollWidth - node.clientWidth);
  const top = async (one: typeof name) => (await one.boundingBox())!.y;
  expect(await cut()).toBe(0);
  expect(await top(counts)).toBeGreaterThan(await top(name));
  // On a wider phone they stand on one line.
  await page.setViewportSize({ width: 720, height: 852 });
  await expect.poll(async () => Math.abs((await top(counts)) - (await top(name)))).toBeLessThan(8);
  expect(await cut()).toBe(0);
});

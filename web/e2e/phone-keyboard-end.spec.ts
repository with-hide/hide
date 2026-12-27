// The end of a conversation over the iPhone's keyboard (docs/ui-behavior/phone-app/shared-parts.md, Parts every screen shares), on the built
// phone page against a fake computer behind the relay. The app makes its web view shorter in steps, and the room for the home bar goes in
// the first of them: the page lays the conversation out taller by that room and then shorter by as much, within one frame, which a
// component test's page without a layout cannot show.

import { expect, type Locator, type Page } from "@playwright/test";
import { atRest, pairRelay, relayTest as test } from "./phone-relay-fixture";

const PHONE = { width: 393, height: 852 };
test.use({ viewport: PHONE, locale: "ko-KR", hasTouch: true, isMobile: true });

/** The home bar's room at the foot of an iPhone, which a headless page has none of, and how much of it the keyboard's first step takes. */
const [HOME_BAR, FIRST_STEP, STEP, KEYBOARD] = [34, 26, 40, 336];
const SESSION = '[data-phone-agent$="|pane-one"]';

const spoken = (count: number) => Array.from({ length: count }, (_, index) => ({
  id: index + 1, who: index % 2 === 0 ? ("you" as const) : ("agent" as const), truncated: false, at_ms: Date.now() - (90 - index) * 60_000,
  text: index % 2 === 0 ? `${index + 1}번째 부탁이에요.` : `${index + 1}번째 답이에요. 살펴보고 고친 다음 테스트까지 돌려 봤어요. 바뀐 동작은 없어요.`,
}));

/** Gives the page the home bar's room, as the iPhone's web view does. */
const homeBar = (page: Page) => page.addStyleTag({ content: `:root { --test-home-bar: ${HOME_BAR}px } .phone-safe-bottom { padding-bottom: calc(var(--phone-foot, var(--spacing-sm)) + var(--test-home-bar)) !important }` });

/** The keyboard comes up or goes as the iPhone app makes the page follow it: each step the room first and the height after it, both laid out before the next frame. */
const keyboard = (page: Page, up: boolean) => page.evaluate(async ([height, home, first, step, keys, rises]) => {
  const root = document.documentElement;
  const laidOut = () => void document.querySelector("[data-desk-thread-conversation]")?.scrollTop;
  const frame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
  const steps: number[] = [];
  if (rises) for (let taken: number = first!; taken < keys!; taken += step!) steps.push(taken);
  steps.push(rises ? keys! : 0);
  for (const taken of steps) {
    root.style.setProperty("--test-home-bar", `${Math.max(0, home! - taken)}px`);
    laidOut();
    root.style.setProperty("--phone-viewport-height", `${height! - taken}px`);
    laidOut();
    // A browser tells the page of its scroll a frame or two later, before the next step here as on the phone.
    await frame();
    await frame();
  }
  await frame();
}, [PHONE.height, HOME_BAR, FIRST_STEP, STEP, KEYBOARD, up ? 1 : 0]);

const left = (scroller: Locator) => scroller.evaluate((element) => Math.round(element.scrollHeight - element.clientHeight - element.scrollTop));
const talk = (page: Page) => page.locator("[data-desk-thread-conversation]");

async function enter(page: Page, row: string) {
  await page.locator(row).first().tap();
  await atRest(page);
}
async function leave(page: Page) {
  await page.locator("[data-phone-back]").last().tap();
  await atRest(page);
}
/** A finger pulls the conversation back to older messages by `by`. */
const readUp = (scroller: Locator, by: number) => scroller.evaluate((element, distance) => {
  element.dispatchEvent(new WheelEvent("wheel", { deltaY: -distance, bubbles: true }));
  element.scrollTop -= distance;
}, by);

/** The keyboard comes and goes twice over a conversation read at its end, and its last words stand over the box each time. */
async function staysAtTheEnd(page: Page, last: Locator) {
  const from: number[] = [];
  for (const up of [true, false, true, false]) {
    await keyboard(page, up);
    from.push(await left(talk(page)));
  }
  expect(from, "how far the end is, at each rise and fall").toEqual([0, 0, 0, 0]);
  await keyboard(page, true);
  await expect(last).toBeInViewport({ ratio: 1 });
  await keyboard(page, false);
}

test("a session read at its end keeps it over the keyboard, opened the first time, on its copy with newer words, and at a place that is its end as well", async ({ page, relay }) => {
  relay.state.spoken = spoken(40);
  await pairRelay(page, relay);
  await homeBar(page);
  await enter(page, SESSION);
  let last = page.getByText("40번째 답이에요.");
  await expect(last).toBeInViewport({ ratio: 1 });
  await staysAtTheEnd(page, last);

  await leave(page);
  relay.state.spoken = spoken(44);
  relay.state.linkMs = 300;
  await enter(page, SESSION);
  last = page.getByText("44번째 답이에요.");
  await expect(last).toBeInViewport({ ratio: 1 });
  await staysAtTheEnd(page, last);

  // Left a little above the end under the keyboard, and opened again with all the room: that place shows the end.
  await keyboard(page, true);
  await readUp(talk(page), 120);
  await expect.poll(() => left(talk(page))).toBe(120);
  await leave(page);
  await keyboard(page, false);
  await enter(page, SESSION);
  await expect(last).toBeInViewport({ ratio: 1 });
  await expect.poll(() => left(talk(page))).toBe(0);
  await staysAtTheEnd(page, last);
});

test("a session read further up keeps its row as the keyboard comes and goes, and opened again", async ({ page, relay }) => {
  relay.state.spoken = spoken(40);
  await pairRelay(page, relay);
  await homeBar(page);
  await enter(page, SESSION);
  const scroller = talk(page);
  await expect(page.getByText("40번째 답이에요.")).toBeInViewport();
  await readUp(scroller, 700);
  const stands = () => scroller.evaluate((element) => {
    const top = element.getBoundingClientRect().top;
    const read = [...element.querySelectorAll<HTMLElement>("[data-scroll-anchor]")].find((one) => one.getBoundingClientRect().bottom > top)!;
    return { row: read.dataset.scrollAnchor, top: Math.round(read.getBoundingClientRect().top - top) };
  });
  // The rows a scroll reaches are drawn a frame later, and measured after that.
  let place = await stands();
  await expect.poll(async () => { const was = place; place = await stands(); return place.top <= 0 && was.row === place.row && was.top === place.top; }).toBe(true);
  for (let visit = 0; visit < 2; visit += 1) {
    for (const up of [true, false]) {
      await keyboard(page, up);
      expect(await stands()).toEqual(place);
    }
    await leave(page);
    await enter(page, SESSION);
    await expect.poll(stands).toEqual(place);
  }
});

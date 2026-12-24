// Only the bundled phone page exercises the computer's optional writer fields
// through frame decoding, a tap on the room row and rendering the waiting posts.
import { expect } from "@playwright/test";
import { pairRelay, relayTest as test } from "./phone-relay-fixture";

test.use({ viewport: { width: 402, height: 874 }, deviceScaleFactor: 2, locale: "ko-KR", hasTouch: true, isMobile: true });

test("a bot room distinguishes a connection, a local program and the operator", async ({ page, relay }) => {
  relay.state.bots = true;
  relay.state.botRoom = true;
  relay.state.botAuthors = true;
  relay.state.interfaceLanguage = "ko";
  await pairRelay(page, relay);
  await page.locator('[data-phone-bot="hide"] button').tap();
  const room = page.locator('[data-phone-bot-room="hide"]');
  await expect(room).toBeVisible();
  const local = room.locator('[data-post-author="operator"]');
  await expect(local).toHaveText("나 · Muse에서");
  await expect(room.locator("[data-post-author-chip]")).toHaveText(["외부 연결"]);
  await expect(room.locator('[data-post-author="connection"]')).toContainText("Hermes");
  await room.locator('[data-desk-line="2"] [data-desk-line-open]').tap();
  await expect(page.locator('[data-phone-bot-box="thread:2"]')).toBeVisible();
  const thread = page.locator('[data-phone-bot-thread="2"]');
  await expect(thread.locator('[data-post-author="operator"]')).toHaveText(["나 · Muse에서", "나 · Muse에서"]);
  // My own waiting post stands at the right as a bubble with no name, as on the desktop (Doop 16).
  await expect(thread.locator('[data-phone-bot-queued-id="4"] [data-desk-message-mine]')).toContainText("고마워");
  await expect(thread.locator('[data-phone-bot-queued-id="4"] [data-desk-message-head]')).toHaveCount(0);
  await expect(thread.locator('[data-phone-bot-queued-id="5"] [data-post-author-chip]')).toHaveText("외부 연결");
});

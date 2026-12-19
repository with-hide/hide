import { expect, test } from "@playwright/test";
import { startRooms, threadOf, type ThreadFiles } from "./hide-bot-stack";
import { chooseTheme, screenshot } from "./wire";

// Mission-135 `인용해 말하기` on an isolated engine and hided: a thread's line's menu offers it where `대화창에 @로 넣기`
// stood, and a press reads the thread through the core and sets its last reply over the conversation's box in the thread's
// quote band, the box taking the keyboard; ✕ takes it out. A post sent with the quote starts a thread whose first post
// carries it: no Hide Bot agent runs here, so thread 2 is written into the stack's state as the core keeps such a post
// (the core test `a_post_quoting_a_thread_hands_its_agent_the_quote_and_is_titled_by_its_words` holds the send and what
// the agent reads); its message in the conversation draws the quote, the core titles it by its own words, and a press on
// that quote opens the quoted thread.

const REPLY = "둘 다 아직 열려 있어요. 외부 기여자의 PR이에요.";
const WORDS = "그럼 3580부터 고쳐 줘";
/** The page's clock, so the quote heads the spec writes read as the window writes them. */
const ZONE = "UTC";
test.use({ timezoneId: ZONE });
const SOURCE = threadOf(1, "이슈 3580, 3589 처리 안 됐어?", REPLY, [], []);
/** Thread 1's reply, item 2 (`threadOf`), as a post's head names it: its writer and its time (`postHead`). */
const REPLIED = (SOURCE.body as { conversation: { items: { at_ms: number }[] } }).conversation.items[0]!.at_ms;
const HEAD = `Hide · ${new Date(REPLIED).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit", hour12: false, timeZone: ZONE })}`;
/** Thread 2's post quotes that reply as `quotedText` in `web/src/deskQuote.ts` writes it. */
const QUOTING = `> [${HEAD}](#thread-1-item-2)\n> ${REPLY}\n\n${WORDS}`;

function files(): ThreadFiles {
  const made = [SOURCE, threadOf(2, QUOTING, "3580부터 볼게요.", [], [])];
  return { index: JSON.stringify({ schema_version: 1, next_number: 3, lines: made.map((one) => one.line) }), bodies: made.map((one) => JSON.stringify(one.body)) };
}

test("a thread line's 인용해 말하기 quotes its last reply over the conversation's box, and a message that quotes a thread shows the quote, is titled by its words and opens the quoted thread (mission-135) @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { engine, daemon } = await startRooms(page, "hide-bot-room-quote", false, false, files());
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    const room = page.locator('[data-desk-find-scope="room"]');

    // The quoting message draws the quote over its words, and its thread is titled by the words, not the quote.
    const quoting = room.locator("[data-scroll-anchor]").filter({ has: page.locator("[data-desk-line='2']") });
    await expect(quoting.locator("[data-desk-quote='2']")).toContainText(HEAD);
    await expect(quoting.locator("[data-desk-quote='2']")).toContainText(REPLY);
    await expect(quoting.locator("[data-desk-user-words]")).toContainText(WORDS);
    await page.locator("[data-desk-line='2'] [data-desk-line-open]").click();
    await expect(page.locator("[data-desk-thread-title='2']")).toHaveText(`${WORDS}#2`);
    await expect(page.locator("[data-hide-bot-thread='2'] [data-desk-origin-words]")).toHaveText(WORDS);
    await quoting.locator("[data-desk-quote='2']").click();
    await expect(page.locator("[data-hide-bot-thread='1']")).toBeVisible();

    // The menu: 인용해 말하기 where 대화창에 @로 넣기 stood, its press quoting thread 1's last reply over the conversation's box;
    // ↻ 반복하기 stands right after 열기 (round-3, mission-169).
    await room.locator("[data-desk-thread-menu='1']").click({ button: "right" });
    const items = page.locator("[data-menu-item]");
    await expect(items).toHaveCount(10);
    expect(await items.evaluateAll((all) => all.map((one) => one.getAttribute("data-menu-item")))).toEqual(["open", "repeat", "read", "unread", "quote", "reference", "copy", "stop", "cancel", "delete"]);
    await page.locator("[data-menu-item='quote']").click();
    const band = room.locator("[data-desk-quote-band='2'][data-desk-quote-thread='1']");
    await expect(band).toContainText(REPLY);
    // The band names the same reply at the same time as the post that quoted it.
    await expect(band).toContainText(HEAD);
    await expect(room.locator("[data-desk-composer-input]")).toBeFocused();
    for (const theme of ["dark", "light"] as const) {
      await chooseTheme(page, theme);
      await screenshot(page, `hide-bot-room-quote-${theme}`);
    }
    await band.locator("[data-desk-quote-remove]").click();
    await expect(room.locator("[data-desk-quote-band]")).toHaveCount(0);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

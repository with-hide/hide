// mission-135 my-links: a web address the operator typed is the link an answer draws, wherever the operator's words
// stand: a bot room's post, a thread's first post, a session conversation's own message, and the phone's bot thread
// and conversation. A press on it opens it the way a press on an answer's link does: in the room or a thread, a page of
// Hide Bot's desk; in a pane's conversation, a page of the Workspace in front; on the phone, the phone's browser. The
// unit test (`desk-chat.test.tsx`) holds the drawing itself; this flow holds the stack around it.
import { expect, test, type BrowserContext, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { agentIn, withControl } from "./daemon-actions";
import { startFixture } from "./engine-fixture";
import { deskStore, threadOf } from "./hide-bot-stack";
import { startHided, type Daemon } from "./hided-fixture";
import { startLoopbackRelay } from "./loopback-relay";
import { claudeProjects } from "./pane-fixture";
import { pairPhone, phoneRow } from "./phone-pair";
import { enterWorkspace, screenshot } from "./wire";

const WATCH = "https://www.youtube.com/watch?v=9bZkp7q19f0";
const SHORT = "https://youtu.be/dQw4w9WgXcQ";
const READ = "https://www.reddit.com/r/rust/comments/1h8x2kq/what_is_the_most_underrated_crate_you_have_used_in_production_this_year/";
/** The operator's words: two videos and a long post, as typed. */
const WORDS = `이 영상 두 개 같이 봐줘 ${WATCH} , ${SHORT}\n그리고 이 글도 읽어 봐: ${READ}`;
/** An answer's link, for the same press to compare with. */
const ANSWERED = "https://example.com/answer";
const ADDRESSES = [WATCH, SHORT, READ];

/** The browser display's address, as its toolbar names it: without the scheme. */
const bare = (url: string) => url.replace(/^https?:\/\//, "");

/** The phone in Light and Dark, as its system says, each captured. */
async function themed(page: Page, name: string): Promise<void> {
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme });
    await screenshot(page, `${name}-${colorScheme}`);
  }
}

/** The desktop in Korean and Light, then Dark, chosen in Settings › General as the operator does, each captured. */
async function looks(page: Page, name: string): Promise<void> {
  for (const theme of ["light", "dark"] as const) {
    await page.locator("[data-open-settings]").click();
    await page.locator('[data-settings-tab="general"]').click();
    if ((await page.locator("html").getAttribute("lang")) !== "ko") {
      await page.locator("[data-interface-language]").click();
      await page.locator('[data-language-option="ko"]').click();
      await expect(page.locator("html")).toHaveAttribute("lang", "ko");
    }
    await page.locator(`[data-theme-option="${theme}"]`).click();
    await expect(page.locator("[data-theme-choice]")).toHaveAttribute("data-theme-choice", theme);
    await page.locator("[data-settings-close]").click();
    await screenshot(page, `${name}-${theme}`);
  }
}

test("a web address in the operator's words is an answer's link in the room, a thread, a conversation and on the phone, and opens as one does", async ({ page, browser }) => {
  test.setTimeout(180_000); // wait-ok: the stand-ins, a daemon started and restarted, and a paired phone precede the presses.
  await page.setViewportSize({ width: 1440, height: 900 });
  const fixture = await startFixture();
  const relay = await startLoopbackRelay();
  let daemon: Daemon | null = null;
  let context: BrowserContext | null = null;
  try {
    const first = await startHided(fixture, "my-links", undefined, relay.env);
    const pane = fixture.panes[0]!;
    // The first agent's Claude session: the operator's message with the addresses, and an answer.
    const records = [
      { type: "user", sessionId: "fixture-one", timestamp: "2026-10-01T09:05:00Z", origin: { kind: "human" }, message: { role: "user", content: WORDS } },
      { type: "assistant", sessionId: "fixture-one", timestamp: "2026-10-01T09:05:01Z", message: { role: "assistant", content: [{ type: "text", text: `봤어요. 정리는 ${ANSWERED} 에 있어요.` }] } },
      { type: "system", subtype: "turn_duration", isSidechain: false, isMeta: false, sessionId: "fixture-one", timestamp: "2026-10-01T09:05:02Z" },
    ];
    fs.appendFileSync(path.join(claudeProjects(fixture), "e2e", "fixture-one.jsonl"), records.map((record) => `${JSON.stringify(record)}\n`).join(""));
    // Hide Bot on, its thread 1 the operator's post with the same words and a reply holding an answer's link.
    const thread = threadOf(1, WORDS, `정리했어요: ${ANSWERED}`, [], []);
    daemon = await first.restart((stateDir) => {
      fs.mkdirSync(path.join(stateDir, "desk", "threads"), { recursive: true });
      fs.writeFileSync(path.join(stateDir, "desk", "desk.json"), deskStore());
      fs.writeFileSync(path.join(stateDir, "desk", "threads", "index.json"), JSON.stringify({ schema_version: 1, next_number: 2, lines: [thread.line] }));
      fs.writeFileSync(path.join(stateDir, "desk", "threads", "1.json"), JSON.stringify(thread.body));
    });
    await withControl(daemon, (control) => control.until((rest) => agentIn(rest, pane)?.session_id === "fixture-one" || undefined, "the first agent's session"));
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");

    // A session's conversation: the operator's message holds the same links, opened in the Workspace in front as its
    // answer's link is.
    await page.locator(`[data-pane-view="${pane}"] [data-pane-conversation-toggle="${pane}"]`).click();
    const conversation = page.locator(`[data-pane-conversation="${pane}"]`);
    const mine = conversation.locator('[data-desk-thread-line="user"] [data-desk-thread-words]').filter({ hasText: SHORT });
    await expect(mine.locator("a")).toHaveText(ADDRESSES);
    await looks(page, "my-links-conversation");
    await mine.getByText(WATCH).click();
    await expect(page.locator("[data-workspace-screen] [data-browser-address]").filter({ hasText: bare(WATCH) })).toHaveCount(1);

    // The room: the message's addresses are links, the words around them as typed.
    await page.locator('[data-sidebar-bot="hide"]').click();
    const room = page.locator('[data-desk-find-scope="room"]');
    const post = room.locator("[data-scroll-anchor]").filter({ has: page.locator("[data-desk-line='1']") }).locator("[data-desk-user-words]");
    await expect(post.locator("a")).toHaveText(ADDRESSES);
    await expect(post).toHaveText(WORDS, { useInnerText: true });
    await looks(page, "my-links-room");
    const display = page.locator("[data-browser-address]");
    await post.getByText(SHORT).click();
    await expect(display).toHaveText(bare(SHORT));
    // Pressed in the conversation it stands in the panel's 파일 tab, never over the conversation (design.md, Where a press
    // opens, rule 2); another tab puts it away, as Escape never steps back from a tab.
    const desk = page.locator("[data-desk-tab-panel]");
    await expect(page.locator("[data-room-panel]")).toHaveAttribute("data-room-panel", "files");
    await expect(desk).toHaveAttribute("data-desk-tab-panel", "right");
    await page.locator('[data-room-panel-tab="overview"]').click();
    await expect(desk).toBeHidden();

    // The thread: the addresses of the message it started from are links that open a page of Hide Bot's desk, as the reply's link does.
    await page.locator("[data-desk-line='1'] [data-desk-line-open]").click();
    const side = page.locator('[data-desk-find-scope="side"]');
    const opening = side.locator("[data-desk-origin-words] a");
    await expect(opening).toHaveText(ADDRESSES);
    await looks(page, "my-links-thread");
    await opening.filter({ hasText: READ }).click();
    await expect(display.filter({ hasText: bare(READ) })).toHaveCount(1);
    await page.keyboard.press("Escape");
    await expect(desk).toBeHidden();
    await side.locator(".cm-md-link").filter({ hasText: ANSWERED }).click();
    await expect(display.filter({ hasText: bare(ANSWERED) })).toHaveCount(1);

    // The phone: the message the bot's thread started from and the conversation's own message hold the links; a tap leaves for the
    // phone's browser, as an answer's link does there.
    const paired = await pairPhone(browser, daemon, relay, { viewport: { width: 402, height: 874 } });
    context = paired.context;
    const phone = paired.phone;
    // The pages are answered here, never from the network.
    await context.route(/^https:\/\/(www\.)?(youtube\.com|youtu\.be|reddit\.com)\//, (route) => route.fulfill({ contentType: "text/plain", body: "opened" }));
    await (await phoneRow(phone, pane)).tap();
    const said = phone.locator('[data-desk-thread-line="user"]').filter({ hasText: SHORT });
    await expect(said.locator('a[target="_blank"]')).toHaveText(ADDRESSES);
    await themed(phone, "my-links-phone-conversation");
    const [tab] = await Promise.all([context.waitForEvent("page"), said.getByText(READ).tap()]);
    await expect.poll(() => tab.url()).toBe(READ);
    await tab.close();
    await phone.locator("button[data-phone-back]").tap();
    await phone.locator('[data-phone-bot="hide"] button').tap();
    await phone.locator("[data-phone-bot-room='hide'] [data-desk-line='1'] [data-desk-line-open]").tap();
    const bubble = phone.locator("[data-phone-bot-thread] [data-desk-origin-words]");
    await expect(bubble.locator('a[target="_blank"]')).toHaveText(ADDRESSES);
    await themed(phone, "my-links-phone-thread");
    const [video] = await Promise.all([context.waitForEvent("page"), bubble.getByText(SHORT).tap()]);
    await expect.poll(() => video.url()).toBe(SHORT);
  } finally {
    await context?.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
  }
});

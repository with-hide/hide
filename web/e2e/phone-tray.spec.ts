// The tray over the input box on the built phone app against a fake computer behind the relay (mission-135 tray-phone): a
// session's conversation is the desktop's (`ThreadView`) at the phone's size, and over its reply bar stands the desktop's tray, one line until pressed,
// a question, the Views not looked at yet and what it still runs, each press doing what the desktop's does; a Hide Bot thread
// draws the same tray over its box; a file the operator sent that is not a picture opens in the full-screen viewer a View opens
// in; and a computer that sends none of it shows the phone as it was.

import { expect, type Page } from "@playwright/test";
import { pairRelay, relayTest as test } from "./phone-relay-fixture";
import { screenshot } from "./wire";

test.use({ viewport: { width: 402, height: 874 }, deviceScaleFactor: 3, locale: "ko-KR", hasTouch: true, isMobile: true });

/** The stored name of the operator's sent note, as Hide keeps a sent file, and its words. */
const NOTE = "01234567-0123-4123-8123-0123456789ab-0-release-notes.md";
const NOTE_TEXT = "# 1.4.1 릴리즈 노트\n\n- 새 단축키 ⌘K\n- 폰 트레이\n";

/** Captures the screen in Light and Dark under `name`, the colours settled before each picture. */
async function both(page: Page, name: string) {
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme });
    // The colours ease to the new scheme from the next frame, over the theme's own transition; the working dot breathes for as
    // long as work runs.
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    await page.waitForFunction(() => document.getAnimations().every((animation) => animation.playState !== "running" || (animation.effect?.getComputedTiming().iterations ?? 1) === Infinity));
    await screenshot(page, `${name}-${colorScheme}`);
  }
  await page.emulateMedia({ colorScheme: "light" });
}

test("a session's conversation draws the desktop's tray over its reply bar, and a View and a sent file open full screen", async ({ page, relay }) => {
  relay.state.tray = true;
  relay.state.sentFiles = true;
  relay.state.attachments = true;
  relay.state.sent.set(NOTE, Buffer.from(NOTE_TEXT));
  relay.state.said = `"/Users/me/.hide/state/attachments/${NOTE}" 이 노트 반영해 줘`;
  relay.state.look = { id: "v-notes", kind: "doc", name: "release-notes.md", mode: "markdown", bytes: Buffer.from(NOTE_TEXT) };
  await pairRelay(page, relay);
  await page.locator('[data-phone-agent$="|pane-one"]').tap();
  const tray = page.locator("[data-phone-over-box] [data-desk-thread-asks]");
  // The question its session asks, the Views not looked at yet folded under one head, and what still runs under another.
  await expect(tray.locator("[data-desk-thread-ask-words]")).toHaveText("릴리즈 노트에 새 단축키도 넣을까요?");
  await expect(tray.locator("[data-tray-views]")).toHaveAttribute("data-tray-views", "2");
  await expect(tray.locator("[data-running-head]")).toHaveAttribute("data-running-sessions", "1");
  await expect(page.locator('[data-desk-thread-line="user"]')).toContainText("이 노트 반영해 줘");
  await both(page, "phone-tray-session");
  // It stands as one line until it is pressed.
  await tray.locator("[data-tray-unfold]").tap();
  await both(page, "phone-tray-session-open");

  // The running work unfolded: the child session in the phone's own row, the subagent in the sidebar's line.
  await tray.locator("[data-running-head]").tap();
  await expect(tray.locator('[data-running-kind="session"]')).toContainText("단축키 목록 정리");
  await expect(tray.locator('[data-running-kind="subagent"]')).toContainText("이전 릴리즈 노트 형식 찾기");
  await both(page, "phone-tray-session-running");
  await tray.locator("[data-running-head]").tap();

  // A View pressed in the tray opens full screen, as a row of 볼 것 does, and its back is the conversation it was pressed in.
  await tray.locator("[data-tray-views-head]").tap();
  await tray.locator('[data-desk-view-row="v-notes"]').tap();
  await expect(page.locator("[data-phone-viewing]")).toHaveAttribute("data-phone-viewing", "release-notes.md");
  await expect(page.locator("[data-phone-detail]")).toContainText("새 단축키");
  await both(page, "phone-tray-view-open");
  await page.locator('[data-phone-back="conversation"]').tap();

  // The note the operator sent opens in the same viewer, read by the name Hide kept it under, and back is the conversation.
  await page.locator('[data-desk-thread-line="user"] [data-desk-attachment-open="release-notes.md"]').tap();
  const sent = page.locator(`[data-phone-sent-file="${NOTE}"]`);
  await expect(sent).toContainText("폰 트레이");
  await both(page, "phone-tray-sent-file");
  await sent.locator('[data-phone-back="sent"]').tap();
  await expect(sent).toHaveCount(0);
  await expect(tray).toBeVisible();
});

test("a Hide Bot thread draws the same tray over its box, and its View opens full screen by the thread", async ({ page, relay }) => {
  relay.state.bots = true;
  relay.state.botRoom = true;
  relay.state.tray = true;
  relay.state.look = { id: "v-notes", kind: "doc", name: "mention-버튼-정리.md", mode: "markdown", bytes: Buffer.from("# mention 버튼\n\n정리했어요.\n") };
  await pairRelay(page, relay);
  await page.locator('[data-phone-bot="hide"] button').tap();
  await page.locator('[data-phone-bot-room="hide"] [data-desk-line="42"] [data-desk-line-open]').tap();
  const tray = page.locator('[data-phone-bot-thread="42"] [data-desk-thread-asks]');
  await expect(tray.locator("[data-desk-thread-ask-words]")).toHaveText("테스트가 끝나면 PR까지 바로 올릴까요?");
  await expect(tray.locator("[data-tray-views-head]")).toContainText("mention-버튼-정리.md");
  await expect(tray.locator("[data-running-head]")).toHaveAttribute("data-running-background", "1");
  await both(page, "phone-tray-bot-thread");
  await tray.locator("[data-tray-unfold]").tap();
  await tray.locator("[data-tray-views-head]").tap();
  await expect(page.locator("[data-phone-viewing]")).toHaveAttribute("data-phone-viewing", "mention-버튼-정리.md");
  await both(page, "phone-tray-bot-view-open");
});

test("a computer that sends no tray line shows the phone as it was", async ({ page, relay }) => {
  relay.state.bots = true;
  relay.state.botRoom = true;
  await pairRelay(page, relay);
  await page.locator('[data-phone-agent$="|pane-one"]').tap();
  await expect(page.locator("[data-phone-conversation]")).toBeVisible();
  await expect(page.locator("[data-desk-thread-asks]")).toHaveCount(0);
  await both(page, "phone-tray-older-session");
  await page.locator('[data-phone-back="true"]').tap();
  await page.locator('[data-phone-bot="hide"] button').tap();
  await page.locator('[data-phone-bot-room="hide"] [data-desk-line="42"] [data-desk-line-open]').tap();
  await expect(page.locator('[data-phone-bot-box="thread:42"]')).toBeVisible();
  await expect(page.locator("[data-desk-thread-asks]")).toHaveCount(0);
  await both(page, "phone-tray-older-bot-thread");
});

// A Hide Bot room and thread on the built phone app against a fake computer behind the relay (mission-135): both are the
// desktop's parts at the phone's size (`DeskChat`, and `ThreadLines` under the message each thread started from), each box
// carries the desktop's `DeskAgentBar`, one chip at this size whose sheet's pick reaches the computer as `bot_select` and comes back on the next frame
// (c1); a bot with no pick shows the first agent switched on, and with none on asks for one before a send (c2); the open
// thread is kept in the address, so a reload opens it again (c3). A box takes files with the session reply bar's parts, a sent
// picture shows in the thread and the session as the desktop draws it and opens large, read back by the name Hide kept it under,
// and a computer before it keeps the box without + (phone-files). Most of these run against an older computer, whose bots keep
// a list of posts (contract B25); `botTalk` is one whose bot has its lasting conversation (mission-160; drawing 14).

import { readFile } from "node:fs/promises";
import { expect, type Page } from "@playwright/test";
import { atRest, fromEnd, pairRelay, relayTest as test } from "./phone-relay-fixture";
import { screenshot } from "./wire";
import { openHead, pressHeadRow } from "./phone-head";

test.use({ viewport: { width: 390, height: 844 }, locale: "en-US", hasTouch: true, isMobile: true });

/** Opens a box's chip and gives back its sheet. */
const openSheet = async (page: Page, box: string) => {
  await page.locator(`[data-phone-bot-box="${box}"] [data-desk-bar="agent"]`).tap();
  return page.locator("[data-desk-agent-sheet]");
};
/** Picks a line in a box's chip sheet, which stays open for the next, and closes it. */
const pick = async (page: Page, box: string, part: "agent" | "model", item: string) => {
  const sheet = await openSheet(page, box);
  await sheet.locator(`[data-desk-agent-sheet-part="${part}"]`).getByRole("radio", { name: item }).tap();
  await page.keyboard.press("Escape");
  await expect(sheet).toHaveCount(0);
};

test("a bot's room and thread are the desktop's parts, and the box's agent bar picks on the computer (c1)", async ({ page, relay }) => {
  relay.state.bots = true;
  relay.state.botRoom = true;
  await pairRelay(page, relay);

  // The room: each post with its thread's line, opened at the newest, and its box with the bot's agent, model and effort.
  await page.locator('[data-phone-bot="hide"] button').tap();
  const room = page.locator('[data-phone-bot-room="hide"]');
  await expect(room.locator("[data-desk-line]")).toHaveCount(5);
  await expect(room.locator('[data-desk-line="48"]')).toBeInViewport();
  const roomChip = page.locator('[data-phone-bot-box="bot:hide"] [data-desk-agent-bar="true"] [data-desk-bar="agent"]');
  await expect(roomChip).toHaveAttribute("aria-label", /^Claude Code, /);
  await expect(roomChip).toContainText("Opus 5.5");
  // The words have the box's whole width, and its controls a row under them (operator 2026-12-28).
  const [frame, words, chip] = await Promise.all([page.locator('[data-phone-bot-box="bot:hide"] [data-phone-composer]'), page.locator('[data-phone-bot-input="bot:hide"]'), roomChip].map(async (one) => (await one.boundingBox())!));
  expect(words!.width).toBeGreaterThan(frame!.width * 0.9);
  expect(chip!.y).toBeGreaterThan(words!.y + words!.height - chip!.height / 2);
  expect(chip!.y + chip!.height).toBeLessThan(frame!.y + frame!.height);
  // Where the row is short, as with ■ and 🎤 on a common phone, the effort leaves and the model is read whole.
  await page.setViewportSize({ width: 250, height: 844 });
  const model = roomChip.getByText("Opus 5.5", { exact: true });
  await expect(roomChip.getByText("· High")).not.toBeInViewport();
  expect(await model.evaluate((words) => words.scrollWidth <= words.clientWidth)).toBe(true);
  await page.setViewportSize({ width: 390, height: 844 });
  await screenshot(page, "phone-bot-room");

  // A pick in the room's chip is the bot's own: the computer keeps it and the next frame draws it.
  await pick(page, "bot:hide", "agent", "Codex");
  await expect(roomChip).toHaveAttribute("aria-label", /^Codex/);

  // The thread: the desktop's head and messages, its agent fixed, and its model a pick of the thread's own.
  await room.locator('[data-desk-line="42"] [data-desk-line-open]').tap();
  const thread = page.locator('[data-phone-bot-thread="42"]');
  await expect(thread.locator("[data-desk-thread-first]")).toContainText("mention 버튼 정리하고 PR까지 올려 줘");
  await expect(thread.locator('[data-desk-item="reply"]').last()).toContainText("테스트는 mention 세션에 이어서 맡겼어요.");
  const threadChip = page.locator('[data-phone-bot-box="thread:42"] [data-desk-bar="agent"]');
  await expect(threadChip).toContainText("Opus 5.5");
  await screenshot(page, "phone-bot-thread");
  // Its sheet lists no agent, and says why in their place.
  const sheet = await openSheet(page, "thread:42");
  await expect(sheet.locator('[data-desk-agent-sheet-part="agent"]')).toHaveCount(0);
  await expect(sheet.locator("[data-slot=sheet-description]")).toHaveText("A thread keeps the agent it started with");
  await screenshot(page, "phone-bot-thread-sheet");
  await page.keyboard.press("Escape");
  await pick(page, "thread:42", "model", "Sonnet 5.5");
  await expect(threadChip).toContainText("Sonnet 5.5");
});

test("a bot with no pick shows the first agent switched on, and with none on asks for one before a send (c2)", async ({ page, relay }) => {
  relay.state.bots = true;
  relay.state.botRoom = true;
  await pairRelay(page, relay);
  await page.locator('[data-phone-bot="notes"] button').tap();
  const box = page.locator('[data-phone-bot-box="bot:notes"]');
  // The computer's core shows 메모 on its first agent switched on: no line, and the post goes.
  await expect(box.locator('[data-desk-bar="agent"]')).toHaveAttribute("aria-label", /^Claude Code/);
  await expect(box.locator("[data-phone-bot-pick]")).toHaveCount(0);
  // The desktop's empty room: what to hand the bot over four examples.
  await expect(page.locator("[data-desk-empty] [data-desk-example]")).toHaveCount(4);
  await screenshot(page, "phone-bot-empty-room");
  await page.locator('[data-phone-bot-input="bot:notes"]').fill("이번 주 메모 정리해 줘");
  await expect(box.locator("[data-phone-bot-send]")).toBeEnabled();

  // No agent switched on: the agent menu stands out, a quiet line asks for one, and nothing is sent.
  relay.state.agentsOff = true;
  relay.disconnect();
  await expect(box.locator('[data-desk-bar="agent"]')).toHaveAttribute("data-desk-bar-pick", "true");
  await expect(box.locator("[data-phone-bot-pick]")).toBeVisible();
  await expect(box.locator("[data-phone-bot-send]")).toBeDisabled();
  await screenshot(page, "phone-bot-no-agent");
});

test("the open thread is kept in the address, and a reload opens it again (c3)", async ({ page, relay }) => {
  relay.state.bots = true;
  relay.state.botRoom = true;
  await pairRelay(page, relay);
  await page.locator('[data-phone-bot="hide"] button').tap();
  await page.locator('[data-phone-bot-room="hide"] [data-desk-line="43"] [data-desk-line-open]').tap();
  await expect(page.locator('[data-phone-bot-thread="43"]')).toBeVisible();
  await expect.poll(() => new URL(page.url()).searchParams.get("thread")).toBe("43");

  await page.reload();
  await expect(page.locator('[data-phone-bot-thread="43"]')).toBeVisible();
});

// A picture the desktop sent, as Hide keeps it among its sent files, and its name there.
const DESK_PICTURE = "01234567-0123-4123-8123-0123456789ab-0-release-diff.png";
const picture = () => readFile(new URL("./fixtures/image.png", import.meta.url));

test("a bot's box takes a photo and a file as the reply bar does, and a sent picture shows and opens large in the thread and the session", async ({ page, relay }) => {
  relay.state.bots = true;
  relay.state.botRoom = true;
  relay.state.attachments = true;
  relay.state.sentFiles = true;
  relay.state.sent.set(DESK_PICTURE, await picture());
  relay.state.botFiles = [{ name: "release-diff.png", stored: DESK_PICTURE }, { name: "notes.md" }];
  relay.state.said = `"/Users/me/.hide/state/attachments/${DESK_PICTURE}" 이 화면 봐 줘.`;
  await pairRelay(page, relay);
  await page.locator('[data-phone-bot="hide"] button').tap();

  // The reply bar's +, file row and uploads, in the room's box.
  const box = page.locator('[data-phone-bot-box="bot:hide"]');
  const chooser = page.waitForEvent("filechooser");
  await box.locator("[data-phone-attach]").tap();
  await (await chooser).setFiles([
    { name: "holder.png", mimeType: "image/png", buffer: await picture() },
    { name: "holder.log", mimeType: "text/plain", buffer: Buffer.from("busy 248 MB\n") },
  ]);
  await expect(box.locator('[data-phone-attached="ready"]')).toHaveCount(2);
  await page.locator('[data-phone-bot-input="bot:hide"]').fill("holder가 왜 바쁜지 봐 줘");
  await screenshot(page, "phone-bot-box-files");
  await box.locator("[data-phone-bot-send]").tap();

  // The post's thread: the photo drawn at once from what the phone sent (a photo goes up as JPEG), the log as its name, and the
  // photo opens large.
  await expect(box.locator("[data-phone-attached]")).toHaveCount(0);
  await page.locator('[data-phone-bot-room="hide"] [data-desk-line="49"] [data-desk-line-open]').tap();
  const thread = page.locator('[data-phone-bot-thread="49"]');
  await expect(thread.locator("[data-desk-thread-first]")).toContainText("holder가 왜 바쁜지 봐 줘");
  await expect(thread.locator('[data-desk-attachment-open="holder.jpg"] img')).toBeVisible();
  await expect(thread.locator('[data-desk-attachment-kind="file"]')).toContainText("holder.log");
  await screenshot(page, "phone-bot-thread-files");
  await thread.locator('[data-desk-attachment-open="holder.jpg"]').tap();
  await expect(page.locator("[data-image-preview] img")).toBeVisible();
  await screenshot(page, "phone-bot-picture-large");
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-image-preview]")).toHaveCount(0);

  // A picture the desktop sent is read by its stored name and drawn in the thread and in the session alike.
  const back = () => page.getByRole("button", { name: "Back", exact: true }).tap();
  await back();
  // Up from the newest post by the reader's own scroll; any other move is taken back to the end.
  await page.locator('[data-phone-bot-room="hide"] > div.overflow-auto').hover();
  await page.mouse.wheel(0, -4000);
  await page.locator('[data-phone-bot-room="hide"] [data-desk-line="41"] [data-desk-line-open]').tap();
  await expect(page.locator('[data-phone-bot-thread="41"] [data-desk-attachment-open="release-diff.png"] img')).toBeVisible();
  await back();
  await back();
  await page.locator('[data-phone-agent="test-device|pane-one"]').tap();
  const said = page.locator('[data-desk-thread-line="user"]');
  await expect(said.locator('[data-desk-attachment-open="release-diff.png"] img')).toBeVisible();
  await screenshot(page, "phone-session-picture");
  await said.locator('[data-desk-attachment-open="release-diff.png"]').tap();
  await expect(page.locator("[data-image-preview] img")).toBeVisible();
  expect(relay.received.filter((message) => message.type === "still_open").map((message) => message.sent)).toContain(DESK_PICTURE);
  expect(relay.received.filter((message) => message.type === "still_open").every((message) => !("path" in message))).toBe(true);
});

test("a computer that takes no bot's files keeps the box without + and its pictures as names, and the reply bar's + stays", async ({ page, relay }) => {
  relay.state.bots = true;
  relay.state.botRoom = true;
  relay.state.attachments = true;
  // A computer at this protocol before stored names sends each file's name alone.
  relay.state.botFiles = ["release-diff.png", "notes.md"];
  await pairRelay(page, relay);
  await page.locator('[data-phone-bot="hide"] button').tap();
  await expect(page.locator('[data-phone-bot-box="bot:hide"] [data-phone-bot-input]')).toBeVisible();
  await expect(page.locator('[data-phone-bot-box="bot:hide"] [data-phone-attach]')).toHaveCount(0);
  await page.locator('[data-phone-bot-room="hide"] [data-desk-line="41"] [data-desk-line-open]').tap();
  const thread = page.locator('[data-phone-bot-thread="41"]');
  await expect(thread.locator('[data-desk-attachment-kind="file"]')).toHaveCount(2);
  await expect(thread.locator("[data-desk-attachment-open]")).toHaveCount(0);
  await screenshot(page, "phone-bot-older-mac");
  expect(relay.received.some((message) => message.type === "still_open")).toBe(false);
  // A session's reply bar still takes files there.
  const back = () => page.getByRole("button", { name: "Back", exact: true }).tap();
  await back();
  await back();
  await page.locator('[data-phone-agent="test-device|pane-one"]').tap();
  await expect(page.locator("[data-phone-reply]")).toBeVisible();
  await expect(page.locator("[data-phone-attach]")).toHaveCount(1);
});

// On a short screen, as with the keyboard up, the room scrolls: read above its newest line, it comes back to the line read
// after a thread and after the room is left and opened again (`useConversationFoot` over the rows' `data-scroll-anchor`).
test.describe("a short screen", () => {
  test.use({ viewport: { width: 402, height: 420 } });

  test("keeps the room's place across a thread and a reopen, and opens it at the newest first (c1)", async ({ page, relay }) => {
    relay.state.bots = true;
    relay.state.botRoom = true;
    await pairRelay(page, relay);
    await page.locator('[data-phone-bot="hide"] button').tap();
    await atRest(page);
    const room = page.locator('[data-phone-bot-room="hide"]');
    const scroller = room.locator(":scope > div.overflow-auto");
    await expect.poll(() => scroller.evaluate((box) => box.scrollHeight - box.clientHeight)).toBeGreaterThan(100);
    await expect(room.locator('[data-desk-line="48"]')).toBeInViewport();
    const foot = () => fromEnd(scroller);
    await expect.poll(foot).toBe(0);
    await page.setViewportSize({ width: 402, height: 360 });
    await expect.poll(foot).toBe(0);
    await page.setViewportSize({ width: 402, height: 420 });
    await expect.poll(foot).toBe(0);
    // Actually leave the end with a finger gesture. scrollIntoView alone is layout/programmatic movement,
    // so it cannot stand in for the operator's own.
    const bounds = await scroller.boundingBox();
    expect(bounds).not.toBeNull();
    const start = { x: bounds!.x + bounds!.width / 2, y: bounds!.y + 24 };
    // The lifted finger leaves the room coasting, and a place read while it coasts is not where the reader stops.
    await scroller.evaluate((box) => {
      const rested = new Promise<void>((done) => {
        box.addEventListener("touchend", () => box.addEventListener("scrollend", () => done(), { once: true }), { once: true });
      });
      (window as unknown as { roomRested: Promise<void> }).roomRested = rested;
    });
    const input = await page.context().newCDPSession(page);
    try {
      await input.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ ...start, id: 0 }] });
      for (const distance of [20, 40, 60, 80, 100, 120]) {
        await input.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x: start.x, y: start.y + distance, id: 0 }] });
      }
      await input.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    } finally {
      await input.detach();
    }
    await page.evaluate(() => (window as unknown as { roomRested: Promise<void> }).roomRested);
    await expect.poll(foot).toBeGreaterThan(48);
    // Read up to the first thread's row, then open the second from there.
    await room.locator('[data-desk-line="41"]').evaluate((row) => row.scrollIntoView({ block: "start" }));
    await room.locator('[data-desk-line="42"] [data-desk-line-open]').scrollIntoViewIfNeeded();
    const read = await scroller.evaluate((box) => box.scrollTop);
    expect(await foot()).toBeGreaterThan(48);
    await room.locator('[data-desk-line="42"] [data-desk-line-open]').tap();
    await expect(page.locator('[data-phone-bot-page="ok"]')).toBeVisible();
    await page.locator('[data-phone-back="thread"]').tap();
    await expect.poll(() => scroller.evaluate((box) => box.scrollTop)).toBeCloseTo(read, 0);
    await page.locator('[data-phone-back="bots"]').tap();
    await page.locator('[data-phone-bot="hide"] button').tap();
    await expect.poll(() => scroller.evaluate((box) => box.scrollTop)).toBeCloseTo(read, 0);
  });
});

// phone-thread-head: a thread's head draws what its sessions made, as the core put it on the thread's row, with the desktop's parts
// at the phone's size: `뷰 N` opens the thread's 볼 것 and a View full screen, the mission and the pull request open their phone
// pages, and a reply's mission and automation are the desktop's chips; no 작업공간 ↗ or 파일 on the phone. The unit tests
// (`botsTab.test.tsx`) hold what the head draws and sends; only the built page over the relay shows the View's content
// arriving in chunks and drawn full screen at the phone's size, and finger taps reaching the presses in the head's row.
test("a thread's title opens its Views, mission and pull request, and each opens on the phone", async ({ page, relay }) => {
  relay.state.bots = true;
  relay.state.botRoom = true;
  relay.state.automations = true;
  relay.state.threadMade = true;
  relay.state.look = { id: "v-notes", kind: "doc", name: "mention-버튼-정리.md", mode: "markdown", bytes: Buffer.from("# mention 버튼 정리\n\n- 버튼 크기를 하나로\n- 테스트는 mention 세션에서\n") };
  await pairRelay(page, relay);
  await page.locator('[data-phone-bot="hide"] button').tap();
  // The line's own press at its start: the thread's PR mark stands after its number and takes its own taps.
  await page.locator('[data-phone-bot-room="hide"] [data-desk-line="42"] [data-desk-line-open]').tap({ position: { x: 4, y: 4 } });
  const thread = page.locator('[data-phone-bot-thread="42"]');
  await expect(thread.locator("[data-phone-head-unseen]")).toHaveText("1");
  const made = await openHead(page);
  await expect(made.locator("[data-phone-thread-views]")).toHaveAttribute("data-phone-thread-views", "2");
  await expect(made.locator('[data-phone-head-mission="mission-one"]')).toBeVisible();
  await expect(made.locator("[data-phone-head-pr]")).toContainText("3741");
  await screenshot(page, "phone-bot-thread-made-head");
  await page.keyboard.press("Escape");
  await expect(made).toHaveCount(0);
  // A reply's mission and automation are the desktop's chips, each opening its phone page.
  await expect(thread.locator('[data-desk-item="reply"] [data-mission-chip="mission-one"]')).toContainText("Ship the release");
  await expect(thread.locator('[data-desk-automation-chip="nightly"]')).toContainText("Nightly build");
  await screenshot(page, "phone-bot-thread-made");

  // 볼 것 N: the thread's 볼 것, then one View full screen, back to the list and back to the thread.
  await pressHeadRow(page, "[data-phone-thread-views]");
  await expect(page.locator('[data-phone-thread-looks="42"] [data-phone-look]')).toHaveCount(2);
  await screenshot(page, "phone-bot-thread-looks");
  await page.locator('[data-phone-look="v-notes"]').tap();
  await expect(page.locator('[data-phone-viewing="mention-버튼-정리.md"]')).toBeVisible();
  await expect(page.locator('[data-phone-thread-looks="42"]')).toContainText("버튼 크기를 하나로");
  await screenshot(page, "phone-bot-thread-look-open");
  await page.locator('[data-phone-back="looks"]').tap();
  await page.locator('[data-phone-back="thread"]').tap();
  await expect(thread).toBeVisible();

  // The mission and the pull request open their phone pages.
  await pressHeadRow(page, '[data-phone-head-mission="mission-one"]');
  await expect(page.locator('[data-phone-mission-page="mission-one"]')).toBeVisible();
  await page.locator('[data-phone-mission-page="mission-one"] [data-phone-back]').tap();
  await pressHeadRow(page, "[data-phone-head-pr]");
  await expect(page.locator('[data-phone-pr-page="p1#3741"]')).toBeVisible();
  await page.locator('[data-phone-pr-page="p1#3741"] [data-phone-back]').tap();
  await thread.locator('[data-desk-automation-chip="nightly"]').tap();
  await expect(page.locator('[data-phone-automation-page="nightly"]')).toBeVisible();
});

// Issue 4200: only the built page lays the bubble and the card out.
test("a held message of mine is raised on a card its own size, with the lines under it, and a bot's on its whole row", async ({ page, relay }) => {
  relay.state.bots = true;
  relay.state.botRoom = true;
  relay.state.botTalk = true;
  await pairRelay(page, relay);
  await page.locator('[data-phone-bot="hide"] button').tap();
  await atRest(page);
  const input = await page.context().newCDPSession(page);
  const raised = async (item: number) => {
    const row = page.locator(`[data-desk-message-hold="${item}"]`).first();
    await expect(row).toBeInViewport();
    const box = (await row.boundingBox())!;
    await input.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: box.x + box.width / 2, y: box.y + box.height / 2 }] });
    await expect(page.locator("[data-phone-message-sheet]")).toBeVisible();
    await input.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    const card = (await row.locator("[data-desk-message-card]").boundingBox())!;
    const parts = await row.locator("[data-desk-message-mine] > *").evaluateAll((all) => all.map((one) => one.getBoundingClientRect()).map(({ left, right }) => ({ left, right })));
    await screenshot(page, `phone-bot-held-${item}`);
    await page.keyboard.press("Escape");
    await expect(page.locator("[data-phone-message-sheet]")).toHaveCount(0);
    return { card, box, parts };
  };
  const mine = await raised(28);
  const [left, right] = [Math.min(...mine.parts.map((part) => part.left)), Math.max(...mine.parts.map((part) => part.right))];
  expect(mine.parts.length, "the bubble and the lines under it").toBe(2);
  expect(left - mine.card.x).toBeCloseTo(mine.card.x + mine.card.width - right, 0);
  const bots = await raised(29);
  expect(bots.card.width).toBeCloseTo(bots.box.width - 2 * (bots.card.x - bots.box.x), 0);
});

// Mission-160 (contract B1, B5, B6, B21; drawing 14). The unit tests hold what each page draws and sends; only the built page shows a
// finger's hold opening the tools with the message raised and in sight over them, the line and the draft under their message, and
// the conversation coming back at the place it was left.
test("a bot's one conversation: hold a message to start a thread, and go back to where it was read", async ({ page, relay }) => {
  relay.state.bots = true;
  relay.state.botRoom = true;
  relay.state.botTalk = true;
  relay.state.interfaceLanguage = "ko";
  await pairRelay(page, relay);
  await page.locator('[data-phone-bot="hide"] button').tap();
  await atRest(page);
  const room = page.locator('[data-phone-bot-room="hide"]');
  const message = (item: number) => room.locator(`[data-desk-message-hold="${item}"]`).first();
  const scroller = room.locator(":scope > div.overflow-auto");
  await expect(message(29)).toBeInViewport();
  await expect(message(28).locator('[data-desk-line="42"]')).toBeVisible();
  await screenshot(page, "phone-bot-talk");

  // The newest message, at the foot, is raised over its tools rather than left under them.
  const hold = async (item: number) => {
    const box = (await message(item).boundingBox())!;
    const input = await page.context().newCDPSession(page);
    await input.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: box.x + 60, y: box.y + box.height / 2 }] });
    await expect(page.locator("[data-phone-message-sheet]")).toBeVisible();
    await input.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    await input.detach();
  };
  await hold(29);
  const sheet = page.locator("[data-phone-message-sheet]");
  await expect(sheet.locator("[data-phone-message-action]")).toHaveText(["답하기", "글 복사", "여기서 스레드 열기"]);
  await expect.poll(async () => {
    const [raised, tools] = [await message(29).boundingBox(), await sheet.boundingBox()];
    return raised!.y + raised!.height <= tools!.y;
  }).toBe(true);
  await screenshot(page, "phone-bot-talk-hold");
  await sheet.locator('[data-phone-message-action="start"]').tap();
  await expect(page.locator('[data-phone-bot-start="29"] [data-desk-origin-words]')).toBeVisible();
  await page.locator('[data-phone-bot-input="start:40:29"]').fill("제목 세 개만 뽑아 줘");
  await screenshot(page, "phone-bot-talk-start");
  await page.locator('[data-phone-back="start"]').tap();
  await expect(message(29).locator("[data-desk-line-draft]")).toContainText("제목 세 개만 뽑아 줘");
  await message(29).locator("[data-desk-line-draft] [data-desk-line-open]").tap();
  await page.locator('[data-phone-bot-start="29"] [data-phone-bot-send]').tap();
  await expect(page.locator('[data-phone-bot-thread="50"] [data-desk-origin-opened="operator"]')).toBeVisible();
  await page.locator('[data-phone-back="thread"]').tap();
  await expect(message(29).locator('[data-desk-line="50"]')).toBeVisible();

  // Read further up, a thread opened from there comes back to that place.
  await scroller.hover();
  await page.mouse.wheel(0, -40);
  await message(8).evaluate((row) => row.scrollIntoView({ block: "start" }));
  await message(9).locator('[data-desk-line="41"] [data-desk-line-open]').scrollIntoViewIfNeeded();
  const read = await scroller.evaluate((box) => box.scrollTop);
  await message(9).locator('[data-desk-line="41"] [data-desk-line-open]').tap();
  await expect(page.locator('[data-phone-bot-thread="41"]')).toBeVisible();
  await page.locator('[data-phone-back="thread"]').tap();
  await expect.poll(() => scroller.evaluate((box) => box.scrollTop)).toBeCloseTo(read, 0);

  // Going on with the conversation from up there brings it to its end, at the message just sent.
  await page.locator('[data-phone-bot-input="bot:hide"]').fill("고마워, 그렇게 하자");
  await room.locator("[data-phone-bot-send]").tap();
  await expect(message(30)).toBeInViewport();

  // The pill: the bot's threads, and back.
  await page.locator("[data-desk-head-now]").tap();
  await expect(page.locator('[data-phone-bot-threads="hide"] [data-phone-bot-item="48"]')).toBeVisible();
  await screenshot(page, "phone-bot-talk-threads");
  // Words the row does not say find its thread, opened at the message that has them.
  await page.locator("[data-phone-bot-search]").fill("같이 돌려");
  await page.locator('[data-phone-bot-found] [data-phone-bot-item="41"] [data-desk-thread-row-open]').tap();
  await expect(page.locator('[data-phone-bot-thread="41"] [data-scroll-anchor="20"]')).toBeInViewport();
  await page.locator('[data-phone-back="thread"]').tap();
  await expect(page.locator('[data-phone-bot-found="1"]')).toBeVisible();
  await page.locator('[data-phone-back="threads"]').tap();
  await expect(room).toBeVisible();
});

// The card's fold is the computer's (`bot_ask_fold`): the phone leaves the thread to show its list, the fold survives that
// trip, and the box still sends to the same thread, as a message of its own while the card is folded.
test("fold a question on the phone, come back, reopen it and reply from the box while folded", async ({ page, relay }) => {
  relay.state.bots = relay.state.botRoom = relay.state.botTalk = relay.state.askFold = true;
  relay.state.interfaceLanguage = "ko";
  await pairRelay(page, relay);
  await page.locator('[data-phone-bot="hide"] button').tap();
  await page.locator("[data-desk-head-now]").tap();
  const row = page.locator('[data-phone-bot-item="43"] [data-desk-thread-row-open]');
  await expect(row).toBeVisible();
  await screenshot(page, "phone-list");
  await row.tap();
  const thread = page.locator('[data-phone-bot-thread="43"]');
  const collapse = thread.locator("[data-desk-ask-collapse]");
  await expect(thread.locator("[data-desk-ask-question]")).toHaveText("다크 모드도 찍을까요?");
  await screenshot(page, "phone-ask");
  await collapse.tap();
  await expect.poll(() => relay.received.filter((one) => one.type === "bot_ask_fold")).toMatchObject([{ id: "desk:43:3", status: "dismissed" }]);
  await expect(thread.locator("[data-desk-ask-reopen]")).toHaveText("Hide의 질문 · 다시 보기");
  await screenshot(page, "phone-fold");
  await page.locator('[data-phone-back="thread"]').tap();
  await row.tap();
  await thread.locator("[data-desk-ask-reopen]").tap();
  await expect(thread.locator("[data-desk-ask-choice]")).toHaveCount(2);
  await collapse.tap();
  await thread.locator('[data-phone-bot-input="thread:43"]').fill("둘 다 찍어 주세요");
  await thread.locator("[data-phone-bot-send]").tap();
  await expect.poll(() => relay.received.filter((one) => one.type === "bot_thread" && (one.call as { send?: object }).send))
    .toMatchObject([{ call: { send: { thread: 43, text: "둘 다 찍어 주세요" } } }]);
});

test("a computer that takes a switch starts a new topic from the room's name and lets a thread's bar pick another agent for its next turn (mission-163)", async ({ page, relay }) => {
  relay.state.bots = relay.state.botRoom = relay.state.botTalk = true;
  relay.state.interfaceLanguage = "ko";
  await pairRelay(page, relay);
  await page.locator('[data-phone-bot="hide"] button').tap();
  const room = page.locator('[data-phone-bot-room="hide"]');
  // A computer before it offers nothing there.
  await expect(room.locator("[data-desk-message-hold]").first()).toBeVisible();
  await expect(room.locator("[data-phone-head-press]")).toHaveCount(0);

  relay.state.switch = true;
  relay.disconnect();
  await expect(room.locator("[data-phone-head-press]")).toBeVisible();
  await pressHeadRow(page, "[data-phone-head-topic]");
  const divider = room.locator('[data-desk-item="topic"]');
  await expect(divider).toContainText("새 주제로 시작");
  await expect(divider).toContainText("이전 대화와 기억은 남아 있어요. 다음 메시지부터 새 주제로 답할게요.");
  await screenshot(page, "phone-bot-new-topic");

  // The thread's bar takes another agent, which waits for its next turn.
  await page.locator("[data-desk-head-now]").tap();
  await page.locator('[data-phone-bot-item="42"] [data-desk-thread-row-open]').tap();
  const bar = page.locator('[data-phone-bot-box="thread:42"]');
  await pick(page, "thread:42", "agent", "Codex");
  await expect(bar.locator("[data-desk-switch-next]")).toHaveText("다음 메시지부터");
  await expect(bar.locator('[data-desk-bar="agent"]')).toHaveAttribute("aria-label", /^Codex/);
  await screenshot(page, "phone-bot-switch-waits");
});

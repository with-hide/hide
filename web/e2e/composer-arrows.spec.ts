import { expect, test, type Locator, type Page } from "@playwright/test";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { startRooms, threadOf } from "./hide-bot-stack";
import { continueFixtureTranscript } from "./pane-fixture";
import { screenshot } from "./wire";

// with-hide/hide#3782: ↑ and ↓ in a message box call earlier messages back only from the first and last line the box
// draws, so on a line it wraps the arrows move the caret.
// e2e: where a line wraps is the browser's own layout of the real fonts and box, which jsdom does not have.

/** Long enough to wrap to three or more lines in a session's box, and short of the eight at which a box scrolls. */
const LONG = [
  ["English", "please check the release notes once more before we ship them and tell me which of the fixes still lack a screenshot or a short line for the people who reported them to us last week"],
  ["Korean", "릴리스 노트를 내보내기 전에 한 번 더 확인해 주시고 아직 화면 사진이 없거나 지난주에 제보해 주신 분들께 드릴 짧은 한 줄이 빠진 수정이 어느 것인지 하나씩 알려 주세요 부탁드립니다 그리고 남은 일도 함께"],
] as const;

/**
 * The words a bot thread's box walks: said twice, since that box stands in the room's half-wide panel (mission-168),
 * wider than a session's, where the words once wrap to two lines; twice they wrap to three or more and stay short of eight.
 */
const inThread = (words: string) => `${words} ${words}`;

/** The box's words, its caret's place in them, and how many lines it draws them on. */
const boxState = (input: Locator) => input.evaluate((box) => {
  const plain = box instanceof HTMLTextAreaElement;
  let caret = plain ? box.selectionStart : 0;
  if (!plain) {
    const before = document.getSelection()!.getRangeAt(0).cloneRange();
    before.setStart(box, 0);
    caret = before.toString().length;
  }
  const style = getComputedStyle(box);
  const lines = Math.round((box.scrollHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom)) / parseFloat(style.lineHeight));
  return { text: plain ? box.value : box.textContent ?? "", caret, lines };
});

/** Puts the caret at `at` in the box's words, which are one run of text. */
const placeCaret = (input: Locator, at: number) => input.evaluate((box, offset) => {
  if (box instanceof HTMLTextAreaElement) box.setSelectionRange(offset, offset);
  else document.getSelection()!.setPosition(box.firstChild!, offset);
}, at);

/** Presses `key` and expects it to be the caret's: the words stay and the caret goes `to` an earlier or a later place. */
async function moves(page: Page, input: Locator, key: "ArrowUp" | "ArrowDown", words: string) {
  const from = (await boxState(input)).caret;
  await page.keyboard.press(key);
  await expect.poll(async () => {
    const now = await boxState(input);
    return now.text === words && (key === "ArrowUp" ? now.caret < from : now.caret > from);
  }, { message: `${key} moves the caret in the box` }).toBe(true);
}

async function recalls(page: Page, input: Locator, key: "ArrowUp" | "ArrowDown", words: string) {
  await page.keyboard.press(key);
  await expect.poll(async () => (await boxState(input)).text, { message: `${key} calls words back` }).toBe(words);
}

/** The walk through one box whose newest sent message, `sent`, wraps, as the words typed into it do. */
async function arrows(page: Page, input: Locator, sent: string, typed: string) {
  await input.click();
  await page.keyboard.insertText(typed);
  const { lines } = await boxState(input);
  expect(lines, "the typed line wraps").toBeGreaterThanOrEqual(3);
  // From a column inside the first line down to the last, then up: every ↑ below the first line is the caret's.
  await placeCaret(input, 3);
  for (let line = 1; line < lines; line += 1) await moves(page, input, "ArrowDown", typed);
  for (let line = 1; line < lines; line += 1) await moves(page, input, "ArrowUp", typed);
  // The start of the second line is the same place in the words as the end of the first: ↑ there is the caret's too.
  await placeCaret(input, 0);
  await moves(page, input, "ArrowDown", typed);
  await moves(page, input, "ArrowUp", typed);

  await recalls(page, input, "ArrowUp", sent);
  // The recalled message wraps as well, its caret at its end: ↑ walks up its lines before anything older.
  const called = (await boxState(input)).lines;
  expect(called, "the recalled message wraps").toBeGreaterThanOrEqual(3);
  await placeCaret(input, 3);
  for (let line = 1; line < called; line += 1) await moves(page, input, "ArrowDown", sent);
  for (let line = 1; line < called; line += 1) await moves(page, input, "ArrowUp", sent);
  for (let line = 1; line < called; line += 1) await moves(page, input, "ArrowDown", sent);
  // On the last line ↓ brings back the words typed.
  await recalls(page, input, "ArrowDown", typed);

  // An input method still composing keeps the arrow, from the first line too.
  await placeCaret(input, 3);
  const ime = await page.context().newCDPSession(page);
  await ime.send("Input.imeSetComposition", { text: "한", selectionStart: 1, selectionEnd: 1 });
  const composed = (await boxState(input)).text;
  await ime.send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "ArrowUp", code: "ArrowUp", windowsVirtualKeyCode: 229 });
  // The key is handled, and React has drawn what it changed, by the time the browser answers the call.
  expect((await boxState(input)).text).toBe(composed);
  await ime.send("Input.insertText", { text: "한" });
  await ime.detach();

  // Words that end in a line break have an empty last line, from which ↑ moves up.
  await input.fill("");
  await input.click();
  await page.keyboard.insertText("short");
  await page.keyboard.press("Shift+Enter");
  const broken = (await boxState(input)).text;
  await page.keyboard.press("ArrowUp");
  await expect.poll(async () => (await boxState(input)).caret).toBeLessThan("short\n".length);
  expect((await boxState(input)).text).toBe(broken);
  await recalls(page, input, "ArrowUp", sent);
  await input.fill("");
}

for (const [language, long] of LONG) {
  test(`in a session's conversation, ↑ and ↓ move through a wrapped ${language} line before they call a message back (with-hide/hide#3782) @platform`, async ({ page }) => {
    test.setTimeout(120_000);
    // Narrow enough that the pane's box wraps these words to three lines.
    await page.setViewportSize({ width: 1100, height: 900 });
    const fixture = await startFixture();
    let daemon: Daemon | null = null;
    try {
      daemon = await startHided(fixture, `composer-arrows-session-${language}`);
      // The newest message the operator sent that session, which wraps; the record adds its own words after the task.
      continueFixtureTranscript(fixture, "fixture-one", { task: long });
      const pane = fixture.panes[0];
      await page.goto(`${daemon.origin}/#token=${daemon.token}`);
      await page.locator(`nav[data-sidebar] [data-pane="${pane}"]`).click();
      await page.locator(`[data-pane-conversation-toggle="${pane}"]`).click();
      const cover = page.locator(`[data-pane-conversation="${pane}"]`);
      const own = cover.locator('[data-desk-thread-line="user"]').filter({ hasText: long.slice(0, 20) });
      await expect(own).toBeVisible({ timeout: 30_000 }); // wait-ok: the node reading the session record into the thread
      const input = cover.locator("[data-desk-composer-input]");
      // The message as the record holds it, called back from the empty box.
      await input.click();
      await page.keyboard.press("ArrowUp");
      await expect(input).toHaveValue(new RegExp(`^${long.slice(0, 20)}`));
      const sent = await input.inputValue();
      await input.fill("");
      await arrows(page, input, sent, `${long} typed`);
      await screenshot(page, `composer-arrows-session-${language}`);
    } finally {
      daemon?.stop();
      fixture.stop();
    }
  });

  test(`in a bot thread, ↑ and ↓ move through a wrapped ${language} line before they call a message back (with-hide/hide#3782) @platform`, async ({ page }) => {
    test.setTimeout(120_000);
    const said = inThread(long);
    const thread = threadOf(1, said, "ok", [], []);
    const files = { index: JSON.stringify({ schema_version: 1, next_number: 2, lines: [thread.line] }), bodies: [JSON.stringify(thread.body)] };
    const { engine, daemon } = await startRooms(page, `composer-arrows-bot-${language}`, false, false, files);
    try {
      await page.locator('[data-sidebar-bot="hide"]').click();
      await page.locator("[data-desk-line='1'] [data-desk-line-open]").click();
      const side = page.locator('[data-desk-find-scope="side"]');
      await expect(side.locator("[data-hide-bot-thread='1']")).toBeVisible();
      await arrows(page, side.locator("[data-desk-composer-input]"), said, `${said} typed`);
      await screenshot(page, `composer-arrows-bot-${language}`);
    } finally {
      daemon.stop();
      engine.stop();
    }
  });
}

test("in a bot thread, a message with chips first and near its end walks the same way (with-hide/hide#3782) @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const chip = { kind: "project", id: "/work/app", name: "app" };
  const token = "@project(/work/app app)";
  const thread = threadOf(1, "older", "ok", [], []);
  // A later reply of the operator's, the newest message the box calls back, with a chip first and one near its end.
  (thread.body as { conversation: { next_id: number; items: unknown[] } }).conversation.items.push({ kind: "user", id: 3, text: `${token} ${inThread(LONG[1][1])} ${token} 끝`, at_ms: 1_796_000_120_000, mentions: [chip] });
  (thread.body as { conversation: { next_id: number } }).conversation.next_id = 4;
  const files = { index: JSON.stringify({ schema_version: 1, next_number: 2, lines: [thread.line] }), bodies: [JSON.stringify(thread.body)] };
  const { engine, daemon } = await startRooms(page, "composer-arrows-chips", false, false, files);
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    await page.locator("[data-desk-line='1'] [data-desk-line-open]").click();
    const side = page.locator('[data-desk-find-scope="side"]');
    await expect(side.locator("[data-hide-bot-thread='1']")).toBeVisible();
    // The box calls back the messages of the thread it has read, so the newest one is on screen first.
    await expect(side.getByText(inThread(LONG[1][1]).slice(0, 20)).first()).toBeVisible();
    const input = side.locator("[data-desk-composer-input]");
    await input.click();
    await page.keyboard.press("ArrowUp");
    await expect(input.locator("[data-desk-token]")).toHaveCount(2);
    const { text, lines } = await boxState(input);
    expect(lines, "the recalled message wraps").toBeGreaterThanOrEqual(3);
    // From the end of the words up to the first line, then back down: all of it the caret's.
    const unchanged = async (key: "ArrowUp" | "ArrowDown") => {
      await page.keyboard.press(key);
      expect((await boxState(input)).text).toBe(text);
    };
    for (let line = 1; line < lines; line += 1) await unchanged("ArrowUp");
    for (let line = 1; line < lines; line += 1) await unchanged("ArrowDown");
    // On the last line, which holds a chip, ↓ goes on to the words written, here none.
    await recalls(page, input, "ArrowDown", "");
    await recalls(page, input, "ArrowUp", text);
    for (let line = 1; line < lines; line += 1) await unchanged("ArrowUp");
    // On the first line, which a chip starts, ↑ goes on to the older message.
    await recalls(page, input, "ArrowUp", "older");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

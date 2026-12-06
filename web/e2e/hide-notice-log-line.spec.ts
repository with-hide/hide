// mission-135 hide-notice: what Hide itself sends a session (its notifier's doorbell lines) is Hide's own log line in a
// dashed box, never a speaker's message, and notices one after another fold into one line that a press unfolds in the same
// box (Doop frames ⑥ E, ⑦ F and ⑫ K). The desktop's pane conversation and the phone's conversation at 402 points draw it
// with the same part: one notice, three folded, three unfolded. A component test draws the part but has no layout to
// measure the box against the conversation's width, nor the phone's presses against a finger.
import { expect, test, type BrowserContext, type Locator, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { agentIn, showTabOf, withControl } from "./daemon-actions";
import { startFixture } from "./engine-fixture";
import { startLoopbackRelay } from "./loopback-relay";
import { startHided, type Daemon } from "./hided-fixture";
import { claudeProjects } from "./pane-fixture";
import { pairPhone, phoneRow } from "./phone-pair";
import { enterWorkspace, screenshot } from "./wire";

/** An iPhone 16 Pro's screen, the narrowest the phone app is drawn for now. */
const PHONE = { width: 402, height: 874 };
/** `--size-touch-target`. */
const TOUCH = 44;

/**
 * The first agent's Claude session as Claude Code records it, each record a minute after the one before: the operator's
 * ask and the answer, one notice from Hide and the answer to it, then three notices with nothing between and the answer.
 * Invented text, as every capture of it is.
 */
function records(): object[] {
  let at = Date.parse("2026-12-06T09:00:00Z");
  let n = 0;
  // Each record has its own uuid, as Claude Code writes it: the reader keys a message by it, so two rings in a row stay two.
  const record = (body: object) => ({ sessionId: "fixture-one", uuid: `notice-${(n += 1)}`, timestamp: new Date((at += 60_000)).toISOString(), ...body });
  const said = (text: string) => record({ type: "assistant", message: { role: "assistant", content: [{ type: "text", text }] } });
  const rung = (text: string) => record({ type: "user", message: { role: "user", content: `🦉 Hide ${text} · hide inbox` } });
  return [
    record({ type: "user", origin: { kind: "human" }, message: { role: "user", content: "로그인 고친 PR이 main에 들어가면 다음 단계 시작해 줘" } }),
    said("네, PR이 들어가면 바로 이어서 할게요."),
    rung("진행: PR #4120 is in main (node expiry-fix)"),
    said("PR #4120이 main에 들어갔어요. 이제 폰 단계만 남았어요."),
    rung("진행: PR #4121 is in main (node phone-login)"),
    rung("요청: release-check 기다림 끝"),
    rung("보고: CI passed on feat/login-expiry"),
    said("세 가지 다 확인했어요. 릴리스 점검을 시작할게요."),
    record({ type: "system", subtype: "turn_duration", isSidechain: false, isMeta: false }),
  ];
}

/**
 * What a conversation shows of Hide's notices, read in one frame: each box's notices count, whether it is unfolded,
 * its lines' kinds, and whether any notice stands in a message (under a face and a name) or on a rail.
 */
async function noticesOf(conversation: Locator) {
  return conversation.evaluate((root) => ({
    boxes: Array.from(root.querySelectorAll<HTMLElement>("[data-conversation-notices]"), (box) => ({
      count: box.dataset.conversationNotices,
      open: box.dataset.noticesOpen === "true",
      lines: Array.from(box.querySelectorAll<HTMLElement>("[data-conversation-notice]"), (line) => line.dataset.conversationNotice),
      dashed: getComputedStyle(box.querySelector("[data-notice-box]")!).borderTopStyle,
    })),
    inMessage: root.querySelectorAll("[data-desk-message] [data-conversation-notices], [data-phone-writer] [data-conversation-notices], [data-rail-mark] [data-conversation-notices]").length,
    owl: root.querySelectorAll('[data-bot-face="hide"]').length,
  }));
}

/** The words a screen heads a notice and a run with, in its own language: the desktop's English page, the phone's Korean. */
type Words = { one: string; run: string };

/** One notice, then three folded; a press on the run's line unfolds it in its box, and its whole run reads in order. */
async function checkNotices(conversation: Locator, words: Words, press: (target: Locator) => Promise<void>) {
  await expect(conversation.getByText("세 가지 다 확인했어요")).toBeVisible({ timeout: 30_000 }); // wait-ok: the core's first read of the Claude session file
  const folded = await noticesOf(conversation);
  expect(folded).toEqual({
    boxes: [
      { count: "1", open: false, lines: ["progress"], dashed: "dashed" },
      { count: "3", open: false, lines: [], dashed: "dashed" },
    ],
    inMessage: 0,
    owl: 0,
  });
  const run = conversation.locator('[data-conversation-notices="3"]');
  await expect(run.locator("[data-notices-head] [data-notice-from]")).toHaveText(words.run);
  await expect(conversation.locator('[data-conversation-notices="1"] [data-notice-from]')).toHaveText(words.one);
  await press(run.locator("[data-notices-head] button"));
  await expect(run).toHaveAttribute("data-notices-open", "true");
  expect((await noticesOf(conversation)).boxes[1]).toEqual({ count: "3", open: true, lines: ["progress", "request", "report"], dashed: "dashed" });
}

/**
 * The box spans the conversation as a message does: it starts where a message's face does and ends where its words may,
 * the same padding on both sides of the message's row, inside the screen.
 */
async function checkBoxWidth(conversation: Locator, message: Locator, width: number) {
  const box = (await conversation.locator("[data-notice-box]").first().boundingBox())!;
  const row = (await message.boundingBox())!;
  const left = box.x - row.x;
  const right = row.x + row.width - (box.x + box.width);
  expect(left).toBeGreaterThan(0);
  expect(Math.abs(left - right)).toBeLessThanOrEqual(1);
  expect(box.x + box.width).toBeLessThanOrEqual(width);
}

/** The page once its colours have eased to the scheme just chosen. */
async function settled(page: Page) {
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  await page.waitForFunction(() => document.getAnimations().every((animation) => animation.playState !== "running"));
}

/** The phone follows the system's scheme: a picture in each. */
async function phoneShots(page: Page, name: string) {
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme });
    await settled(page);
    await screenshot(page, `${name}-${colorScheme}`);
  }
}

/**
 * The desktop keeps its own theme setting: each is chosen in Settings › General as the operator does, and the run is
 * unfolded again if closing Settings drew the conversation anew.
 */
async function desktopShots(page: Page, conversation: Locator, name: string) {
  for (const theme of ["light", "dark"] as const) {
    await page.locator("[data-open-settings]").click();
    await page.locator('[data-settings-tab="general"]').click();
    await page.locator(`[data-theme-option="${theme}"]`).click();
    await expect(page.locator("[data-theme-choice]")).toHaveAttribute("data-theme-choice", theme);
    await page.locator("[data-settings-close]").click();
    const run = conversation.locator('[data-conversation-notices="3"]');
    if ((await run.getAttribute("data-notices-open")) !== "true") await run.locator("[data-notices-head] button").click();
    await expect(run).toHaveAttribute("data-notices-open", "true");
    await settled(page);
    await screenshot(page, `${name}-${theme}`, (await conversation.boundingBox())!);
  }
}

test("Hide's own notices are its log line in a dashed box on the desktop's conversation and the phone's at 402 points, folding a run that a press unfolds", async ({ page, browser }) => {
  test.setTimeout(180_000); // wait-ok: the stand-ins, the daemon's startup and a paired phone precede the checks.
  const fixture = await startFixture({});
  const relay = await startLoopbackRelay();
  let daemon: Daemon | null = null;
  let context: BrowserContext | null = null;
  try {
    daemon = await startHided(fixture, "hide-notice-log-line", undefined, relay.env);
    const pane = fixture.panes[0]!;
    fs.appendFileSync(path.join(claudeProjects(fixture), "e2e", "fixture-one.jsonl"), records().map((record) => `${JSON.stringify(record)}\n`).join(""));
    await withControl(daemon, (control) => control.until((rest) => agentIn(rest, pane)?.session_id === "fixture-one" || undefined, "the first agent's session"));

    // The desktop: the pane's conversation.
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    await withControl(daemon, (control) => showTabOf(control, pane));
    await page.locator(`[data-pane-conversation-toggle="${pane}"]`).click();
    const desktop = page.locator(`[data-pane-conversation="${pane}"] [data-desk-thread-conversation]`);
    await checkNotices(desktop, { one: "Hide Progress", run: "3 Hide notices" }, (target) => target.click());
    await checkBoxWidth(desktop, desktop.locator("[data-desk-message]").first(), page.viewportSize()!.width);
    await desktopShots(page, desktop, "hide-notice-desktop-unfolded");
    // A press again folds it.
    await desktop.locator('[data-conversation-notices="3"] [data-notices-head] button').click();
    await expect(desktop.locator('[data-conversation-notices="3"]')).not.toHaveAttribute("data-notices-open", "true");

    // The phone at 402 points: the same part, the same boxes, each press a finger's height.
    const paired = await pairPhone(browser, daemon, relay, { locale: "ko-KR", viewport: PHONE });
    context = paired.context;
    const phone = paired.phone;
    await (await phoneRow(phone, pane, "agents")).tap();
    const conversation = phone.locator("[data-phone-conversation]");
    await checkNotices(conversation, { one: "Hide 진행", run: "Hide 알림 3개" }, (target) => target.tap());
    await checkBoxWidth(conversation, conversation.locator("[data-phone-writer]").first(), PHONE.width);
    for (const press of await conversation.locator("[data-conversation-notices] button").all()) {
      expect((await press.boundingBox())!.height, `${await press.getAttribute("aria-label")} is a finger's height`).toBeGreaterThanOrEqual(TOUCH - 0.5);
    }
    // Nothing reaches past the screen's sides.
    expect(await phone.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBeLessThanOrEqual(0);
    await phoneShots(phone, "hide-notice-phone-unfolded");
  } finally {
    await context?.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
  }
});

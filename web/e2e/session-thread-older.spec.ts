import { expect, test, type Locator, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { agentIn, sendKeys, withControl } from "./daemon-actions";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { nativeSessionId, PI_ID, prepareEngineWriter } from "./session-reader-fixture";
import { enterWorkspace } from "./wire";

// mission-125 older-pages: scrolling up a session's conversation reads older pages by itself all the way to the
// session's first message, through pages that draw nothing, and coming back down (or `최신으로`) brings the newest
// pages back and follows the session live again. The record is a synthetic Pi session of more than eight 4 MiB pages:
// a turn at its start, then pictures too large to keep and Pi's own records the conversation does not draw (one page
// each, none drawing enough to move the list), then enough turns that the newest page scrolls. Pi's stand-in reports its
// session for a Unix shell, as desk-scroll.spec.ts's Pi test, so no Windows lane runs this.

const FIRST = "맨 처음 질문: 세션의 첫 메시지";
const timestamp = "2026-10-03T01:00:00Z";
/** A record just under one page: the reader reads it alone on its page. */
const BIG = 3_800_000;
const words = (n: number) => Array.from({ length: 4 }, (_, line) => `${n}번째 답의 ${line + 1}번째 줄: 지금 돌고 있는 세션을 정리해서 알려 드려요.`).join("\n\n");

/** Pi's session records, oldest first, each chained to the one before: the seed (its header and first turn, which the
 * stand-in copies, at most 64 KiB) and the rest, which the spec writes on as the session would. */
function piRecords(cwd: string): { seed: string; rest: string } {
  const records: unknown[] = [{ type: "session", version: 3, id: PI_ID, timestamp, cwd }];
  let parent: string | null = null;
  let next = 0;
  const message = (message: Record<string, unknown>) => {
    const id = `m${String((next += 1)).padStart(7, "0")}`;
    records.push({ type: "message", id, parentId: parent, timestamp, message });
    parent = id;
  };
  const turn = (ask: string, answer: string) => {
    message({ role: "user", content: ask });
    message({ role: "assistant", content: [{ type: "text", text: answer }], stopReason: "stop" });
  };
  turn(FIRST, "첫 답");
  const seeded = records.length;
  for (let block = 0; block < 2; block += 1) {
    // A picture too large to keep leaves its data out; Pi's own record draws nothing at all.
    for (let n = 0; n < 2; n += 1) message({ role: "user", content: [{ type: "image", data: "A".repeat(BIG), mimeType: "image/png" }] });
    for (let n = 0; n < 3; n += 1) message({ role: "custom", customType: "fixture-capture", content: "B".repeat(BIG), display: false });
    turn(`${block + 1}번째 중간 질문`, words(block));
  }
  for (let n = 1; n <= 24; n += 1) turn(`${n}번째 최근 질문`, words(n));
  const lines = (from: number, to?: number) => records.slice(from, to).map((record) => `${JSON.stringify(record)}\n`).join("");
  return { seed: lines(0, seeded), rest: lines(seeded) };
}

/** What the session writes next: one more turn, chained to nothing, which the reader reads all the same. */
const written = (text: string) => `${JSON.stringify({ type: "message", id: `w${Date.now()}`, parentId: null, timestamp, message: { role: "assistant", content: [{ type: "text", text }], stopReason: "stop" } })}\n`;

/** A fixture with one Pi pane on its long session, and a page on the daemon. */
async function piOnLongSession(page: Page, name: string): Promise<{ daemon: Daemon; pane: string; session: string; stop: () => void }> {
  const engine = await startFixture({ agents: false });
  const daemon = await startHided(engine, name, path.join(engine.root, "home"));
  const pane = engine.panes[0]!;
  const session = prepareEngineWriter(engine, "pi");
  const { seed, rest } = piRecords(fs.realpathSync(path.join(engine.root, "fixture")));
  fs.writeFileSync(path.join(engine.root, "pi-session-seed.jsonl"), seed);
  await withControl(daemon, async (control) => sendKeys(control, pane, "pi\r"));
  await expect.poll(() => fs.existsSync(session)).toBe(true);
  await withControl(daemon, (control) => control.until((rest) => (agentIn(rest, pane)?.session_id === nativeSessionId("pi") ? true : undefined), `${pane} on its pi session`, 30_000));
  fs.appendFileSync(session, rest);
  await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
  await enterWorkspace(page, "fixture");
  return { daemon, pane, session, stop: () => { daemon.stop(); engine.stop(); } };
}

/** One turn of the wheel over `box`, as the operator gives it, far enough to reach the list's edge that way. */
async function wheel(page: Page, box: Locator, deltaY: number) {
  await box.hover();
  await page.mouse.wheel(0, deltaY);
}

/** The conversation's box is off the record's end, saying so with `최신으로`. */
const latest = (box: Locator) => box.locator("..").locator('[data-thread-latest="true"]');

test("a pane's conversation scrolls up to the session's first message without a press, and scrolling back down follows the session live again", async ({ page }) => {
  test.setTimeout(240_000);
  const { pane, session, stop } = await piOnLongSession(page, "thread-older-pane");
  try {
    await page.locator(`[data-pane-view="${pane}"]`).click();
    await page.locator(`[data-pane-conversation-toggle="${pane}"]`).click();
    const box = page.locator(`[data-pane-conversation="${pane}"] [data-desk-thread-conversation]`);
    await expect(box.getByText("24번째 최근 질문")).toBeVisible({ timeout: 30_000 }); // wait-ok: the core's first read of the Pi session file

    // One wheel up to the top and nothing after it: no page between the newest and the first draws enough to move the
    // list off its top, so the read goes on through all of them to the session's start.
    await wheel(page, box, -100_000);
    await expect(box.getByText(FIRST)).toBeVisible({ timeout: 60_000 }); // wait-ok: about ten 4 MiB pages read one after another on the node
    // Past four pages the newest went: the conversation is off the record's end.
    await expect(latest(box)).toBeVisible();
    await expect(box.getByText("24번째 최근 질문")).toHaveCount(0);

    // What the session writes meanwhile is read once the conversation comes back down to the end.
    // One wheel down: the pages after read in one after another while the reader stays at the foot.
    fs.appendFileSync(session, written("내려오는 사이에 쓴 말"));
    await wheel(page, box, 100_000);
    await expect(box.getByText("내려오는 사이에 쓴 말")).toBeVisible({ timeout: 60_000 }); // wait-ok: the pages back down read one after another
    await expect(latest(box)).toHaveCount(0);
    // Live again: what the session writes next is followed.
    fs.appendFileSync(session, written("다시 따라 읽는 새 말"));
    await expect(box.getByText("다시 따라 읽는 새 말")).toBeVisible({ timeout: 15_000 }); // wait-ok: the once-a-second look at the session's file
  } finally {
    stop();
  }
});

test("Desk's session panel scrolls up to the session's first message the same way, and 최신으로 follows the session live again", async ({ page }) => {
  test.setTimeout(240_000);
  const { pane, session, stop } = await piOnLongSession(page, "thread-older-desk");
  try {
    await page.locator("[data-open-settings]").click();
    await page.locator('[data-settings-tab="labs"]').click();
    await page.locator("[data-desk-use]").click();
    await expect(page.locator("[data-desk-use]")).toHaveAttribute("data-desk-use", "true");
    await page.locator("[data-settings-close]").click();
    await page.locator('[data-sidebar-bot="hide"]').click();
    const row = page.locator(`[data-agent-open="${pane}"]`);
    const folded = page.locator('nav[data-sidebar] [data-checkout-toggle][aria-expanded="false"]');
    await expect(row.or(folded)).toBeVisible();
    if (!(await row.isVisible())) await folded.click();
    await row.click();
    const box = page.locator(`[data-desk-thread-panel="${pane}"] [data-desk-thread-conversation]`);
    await expect(box.getByText("24번째 최근 질문")).toBeVisible({ timeout: 30_000 }); // wait-ok: the core's first read of the Pi session file

    await wheel(page, box, -100_000);
    await expect(box.getByText(FIRST)).toBeVisible({ timeout: 60_000 }); // wait-ok: about ten 4 MiB pages read one after another on the node
    await expect(latest(box)).toBeVisible();
    fs.appendFileSync(session, written("최신으로 읽는 말"));
    await latest(box).click();
    await expect(box.getByText("최신으로 읽는 말")).toBeVisible({ timeout: 30_000 }); // wait-ok: the newest page read anew
    await expect(latest(box)).toHaveCount(0);
    fs.appendFileSync(session, written("데스크에서 따라 읽는 새 말"));
    await expect(box.getByText("데스크에서 따라 읽는 새 말")).toBeVisible({ timeout: 15_000 }); // wait-ok: the once-a-second look at the session's file
  } finally {
    stop();
  }
});

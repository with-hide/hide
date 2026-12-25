import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import type { DeskThreadPage } from "../src/snapshot";
import { deskCall, look } from "./bot-calls";
import { asksFirst, cutRooms, goOn, nextTurn, prepareBotSeat, tookTurn } from "./bot-seat";
import { startFixture } from "./engine-fixture";
import type { Stack } from "./hide-bot-stack";
import { startHided } from "./hided-fixture";
import { startLoopbackRelay } from "./loopback-relay";
import { pairPhone } from "./phone-pair";
import { screenshot } from "./wire";

// A bot's turn under which Hide ends (with-hide/hide#4110), on an isolated engine and hided whose bot is the stand-in
// seat: the daemon is killed under the turn and started again. The bot works on in its room and the thread goes on; where
// the room went too, as in a reboot, the work was cut and one question stands. Only a real daemon and a real agent process
// show what the disk held at that moment and what reaches the agent after it.

type Held = Stack & { seat: string };

const CHECKS = '[data-desk-find-scope="room"] [data-desk-checks]';
const QUESTION = "하던 일이 중간에 멈췄어요. 어디까지 했는지 보고 이어서 하라고 할까요?";

const read = async (held: Held, number: number) => (await deskCall(held, { read: { thread: number } })) as unknown as DeskThreadPage;
const prompt = (held: Held) => fs.readFileSync(path.join(held.seat, "last-prompt.txt"), "utf8");

/** A thread whose agent works with no end, and a message waiting behind that turn; its number. */
async function works(held: Held, text: string, behind: string): Promise<number> {
  nextTurn(held.seat, { goesOn: true });
  const number = (await deskCall(held, { send: { text, mentions: [], start: "new", intent: text } })).thread as number;
  await expect.poll(async () => (await read(held, number)).row.state).toBe("thinking");
  await expect.poll(() => fs.existsSync(path.join(held.seat, "next-turn.json")), "the agent has it").toBe(false);
  await deskCall(held, { send: { thread: number, text: behind, mentions: [] } });
  const file = path.join(held.daemon.stateDir, "desk", "threads", `${number}.json`);
  await expect.poll(() => fs.readFileSync(file, "utf8"), "what the kill leaves holds it").toContain(behind);
  return number;
}

/** Kills the daemon as a crash does, with the bots' rooms as a reboot does if `rooms`, starts it again and opens the bot's room. */
async function killed(held: Held, page: Page, rooms: "rooms too" | "rooms stay"): Promise<void> {
  process.kill(held.daemon.pid, "SIGKILL");
  await expect.poll(() => fetch(`${held.daemon.origin}/health`).then(() => "up", () => "gone")).toBe("gone");
  if (rooms === "rooms too") cutRooms(held.daemon.stateDir);
  held.daemon = await held.daemon.restart();
  await page.goto("about:blank");
  await page.goto(`${held.daemon.origin}/#token=${held.daemon.token}`);
  await page.locator('[data-sidebar-bot="hide"]').click();
}

test("work a killed Hide cut is one question in its thread, over the main box and on the phone, goes on once or is left", async ({ page, browser }) => {
  test.setTimeout(180_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const relay = await startLoopbackRelay();
  const engine = await startFixture({ agents: false });
  const first = await startHided(engine, "bot-cut-work", undefined, relay.env, true);
  const held = { page, engine, daemon: first, agent: null, seat: "" } as Held;
  let context: Awaited<ReturnType<typeof pairPhone>>["context"] | null = null;
  try {
    Object.assign(held, await prepareBotSeat(engine, first));
    await page.goto(`${held.daemon.origin}/#token=${held.daemon.token}`);
    await look(page, "dark");
    const fix = await works(held, "배포 스크립트 고쳐 줘", "끝나면 알려 줘");
    await killed(held, page, "rooms too");

    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "1");
    await expect(page.locator(`${CHECKS} [data-desk-check-question]`)).toHaveText(QUESTION);
    await screenshot(page, "cut-checks-desktop");
    await page.locator(`${CHECKS} [data-desk-check-open]`).click();
    const card = page.locator('[data-desk-ask-card="waiting"]');
    await expect(card.locator("[data-desk-ask-lost]")).toContainText("Hide가 꺼졌다 켜졌어요");
    await expect(card.locator("[data-desk-ask-question]")).toHaveText(QUESTION);
    await expect(page.locator('[data-queue-group="asked"]'), "what waits says what it waits for").toContainText("답하면 보내요");
    await screenshot(page, "cut-thread-desktop");
    expect((await read(held, fix)).queued.map((one) => one.text)).toEqual(["끝나면 알려 줘"]);
    expect(prompt(held), "nothing went by itself").toContain("배포 스크립트 고쳐 줘");

    const paired = await pairPhone(browser, held.daemon, relay, { locale: "ko-KR", viewport: { width: 390, height: 844 } });
    context = paired.context;
    const { phone } = paired;
    await phone.locator('[data-phone-bot="hide"] button').tap();
    await phone.locator("[data-desk-checks] [data-tray-unfold]").tap();
    await expect(phone.locator("[data-desk-checks] [data-desk-check-question]")).toHaveText(QUESTION);
    await screenshot(phone, "cut-checks-phone");
    await phone.locator("[data-desk-checks] [data-desk-check-open]").tap();
    const onPhone = phone.locator('[data-desk-ask-card="waiting"]');
    await expect(onPhone.locator("[data-desk-ask-question]")).toHaveText(QUESTION);
    await expect(phone.locator("[data-phone-bot-queued]")).toContainText("답하면 보내요");
    await screenshot(phone, "cut-thread-phone");

    // `이어서 시키기`, pressed on the phone: the agent is told what happened, once, then given what waited.
    nextTurn(held.seat, { hide: [], says: "마저 고쳤어요." });
    await onPhone.locator('[data-desk-ask-choice="0"]').tap();
    await expect(page.locator(CHECKS)).toHaveCount(0);
    await expect.poll(async () => (await read(held, fix)).items.flatMap((item) => (item.kind === "reply" && item.state === "done" ? [item.text] : []))).toEqual(["마저 고쳤어요.", "Done"]);
    expect(tookTurn(held.seat)).toBe(true);
    expect((await read(held, fix)).items.flatMap((item) => (item.kind === "user" ? [item.text] : []))).toEqual(["이어서 시키기", "끝나면 알려 줘"]);

    // `그만하기` sends nothing of the cut work: the one thing the agent answers is what waited.
    // The stand-in's next turn is asked for once the main bot told the first thread's result, a turn of its own.
    await expect(page.locator(`[data-desk-find-scope="room"] [data-desk-result-thread="${fix}"]`).first()).toBeVisible();
    const search = await works(held, "로그 찾아 줘", "그럼 이것만 봐 줘");
    await killed(held, page, "rooms too");
    await page.locator(`${CHECKS} [data-desk-check-act="choice-1"]`).click();
    await expect(page.locator(CHECKS)).toHaveCount(0);
    await expect.poll(async () => (await read(held, search)).row.state).toBe("done");
    expect((await read(held, search)).items.flatMap((item) => (item.kind === "user" || (item.kind === "reply" && item.state === "done") ? [item.text] : []))).toEqual(["그만하기", "그럼 이것만 봐 줘", "Done"]);
  } finally {
    await context?.close();
    held.daemon.stop();
    engine.stop();
    await relay.stop();
  }
});

test("a bot works on through a killed Hide: its half reply goes on, its card still takes the answer, and nothing asks", async ({ page }) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const engine = await startFixture({ agents: false });
  const first = await startHided(engine, "bot-goes-on", undefined, {}, true);
  const held = { page, engine, daemon: first, agent: null, seat: "" } as Held;
  try {
    Object.assign(held, await prepareBotSeat(engine, first));
    await page.goto(`${held.daemon.origin}/#token=${held.daemon.token}`);
    await look(page, "dark");
    await asksFirst(held.daemon);
    await page.locator('[data-sidebar-bot="hide"]').click();
    /** A thread whose agent does `turn` with `text`; its number. */
    const begins = async (text: string, turn: Parameters<typeof nextTurn>[1]) => {
      nextTurn(held.seat, turn);
      const number = (await deskCall(held, { send: { text, mentions: [], start: "new", intent: text } })).thread as number;
      await expect.poll(() => fs.existsSync(path.join(held.seat, "next-turn.json")), "the agent has it").toBe(false);
      return number;
    };
    /** Each thread's finished replies and cards, in order. */
    const holds = async (number: number) => (await read(held, number)).items.map((item) => (item.kind === "reply" ? item.text : item.kind));
    const half = page.locator("[data-desk-thread-drop] [data-conversation-text]").filter({ hasText: "초안을 쓰고" });
    const report = await begins("보고서 써 줘", { half: "초안을 쓰고 ", rest: "다듬었어요." });
    await page.locator(`[data-desk-line="${report}"]`).click();
    await expect(half).toBeVisible();
    const cleans = await begins("빌드 폴더 비워 줘", { run: "rm -rf nightly/build-12-10", options: [{ optionId: "once", name: "Yes", kind: "allow_once" }, { optionId: "no", name: "No", kind: "reject_once" }] });
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "1");

    await killed(held, page, "rooms stay");
    // The half reply stands and is being written, the card waits as before, and no question of a cut work stands beside them.
    await page.locator(`[data-desk-line="${report}"]`).click();
    await expect(half).toBeVisible();
    expect((await read(held, report)).row.state).toBe("thinking");
    await screenshot(page, "goes-on-half");
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "1");
    await page.locator(`${CHECKS} [data-desk-check-open]`).click();
    const card = page.locator('[data-desk-approval="waiting"]');
    await expect(card).toContainText("rm -rf nightly/build-12-10");
    await screenshot(page, "goes-on-card");
    await card.locator('[data-desk-approval-kind="allow_once"]').click();
    await expect.poll(() => holds(cleans), "the agent got the answer").toEqual(["approval", "Pressed once"]);
    await expect(page.locator(CHECKS)).toHaveCount(0);

    goOn(held.seat);
    await expect.poll(() => holds(report), "one whole reply").toEqual(["초안을 쓰고 다듬었어요."]);
    await expect.poll(async () => (await read(held, report)).row.state).toBe("done");
  } finally {
    held.daemon.stop();
    engine.stop();
  }
});

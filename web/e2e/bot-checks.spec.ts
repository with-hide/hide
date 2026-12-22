import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import type { DeskItem, DeskThreadPage } from "../src/snapshot";
import { deskCall, look } from "./bot-calls";
import { nextTurn, prepareBotSeat, type SeatTurn } from "./bot-seat";
import { startFixture } from "./engine-fixture";
import type { Stack } from "./hide-bot-stack";
import { startHided } from "./hided-fixture";
import { enterWorkspace, screenshot } from "./wire";

// `확인할 것` over a bot's main box (mission-181), on an isolated engine and hided whose bot is the stand-in seat: what a
// thread asks stands there and is answered there by a choice, in words picked for it and in words just typed, each
// reaching that thread once through the bot's own `hide thread answer`. A unit test cannot see this: the words cross from
// the page to the core, to a real agent process that runs the real command line, and back into another thread.

type Held = Stack & { seat: string };

async function start(page: Page, name: string): Promise<Held> {
  const engine = await startFixture({ agents: false });
  const first = await startHided(engine, name, undefined, {}, true);
  const { daemon, seat } = await prepareBotSeat(engine, first).catch((error) => {
    first.stop();
    engine.stop();
    throw error;
  });
  await page.goto(`${daemon.origin}/#token=${daemon.token}`);
  await enterWorkspace(page, "fixture");
  await look(page, "dark");
  await page.locator('[data-sidebar-bot="hide"]').click();
  return { page, engine, daemon, agent: null, seat };
}

const CHECKS = '[data-desk-find-scope="room"] [data-desk-checks]';

/** A new thread whose agent does `turn`; its number. */
async function thread(held: Held, text: string, turn: SeatTurn): Promise<number> {
  nextTurn(held.seat, turn);
  return (await deskCall(held, { send: { text, mentions: [], start: "new", intent: text } })).thread as number;
}

/** The check of thread `number`, by its line or open. */
const checkOf = (page: Page, number: number) => page.locator(`${CHECKS} :is([data-desk-check-row^="desk:${number}:"], [data-desk-check^="desk:${number}:"])`);

/** Thread `number`'s question name as the bot is given it, `#<thread>:<item>`. */
async function named(page: Page, number: number): Promise<string> {
  const check = checkOf(page, number);
  const id = (await check.getAttribute("data-desk-check-row")) ?? (await check.getAttribute("data-desk-check"));
  return `#${id!.slice("desk:".length)}`;
}

const read = async (held: Held, number: number) => (await deskCall(held, { read: { thread: number } })) as unknown as DeskThreadPage;
/** The operator's messages thread `number` got after its first, those still waiting for its turn too. */
const said = async (held: Held, number: number) => {
  const { items, queued } = await read(held, number);
  return [...items.flatMap((item) => (item.kind === "user" ? [item.text] : [])), ...queued.map((one) => one.text)];
};
const answered = async (held: Held, number: number) => (await read(held, number)).items.flatMap((item: DeskItem) => (item.kind === "ask" ? [item.answer?.text ?? null] : []));

async function type(page: Page, words: string) {
  await page.locator('[data-desk-find-scope="room"] [data-desk-composer-input]').click();
  await page.keyboard.type(words);
  await page.keyboard.press("Enter");
}

test("what threads ask stands over the main box and each answer given there reaches its thread once", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const held = await start(page, "bot-checks");
  try {
    const issue = await thread(held, "지표 확인해 줘", { ask: "이 버그, 이슈로 남길까요?", choices: ["남기기", "그만두기"] });
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "1");
    const release = await thread(held, "릴리스 준비해 줘", { ask: "언제 낼까요? 화요일이면 검수가 하루 있고, 금요일이면 사흘 있어요.", choices: [] });
    // The stand-in takes one turn at a time, so the next is asked for once this one was taken.
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "2");
    const broken = await thread(held, "검사 돌려 줘", { fails: "network" });
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "3");
    await expect(page.locator(`${CHECKS} [data-desk-check]`), "the oldest is open").toHaveAttribute("data-desk-check", new RegExp(`^desk:${issue}:`));
    await expect(page.locator("[data-desk-talk-foot]")).toHaveCount(0);
    // The part has a most height and the box stays in view under it.
    const box = page.locator('[data-desk-find-scope="room"] [data-desk-composer]');
    await expect(box).toBeInViewport({ ratio: 1 });
    expect((await page.locator(`${CHECKS} [data-desk-checks-list]`).boundingBox())!.height).toBeLessThanOrEqual(900 * 0.4);
    await screenshot(page, "checks-desktop-dark");

    // The stopped thread goes on with the same message, once.
    await checkOf(page, broken).click();
    await page.locator(`${CHECKS} [data-desk-check-act="retry"]`).click();
    await expect(checkOf(page, broken)).toHaveCount(0);
    expect(await said(held, broken)).toEqual(["검사 돌려 줘"]);

    // A choice.
    await checkOf(page, issue).click();
    await page.locator(`${CHECKS} [data-desk-check-act="choice-0"]`).click();
    await expect(checkOf(page, issue)).toHaveCount(0);
    expect(await answered(held, issue)).toEqual(["남기기"]);
    expect(await said(held, issue)).toEqual(["남기기"]);

    // Words just typed: the bot is given the question and passes them on, however often it runs the command.
    const name = await named(page, release);
    nextTurn(held.seat, { hide: [["thread", "answer", name], ["thread", "answer", name]], says: "릴리스 스레드에 전했어요." });
    await type(page, "금요일로 하자");
    await expect(page.locator(CHECKS)).toHaveCount(0);
    await expect(page.locator('[data-desk-find-scope="room"]').getByText("릴리스 스레드에 전했어요.")).toBeVisible();
    expect(fs.readFileSync(path.join(held.seat, "last-prompt.txt"), "utf8").length).toBeGreaterThan(0);
    expect(await answered(held, release)).toEqual(["금요일로 하자"]);
    expect(await said(held, release)).toEqual(["금요일로 하자"]);
  } finally {
    held.daemon.stop();
    held.engine.stop();
  }
});

test("each question is put away and back by itself, words the bot cannot place answer nothing, and the part folds", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const held = await start(page, "bot-checks-fold");
  try {
    const day = await thread(held, "회의 잡아 줘", { ask: "어느 요일이 좋아요?", choices: ["화요일", "수요일"] });
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "1");
    const place = await thread(held, "장소 알아봐 줘", { ask: "어디가 좋아요?", choices: ["2층", "카페"] });
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "2");

    await type(page, "응 그걸로");
    await expect(page.locator('[data-desk-find-scope="room"] [data-desk-item="reply"]').getByText("Done")).toBeVisible();
    const prompt = fs.readFileSync(path.join(held.seat, "last-prompt.txt"), "utf8");
    expect(prompt).toContain(`- ${await named(page, day)} thread #${day}`);
    expect(prompt).toContain("어디가 좋아요?");
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "2");
    for (const number of [day, place]) expect(await answered(held, number)).toEqual([null]);

    await page.locator(`${CHECKS} [data-desk-check-dismiss]`).click();
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "1");
    await page.locator(`${CHECKS} [data-desk-check-dismiss]`).click();
    await expect(page.locator(`${CHECKS} [data-desk-check-away]`)).toHaveCount(2);
    await screenshot(page, "checks-away");
    await page.locator(`${CHECKS} [data-desk-check-undo]`).nth(1).click();
    await expect(page.locator(`${CHECKS} [data-desk-check]`)).toHaveAttribute("data-desk-check", new RegExp(`^desk:${place}:`));
    await page.locator(`${CHECKS} [data-desk-check-undo]`).click();
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "2");

    await page.locator("[data-desk-checks-head]").click();
    await expect(page.locator("[data-desk-checks-list]")).toHaveCount(0);
    await screenshot(page, "checks-folded");
    await page.reload();
    await enterWorkspace(page, "fixture");
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(page.locator(CHECKS), "the fold is kept").toHaveAttribute("data-desk-checks-folded", "true");
  } finally {
    held.daemon.stop();
    held.engine.stop();
  }
});

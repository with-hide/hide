import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import type { DeskItem, DeskThreadPage } from "../src/snapshot";
import { deskCall, look } from "./bot-calls";
import { addCodexSeat, botSeatReady, die, nextTurn, prepareBotSeat, type SeatTurn } from "./bot-seat";
import { startFixture } from "./engine-fixture";
import type { Stack } from "./hide-bot-stack";
import { startHided } from "./hided-fixture";
import { startLoopbackRelay } from "./loopback-relay";
import { pairPhone } from "./phone-pair";
import { enterWorkspace, screenshot } from "./wire";

// `확인할 것` over a bot's main box (mission-181), on an isolated engine and hided whose bot is the stand-in seat: what a
// thread asks stands there and is answered there by a choice, in words picked for it and in words just typed, each
// reaching that thread once through the bot's own `hide thread answer`. A unit test cannot see this: the words cross from
// the page to the core, to a real agent process that runs the real command line, and back into another thread.

type Held = Stack & { seat: string };

async function start(page: Page, name: string, env: NodeJS.ProcessEnv = {}): Promise<Held> {
  const engine = await startFixture({ agents: false });
  const first = await startHided(engine, name, undefined, env, true);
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

/**
 * Waits for the main bot to have told thread `number`'s result, the last turn that thread leads to: the stand-in gives the
 * next turn asked of it to whichever message comes first, the main bot's own about a result included.
 */
const told = (page: Page, number: number) =>
  expect(page.locator(`[data-desk-find-scope="room"] [data-desk-result-thread="${number}"]`).first()).toBeVisible();

/** What the stand-in in `seat` was last handed, nothing before its first turn: the page shows a turn before its agent has it. */
const handed = (seat: string) => {
  const file = path.join(seat, "last-prompt.txt");
  return fs.existsSync(file) ? fs.readFileSync(file, "utf8") : "";
};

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
    const issue = await thread(held, "지표 확인해 줘", { ask: "이 버그, 이슈로 남길까요?", choices: ["남기기", "그만두기"], only: true });
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "1");
    const release = await thread(held, "릴리스 준비해 줘", { ask: "언제 낼까요? 화요일이면 검수가 하루 있고, 금요일이면 사흘 있어요.", choices: [], only: true });
    // The stand-in takes one turn at a time, so the next is asked for once this one was taken.
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "2");
    const broken = await thread(held, "검사 돌려 줘", { fails: "network" });
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "3");
    const title = await thread(held, "제목 지어 줘", { ask: "제목을 뭐라고 할까요?", choices: ["A안", "B안"], only: true });
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "4");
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
    // It took the retried one's place, so it takes no press until a double tap could no longer reach it.
    await checkOf(page, issue).click();
    await expect(page.locator(`${CHECKS} [data-held]`)).toHaveCount(0);
    await page.locator(`${CHECKS} [data-desk-check-act="choice-0"]`).click();
    await expect(checkOf(page, issue)).toHaveCount(0);
    expect(await answered(held, issue)).toEqual(["남기기"]);
    expect(await said(held, issue)).toEqual(["남기기"]);

    // Words written for it: the box says which question it answers, and the words go to that thread and not to the bot.
    await checkOf(page, title).click();
    await page.locator(`${CHECKS} [data-desk-check-act="write"]`).click();
    await expect(page.locator(`${CHECKS} [data-answering]`)).toHaveCount(1);
    await type(page, "A안인데 짧게");
    await expect(checkOf(page, title)).toHaveCount(0);
    expect(await answered(held, title)).toEqual(["A안인데 짧게"]);
    const written = await said(held, title);
    expect(written, "one message, headed by the question it answers").toHaveLength(1);
    expect(written[0]).toMatch(/제목을 뭐라고 할까요\?\s+A안인데 짧게$/);

    // Words just typed: the bot is given the question and passes them on, however often it runs the command.
    const name = await named(page, release);
    for (const done of [broken, issue, title]) await told(page, done);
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

test("a question is put away from its own line, all of them in one press, and back, words the bot cannot place answer nothing, and the part folds", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const held = await start(page, "bot-checks-fold");
  try {
    const day = await thread(held, "회의 잡아 줘", { ask: "어느 요일이 좋아요?", choices: ["화요일", "수요일"], only: true });
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "1");
    const place = await thread(held, "장소 알아봐 줘", { ask: "어디가 좋아요?", choices: ["2층", "카페"], only: true });
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "2");

    await type(page, "응 그걸로");
    await expect(page.locator('[data-desk-find-scope="room"] [data-desk-item="reply"]').getByText("Done")).toBeVisible();
    const prompt = fs.readFileSync(path.join(held.seat, "last-prompt.txt"), "utf8");
    expect(prompt, "named with the message that brought it").toMatch(new RegExp(`- ${await named(page, day)}:\\d+ thread #${day} `));
    expect(prompt).toContain("어디가 좋아요?");
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "2");
    for (const number of [day, place]) expect(await answered(held, number)).toEqual([null]);

    const open = page.locator(`${CHECKS} [data-desk-check]`);
    const away = page.locator(`${CHECKS} [data-desk-check-away]`);
    const undo = page.locator(`${CHECKS} [data-desk-check-undo]`);
    await page.locator(`${CHECKS} [data-desk-check-dismiss]`).last().click();
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "1");
    await expect(away).toContainText("어디가 좋아요?");
    await expect(open, "put away without opening it").toHaveAttribute("data-desk-check", new RegExp(`^desk:${day}:`));
    await undo.click();
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "2");
    await page.locator(`${CHECKS} [data-desk-checks-dismiss-all]`).click();
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "0");
    await expect(away).toHaveAttribute("data-desk-check-away", "2");
    await screenshot(page, "checks-away");
    await undo.click();
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "2");
    await expect(open).toHaveAttribute("data-desk-check", new RegExp(`^desk:${day}:`));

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

test("the bot's own questions all stand, the newer answered first leaves the older, and a restart keeps it", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const held = await start(page, "bot-checks-own");
  try {
    const ask = (question: string, ...options: string[]) => ["thread", "ask", question, ...options.flatMap((option) => ["--option", option])];
    nextTurn(held.seat, { hide: [ask("영상은 언제 올릴까요?", "화요일", "금요일"), ask("장소는 어디로 할까요?", "2층", "카페"), ask("장소는 어디로 할까요?", "2층", "카페")], says: "두 가지만 정해 주세요." });
    await type(page, "출시 준비하자");
    await expect(page.locator(CHECKS), "one asked twice word for word stands once").toHaveAttribute("data-desk-checks", "2");
    await expect(page.locator(`${CHECKS} [data-desk-check-question]`)).toHaveText("영상은 언제 올릴까요?");
    await page.locator(`${CHECKS} [data-desk-check-row]`).focus();
    await page.keyboard.press("Enter");
    await expect(page.locator(`${CHECKS} [data-desk-check-question]`)).toHaveText("장소는 어디로 할까요?");
    await expect(page.locator(`${CHECKS} [data-desk-check-open]`), "the keyboard stays where the line opened, on what answers nothing").toBeFocused();
    await page.locator(`${CHECKS} [data-desk-check-act="choice-1"]`).click();
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "1");
    await expect(page.locator(`${CHECKS} [data-desk-check-question]`)).toHaveText("영상은 언제 올릴까요?");

    // Words about something else leave the one that stands alone where it is: only the bot says they answer it.
    await type(page, "오늘이 무슨 요일이지?");
    await expect(page.locator('[data-desk-find-scope="room"] [data-desk-item="reply"]').getByText("Done").last()).toBeVisible();
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "1");

    held.daemon = await held.daemon.restart();
    await botSeatReady(held.daemon, { restarted: true });
    await page.goto("about:blank");
    await page.goto(`${held.daemon.origin}/#token=${held.daemon.token}`);
    await enterWorkspace(page, "fixture");
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(page.locator(`${CHECKS} [data-desk-check-question]`)).toHaveText("영상은 언제 올릴까요?");
    await page.locator(`${CHECKS} [data-desk-check-act="choice-0"]`).click();
    await expect(page.locator(CHECKS)).toHaveCount(0);
  } finally {
    held.daemon.stop();
    held.engine.stop();
  }
});

test("a thread whose process dies holds the message behind it, and one press sends the cut one and then that, each once", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const held = await start(page, "bot-checks-dies");
  try {
    const broken = await thread(held, "검사 돌려 줘", { dies: true });
    const row = async () => (await read(held, broken)).row.state;
    await expect.poll(row).toBe("thinking");
    await deskCall(held, { send: { thread: broken, text: "끝나면 알려 줘", mentions: [] } });
    die(held.seat);
    await expect(checkOf(page, broken)).toHaveCount(1);
    await expect.poll(row).toBe("stopped");
    expect((await read(held, broken)).queued.map((one) => one.text), "it waits for the press").toEqual(["끝나면 알려 줘"]);
    await page.locator(`${CHECKS} [data-desk-check-act="retry"]`).click();
    await expect(page.locator(CHECKS)).toHaveCount(0);
    await expect.poll(async () => (await read(held, broken)).items.filter((item) => item.kind === "reply" && item.state === "done").length).toBe(2);
    expect(await said(held, broken)).toEqual(["검사 돌려 줘", "끝나면 알려 줘"]);
  } finally {
    held.daemon.stop();
    held.engine.stop();
  }
});

/** A question whose words are longer than the part is tall on a phone. */
const LONG_ASK = `언제 낼까요? 화요일이면 검수가 하루 있고, 금요일이면 사흘 있어서 문서까지 손볼 수 있어요.\n\n${"늦게 내면 고친 것을 한 번 더 써 볼 수 있지만, 기다리는 사람이 하루 더 기다려요. ".repeat(8)}`;

test("the phone shows the same questions on two lines, answers one in the thread that asked, puts one away and back, and folds", async ({ page, browser }) => {
  test.setTimeout(150_000);
  const relay = await startLoopbackRelay();
  let held: Held | null = null;
  let context: Awaited<ReturnType<typeof pairPhone>>["context"] | null = null;
  try {
    held = await start(page, "bot-checks-phone", relay.env);
    const issue = await thread(held, "지표 확인해 줘", { ask: "이 버그, 이슈로 남길까요?", choices: ["남기기", "그만두기"], only: true });
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "1");
    const release = await thread(held, "이번 주 릴리스에 들어갈 것을 모두 모아서 준비해 줘", { ask: LONG_ASK, choices: ["화요일", "금요일"], only: true });
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "2");
    const broken = await thread(held, "검사 돌려 줘", { fails: "network" });
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "3");

    const paired = await pairPhone(browser, held.daemon, relay, { locale: "ko-KR", viewport: { width: 390, height: 844 } });
    context = paired.context;
    const { phone } = paired;
    await phone.locator('[data-phone-bot="hide"] button').tap();
    const part = phone.locator("[data-desk-checks]");
    await expect(part).toHaveAttribute("data-desk-checks", "3");
    await expect(part.locator("[data-tray-folded-ask]"), "one line, the oldest question's, until it is pressed").toContainText("이 버그, 이슈로 남길까요?");
    await expect(part.locator("[data-desk-checks-list]")).toHaveCount(0);
    await part.locator("[data-tray-unfold]").tap();
    const row = (number: number) => part.locator(`:is([data-desk-check-row^="desk:${number}:"], [data-desk-check^="desk:${number}:"])`);
    // The long question takes two lines, the stopped thread's words one.
    const lines = async (number: number) => part.locator("li", { has: phone.locator(`[data-desk-check-row^="desk:${number}:"]`) }).locator("[data-desk-check-words]").evaluate((span) => Math.round(span.getBoundingClientRect().height / parseFloat(getComputedStyle(span).lineHeight)));
    expect([await lines(release), await lines(broken)]).toEqual([2, 1]);
    await expect(phone.locator('[data-phone-bot-input="bot:hide"]')).toBeInViewport({ ratio: 1 });
    await screenshot(phone, "checks-phone-dark");
    await phone.emulateMedia({ colorScheme: "light" });

    await part.locator("[data-desk-checks-head]").tap();
    await expect(part.locator("[data-desk-checks-list]")).toHaveCount(0);
    await screenshot(phone, "checks-phone-folded-light");
    await part.locator("[data-desk-checks-head]").tap();
    await expect(part.locator("[data-desk-checks-list]")).toBeVisible();
    await screenshot(phone, "checks-phone-light");

    // Opened in the middle, a question longer than the part keeps its buttons in sight and its time on one line; its last
    // words are read by scrolling the part, over the buttons.
    await row(release).tap();
    const act = part.locator('[data-desk-check-act="choice-0"]');
    await expect(act).toHaveText("화요일");
    await expect(act).toBeInViewport({ ratio: 1 });
    const inPart = () => part.evaluate((node) => {
      const list = node.querySelector("[data-desk-checks-list]")!;
      const acts = node.querySelector("[data-desk-check-acts]")!.getBoundingClientRect();
      const words = node.querySelector("[data-desk-check-question]")!.getBoundingClientRect();
      const ago = node.querySelector("[data-desk-thread-ask-ago]")!;
      return { longer: words.bottom > acts.top, below: acts.bottom - list.getBoundingClientRect().bottom, agoLines: Math.round(ago.getBoundingClientRect().height / parseFloat(getComputedStyle(ago).lineHeight)) };
    });
    const opened = await inPart();
    expect(opened).toMatchObject({ longer: true, agoLines: 1 });
    expect(opened.below).toBeLessThanOrEqual(1);
    await part.locator("[data-desk-checks-list]").evaluate((list) => { list.scrollTop = list.scrollHeight; });
    expect((await inPart()).longer, "its last words stand over the buttons").toBe(false);
    await screenshot(phone, "checks-phone-long-light");
    await row(issue).tap();

    await part.locator("[data-desk-check] [data-desk-check-dismiss]").tap();
    await expect(page.locator(CHECKS), "put away on the desktop too").toHaveAttribute("data-desk-checks", "2");
    await part.locator("[data-desk-check-undo]").tap();
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "3");
    await part.locator("[data-desk-checks-dismiss-all]").tap();
    await expect(page.locator(CHECKS), "all of them, in one press").toHaveCount(0);
    await part.locator("[data-desk-check-undo]").tap();
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "3");
    await expect(part.locator("[data-desk-checks-list] li"), "back as the list they were put away from").toHaveCount(3);
    await row(issue).tap();

    await part.locator('[data-desk-check-act="choice-1"]').tap();
    await expect(row(issue)).toHaveCount(0);
    await expect(checkOf(page, issue)).toHaveCount(0);
    expect(await answered(held, issue)).toEqual(["그만두기"]);
    expect(await said(held, issue)).toEqual(["그만두기"]);
  } finally {
    await context?.close();
    held?.daemon.stop();
    held?.engine.stop();
    await relay.stop();
  }
});

/** The read Hide AI makes of the last reply of each of `threads` as a question, which this home has no Hide AI to make. */
function readAsQuestion(stateDir: string, threads: readonly number[], line: string): void {
  const file = path.join(stateDir, "desk", "threads", "index.json");
  const index = JSON.parse(fs.readFileSync(file, "utf8")) as { lines: { number: number; last_reply?: number; verdict?: unknown }[] };
  for (const one of index.lines.filter((one) => threads.includes(one.number))) {
    if (one.last_reply === undefined) throw new Error(`thread ${one.number} has no reply to read`);
    one.verdict = { reply: one.last_reply, line, question: true };
  }
  fs.writeFileSync(file, JSON.stringify(index));
}

test("what a told result asks stands once, on the bot's card, and a question put away makes the bot say nothing", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const held = await start(page, "bot-checks-once");
  try {
    // Its card is all it left, so it has no result, put away or not.
    const away = await thread(held, "모임 장소 물어봐 줘", { ask: "어디로 할까요?", choices: ["국밥집", "파스타집"], only: true });
    await expect(page.locator(CHECKS)).toHaveAttribute("data-desk-checks", "1");
    await page.locator(`${CHECKS} [data-desk-check-dismiss]`).click();
    await expect(page.locator(`${CHECKS} [data-desk-check-undo]`)).toBeVisible();

    // The next thread's result is told, and with it the bot asks what both ask.
    const list = await thread(held, "목록 그려 줘", { hide: [], says: "**목록을 그렸어요.** 그림을 올리려면 로그인해 주세요." });
    await expect.poll(() => fs.existsSync(path.join(held.seat, "next-turn.json")), "its turn was taken").toBe(false);
    nextTurn(held.seat, { ask: "그림을 올리는 곳에 로그인해 주시겠어요?", choices: ["로그인했어요", "나중에"] });
    await told(page, list);
    await expect(page.locator(`[data-desk-find-scope="room"] [data-desk-result-thread="${away}"]`), "put away, it told nothing").toHaveCount(0);
    await expect(page.locator('[data-desk-find-scope="room"] [data-desk-item="letter"]'), "what brought it is not drawn beside the message that tells it").toHaveCount(0);
    await expect(page.locator(`${CHECKS} [data-desk-check]`)).toHaveCount(1);

    held.daemon = await held.daemon.restart((stateDir) => readAsQuestion(stateDir, [list], "그림을 올리게 로그인해 주세요"));
    await botSeatReady(held.daemon, { restarted: true });
    await page.goto("about:blank");
    await page.goto(`${held.daemon.origin}/#token=${held.daemon.token}`);
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(page.locator(CHECKS), "the card alone, not the thread's reply beside it").toHaveAttribute("data-desk-checks", "1");
    await expect(page.locator(`${CHECKS} [data-desk-check-question]`)).toHaveText("그림을 올리는 곳에 로그인해 주시겠어요?");
    await screenshot(page, "checks-one-asking");
    await page.locator(`${CHECKS} [data-desk-check-act="choice-0"]`).click();
    await expect(page.locator(CHECKS)).toHaveCount(0);
    await expect.poll(() => handed(held.seat), "the bot hears whom it asked for").toContain(`#${list}`);
  } finally {
    held.daemon.stop();
    held.engine.stop();
  }
});

test("a thread at its agent's limit says so and goes on with another agent, and a turn that ends with nothing says it did not finish", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const held = await start(page, "bot-checks-limit");
  try {
    const { daemon, seat: codex } = await addCodexSeat(held.engine, held.daemon);
    held.daemon = daemon;
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await page.locator('[data-sidebar-bot="hide"]').click();
    const refusal = "Internal error: You've hit your session limit \u00b7 resets 6:42pm (Asia/Seoul)";
    const words = "Claude Code 사용 한도를 다 썼어요 · You've hit your session limit \u00b7 resets 6:42pm (Asia/Seoul)";
    const limited = await thread(held, "PR 정리해 줘", { fails: refusal, data: { errorKind: "rate_limit" } });
    await expect(page.locator(`${CHECKS} [data-desk-check-question]`)).toHaveText(words);
    await screenshot(page, "checks-limit");
    await page.locator(`${CHECKS} [data-desk-check-open="${limited}"]`).click();
    const notice = page.locator('[data-desk-find-scope="side"] [data-desk-notice="turn_failed"]');
    await expect(notice).toHaveText(words);
    await expect(page.locator("[data-desk-talk-retry]")).toBeVisible();
    await screenshot(page, "thread-limit");
    // Another agent comes before the retry, and goes on with the very message the turn was cut in.
    const acts = page.locator(`${CHECKS} [data-desk-check] :is([data-desk-talk-continue], [data-desk-check-act])`);
    await expect(acts).toHaveText(["다른 에이전트로 이어 가기", "다시 시도"]);
    await acts.first().click();
    await page.locator('[data-desk-talk-continue-with="codex"]').click();
    await expect(checkOf(page, limited)).toHaveCount(0);
    await expect(page.locator('[data-desk-find-scope="side"] [data-desk-agent-from="codex"]')).toBeVisible();
    await expect.poll(() => handed(codex), "the other agent has the message").toContain("PR 정리해 줘");
    expect(await said(held, limited), "sent on once").toEqual(["PR 정리해 줘"]);

    nextTurn(held.seat, { nothing: true });
    await type(page, "급한 거 있어?");
    const silent = page.locator('[data-desk-find-scope="room"] [data-desk-notice="turn_failed"]');
    await expect(silent).toContainText("답을 끝내지 못했어요");
    await screenshot(page, "conversation-nothing");
    await silent.locator('[data-desk-notice-action="retry"]').click();
    await expect(page.locator('[data-desk-find-scope="room"] [data-desk-item="reply"]').getByText("Done").last()).toBeVisible();
    await expect(silent.locator("[data-desk-notice-action]")).toHaveCount(0);
  } finally {
    held.daemon.stop();
    held.engine.stop();
  }
});

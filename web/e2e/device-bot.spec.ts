import fs from "node:fs";
import path from "node:path";
import { expect, test, type Locator, type Page } from "@playwright/test";
import type { DeskSection, DeskThreadPage } from "../src/snapshot";
import { deskCall, look } from "./bot-calls";
import { asksFirst, cutRooms, goOn, nextTurn, prepareBotSeat, tookTurn, type SeatTurn } from "./bot-seat";
import { bundledExecutable } from "./bundled-app";
import { startFixture } from "./engine-fixture";
import { connectControl, useControl } from "./hided-control.mjs";
import { startHided, type Daemon } from "./hided-fixture";
import { startLoopbackRelay } from "./loopback-relay";
import { freePeerPort, loopbackMachine, pairHides } from "./pair-hides";
import { pairPhone } from "./phone-pair";
import { fixtureHomeEnv, inheritedFixtureEnv } from "./platform-fixture";
import { afterCleanup } from "./worker-owned";
import { enterWorkspace, screenshot } from "./wire";

// A bot of another device called into a thread here (PRD bot-other-device 3-5; Doop page `다른 기기 봇과 대화 (12-21)`): two private
// Hides paired on loopback, each on its own engine with the stand-in seat (`bot-seat.ts`). The call, the thread, its count,
// the answers, the cards and what is asked about lost work are the two daemons' own; only the agent at the far end is a
// stand-in. The other Hide is stopped for real where its computer goes away (operator 2026-12-22).

test.use({ actionTimeout: 15_000 });

const HERE = "device-bot-here";
const THERE = "device-bot-there";

/** The desk this daemon publishes once `ready` holds of it. */
async function deskOnce(daemon: Daemon, ready: (desk: DeskSection) => boolean, what: string): Promise<DeskSection> {
  return useControl(await connectControl({ ...daemon, clientKind: "web" }), async (control) => {
    let held: DeskSection | null = null;
    await control.until((_: unknown, { desk }: { desk?: unknown }) => {
      held = desk as DeskSection | null;
      return held !== null && ready(held);
    }, what, 30_000); // wait-ok: the paired device connects and tells its bots
    return held!;
  });
}

/** Two private Hides paired on loopback, 빌드 made in the other one's own window; `here` runs with `env` too, and its page is `page`, not opened yet. */
async function startPaired(page: Page, env: NodeJS.ProcessEnv = {}) {
  const stops: (() => void)[] = [];
  const stop = () => { for (const one of stops.splice(0).reverse()) one(); };
  try {
    const start = async (machine: string, port = 0) => {
      const engine = await startFixture({ agents: false });
      stops.push(engine.stop);
      const { daemon, seat } = await prepareBotSeat(engine, await startHided(engine, machine, undefined, { ...loopbackMachine(machine, port), ...(machine === HERE ? env : {}) }, true));
      stops.push(daemon.stop);
      return { engine, daemon, seat };
    };
    const there = await start(THERE, await freePeerPort());
    const here = await start(HERE);
    const other = await page.context().newPage();
    await other.goto(`${there.daemon.origin}/#token=${there.daemon.token}`);
    await enterWorkspace(other, "fixture");
    await deskCall({ page: other, daemon: there.daemon }, { bot_create: { name: "빌드", agent: "claude", words: "밤마다 빌드하고 원인을 찾아요. 로그는 줄여서 말해요." } });
    await other.close();
    await pairHides(there.daemon, bundledExecutable("hide"), { ...inheritedFixtureEnv(), ...fixtureHomeEnv(here.daemon.home), PATH: here.engine.fixturePath, HIDE_STATE_DIR: here.daemon.stateDir, ...loopbackMachine(HERE) });
    // On the first connection, with no restart: the bots told while this Hide learns of the device it was just let into stay.
    const desk = await deskOnce(here.daemon, (held) => held.device_bots?.some((bot) => bot.name === "빌드" && !bot.unreachable) === true, "the other device's bots reached");
    const build = desk.device_bots!.find((bot) => bot.name === "빌드")!;
    /**
     * The other Hide stopped while `meanwhile` runs, then started again, as that computer restarted. Its login shell takes
     * as long as Hide waits for one there, so its agents are being looked at for that long after its start, as on a
     * computer with a slow shell profile (a zsh one: `.zlogin` is no file the fixture writes).
     */
    const away = async (meanwhile: () => Promise<void>) => {
      fs.writeFileSync(path.join(there.daemon.home, ".zlogin"), "sleep 12\n");
      const again = await there.daemon.restart((stateDir) => {
        cutRooms(stateDir);
        return meanwhile();
      });
      stops.push(again.stop);
    };
    const stack = {
      here: here.daemon, there: there.daemon, seat: there.seat, build, away, stop,
      /** The Hide of `side` stopped and started again as an update does it, its bots at work left in their rooms. */
      updated: async (side: "here" | "there") => {
        stack[side] = await stack[side].restart();
        stops.push(stack[side].stop);
      },
    };
    return stack;
  } catch (error) {
    throw afterCleanup(error, stop);
  }
}

/** Opens this Hide's room and calls 빌드 there with `words`; answers the room, the thread's line and the thread at the right, its first answer in. */
async function callBuild(page: Page, here: Daemon, build: { id: string; device: string }, words: string) {
  await page.goto(`${here.origin}/#token=${here.token}`);
  await enterWorkspace(page, "fixture");
  await look(page, "light");
  await page.locator('[data-sidebar-bot="hide"]').click();
  const room = page.locator('[data-desk-find-scope="room"]');
  const box = room.locator("[data-desk-composer-input]");
  await box.click();
  await page.keyboard.type("@빌");
  await expect(page.locator(`[data-desk-mention-bot="${build.id}"] [data-desk-mention-bot-role]`)).toHaveText(`${build.device} · 밤마다 빌드하고 원인을 찾아요.`);
  await screenshot(page, "device-bot-1-call");
  await page.keyboard.press("Enter");
  await expect(box.locator('[data-mention-chip="bot"]')).toHaveCount(1);
  await page.keyboard.type(words);
  await page.keyboard.press("Enter");
  // The thread is here, led by the other device's bot, and the answer written there stands under its name and device.
  const line = room.locator("[data-desk-line]").filter({ has: page.locator(`[data-desk-talk-face="${build.id}"]`) });
  await expect(line).toHaveCount(1);
  await line.click();
  await expect(page.locator("[data-desk-thread-with]")).toContainText(`${build.device}의 빌드`);
  const side = page.locator("[data-desk-thread-drop]");
  await expect(side.locator("[data-conversation-text]").filter({ hasText: "Done" })).toBeVisible({ timeout: 30_000 }); // wait-ok: the seat on the other device answers
  await expect(side.locator("[data-desk-message-device]")).toHaveText(build.device);
  // The answer stands in this room too, on the bots' side under the same name and device (ADR 0071, Called from the room).
  const answered = inRoom(room);
  await expect(answered).toHaveText(["Done"]);
  await expect(room.locator("[data-desk-message-device]")).toHaveText(build.device);
  await screenshot(page, "device-bot-2-answer");
  return { line, side, room };
}

/** What the called bot has said in `room`, oldest first. */
const inRoom = (room: Locator) => room.locator("[data-desk-message]:not([data-desk-message-mine]) [data-conversation-text]");

const CLEANS: SeatTurn = { run: "rm -rf nightly/build-12-10", options: [{ optionId: "always", name: "Yes, and don't ask again", kind: "allow_always" }, { optionId: "once", name: "Yes", kind: "allow_once" }, { optionId: "no", name: "No", kind: "reject_once" }] };

/** Sends what the thread's box holds: the box takes no message until the one before it is kept. */
const sendBox = async (page: Page, side: Locator) => {
  await expect(side.locator('[data-desk-composer-send="true"], [data-desk-composer-send="waits"]')).toBeEnabled();
  await page.keyboard.press("Enter");
};

const say = async (page: Page, side: Locator, words: string) => {
  await side.locator("[data-desk-composer-input]").click();
  await page.keyboard.type(words);
  await sendBox(page, side);
};

test("@ calls another device's bot, and its answer, its card and its question come back and are answered here", async ({ page }) => {
  test.setTimeout(120_000); // wait-ok: two private daemons start, pair and connect
  const stack = await startPaired(page);
  try {
    const { here, there, seat, build } = stack;
    await asksFirst(there);
    const { line, side, room } = await callBuild(page, here, build, "어젯밤 빌드 왜 실패했어?");
    const answer = side.locator("[data-conversation-text]");

    nextTurn(seat, CLEANS);
    await say(page, side, "지난 빌드 폴더 지우고 다시 돌려 줘");
    const card = side.locator("[data-desk-approval]");
    await expect(card).toHaveAttribute("data-desk-approval", "waiting", { timeout: 30_000 }); // wait-ok: the seat on the other device asks
    await expect(card).toContainText(`빌드가 ${build.device}에서 이 일을 하려고 해요`);
    await expect(card).toContainText("rm -rf nightly/build-12-10");
    await expect(line).toContainText(`${build.device}에서 할 일을 허락해 주세요`);
    await expect(side.locator("[data-desk-composer-stop]"), "its turn waits on the card, so ■ ends it").toBeVisible();
    await screenshot(page, "device-bot-3-approval");
    await card.locator('[data-desk-approval-kind="allow_once"]').click();
    await expect(answer.filter({ hasText: "Pressed once" }), "its agent was handed its own option").toBeVisible({ timeout: 30_000 }); // wait-ok: the press crosses and the seat answers
    await expect(card).toHaveAttribute("data-desk-approval", "allowed");
    await expect(side.locator("[data-desk-composer-stop]")).toHaveCount(0);

    nextTurn(seat, { ask: "로그도 지울까요?", choices: ["지워 줘", "그냥 둬"] });
    await say(page, side, "로그 폴더도 봐 줘");
    const asked = side.locator('[data-desk-ask-card="waiting"]');
    await expect(asked.locator("[data-desk-ask-question]")).toHaveText("로그도 지울까요?", { timeout: 30_000 }); // wait-ok: the seat on the other device asks
    await expect(asked).toContainText("빌드");
    await screenshot(page, "device-bot-3-question");
    // The turn that asked writes on after its question went out, and that reply stands before it is answered.
    const done = answer.filter({ hasText: "Done" });
    await expect(done).toHaveCount(2, { timeout: 30_000 }); // wait-ok: the asking turn's reply crosses
    await asked.locator('[data-desk-ask-choice="1"]').click();
    await expect(side.locator('[data-desk-ask-card="answered"]')).toHaveCount(1);
    await expect(done).toHaveCount(3, { timeout: 30_000 }); // wait-ok: the choice crosses as a message and the seat answers
    // What was said in the thread stayed there: the room still holds the first answer alone.
    await expect(inRoom(room)).toHaveText(["Done"]);
  } finally {
    stack.stop();
  }
});

test("a device that stops right after a message went to it leaves no wait: work that went is asked about and goes on with one press", async ({ page }) => {
  test.setTimeout(120_000); // wait-ok: two private daemons start, pair and connect, and one of them stops and starts again
  const stack = await startPaired(page);
  try {
    const { here, seat, build } = stack;
    const { line, side } = await callBuild(page, here, build, "1.6 빌드 준비됐어?");
    nextTurn(seat, { goesOn: true });
    await say(page, side, "그럼 다시 돌려 줘");
    // Stopped at once, whether or not its answer that it has the message crossed; the bot had it, or finds it once it is back.
    let took = false;
    await stack.away(async () => {
      took = tookTurn(seat);
      await expect(side.locator("[data-desk-drop]")).toBeVisible({ timeout: 30_000 }); // wait-ok: this Hide sees the other one gone
      await screenshot(page, "device-bot-4-drop");
    });
    test.info().annotations.push({ type: "the bot had the message before the stop", description: String(took) });
    const card = side.locator('[data-desk-ask-card="waiting"]');
    const done = side.locator("[data-conversation-text]").filter({ hasText: "Done" });
    if (!took) {
      await expect(done, "it only waited, so nothing is asked").toHaveCount(2, { timeout: 60_000 }); // wait-ok: the device is back and its seat answers the message that waited
      await expect(card).toHaveCount(0);
      return;
    }
    await expect(card.locator("[data-desk-ask-lost]")).toContainText(`${build.device}`, { timeout: 60_000 }); // wait-ok: the device is back and tells what its stop cut
    await expect(line).toContainText("하던 일이 멈췄어요 · 다시 시킬까요?");
    await expect(card.locator("[data-desk-ask-choice]")).toHaveText(["이어서 시키기", "그만하기"]);
    await screenshot(page, "device-bot-5-lost");
    await card.locator('[data-desk-ask-choice="0"]').click();
    await expect(done).toHaveCount(2, { timeout: 30_000 }); // wait-ok: the same message goes again and the seat answers
    await expect(side.locator('[data-desk-ask-card="waiting"]')).toHaveCount(0);
  } finally {
    stack.stop();
  }
});

test("work on another device goes on when the Hide there and then the Hide here start again: one whole answer, and nothing asks", async ({ page }) => {
  test.setTimeout(120_000); // wait-ok: two private daemons start, pair and connect, and each stops and starts again
  const stack = await startPaired(page);
  try {
    const { seat, build } = stack;
    const { line } = await callBuild(page, stack.here, build, "1.6 빌드 준비됐어?");
    const thread = Number(await line.getAttribute("data-desk-line"));
    const read = async () => (await deskCall({ page, daemon: stack.here }, { read: { thread } })) as unknown as DeskThreadPage;
    const answers = async () => (await read()).items.flatMap((item) => (item.kind === "reply" ? [item.text] : item.kind === "ask" ? ["a question"] : []));
    nextTurn(seat, { half: "돌리는 중이에요. ", rest: "다 됐어요." });
    await say(page, page.locator("[data-desk-thread-drop]"), "그럼 다시 돌려 줘");
    await expect.poll(() => fs.existsSync(path.join(seat, "next-turn.json")), { timeout: 30_000, message: "the bot has it" }).toBe(false); // wait-ok: the message crosses to the seat on the other device
    await stack.updated("there");
    await stack.updated("here");
    await page.goto("about:blank");
    await page.goto(`${stack.here.origin}/#token=${stack.here.token}`);
    goOn(seat);
    await expect.poll(answers, { timeout: 60_000 }).toEqual(["Done", "돌리는 중이에요. 다 됐어요."]); // wait-ok: the two are connected again and the seat writes the rest
  } finally {
    stack.stop();
  }
});

test("a message to a bot whose device is away waits for it and goes once, while this computer's own bot answers at once", async ({ page }) => {
  test.setTimeout(120_000); // wait-ok: two private daemons start, pair and connect, and one of them stops and starts again
  const stack = await startPaired(page);
  try {
    const { here, build } = stack;
    const { line, side } = await callBuild(page, here, build, "1.6 빌드 다시 돌려 줘");
    const thread = Number(await line.getAttribute("data-desk-line"));
    const box = side.locator("[data-desk-composer-input]");
    const read = async () => (await deskCall({ page, daemon: here }, { read: { thread } })) as unknown as DeskThreadPage;
    const answers = async (bot: (id: string | undefined) => boolean) => (await read()).items.filter((item) => item.kind === "reply" && bot(item.bot)).length;
    const fromBuild = () => answers((id) => id === build.id);
    await stack.away(async () => {
      await expect(side.locator("[aria-placeholder]")).toHaveAttribute("aria-placeholder", new RegExp(`${build.device}.+ 연결되면 전할게요`, "u"), { timeout: 30_000 }); // wait-ok: this Hide sees the other one gone
      await say(page, side, "끝나면 크기도 알려 줘");
      // Kept: it stands in the thread, the box is empty again and the thread says which device it waits for.
      await expect(side.locator("[data-desk-message-mine]").filter({ hasText: "끝나면 크기도 알려 줘" })).toBeVisible();
      await expect(box).toHaveText("");
      await expect(side.locator("[data-desk-drop]")).toBeVisible();
      await expect(line.locator("[data-desk-line-action]"), "nothing to press while it waits").toHaveCount(0);
      await screenshot(page, "device-bot-4-away");
      // A bot of this computer named meanwhile answers with the other device still stopped.
      await page.keyboard.type("@Hide");
      await expect(page.locator('[data-desk-mention-bot="hide"]')).toBeVisible();
      await page.keyboard.press("Enter");
      await expect(box.locator('[data-mention-chip="bot"]')).toHaveCount(1);
      await page.keyboard.type("그동안 변경 내역 정리해 줘");
      await sendBox(page, side);
      await expect.poll(() => answers((id) => id !== build.id), { timeout: 30_000 }).toBe(1); // wait-ok: this computer's seat answers
      expect(await fromBuild(), "nothing reached the stopped device").toBe(1);
      await screenshot(page, "device-bot-4-own-bot");
    });
    await expect.poll(fromBuild, { timeout: 60_000 }).toBe(2); // wait-ok: the device is back and its seat answers the message that waited
    await expect(side.locator("[data-desk-drop]")).toHaveCount(0);
    // One more message and its answer follow it, so a second sending of the first would have been answered by now.
    await say(page, side, "고마워");
    await expect.poll(fromBuild, { timeout: 30_000 }).toBe(3); // wait-ok: the seat on the other device answers
    const { items } = await read();
    expect(items.filter((item) => item.kind === "user" && item.text.includes("크기도"))).toHaveLength(1);
  } finally {
    stack.stop();
  }
});

test("a guest whose device is away is still picked with @, and what it is told goes once and is answered once when the device is back", async ({ page }) => {
  test.setTimeout(120_000); // wait-ok: two private daemons start, pair and connect, and one of them stops and starts again
  const stack = await startPaired(page);
  try {
    const { here, build } = stack;
    await page.goto(`${here.origin}/#token=${here.token}`);
    await enterWorkspace(page, "fixture");
    await look(page, "light");
    await page.locator('[data-sidebar-bot="hide"]').click();
    const room = page.locator('[data-desk-find-scope="room"]');
    const side = page.locator("[data-desk-thread-drop]");
    const box = side.locator("[data-desk-composer-input]");
    // A thread this computer's own bot leads, the other device's bot its guest.
    await room.locator("[data-desk-composer-input]").click();
    await page.keyboard.type("1.6 출시 점검해 줘");
    await page.keyboard.press("ControlOrMeta+Enter");
    const line = room.locator("[data-desk-line]").last();
    await line.click();
    const thread = Number(await line.getAttribute("data-desk-line"));
    const read = async () => (await deskCall({ page, daemon: here }, { read: { thread } })) as unknown as DeskThreadPage;
    const answers = async (bot: (id: string | undefined) => boolean) => (await read()).items.filter((item) => item.kind === "reply" && bot(item.bot)).length;
    const fromBuild = () => answers((id) => id === build.id);
    const fromHide = () => answers((id) => id !== build.id);
    const tell = async (words: string) => {
      await box.click();
      await page.keyboard.type("@빌");
      const row = page.locator(`[data-desk-mention-bot="${build.id}"]`);
      await expect(row).toBeVisible();
      await expect(row).not.toHaveAttribute("data-desk-mention-bot-dimmed", "true");
      return { row, send: async () => {
        await page.keyboard.press("Enter");
        await expect(box.locator('[data-mention-chip="bot"]')).toHaveCount(1);
        await page.keyboard.type(words);
        await sendBox(page, side);
        await expect(box).toHaveText("");
      } };
    };
    await expect.poll(fromHide, { timeout: 30_000 }).toBe(1); // wait-ok: this computer's seat answers
    await (await tell("어젯밤 빌드도 봐 줘")).send();
    await expect.poll(fromBuild, { timeout: 30_000 }).toBe(1); // wait-ok: the seat on the other device answers
    await stack.away(async () => {
      const { row, send } = await tell("끝나면 크기도 알려 줘");
      await expect(row.locator("[data-desk-mention-bot-role]")).toContainText("연결되면 전할게요", { timeout: 30_000 }); // wait-ok: this Hide sees the other one gone
      await screenshot(page, "device-bot-6-guest-away");
      await send();
      await expect(side.locator("[data-desk-message-mine]").filter({ hasText: "끝나면 크기도 알려 줘" })).toBeVisible();
      await expect(side.locator("[data-desk-drop]"), "the thread waits for the device now").toBeVisible();
      await expect(side.locator("[data-working-line]"), "the bot that leads it does nothing meanwhile").toHaveCount(0);
      await screenshot(page, "device-bot-6-guest-told");
    });
    await expect.poll(fromBuild, { timeout: 60_000 }).toBe(2); // wait-ok: the device is back and its seat answers the message that waited
    // One more message and its answer follow it, so a second sending of the first would have been answered by now.
    await (await tell("고마워")).send();
    await expect.poll(fromBuild, { timeout: 30_000 }).toBe(3); // wait-ok: the seat on the other device answers
    expect(await fromHide(), "the bot that leads the thread answered none of what its guest was told").toBe(1);
    expect((await read()).items.filter((item) => item.kind === "user" && item.text.includes("크기도"))).toHaveLength(1);
  } finally {
    stack.stop();
  }
});

test("the phone calls another device's bot, answers its card, and says a drop and the lost work as the desktop does", async ({ page, browser }) => {
  test.setTimeout(120_000); // wait-ok: two private daemons start, pair and connect, a phone pairs, and one daemon stops and starts again
  const relay = await startLoopbackRelay();
  let stack: Awaited<ReturnType<typeof startPaired>> | null = null;
  let context: Awaited<ReturnType<typeof pairPhone>>["context"] | null = null;
  try {
    stack = await startPaired(page, relay.env);
    const { here, there, seat, build } = stack;
    await asksFirst(there);
    const paired = await pairPhone(browser, here, relay, { locale: "ko-KR" });
    context = paired.context;
    const { phone } = paired;
    await phone.locator('[data-phone-bot="hide"] button').tap();
    const box = phone.locator('[data-phone-bot-input="bot:hide"]');
    await box.fill("@빌");
    await phone.locator(`[data-phone-bot-pick="${build.id}"]`).tap();
    nextTurn(seat, CLEANS);
    await box.pressSequentially("지난 빌드 폴더 지워 줘");
    await phone.locator('[data-phone-bot-box="bot:hide"] [data-phone-bot-send]').tap();
    await phone.locator('[data-phone-bot-room="hide"] [data-desk-line-open]').first().tap();
    const thread = phone.locator("[data-phone-bot-thread]");
    const card = thread.locator("[data-desk-approval]");
    await expect(card).toContainText(`빌드가 ${build.device}에서 이 일을 하려고 해요`, { timeout: 30_000 }); // wait-ok: the seat on the other device asks
    await screenshot(phone, "device-bot-phone-3-approval");
    await card.locator('[data-desk-approval-kind="allow_once"]').tap();
    await expect(thread.locator("[data-conversation-text]").filter({ hasText: "Pressed once" })).toBeVisible({ timeout: 30_000 }); // wait-ok: the press crosses and the seat answers

    nextTurn(seat, { goesOn: true });
    await phone.locator('[data-phone-bot-input^="thread:"]').fill("다시 돌려 줘");
    await phone.locator('[data-phone-bot-box^="thread:"] [data-phone-bot-send]').tap();
    await expect(thread.locator(`[data-working-line="thinking"]`)).toBeVisible({ timeout: 30_000 }); // wait-ok: the seat on the other device takes the message
    await stack.away(async () => {
      await expect(thread.locator("[data-desk-drop]")).toContainText("연결이 끊겼어요. 다시 이어지면 그동안의 답을 가져올게요.", { timeout: 30_000 }); // wait-ok: this Hide sees the other one gone
      await screenshot(phone, "device-bot-phone-4-drop");
    });
    const lost = thread.locator('[data-desk-ask-card="waiting"]');
    await expect(lost.locator("[data-desk-ask-lost]")).toContainText(build.device, { timeout: 60_000 }); // wait-ok: the device is back and tells what its stop cut
    await screenshot(phone, "device-bot-phone-5-lost");
    await lost.locator('[data-desk-ask-choice="0"]').tap();
    await expect(thread.locator("[data-conversation-text]").filter({ hasText: "Done" })).toBeVisible({ timeout: 30_000 }); // wait-ok: the same message goes again and the seat answers
  } finally {
    await context?.close();
    stack?.stop();
    await relay.stop();
  }
});

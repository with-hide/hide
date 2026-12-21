import { expect, test, type Page } from "@playwright/test";
import type { DeskSection, DeskThreadPage } from "../src/snapshot";
import { deskCall, look } from "./bot-calls";
import { prepareBotSeat } from "./bot-seat";
import { bundledExecutable } from "./bundled-app";
import { startFixture } from "./engine-fixture";
import { connectControl, useControl } from "./hided-control.mjs";
import { startHided, type Daemon } from "./hided-fixture";
import { freePeerPort, loopbackMachine, pairHides } from "./pair-hides";
import { fixtureHomeEnv, inheritedFixtureEnv } from "./platform-fixture";
import { afterCleanup } from "./worker-owned";
import { enterWorkspace, screenshot } from "./wire";

// A bot of another device called into a thread here (PRD bot-other-device 3; Doop page `다른 기기 봇과 대화 (12-21)`, frames 1-3):
// two private Hides paired on loopback, each on its own engine with the stand-in seat (`bot-seat.ts`). The call, the thread,
// its count and the answer are the two daemons' own. The approval card is laid over the thread's page on its way to this
// window, because the working device refuses an approval at once until its cards cross (docs/adr/0072-bots-of-another-device.md,
// Consequences); what the window sends for a press is read as it leaves. The other Hide is stopped for real while a message
// waits for its bot (PRD 5; operator 2026-12-22).

const HERE = "device-bot-here";
const THERE = "device-bot-there";

type Sent = { kind: string; payload: Record<string, unknown> };

/** Lays an approval of bot `bot` over the page of thread `card.thread` once `card.on`, and keeps the answers this window sends for it. */
async function withCard(page: Page): Promise<{ card: { on: boolean; bot: string }; sent: Sent[] }> {
  const card = { on: false, bot: "" };
  const sent: Sent[] = [];
  await page.routeWebSocket(/\/ws$/, (socket) => {
    const server = socket.connectToServer();
    socket.onMessage((message) => {
      const event = typeof message === "string" && message.startsWith("{") ? (JSON.parse(message) as Sent) : null;
      if (event?.kind === "desk_approval") return void sent.push(event);
      server.send(message);
    });
    server.onMessage((message) => {
      const frame = card.on && typeof message === "string" && message.startsWith("{") ? JSON.parse(message) : null;
      const value = frame?.type === "desk_thread_result" ? (frame.payload?.value as Partial<DeskThreadPage> | undefined) : undefined;
      if (!value?.items || value.row?.lead !== card.bot) return socket.send(message);
      value.items.push({ kind: "approval", id: 9_000, card: "command", command: "rm -rf ~/nightly/build-12-10", folder: "~/nightly", reason: null, options: [{ id: "once", kind: "allow_once", name: "Yes" }, { id: "no", kind: "reject_once", name: "No" }], state: "waiting", chosen: null, refusal: null, bot: card.bot });
      socket.send(JSON.stringify(frame));
    });
  });
  return { card, sent };
}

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

/** Two private Hides paired on loopback, 빌드 made in the other one's own window; `here`'s page is `page`, not opened yet. */
async function startPaired(page: Page) {
  const stops: (() => void)[] = [];
  const stop = () => { for (const one of stops.splice(0).reverse()) one(); };
  try {
    const start = async (machine: string, port = 0) => {
      const engine = await startFixture({ agents: false });
      stops.push(engine.stop);
      const { daemon } = await prepareBotSeat(engine, await startHided(engine, machine, undefined, loopbackMachine(machine, port), true));
      stops.push(daemon.stop);
      return { engine, daemon };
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
    /** The other Hide stopped while `meanwhile` runs, then started again, as that computer restarted. */
    const away = async (meanwhile: () => Promise<void>) => {
      const again = await there.daemon.restart(meanwhile);
      stops.push(again.stop);
    };
    return { here: here.daemon, build, away, stop };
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
  await screenshot(page, "device-bot-2-answer");
  return { line, side };
}

test("@ calls another device's bot, its answer comes back under its name and device, and its card is answered here", async ({ page }) => {
  test.setTimeout(120_000); // wait-ok: two private daemons start, pair and connect
  const stack = await startPaired(page);
  try {
    const { build } = stack;
    const { card, sent } = await withCard(page);
    const { line, side } = await callBuild(page, stack.here, build, "어젯밤 빌드 왜 실패했어?");

    // The card's own part: the page read again carries it, headed by the bot and its device; a press sends the agent's own option.
    Object.assign(card, { on: true, bot: build.id });
    await page.locator("[data-desk-thread-back]").click();
    await line.click();
    const asked = side.locator('[data-desk-approval="waiting"]');
    await expect(asked).toContainText(`빌드가 ${build.device}에서 이 일을 하려고 해요`);
    await screenshot(page, "device-bot-3-approval");
    await asked.locator('[data-desk-approval-kind="allow_once"]').click();
    await expect.poll(() => sent.map((event) => event.payload)).toEqual([expect.objectContaining({ id: 9_000, option: "once" })]);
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
      await box.click();
      await page.keyboard.type("끝나면 크기도 알려 줘");
      await page.keyboard.press("Enter");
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
      await page.keyboard.press("Enter");
      await expect.poll(() => answers((id) => id !== build.id), { timeout: 30_000 }).toBe(1); // wait-ok: this computer's seat answers
      expect(await fromBuild(), "nothing reached the stopped device").toBe(1);
      await screenshot(page, "device-bot-4-own-bot");
    });
    await expect.poll(fromBuild, { timeout: 60_000 }).toBe(2); // wait-ok: the device is back and its seat answers the message that waited
    await expect(side.locator("[data-desk-drop]")).toHaveCount(0);
    // One more message and its answer follow it, so a second sending of the first would have been answered by now.
    await box.click();
    await page.keyboard.type("고마워");
    await page.keyboard.press("Enter");
    await expect.poll(fromBuild, { timeout: 30_000 }).toBe(3); // wait-ok: the seat on the other device answers
    const { items } = await read();
    expect(items.filter((item) => item.kind === "user" && item.text.includes("크기도"))).toHaveLength(1);
  } finally {
    stack.stop();
  }
});

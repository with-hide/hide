import { expect, test, type Page } from "@playwright/test";
import type { DeskSection, DeskThreadPage } from "../src/snapshot";
import { deskCall, look } from "./bot-calls";
import { prepareBotSeat } from "./bot-seat";
import { bundledExecutable } from "./bundled-app";
import { startFixture } from "./engine-fixture";
import { connectControl, useControl } from "./hided-control.mjs";
import { startHided, type Daemon } from "./hided-fixture";
import { loopbackMachine, pairHides } from "./pair-hides";
import { fixtureHomeEnv, inheritedFixtureEnv } from "./platform-fixture";
import { enterWorkspace, screenshot } from "./wire";

// A bot of another device called into a thread here (PRD bot-other-device 3; Doop page `다른 기기 봇과 대화 (12-21)`, frames 1-3):
// two private Hides paired on loopback, each on its own engine with the stand-in seat (`bot-seat.ts`). The call, the thread,
// its count and the answer are the two daemons' own. The approval card is laid over the thread's page on its way to this
// window, because the working device refuses an approval at once until its cards cross (docs/adr/0072-bots-of-another-device.md,
// Consequences); what the window sends for a press is read as it leaves.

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

test("@ calls another device's bot, its answer comes back under its name and device, and its card is answered here", async ({ page }) => {
  test.setTimeout(120_000); // wait-ok: two private daemons start, pair and connect
  const stops: (() => void)[] = [];
  try {
    const start = async (machine: string) => {
      const engine = await startFixture({ agents: false });
      stops.push(engine.stop);
      const { daemon } = await prepareBotSeat(engine, await startHided(engine, machine, undefined, loopbackMachine(machine), true));
      stops.push(daemon.stop);
      return { engine, daemon };
    };
    const there = await start(THERE);
    let here = await start(HERE);
    // 빌드 lives on the other device alone, made in that device's own window.
    const other = await page.context().newPage();
    await other.goto(`${there.daemon.origin}/#token=${there.daemon.token}`);
    await enterWorkspace(other, "fixture");
    await deskCall({ page: other, daemon: there.daemon }, { bot_create: { name: "빌드", agent: "claude", words: "밤마다 빌드하고 원인을 찾아요. 로그는 줄여서 말해요." } });
    await pairHides(there.daemon, bundledExecutable("hide"), { ...inheritedFixtureEnv(), ...fixtureHomeEnv(here.daemon.home), PATH: here.engine.fixturePath, HIDE_STATE_DIR: here.daemon.stateDir, ...loopbackMachine(HERE) });
    // The bots told while this Hide learns of the device it was just let into are kept from the next connection on.
    here = { ...here, daemon: await here.daemon.restart() };
    stops.push(here.daemon.stop);
    const desk = await deskOnce(here.daemon, (held) => held.device_bots?.some((bot) => bot.name === "빌드" && !bot.unreachable) === true, "the other device's bots reached");
    const build = desk.device_bots!.find((bot) => bot.name === "빌드")!;

    const { card, sent } = await withCard(page);
    await page.goto("about:blank");
    await page.goto(`${here.daemon.origin}/#token=${here.daemon.token}`);
    await enterWorkspace(page, "fixture");
    await look(page, "light");
    await page.locator('[data-sidebar-bot="hide"]').click();
    const room = page.locator('[data-desk-find-scope="room"]');
    const box = room.locator("[data-desk-composer-input]");
    await box.click();
    await page.keyboard.type("@빌");
    const row = page.locator(`[data-desk-mention-bot="${build.id}"]`);
    await expect(row.locator("[data-desk-mention-bot-role]")).toHaveText(`${build.device} · 밤마다 빌드하고 원인을 찾아요.`);
    await screenshot(page, "device-bot-1-call");
    await page.keyboard.press("Enter");
    await expect(box.locator('[data-mention-chip="bot"]')).toHaveCount(1);
    await page.keyboard.type("어젯밤 빌드 왜 실패했어?");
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
    for (const stop of stops.reverse()) stop();
  }
});

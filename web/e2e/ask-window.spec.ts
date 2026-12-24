// Ask with a hotkey's small window against a real daemon and the stand-in bot seat (mission-156, E1 to E4): only the
// two together show that a question asked over another app joins the bot's one hotkey conversation, that its answer
// reads in the small window, that its agent got what was on the screen, and that the conversation stands in 개요 and
// not in the room's list. The desktop host is stood in for by `window.hideAsk`, as its preload exposes it.
import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { prepareBotSeat } from "./bot-seat";
import { startFixture } from "./engine-fixture";
import { startHided } from "./hided-fixture";
import { ASK_WINDOW, CARD_SHADOW, type AskUpdate } from "../src/hostAsk";

test.describe.configure({ timeout: 180_000 }); // wait-ok: a fixture, a daemon and its bot seat, started and stopped whole

/** The host's side of `window.hideAsk`: what the page asked of it, and a way to hand the page the pick. */
async function standInHost(page: Page) {
  await page.addInitScript(() => {
    const listeners: ((update: unknown) => void)[] = [];
    const host = { calls: [] as string[], heights: [] as number[], current: null as unknown, push: (update: unknown) => { host.current = update; for (const one of listeners) one(update); } };
    (window as unknown as { __ask: typeof host }).__ask = host;
    (window as unknown as { hideAsk: unknown }).hideAsk = {
      onUpdate: (listener: (update: unknown) => void) => {
        listeners.push(listener);
        if (host.current) listener(host.current);
        return () => listeners.splice(listeners.indexOf(listener), 1);
      },
      // The conversation Hide's window hands it (`작은 창에서 이어가기`), which this flow never sends.
      onContinue: () => () => undefined,
      drawn: () => undefined,
      endPicking: () => host.calls.push("endPicking"),
      close: () => host.calls.push("close"),
      fold: () => host.calls.push("fold"),
      openHide: () => host.calls.push("openHide"),
      card: () => undefined,
      setHeight: (height: number) => host.heights.push(height),
      move: (phase: string) => host.calls.push(`move:${phase}`),
      activity: () => undefined,
      openSettings: () => host.calls.push("openSettings"),
      probePaths: async (paths: string[]) => paths.map(() => null),
      openPath: () => host.calls.push("openPath"),
    };
  });
  return {
    push: (update: AskUpdate) => page.evaluate((one) => (window as unknown as { __ask: { push: (update: unknown) => void } }).__ask.push(one), update),
    calls: () => page.evaluate(() => (window as unknown as { __ask: { calls: string[] } }).__ask.calls),
    heights: () => page.evaluate(() => (window as unknown as { __ask: { heights: number[] } }).__ask.heights),
  };
}

const pick = (session: string): AskUpdate => ({
  session,
  pick: 0,
  icon: null,
  preview: null,
  maxHeight: ASK_WINDOW.maxHeight,
  picking: true,
  folded: false,
  state: "ready",
  target: { kind: "window", app: "Slack", title: "#release" },
  failure: null,
  bundle: {
    v: 2, kind: "window", unit: "point", capturedAt: Date.now(), readAt: Date.now(), app: { name: "Slack", pid: 1 },
    window: { id: "w1", title: "#release", bounds: [0, 0, 800, 600], frame: "visible", url: null }, focus: null,
    pieces: [{ role: "text", text: "Ship 1.4.4 at seven?", depth: 0, bounds: null, visible: true }], elements: [],
    image: { mime: "image/jpeg", data: Buffer.from("not really a jpeg").toString("base64"), width: 10, height: 10, area: [0, 0, 10, 10], scale: 1, source: "window", takenAt: 0, complete: true },
    completeness: { source: "accessibility", complete: true, lists: [], dropped: {}, text: "read", image: "captured" },
  },
});

test("a question from the small window joins the hotkey conversation, answers there, and opens in Hide", async ({ page }) => {
  const engine = await startFixture({ agents: false });
  let daemon = await startHided(engine, "ask-window", undefined, {}, true);
  try {
    const prepared = await prepareBotSeat(engine, daemon);
    daemon = prepared.daemon;
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(page.locator("[data-desk-chat-column] [data-desk-composer-input]")).toBeVisible();

    const ask = await page.context().newPage();
    // The system window holds the card and the room its shadow takes; it opens at its first height, and takes each
    // height its page asks for its card as the host does.
    const windowOf = (height: number) => ({ width: ASK_WINDOW.width + CARD_SHADOW.side * 2, height: height + CARD_SHADOW.top + CARD_SHADOW.bottom });
    await ask.setViewportSize(windowOf(ASK_WINDOW.initialHeight));
    const host = await standInHost(ask);
    const follow = async () => {
      for (let step = 0; step < 6; step += 1) {
        const asked = (await host.heights()).at(-1);
        if (asked === undefined) return;
        const height = Math.min(Math.max(asked, ASK_WINDOW.minHeight), ASK_WINDOW.maxHeight);
        if (windowOf(height).height === ask.viewportSize()?.height) return;
        await ask.setViewportSize(windowOf(height));
        await ask.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))));
      }
    };
    await ask.goto(`${daemon.origin}/?ask=1&lang=en&host=electron&platform=darwin#token=${daemon.token}`);
    await host.push(pick("p1"));
    const box = ask.locator("[data-desk-composer-input]");
    await expect(box).toBeFocused();
    await expect(ask.locator("[data-ask-target-name]")).toHaveText("Slack · whole app");

    // An empty Enter sends nothing.
    await box.press("Enter");
    await expect(ask.locator("[data-ask-conversation]")).toHaveCount(0);
    expect(await host.calls()).toEqual([]);

    // Enter: the answer reads in the small window, the pick ends, and the agent got what was on the screen.
    await box.fill("What does this ask?");
    await box.press("Enter");
    const conversation = ask.locator("[data-ask-conversation]");
    await expect(conversation).toContainText("What does this ask?");
    await expect(conversation).toContainText("Done");
    // The picture that went with it is read back from Hide and stands over the words.
    await expect(conversation.locator("[data-ask-picked] [data-ask-picture] img")).toHaveAttribute("src", /^blob:/);
    expect(await host.calls()).toEqual(["endPicking"]);
    // The window grows with its answer: at the heights its page asked for, the whole conversation shows.
    await expect.poll(async () => {
      await follow();
      return conversation.evaluate((one) => one.scrollHeight - one.clientHeight);
    }).toBeLessThanOrEqual(0);
    const prompt = fs.readFileSync(path.join(prepared.seat, "last-prompt.txt"), "utf8");
    expect(prompt).toContain("What does this ask?");
    expect(prompt).toContain("<asked-over>");
    expect(prompt).toContain('"Ship 1.4.4 at seven?"');

    // Hide's window: no line in the bot's conversation, its hotkey talk a row of 개요's 바깥에서 온 대화, whose press lists
    // it in the 스레드 tab, which opens it with its picture (mission-168, frame 17).
    await expect(page.locator("[data-desk-line]")).toHaveCount(0);
    await page.locator('[data-desk-glance-part="outside"] [data-desk-outside-place="hotkey"] [data-desk-outside-open]').click();
    const source = page.locator('[data-room-panel="threads"] [data-desk-threads-list] [data-desk-thread-row]');
    await expect(page.locator("[data-desk-threads-filter]")).toHaveText("Hide & Peek");
    await expect(source).toHaveCount(1);
    await expect(source).toContainText("From Hide & Peek");
    await source.click();
    const thread = page.locator("[data-hide-bot-thread]");
    await expect(thread).toContainText("What does this ask?");
    await expect(thread.locator('[data-desk-attachment-open="Slack · whole app.jpg"], [role="img"][aria-label="Slack · whole app.jpg"]')).toHaveCount(1);
    const number = await thread.getAttribute("data-hide-bot-thread");

    // ⌘Enter from the next press: the same conversation, and Hide's window comes to it from another screen.
    // The bot's tile pressed again leaves the room for the screen before it.
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(thread).toHaveCount(0);
    await host.push(pick("p2"));
    await box.fill("Put it in the calendar");
    await box.press("Meta+Enter");
    await expect(page.locator(`[data-hide-bot-thread="${number}"]`)).toContainText("Put it in the calendar");
    await expect.poll(host.calls).toEqual(["endPicking", "endPicking", "openHide"]);
    await expect(page.locator("[data-desk-line]")).toHaveCount(0);

    // ⌘Enter on an empty box sends nothing and brings Hide's window to the conversation drawn there, though it shows
    // a thread the operator just started now.
    // The hotkey conversation stands at the right, so the bot's own box is dimmed beside it until it takes the cursor.
    await page.locator("[data-desk-chat-column] [data-desk-composer-input]").fill("An ordinary post");
    await page.locator("[data-desk-chat-column] [data-desk-composer-input]").press(process.platform === "darwin" ? "Meta+Enter" : "Control+Enter");
    const ordinary = page.locator("[data-desk-line]");
    await expect(ordinary).toHaveCount(1);
    await ordinary.locator("[data-desk-line-open]").click();
    await expect(page.locator(`[data-hide-bot-thread="${number}"]`)).toHaveCount(0);
    const sent = (await host.calls()).length;
    await box.press("Meta+Enter");
    await expect(page.locator(`[data-hide-bot-thread="${number}"]`)).toBeVisible();
    // hided calls the windows before it answers the small window, which then shows Hide beside itself and stays.
    await expect.poll(async () => (await host.calls()).slice(sent)).toEqual(["openHide"]);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

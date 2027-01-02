import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import type { DeskSection } from "../src/snapshot";
import { deskCall, look } from "./bot-calls";
import { nextTurn, prepareBotSeat } from "./bot-seat";
import { startFixture } from "./engine-fixture";
import type { Stack } from "./hide-bot-stack";
import { connectControl, useControl } from "./hided-control.mjs";
import { startHided } from "./hided-fixture";
import { enterWorkspace } from "./wire";

// Bots talking to bots (PRD bot-to-bot-talk 3, 4) on an isolated engine and hided, the bots' agent the stand-in seat
// (`bot-seat.ts`), which answers every turn: a person's `@` of another bot in Hide's room opens a thread that bot leads,
// an `@` inside a thread brings that bot in as its guest, two bots named at once are Hide's to hand the work to and to
// answer for once, and `3번 더` on a talk that used its count up adds three and sends the call it held. Every bot is picked from the box's `@` menu and goes to the core by its id.

const POSTED = 1_796_000_000_000;

/** Hide Bot on with its stand-in seat, 마케팅 (b1) and 개발 (b2) beside Hide, each with its role; `seed` writes threads before the last start. */
async function startBots(page: Page, name: string, seed?: (threads: string) => void): Promise<Stack & { seat: string }> {
  const engine = await startFixture({ agents: false });
  let daemon = await startHided(engine, name, undefined, {}, true);
  try {
    const ready = await prepareBotSeat(engine, daemon);
    daemon = ready.daemon;
    const stack = { page, engine, daemon, agent: null, seat: ready.seat };
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    expect(await deskCall(stack, { bot_create: { name: "마케팅", agent: "claude", words: "영상, 공지, 블로그 글을 맡아요. 공지는 세 줄 안쪽으로." } })).toEqual({ bot: "b1" });
    expect(await deskCall(stack, { bot_create: { name: "개발", agent: "claude", words: "코드, PR, 출시 점검을 맡아요." } })).toEqual({ bot: "b2" });
    if (seed) {
      daemon = await daemon.restart((stateDir) => seed(path.join(stateDir, "desk", "threads")));
      await useControl(await connectControl({ ...daemon, clientKind: "web" }), (control) =>
        control.until((_, { desk }) => (desk as DeskSection | null)?.agents.some((agent) => agent.id === "claude" && agent.state === "ready"), "bot seat ready after the restart"));
      await page.goto("about:blank");
      await page.goto(`${daemon.origin}/#token=${daemon.token}`);
      await enterWorkspace(page, "fixture");
    }
    return { ...stack, daemon };
  } catch (error) {
    daemon.stop();
    engine.stop();
    throw error;
  }
}

/** Picks bot `bot` from box `box`'s `@` menu by the first letter of its name, as the operator does. */
async function pickBot(page: Page, box: ReturnType<Page["locator"]>, bot: string, letter: string) {
  const picked = await box.locator('[data-mention-chip="bot"]').count();
  await page.keyboard.type(`@${letter}`);
  const row = page.locator(`[data-desk-mention-bot="${bot}"]`);
  await expect(row).toBeVisible();
  await expect(row.locator("[data-desk-mention-bot-role]")).not.toHaveText("");
  await page.keyboard.press("Enter");
  await expect(box.locator('[data-mention-chip="bot"]')).toHaveCount(picked + 1);
}

/** Picks bot `bot` in box `box` and sends it `words`. */
async function callBot(page: Page, box: ReturnType<Page["locator"]>, bot: string, letter: string, words: string) {
  await box.click();
  await pickBot(page, box, bot, letter);
  await page.keyboard.type(words);
  await page.keyboard.press("Enter");
}

test("@마케팅 in Hide's room opens a thread 마케팅 leads, and @ inside a thread brings a guest beside others that may still join", async ({ page }) => {
  const stack = await startBots(page, "bot-to-bot-room");
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    const room = page.locator('[data-desk-find-scope="room"]');
    await callBot(page, room.locator("[data-desk-composer-input]"), "b1", "마", "이걸로 공지 초안 써 줘");
    // Under my message a thread 마케팅 leads: its line wears 마케팅's face, and its head says who answers.
    const line = room.locator("[data-desk-line]").filter({ has: page.locator('[data-desk-talk-face="b1"]') });
    await expect(line).toHaveCount(1);
    await line.click();
    await expect(page.locator("[data-desk-thread-with]")).toContainText("마케팅");
    const side = page.locator("[data-desk-thread-drop]");
    await expect(side.locator("[data-desk-message]").first()).toBeVisible();

    // A thread Hide answers: an @ of 개발 there brings 개발 in as its guest.
    await room.locator("[data-desk-composer-input]").click();
    await page.keyboard.type("1.6 변경 내역 정리해 줘");
    await page.keyboard.press("ControlOrMeta+Enter");
    const own = room.locator("[data-desk-line]").filter({ hasNot: page.locator("[data-desk-talk-face]") }).last();
    await own.click();
    await callBot(page, side.locator("[data-desk-composer-input]"), "b2", "개", "출시 전에 점검할 것만 봐 줘");
    await expect(page.locator("[data-desk-thread-with]")).toContainText("개발");
    // Two bots take part now: Hide, which leads, stands first so `@Hide @개발` can be written, and 마케팅 may join them.
    await side.locator("[data-desk-composer-input]").click();
    await page.keyboard.type("@");
    const lead = page.locator("[data-desk-mention-bot]").first();
    await expect(lead).toHaveAttribute("data-desk-mention-bot", "hide");
    await expect(lead).not.toHaveAttribute("data-desk-mention-bot-dimmed", "true");
    const third = page.locator('[data-desk-mention-bot="b1"]');
    await expect(third).toBeVisible();
    await expect(third).not.toHaveAttribute("data-desk-mention-bot-dimmed", "true");
  } finally {
    stack.daemon.stop();
    stack.engine.stop();
  }
});

test("@마케팅 @개발 in Hide's room go to Hide, which hands each its part and answers the room once when both are done", async ({ page }) => {
  const stack = await startBots(page, "bot-to-bot-many");
  try {
    await look(page, "light");
    await page.locator('[data-sidebar-bot="hide"]').click();
    const room = page.locator('[data-desk-find-scope="room"]');
    const box = room.locator("[data-desk-composer-input]");
    await box.click();
    await pickBot(page, box, "b1", "마");
    await pickBot(page, box, "b2", "개");
    await page.keyboard.type("1.6 준비 어때?");
    await expect(room.locator("[data-desk-composer-hint]"), "who takes it, before it goes").toHaveText("Hide가 받아서 둘에게 나눠 줘요");
    const call = (bot: string) => ["thread", "call", bot, "--body", "맡은 쪽을 봐 주세요", "--intent", `part-${bot}`];
    nextTurn(stack.seat, { hide: [call("b1"), call("b2")], says: "둘에게 물어볼게요." });
    await page.keyboard.press("Enter");

    // One thread, and one answer in the room: what Hide says once both are done, under its thread's line.
    const line = room.locator("[data-desk-line]");
    await expect(line).toHaveCount(1);
    await expect(line).toContainText("마케팅, 개발과 함께함");
    await expect(room.getByText("Done", { exact: true })).toHaveCount(1);
    await expect(room.getByText("둘에게 물어볼게요."), "a step of the work stays in the thread").toHaveCount(0);
    // The thread holds the talk: both answered, and Hide said the last word.
    const thread = Number(await line.getAttribute("data-desk-line"));
    const { items } = (await deskCall(stack, { read: { thread } })) as unknown as { items: { kind: string; bot?: string; text?: string }[] };
    const replies = items.filter((item) => item.kind === "reply").map((item) => item.bot ?? "hide");
    expect([[...replies].sort(), replies.at(-1)]).toEqual([["b1", "b2", "hide", "hide"], "hide"]);
  } finally {
    stack.daemon.stop();
    stack.engine.stop();
  }
});

/** Thread 1 of Hide's room, led by 마케팅, whose talk used its six calls: 마케팅's call to 개발 the count held, and 마케팅's question. */
function usedUpTalk(threads: string) {
  const at = POSTED;
  const line = {
    number: 1, bot: "hide", lead: "b1", opener: { kind: "operator" }, at_ms: at, last_at_ms: at + 6_000, last_reply_at_ms: at + 6_000, agent: "claude",
    text: "출시 전 점검", replies: 3, files: 0, preview: { kind: "text", text: "결론이 안 났어요" }, last_reply: 3, seen: 3, spawned: [],
    talk: { start: { by: "message", thread: 1, item: 1 }, starter: "b1", total: 6, used: 6, expect: "이번에 같이 내도 되는지", held: { from: "b1", to: "b2", intent: "held-7", item: 3 }, last_turn: true },
    ask: { item: 4, at_ms: at + 6_000, question: "윈도우 빌드를 이번에 같이 낼까요?", choices: ["다음 주에 따로 내기", "갱신하고 같이 내기"] },
  };
  const body = {
    schema_version: 1, number: 1,
    head: { item: 1, text: "출시 전 점검을 한다.", mentions: [], attachments: [], at_ms: at },
    conversation: { generation: 1, dropped: 0, next_id: 5, items: [
      { kind: "reply", id: 2, agent: "claude", text: "오늘 갱신할 수 있는지 개발에게 물어볼게요.", at_ms: at + 4_000, state: "done", thought_ms: null, mentions: [], missions: [] },
      { kind: "user", id: 3, text: "@개발 인증서를 오늘 갱신할 수 있나요?", at_ms: at + 5_000, mentions: [], author: { kind: "bot", id: "b1", name: "마케팅" } },
      { kind: "ask", id: 4, question: "윈도우 빌드를 이번에 같이 낼까요?", choices: ["다음 주에 따로 내기", "갱신하고 같이 내기"], session: null, at_ms: at + 6_000, answer: null },
    ] },
    queued: [],
  };
  fs.writeFileSync(path.join(threads, "index.json"), JSON.stringify({ schema_version: 1, next_number: 2, lines: [line] }));
  fs.writeFileSync(path.join(threads, "1.json"), JSON.stringify(body));
}

test("3번 더 on a talk that used its count up adds three and sends the call it held", async ({ page }) => {
  const stack = await startBots(page, "bot-to-bot-more", usedUpTalk);
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    await page.locator('[data-desk-line="1"]').click();
    const side = page.locator("[data-desk-thread-drop]");
    await expect(side.locator('[data-desk-talk-count="6/6"]')).toBeVisible();
    await expect(side.locator('[data-desk-talk-tag="out"]')).toHaveCount(1);
    const more = side.locator("[data-desk-ask-more]");
    await expect(side.locator("[data-desk-ask-talk-out]")).toBeVisible();
    await more.click();
    // Three more, and the held call to 개발 went as the seventh: the count reads 7 of 9 and the question is answered.
    await expect(side.locator('[data-desk-talk-count="7/9"]')).toBeVisible();
    await expect(side.locator("[data-desk-ask-more]")).toHaveCount(0);
  } finally {
    stack.daemon.stop();
    stack.engine.stop();
  }
});

test("a bot's 역할, 답변 스타일 and its count between bots are saved from its settings", async ({ page }) => {
  const stack = await startBots(page, "bot-to-bot-settings");
  try {
    await page.locator('[data-sidebar-bot="b1"]').click();
    await page.locator("[data-desk-head-settings]").click();
    const role = page.locator("[data-bot-settings-words]");
    await expect(role).toHaveValue(/영상, 공지/);
    await role.fill("영상과 공지를 맡아요. 숫자는 지어내지 않아요.");
    const style = page.locator("[data-bot-settings-style-words]");
    await expect(style).toHaveValue("");
    await style.fill("반말로 편하게 해줘");
    await expect(page.locator("[data-bot-settings-talk-value]")).toHaveAttribute("data-bot-settings-talk-value", "6");
    await page.locator("[data-bot-settings-talk-more]").click();
    await page.locator("[data-bot-settings-save]").click();
    // The core keeps all three: Hide's @ menu reads the new role's first sentence, and the settings open again on the
    // answer style and 7.
    await page.locator('[data-sidebar-bot="hide"]').click();
    await page.locator('[data-desk-find-scope="room"] [data-desk-composer-input]').click();
    await page.keyboard.type("@마");
    await expect(page.locator('[data-desk-mention-bot="b1"] [data-desk-mention-bot-role]')).toHaveText("영상과 공지를 맡아요.");
    await page.keyboard.press("Escape");
    await page.locator('[data-sidebar-bot="b1"]').click();
    await page.locator("[data-desk-head-settings]").click();
    await expect(page.locator("[data-bot-settings-talk-value]")).toHaveAttribute("data-bot-settings-talk-value", "7");
    await expect(style).toHaveValue("반말로 편하게 해줘");
  } finally {
    stack.daemon.stop();
    stack.engine.stop();
  }
});

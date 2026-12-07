// A Hide Bot room and thread on the built phone app against a fake computer behind the relay (mission-135): both are the
// desktop's parts at the phone's size (the room's `DeskThreadList`, the thread's `ThreadHead` and `DeskChat`), each box
// carries the desktop's `DeskAgentBar` whose pick reaches the computer as `bot_select` and comes back on the next frame
// (c1); a bot with no pick shows the first agent switched on, and with none on asks for one before a send (c2); the open
// thread is kept in the address, so a reload opens it again (c3).

import { expect, type Page } from "@playwright/test";
import { pairRelay, relayTest as test } from "./phone-relay-fixture";
import { screenshot } from "./wire";

test.use({ viewport: { width: 390, height: 844 }, locale: "en-US", hasTouch: true, isMobile: true });

const pick = async (page: Page, box: string, bar: "agent" | "model", item: string) => {
  await page.locator(`[data-phone-bot-box="${box}"] [data-desk-bar="${bar}"]`).click();
  await page.getByRole("menuitemradio", { name: item }).click();
};

test("a bot's room and thread are the desktop's parts, and the box's agent bar picks on the computer (c1)", async ({ page, relay }) => {
  relay.state.bots = true;
  relay.state.botRoom = true;
  await pairRelay(page, relay);

  // The room: the desktop's thread rows, opened at the newest, and its box with the bot's agent, model and effort.
  await page.locator('[data-phone-bot="hide"] button').tap();
  const room = page.locator('[data-phone-bot-room="hide"]');
  await expect(room.locator("[data-desk-thread-open]")).toHaveCount(5);
  await expect(room.locator('[data-desk-thread-open="48"]')).toBeInViewport();
  const roomBar = page.locator('[data-phone-bot-box="bot:hide"] [data-desk-agent-bar="true"]');
  await expect(roomBar.locator('[data-desk-bar="agent"]')).toContainText("Claude Code");
  await expect(roomBar.locator('[data-desk-bar="model"]')).toContainText("Opus 5.5");
  await screenshot(page, "phone-bot-room");

  // A pick in the room's bar is the bot's own: the computer keeps it and the next frame draws it.
  await pick(page, "bot:hide", "agent", "Codex");
  await expect(roomBar.locator('[data-desk-bar="agent"]')).toContainText("Codex");

  // The thread: the desktop's head and messages, its agent fixed, and its model a pick of the thread's own.
  await room.locator('[data-desk-thread-bar="42"]').tap();
  const thread = page.locator('[data-phone-bot-thread="42"]');
  await expect(thread.locator("[data-desk-thread-first]")).toContainText("mention 버튼 정리하고 PR까지 올려 줘");
  await expect(thread.locator('[data-desk-item="reply"]').last()).toContainText("테스트는 mention 세션에 이어서 맡겼어요.");
  const threadBar = page.locator('[data-phone-bot-box="thread:42"]');
  await expect(threadBar.locator('[data-desk-bar="agent"]')).toHaveAttribute("data-desk-bar-fixed", "true");
  await expect(threadBar.locator('[data-desk-bar="model"]')).toContainText("Opus 5.5");
  await screenshot(page, "phone-bot-thread");
  await pick(page, "thread:42", "model", "Sonnet 5.5");
  await expect(threadBar.locator('[data-desk-bar="model"]')).toContainText("Sonnet 5.5");
});

test("a bot with no pick shows the first agent switched on, and with none on asks for one before a send (c2)", async ({ page, relay }) => {
  relay.state.bots = true;
  relay.state.botRoom = true;
  await pairRelay(page, relay);
  await page.locator('[data-phone-bot="notes"] button').tap();
  const box = page.locator('[data-phone-bot-box="bot:notes"]');
  // The computer's core shows 메모 on its first agent switched on: no line, and the post goes.
  await expect(box.locator('[data-desk-bar="agent"]')).toContainText("Claude Code");
  await expect(box.locator("[data-phone-bot-pick]")).toHaveCount(0);
  // The desktop's empty room: what to hand the bot over four examples.
  await expect(page.locator("[data-desk-empty] [data-desk-example]")).toHaveCount(4);
  await screenshot(page, "phone-bot-empty-room");
  await page.locator('[data-phone-bot-input="bot:notes"]').fill("이번 주 메모 정리해 줘");
  await expect(box.locator("[data-phone-bot-send]")).toBeEnabled();

  // No agent switched on: the agent menu stands out, a quiet line asks for one, and nothing is sent.
  relay.state.agentsOff = true;
  relay.disconnect();
  await expect(box.locator('[data-desk-bar="agent"]')).toHaveAttribute("data-desk-bar-pick", "true");
  await expect(box.locator("[data-phone-bot-pick]")).toBeVisible();
  await expect(box.locator("[data-phone-bot-send]")).toBeDisabled();
  await screenshot(page, "phone-bot-no-agent");
});

test("the open thread is kept in the address, and a reload opens it again (c3)", async ({ page, relay }) => {
  relay.state.bots = true;
  relay.state.botRoom = true;
  await pairRelay(page, relay);
  await page.locator('[data-phone-bot="hide"] button').tap();
  await page.locator('[data-phone-bot-room="hide"] [data-desk-thread-bar="43"]').tap();
  await expect(page.locator('[data-phone-bot-thread="43"]')).toBeVisible();
  await expect.poll(() => new URL(page.url()).searchParams.get("thread")).toBe("43");

  await page.reload();
  await expect(page.locator('[data-phone-bot-thread="43"]')).toBeVisible();
});

import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { ADDED, addedAgentReady, installAddedAgent } from "./added-agent";
import { prepareBotSeat } from "./bot-seat";
import { startFixture } from "./engine-fixture";
import type { Stack } from "./hide-bot-stack";
import { startHided } from "./hided-fixture";
import { ok, toolRunner } from "./outside-tool";
import { enterWorkspace, screenshot } from "./wire";

// An agent a definition file adds with `[acp] run`, on an isolated engine and hided: the operator's file in the
// home's `.hide/agents` names a stand-in that speaks ACP (`echo-agent.cjs`), installed as npm installs a command,
// so Windows starts it through npm's `.cmd` launcher. Only a real daemon, Desk worker and process together show
// that the kind is listed beside the catalog's agents, is picked where a bot's agent is picked, and answers.

/** Hide Bot on, its stand-in seat ready, and the added agent's file read at the daemon's start. */
async function startAdded(page: Page, name: string): Promise<Stack> {
  const engine = await startFixture({ agents: false });
  let daemon = await startHided(engine, name, undefined, {}, true);
  try {
    installAddedAgent(engine, daemon.home);
    daemon = (await prepareBotSeat(engine, daemon)).daemon;
    await addedAgentReady(daemon);
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    return { page, engine, daemon, agent: null };
  } catch (error) {
    daemon.stop();
    engine.stop();
    throw error;
  }
}

test("an agent a definition file adds is picked in a bot's box under its file's name and answers in the thread that box starts @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { engine, daemon } = await startAdded(page, "added-agent-talk");
  try {
    // The bot's conversation runs on the bot's own agent, the stand-in seat here; a thread started from one of its
    // messages takes what its box picks.
    await page.locator('[data-sidebar-bot="hide"]').click();
    const room = page.locator('[data-desk-find-scope="room"]');
    const asked = "오늘 할 일을 정리해 줘";
    await room.locator("[data-desk-composer-input]").click();
    await page.keyboard.type(asked);
    await page.keyboard.press("Enter");
    // The reply as the conversation keeps it, not the turn's running line: between the two the operator's message is
    // for a moment the only one, so "the last message" hovered then is not the one whose tool is pressed after.
    await expect(room.locator('[data-desk-item="reply"][data-desk-reply="done"]').last()).toContainText("Done", { timeout: 60_000 }); // wait-ok: the seat's process starts and answers one turn
    const message = room.locator("[data-scroll-anchor]").filter({ hasText: asked });
    await expect(message).toHaveCount(1);
    await message.hover();
    await message.locator("[data-desk-post-tool='start']").click();
    const start = page.locator("[data-hide-bot-start]");
    const bar = start.locator('[data-desk-bar="agent"]');
    await bar.click();
    // The operator's file's agent stands after the catalog's, its program in place; Hermes, which a built-in file
    // adds and whose program is not on this machine, is not listed.
    const row = page.locator(`[data-desk-agent="${ADDED.id}"]`);
    await expect(row).toContainText(ADDED.name);
    await expect(row).toHaveAttribute("data-desk-agent-state", "ready");
    await expect(page.locator("[data-desk-agent]").last()).toHaveAttribute("data-desk-agent", ADDED.id);
    await expect(page.locator('[data-desk-agent="hermes"]')).toHaveCount(0);
    await screenshot(page, "added-agent-menu");
    await row.click();
    await expect(bar).toContainText(ADDED.name);

    // The thread's first message goes to the stand-in over ACP, and its words come back as the thread's reply.
    await start.locator("[data-desk-composer-input]").click();
    await page.keyboard.type("say back: 정의 파일로 붙인 에이전트");
    await page.keyboard.press("Enter");
    const thread = page.locator("[data-hide-bot-thread]");
    await expect(thread.locator('[data-desk-item="reply"]').last()).toContainText("You said: 정의 파일로 붙인 에이전트", { timeout: 60_000 }); // wait-ok: the stand-in's process starts and answers one turn
    await expect(thread.locator('[data-desk-bar="agent"]')).toContainText(ADDED.name);
    await screenshot(page, "added-agent-thread");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("a bot's settings and hide automation add take an added agent, which then answers the bot's conversation, and hide agent catalog says its test passed @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { engine, daemon } = await startAdded(page, "added-agent-picks");
  const home = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "hde-added-")));
  try {
    // The bot's settings pick it with the bar the box uses, and the saved pick is the bot's own agent, the box's too.
    await page.locator('[data-sidebar-bot="hide"]').click();
    await page.locator("[data-desk-head-settings]").click();
    const settings = page.locator('[data-bot-settings="edit"]');
    await settings.locator('[data-bot-settings-agent] [data-desk-bar="agent"]').click();
    await page.locator(`[data-desk-agent="${ADDED.id}"]`).click();
    await expect(settings.locator('[data-bot-settings-agent] [data-desk-bar="agent"]')).toContainText(ADDED.name);
    await screenshot(page, "added-agent-settings");
    await settings.locator("[data-bot-settings-save]").click();
    const room = page.locator('[data-desk-find-scope="room"]');
    await expect(room.locator('[data-desk-bar="agent"]')).toContainText(ADDED.name);
    await room.locator("[data-desk-composer-input]").click();
    await page.keyboard.type("say back: 봇 설정에서 고른 에이전트");
    await page.keyboard.press("Enter");
    await expect(room.locator('[data-desk-item="reply"]').last()).toContainText("You said: 봇 설정에서 고른 에이전트", { timeout: 60_000 }); // wait-ok: the stand-in's process starts and answers one turn
    await screenshot(page, "added-agent-conversation");

    // The command line gives a bot automation the same kind, and refuses a kind Hide Bot talks to no agent of.
    const tool = toolRunner(daemon, home);
    const add = (kind: string) => tool(["automation", "add", "--name", `Digest ${kind}`, "--brief", "say back: 아침 정리", "--schedule", "weekdays 09:00", "--bot", "hide", "--kind", kind]);
    const made = ok(add(ADDED.id), "automation add") as { automation: { bot: { agent: { agent: string } } } };
    expect(made.automation.bot.agent.agent).toBe(ADDED.id);
    expect(add("no-such-agent")).toMatchObject({ ok: false, error: { code: "automation_agent_unknown" } });

    // The catalog answers how the agent's test went, a session opened with no prompt.
    const catalog = ok(tool(["agent", "catalog"]), "agent catalog") as { items: { id: string; acp: unknown }[]; acp_tests_pending: boolean };
    expect(catalog.acp_tests_pending).toBe(false);
    expect(catalog.items.find((item) => item.id === ADDED.id)?.acp).toEqual({ run: ["echo-agent", "--acp"], test: "passed", reason: null });
  } finally {
    daemon.stop();
    engine.stop();
    fs.rmSync(home, { recursive: true, force: true });
  }
});

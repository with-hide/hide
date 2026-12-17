import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { ADDED, addedAgentReady, installAddedAgent, writeDefinition } from "./added-agent";
import { prepareBotSeat } from "./bot-seat";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { enterWorkspace, screenshot } from "./wire";

// Settings › Agents' 직접 추가 and the bot box's agent menu over agents definition files add (mission-164), on an
// isolated engine and hided with Hide Bot's stand-in seat: only a real daemon reads the folder, tests each agent over
// ACP, moves a file aside and back, and starts the thread 에이전트 추가 asks for. Captures are at 2x, in Korean, beside
// the approved frames.
test.use({ deviceScaleFactor: 2, locale: "ko-KR", colorScheme: "light", viewport: { width: 1240, height: 900 } });

type Started = { page: Page; daemon: Daemon; stop: () => void };

/** Hide Bot on with its stand-in seat; `files` writes the definition files before the daemon's last start. */
async function start(page: Page, name: string, files: (engine: { root: string }, home: string) => void): Promise<Started> {
  const engine = await startFixture({ agents: false });
  let daemon = await startHided(engine, name, undefined, {}, true);
  const stop = () => { daemon.stop(); engine.stop(); };
  try {
    files(engine, daemon.home);
    daemon = (await prepareBotSeat(engine, daemon)).daemon;
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    return { page, daemon, stop };
  } catch (error) {
    stop();
    throw error;
  }
}

async function openAgents(page: Page) {
  await page.locator("[data-open-settings]").click();
  await page.locator('[data-settings-tab="agents"]').click();
  return page.locator("[data-agents-added]");
}

test("에이전트 추가 shows the request with the name, copies it, and Hide 봇에게 맡기기 opens a Hide bot thread whose first message is that request @platform", async ({ page }) => {
  test.setTimeout(150_000);
  const { daemon, stop } = await start(page, "added-agent-ask", () => {});
  try {
    await page.context().grantPermissions(["clipboard-read", "clipboard-write"], { origin: daemon.origin });
    const group = await openAgents(page);
    // No file added: the group keeps its head and says how to add one.
    await expect(group.locator("[data-agents-added-empty]")).toBeVisible({ timeout: 30_000 }); // wait-ok: the core's first read of the agent folder after Settings opens
    await expect(group.locator("h3")).toHaveText("직접 추가 0");
    await screenshot(page, "settings-added-empty");

    await group.locator("[data-agents-add]").click();
    const dialog = page.locator("[data-agents-add-dialog]");
    await dialog.locator("[data-agents-add-name]").fill("Hermes");
    const prompt = dialog.locator("[data-agents-add-prompt]");
    await expect(prompt).toContainText("Hide에 에이전트를 하나 추가해 줘: Hermes.");
    await expect(prompt).toContainText("hide guide adding-an-agent");
    await expect(prompt).toContainText("hide agent catalog");
    const asked = (await prompt.textContent())!;
    await screenshot(page, "settings-add-dialog");

    await dialog.locator("[data-agents-add-copy]").click();
    await expect(dialog.locator("[data-agents-add-copy]")).toHaveText("복사했어요");
    // The copy keeps the request as written, its commands marked as code, which the box draws as code.
    const copied = await page.evaluate(() => navigator.clipboard.readText());
    expect(copied.replaceAll("`", "")).toBe(asked);

    await dialog.locator("[data-agents-add-send]").click();
    // Settings closes on the thread the request started, its first message the request as shown.
    await expect(dialog).toHaveCount(0);
    // The message goes into the bot's conversation and the thread opens from it, quoting it at its top.
    const thread = page.locator("[data-hide-bot-thread]");
    const first = thread.locator("[data-desk-origin-words]");
    await expect(first).toContainText("Hide에 에이전트를 하나 추가해 줘: Hermes.", { timeout: 30_000 }); // wait-ok: the core takes the message and opens its thread
    for (const part of ["~/.hide/agents/<id>.toml", "hide guide adding-an-agent", "hide agent catalog", "시험 결과를 알려 줘."]) await expect(first).toContainText(part);
    await screenshot(page, "settings-add-thread");
  } finally {
    stop();
  }
});

test("직접 추가 lists each file's agent by its test with ⋯ and the ⓘ, 빼기 is undone, and the bot's menu dims the ones that cannot talk @platform", async ({ page }) => {
  test.setTimeout(180_000);
  const { daemon, stop } = await start(page, "added-agent-rows", (engine, home) => {
    installAddedAgent(engine, home);
    writeDefinition(home, "muser", "Muser", null);
    writeDefinition(home, "pickle", "Pickle", ["pickle-cli", "--acp"]);
  });
  try {
    await addedAgentReady(daemon);
    const group = await openAgents(page);
    const row = (id: string) => group.locator(`[data-agent-added-row^="agent:${id}:"]`);
    // Opening the page tests the agent no one used yet; its badge comes once it passed.
    await expect(row(ADDED.id)).toHaveAttribute("data-agent-added-row", `agent:${ADDED.id}:talk`, { timeout: 60_000 }); // wait-ok: the stand-in's process starts and answers initialize
    await expect(row(ADDED.id).locator("[data-agent-added-talk]")).toHaveText("대화");
    await expect(row("muser")).toHaveAttribute("data-agent-added-row", "agent:muser:none");
    await expect(row("muser").locator("[data-agent-added-switch]")).toHaveCount(0);
    await expect(row("pickle")).toHaveAttribute("data-agent-added-row", "agent:pickle:failed");
    await expect(row("pickle")).toContainText("이 컴퓨터에서 찾지 못했어요: pickle-cli");
    await expect(group.locator("h3")).toHaveText("직접 추가 3");
    await screenshot(page, "settings-added");

    await group.locator("[data-agents-added-info]").click();
    const info = page.locator("[data-agents-added-info-popover]");
    await expect(info.locator("[data-agents-info-line]")).toHaveCount(7);
    await screenshot(page, "settings-added-info");
    await page.keyboard.press("Escape");

    await row("muser").locator("[data-agent-added-more]").click();
    const items = page.locator("[role=menuitem]");
    await expect(items).toHaveText(["파일 열기", "빼기"]);
    await screenshot(page, "settings-added-menu");
    await items.filter({ hasText: "빼기" }).click();
    // The file is kept aside and no longer read; 되돌리기 puts it back.
    const agents = path.join(daemon.home, ".hide", "agents");
    await expect(row("muser")).toHaveCount(0, { timeout: 30_000 }); // wait-ok: the core moves the file aside and reads the folder again
    expect(fs.existsSync(path.join(agents, "removed", "muser.toml"))).toBe(true);
    await expect(group.locator('[data-agents-set-aside-row="muser.toml"]')).toHaveCount(1);
    await group.locator("[data-agents-set-aside] summary").click();
    await group.locator('[data-agents-restore="muser.toml"]').click();
    await expect(row("muser")).toHaveCount(1, { timeout: 30_000 }); // wait-ok: the core moves the file back and reads the folder again
    expect(fs.existsSync(path.join(agents, "muser.toml"))).toBe(true);
    await page.keyboard.press("Escape");

    // The bot's box lists the one that talks after the catalog's agents, then the others dimmed with why.
    await page.locator('[data-sidebar-bot="hide"]').click();
    const room = page.locator('[data-desk-find-scope="room"]');
    await room.locator('[data-desk-bar="agent"]').first().click();
    await expect(page.locator(`[data-desk-agent="${ADDED.id}"]`).first()).toHaveAttribute("data-desk-agent-state", "ready");
    const dimmed = page.locator("[data-desk-agent-unable]");
    await expect(dimmed).toHaveCount(2);
    await expect(dimmed.nth(0)).toHaveAttribute("data-desk-agent-unable", "muser");
    await expect(dimmed.nth(0)).toHaveAttribute("data-disabled", "");
    // A disabled row takes no pointer; its reason is on the hint around it.
    await page.locator('[data-slot="tooltip-trigger"]:has([data-desk-agent-unable="muser"])').hover();
    await expect(page.getByRole("tooltip").filter({ hasText: "대화는 못 해요" })).toBeVisible();
    await screenshot(page, "bot-menu-added");
  } finally {
    stop();
  }
});

// Only a real daemon and the built CLI can show whether a retired request still
// reaches the desktop, an overview code works, and a local post keeps its writer.
import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { startFixture } from "./engine-fixture";
import { prepareBotSeat } from "./bot-seat";
import { startHided } from "./hided-fixture";
import { ok, toolRunner } from "./outside-tool";
import { enterWorkspace, showTasks } from "./wire";

test.describe.configure({ timeout: 180_000 }); // wait-ok: a fixture and a daemon, started and stopped whole

type Stack = { tool: ReturnType<typeof toolRunner>; stop: () => Promise<void> };

async function start(page: Page, name: string): Promise<Stack> {
  const engine = await startFixture();
  const daemon = await startHided(engine, name);
  const home = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "hde-outside-")));
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(`${daemon.origin}/#token=${daemon.token}`);
  await enterWorkspace(page, "fixture");
  return {
    tool: toolRunner(daemon, home),
    stop: async () => {
      daemon.stop();
      engine.stop();
      fs.rmSync(home, { recursive: true, force: true });
    },
  };
}

test("old requests leave no row, corner notice, Overview entry or route to a full connection", async ({ page }) => {
  const stack = await start(page, "outside-requests");
  try {
    for (const args of [["--full"], ["--bot", "hide"]]) {
      const answer = ok(stack.tool(["bot", "request", "--name", "nightly", ...args, "--no-wait", "--json"]), "request guidance");
      expect(answer.next_action).toContain(args[0] === "--full" ? "directly" : "bot overview");
    }
    await page.locator("[data-sidebar-overview]").click();
    await expect(page.locator("[data-overview-page]")).toBeVisible();
    // Old requests named the program in Overview, the sidebar and the corner notice.
    await expect(page.locator("[data-overview-page]")).not.toContainText("nightly");
    await page.keyboard.press("Escape");
    const tasks = await showTasks(page);
    await expect(tasks).not.toContainText("nightly");
    await expect(page.getByText(/nightly/)).not.toBeVisible();
    await page.locator("[data-open-settings]").click();
    await page.locator('[data-settings-tab="bots"]').click();
    await expect(page.locator('[data-settings-tab="externalTools"], [data-access-create-dialog="full"], [data-access-create="full"]')).toHaveCount(0);
  } finally {
    await stack.stop();
  }
});

test("a bot's overview connects the bot, the program joins with the sentence's code, and only Disconnect remains in either menu", async ({ page }) => {
  const stack = await start(page, "outside-overview");
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    const part = page.locator('[data-desk-glance-part="connections"]');
    await expect(part.locator("h3")).toHaveText("From elsewhereConnect");
    await expect(part.locator("[data-desk-glance-connections-empty]")).toHaveText("An outside AI talks to this bot");

    // B2-B4: the short dialog, a name the core takes, then the sentence with the one-time code.
    await part.locator("[data-desk-glance-connection-new]").click();
    const dialog = page.locator('[data-access-create-dialog="bot"]');
    await expect(dialog.locator('[data-access-create-warning="bot"]')).toHaveText("Anyone who talks to that AI can have this bot do anything.");
    await expect(dialog.locator('[data-access-picture="bot"]')).toHaveAttribute("aria-label", /Hide/);
    await dialog.locator("[data-access-create-name]").fill("invalid name!");
    await expect(dialog.locator("[data-access-create-submit]")).toBeDisabled();
    await dialog.locator("[data-access-create-name]").fill("Hermes");
    await dialog.locator("[data-access-create-submit]").click();
    const sentence = page.locator("[data-access-sentence-text]");
    await expect(sentence).toContainText("any computer");
    await expect(sentence).toContainText("curl -fsSL https://withhide.dev/cli | sh");
    await expect(sentence).toContainText("irm https://withhide.dev/cli.ps1 | iex");
    await expect(sentence).toContainText("hide guide bots");
    const code = /hide bot join ([A-Za-z0-9_-]+)/.exec((await sentence.textContent()) ?? "")?.[1];
    expect(code, "the sentence names a code").toBeTruthy();
    await page.locator("[data-access-sentence-close]").click();
    await expect(part.locator("[data-access-invite]")).toContainText("Waiting to connect");

    ok(stack.tool(["bot", "join", code!, "--json"]), "join");
    const row = part.locator("[data-desk-glance-connection]");
    await expect(row).toContainText("Hermes");
    await expect(part).toContainText("From elsewhere 1");
    await expect(part.locator("[data-access-invite]")).toHaveCount(0);

    await part.locator("[data-desk-glance-connection-new]").click();
    await dialog.locator("[data-access-create-name]").fill("Hermes");
    await dialog.locator("[data-access-create-submit]").click();
    await expect(dialog.locator("[data-access-create-refusal]")).toHaveText("A connection already has this name");
    await page.keyboard.press("Escape");

    await row.getByText("Hermes").click();
    await expect(page.locator("[data-settings]")).toHaveCount(0);
    await row.locator("[data-desk-glance-connection-more]").click();
    await expect(page.getByRole("menuitem")).toHaveText(["Disconnect"]);
    await page.keyboard.press("Escape");
    await row.click({ button: "right" });
    await expect(page.getByRole("menuitem")).toHaveText(["Disconnect"]);
    await page.getByRole("menuitem").click();
    await expect(row).toHaveCount(0);
    await expect(part.locator("[data-desk-glance-connections-empty]")).toBeVisible();
  } finally {
    await stack.stop();
  }
});

test("a direct local post stays out of the bot's conversation and names the program in its thread", async ({ page }) => {
  // A real post through the bundled daemon catches a writer dropped anywhere before the room renders.
  const engine = await startFixture({ agents: false });
  let daemon = await startHided(engine, "outside-author", undefined, {}, true);
  try {
    daemon = (await prepareBotSeat(engine, daemon)).daemon;
    const home = fs.mkdtempSync(path.join(daemon.home, "program-"));
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(page.locator('[data-desk-chat-column] [data-desk-composer-input]')).toBeVisible();
    ok(toolRunner(daemon, home)(["bot", "send", "hide", "--from", "Muse", "--body", "Summarize the notes", "--intent", "summary", "--json"]), "send");
    // Its answer is to read, in 개요 › 지금; the conversation holds nothing of it.
    await page.locator("[data-desk-head-now]").click();
    await page.locator("[data-desk-now-line]").filter({ hasText: "Summarize the notes" }).click();
    await expect(page.locator("[data-desk-chat-column] [data-desk-line], [data-desk-chat-column] [data-scroll-anchor]")).toHaveCount(0);
    await expect(page.locator("[data-hide-bot-thread] [data-post-author]")).toHaveText("Me · via Muse");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("a code past its ten minutes says so and gives a new one", async ({ page }) => {
  await page.clock.install();
  const stack = await start(page, "outside-expiry");
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    const part = page.locator('[data-desk-glance-part="connections"]');
    await part.locator("[data-desk-glance-connection-new]").click();
    await page.locator("[data-access-create-name]").fill("late");
    await page.locator("[data-access-create-submit]").click();
    const first = await page.locator("[data-access-sentence-text]").innerText();
    await page.locator("[data-access-sentence-close]").click();
    const invite = part.locator("[data-access-invite]");
    await expect(invite).toHaveAttribute("data-access-invite-expired", "false");
    await page.evaluate(() => {
      Object.defineProperty(navigator.clipboard, "writeText", { value: async (text: string) => { document.body.dataset.copied = text; } });
    });
    await invite.locator("[data-access-invite-copy]").click();
    await expect(page.locator("body")).toHaveAttribute("data-copied", first);
    await page.clock.fastForward("11:00");
    await expect(invite).toHaveAttribute("data-access-invite-expired", "true");
    await expect(invite).toContainText("Code expired");
    await invite.locator("[data-access-invite-renew]").click();
    const renewed = page.locator("[data-access-sentence-text]");
    await expect(renewed).toContainText("hide bot join");
    await expect(renewed).not.toHaveText(first);
    await page.locator("[data-access-sentence-close]").click();
    await invite.locator("[data-access-invite-cancel]").click();
    await expect(invite).toHaveCount(0);
  } finally {
    await stack.stop();
  }
});

test("the 봇 settings page holds Hide Bot's switch where Labs was, and the sidebar's bot head wears Beta", async ({ page }) => {
  const stack = await start(page, "outside-bots-page");
  try {
    // B45: a chip with no action of its own, its meaning on hover and for a screen reader; a press on it folds as the head does.
    const beta = page.locator("[data-sidebar-bots-beta]");
    await expect(beta).toContainText("Beta");
    await expect(beta.locator(".sr-only")).toHaveText("Beta: this may change or go away");
    const fold = page.locator("[data-sidebar-bots-fold]");
    await expect(fold).toHaveAttribute("aria-expanded", "true");
    await beta.click();
    await expect(fold).toHaveAttribute("aria-expanded", "false");
    await expect(beta).toBeVisible();
    await fold.click();
    await expect(fold).toHaveAttribute("aria-expanded", "true");

    // B43: Labs is gone and 봇 holds the switch, on from the start.
    await page.locator("[data-open-settings]").click();
    await expect(page.locator('[data-settings-tab="labs"]')).toHaveCount(0);
    await page.locator('[data-settings-tab="bots"]').click();
    await expect(page.locator("[data-settings-bots-lead]")).toContainText("Hide");
    await expect(page.locator("[data-desk-use]")).toHaveAttribute("data-desk-use", "true");
  } finally {
    await stack.stop();
  }
});

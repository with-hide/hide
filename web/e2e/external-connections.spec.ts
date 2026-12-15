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
import { enterWorkspace, screenshot, showTasks } from "./wire";

test.describe.configure({ timeout: 180_000 }); // wait-ok: a fixture and a daemon, started and stopped whole

type Stack = { tool: ReturnType<typeof toolRunner>; stop: () => Promise<void> };

/** 개요's `외부 대화` page of the bot in front (bot contract B17). */
async function openOutside(page: Page) {
  await page.locator('[data-desk-glance-line="outside"]').click();
  const outside = page.locator("[data-desk-outside]");
  await expect(outside).toBeVisible();
  return outside;
}

/** Names a connection in the dialog `연결하기` opens and answers the one-time code its sentence gives. */
async function connect(page: Page, name: string): Promise<string> {
  await page.locator("[data-desk-outside-connect]").click();
  const dialog = page.locator('[data-access-create-dialog="bot"]');
  await dialog.locator("[data-access-create-name]").fill(name);
  await dialog.locator("[data-access-create-submit]").click();
  const sentence = page.locator("[data-access-sentence-text]");
  await expect(sentence).toContainText("hide bot join");
  const code = /hide bot join ([A-Za-z0-9_-]+)/.exec((await sentence.textContent()) ?? "")?.[1];
  await page.locator("[data-access-sentence-close]").click();
  return code!;
}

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
    // With no talk yet its line stands without a number, and its page says what it is for (bot contract B17).
    const line = page.locator('[data-desk-glance-line="outside"]');
    await expect(line).toHaveText("Outside talks");
    const part = await openOutside(page);
    await expect(part.locator("[data-desk-outside-empty]")).toHaveText("An outside AI talks to this bot");

    // B2-B4: the short dialog, a name the core takes, then the sentence with the one-time code.
    await part.locator("[data-desk-outside-connect]").click();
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
    const row = part.locator("[data-desk-outside-connection]");
    await expect(row).toContainText("Hermes");
    await expect(part.locator("[data-access-invite]")).toHaveCount(0);
    await page.locator("[data-desk-glance-back]").click();
    await expect(line).toHaveText("Outside talks1");
    await openOutside(page);

    await part.locator("[data-desk-outside-connect]").click();
    await dialog.locator("[data-access-create-name]").fill("Hermes");
    await dialog.locator("[data-access-create-submit]").click();
    await expect(dialog.locator("[data-access-create-refusal]")).toHaveText("A connection already has this name");
    await page.keyboard.press("Escape");

    await row.getByText("Hermes").click();
    await expect(page.locator("[data-settings]")).toHaveCount(0);
    await row.hover();
    await row.locator("[data-desk-outside-more]").click();
    await expect(page.getByRole("menuitem")).toHaveText(["Disconnect"]);
    await page.keyboard.press("Escape");
    await row.getByText("Hermes").click({ button: "right" });
    await expect(page.getByRole("menuitem")).toHaveText(["Disconnect"]);
    await page.getByRole("menuitem").click();
    await expect(row).toHaveCount(0);
    await expect(part.locator("[data-desk-outside-empty]")).toBeVisible();
  } finally {
    await stack.stop();
  }
});

test("what a local program and a connection write stands in the bot's outside talks alone, grouped by where it came from, and a reply to read among what goes on now", async ({ page }) => {
  // Real posts through the bundled daemon catch a writer dropped anywhere before the room renders.
  const engine = await startFixture({ agents: false });
  let daemon = await startHided(engine, "outside-author", undefined, {}, true);
  try {
    daemon = (await prepareBotSeat(engine, daemon)).daemon;
    const home = (name: string) => fs.mkdtempSync(path.join(daemon.home, name));
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(page.locator('[data-desk-chat-column] [data-desk-composer-input]')).toBeVisible();
    ok(toolRunner(daemon, home("program-"))(["bot", "send", "hide", "--from", "Muse", "--body", "Summarize the notes", "--intent", "summary", "--json"]), "send");
    await openOutside(page);
    const hermes = toolRunner(daemon, home("hermes-"));
    ok(hermes(["bot", "join", await connect(page, "Hermes"), "--json"]), "join");
    ok(hermes(["bot", "send", "hide", "--body", "Send me this week's views", "--intent", "views", "--json"]), "connection's send");

    const outside = page.locator("[data-desk-outside]");
    const groups = outside.locator("[data-desk-outside-place]");
    await expect(groups).toHaveCount(2);
    await expect(groups.filter({ hasText: "Muse" }).locator("[data-desk-thread-row]")).toContainText("Summarize the notes");
    await expect(groups.filter({ hasText: "Hermes" }).locator("[data-desk-thread-row]")).toContainText("Send me this week's views");
    await screenshot(page, "bot-outside-talks");

    // Its answers are to read, at 개요's top; no thread of Hide's own started, and the conversation holds nothing of it.
    await page.locator("[data-desk-glance-back]").click();
    await expect(page.locator('[data-desk-glance-line="outside"]')).toHaveText("Outside talks2");
    await expect(page.locator('[data-desk-glance-line="threads"]')).toHaveCount(0);
    await expect(page.locator('[data-desk-now-group="done"] [data-desk-thread-row]')).toHaveCount(2);
    await page.locator('[data-desk-now-group="done"] [data-desk-thread-row]').filter({ hasText: "Summarize the notes" }).click();
    await expect(page.locator("[data-desk-chat-column] [data-desk-line], [data-desk-chat-column] [data-scroll-anchor]")).toHaveCount(0);
    await expect(page.locator("[data-hide-bot-thread] [data-post-author]")).toHaveText("Me · via Muse");

    // Cut, the connection can write no more, and what it wrote stays under its name with nothing left to cut.
    await page.locator("[data-desk-thread-close]").click();
    await openOutside(page);
    const cut = groups.filter({ hasText: "Hermes" });
    await cut.getByText("Hermes").click({ button: "right" });
    await page.getByRole("menuitem").click();
    await expect(cut.locator("[data-desk-outside-more]")).toHaveCount(0);
    await expect(cut.locator("[data-desk-thread-row]")).toHaveCount(1);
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
    const part = await openOutside(page);
    await part.locator("[data-desk-outside-connect]").click();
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

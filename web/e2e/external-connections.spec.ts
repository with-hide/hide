// Outside connections on the screen, against a real daemon and the built `hide`
// as an outside program runs it (PRD external-connections B1-B5, B20, B23,
// B24, B26, B27, B41, B43, B45; final3.html ①②⑤): Settings › 외부 연결 puts a
// program's request up and approves, refuses and disconnects; a bot's overview
// makes a bot connection whose code the program joins with, and lists it in
// both places; a code past its ten minutes offers a new one; Settings › 봇
// holds Hide Bot's switch where Labs was; the sidebar's bot head wears Beta.

import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { ok, toolRunner } from "./outside-tool";
import { enterWorkspace } from "./wire";

test.describe.configure({ timeout: 180_000 }); // wait-ok: a fixture and a daemon, started and stopped whole

type Stack = { daemon: Daemon; tool: ReturnType<typeof toolRunner>; home: string; stop: () => Promise<void> };

async function start(page: Page, name: string): Promise<Stack> {
  const engine = await startFixture();
  const daemon = await startHided(engine, name);
  const home = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "hde-outside-")));
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(`${daemon.origin}/#token=${daemon.token}`);
  await enterWorkspace(page, "fixture");
  return {
    daemon, home, tool: toolRunner(daemon, home),
    stop: async () => {
      daemon.stop();
      engine.stop();
      fs.rmSync(home, { recursive: true, force: true });
    },
  };
}

async function openSettings(page: Page, tab: "externalTools" | "bots") {
  if (!(await page.locator('[data-settings="true"]').isVisible())) await page.locator("[data-open-settings]").click();
  await page.locator(`[data-settings-tab="${tab}"]`).click();
}

test("the 외부 연결 settings page answers a program's requests and disconnects what it approved", async ({ page }) => {
  const stack = await start(page, "outside-settings");
  try {
    await openSettings(page, "externalTools");
    await expect(page.locator('[data-access-empty="full"]')).toHaveText("No full connections");
    await expect(page.locator("[data-access-pending-count]")).toHaveCount(0);

    // B20: two programs ask; each row says what it asks for and offers only Refuse and Approve.
    const nightly = ok(stack.tool(["bot", "request", "--name", "nightly", "--full", "--no-wait", "--json"]), "request nightly");
    const other = toolRunner(stack.daemon, fs.mkdtempSync(path.join(stack.home, "other-")));
    const orca = ok(other(["bot", "request", "--name", "orca", "--full", "--no-wait", "--json"]), "request orca");
    const row = page.locator(`[data-access-pending="${nightly.id as string}"]`);
    await expect(row).toContainText("Wants to run every command as you do");
    await expect(row.locator("button")).toHaveCount(2);

    // Keyboard reach (B41): Tab lands on Approve, and Enter answers.
    await page.locator(`[data-access-refuse="${nightly.id as string}"]`).focus();
    await page.keyboard.press("Tab");
    await expect(page.locator(`[data-access-approve="${nightly.id as string}"]`)).toBeFocused();
    await page.keyboard.press("Enter");
    const connection = page.locator('[data-access-connections="full"] [data-access-mode="full"]');
    await expect(connection).toHaveCount(1);
    await expect(connection).toContainText("nightly");
    await expect.poll(() => stack.tool(["bot", "status", "--json"]).value?.state, { timeout: 20_000 }).toBe("connected"); // wait-ok: the approval reached the program's next status

    await page.locator(`[data-access-refuse="${orca.id as string}"]`).click();
    await expect(page.locator("[data-access-pending-count]")).toHaveCount(0);

    // B27: Disconnect acts at once and the list says it is empty again.
    await connection.locator("[data-access-revoke]").click();
    await expect(page.locator('[data-access-empty="full"]')).toBeVisible();
  } finally {
    await stack.stop();
  }
});

test("a bot's overview connects the bot, the program joins with the sentence's code, and both lists show it", async ({ page }) => {
  const stack = await start(page, "outside-overview");
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    const part = page.locator('[data-desk-glance-part="connections"]');
    await expect(part.locator("h3")).toHaveText("External connectionsConnect");
    await expect(part.locator("[data-desk-glance-connections-empty]")).toHaveText("An outside AI talks to this bot");

    // B2-B4: the short dialog, a name the core takes, then the sentence with the one-time code.
    await part.locator("[data-desk-glance-connection-new]").click();
    const dialog = page.locator('[data-access-create-dialog="bot"]');
    await expect(dialog.locator('[data-access-create-warning="bot"]')).toHaveText("Anyone who talks to that AI can have this bot do anything.");
    await expect(dialog.locator('[data-access-picture="bot"]')).toHaveAttribute("aria-label", /Hide/);
    await dialog.locator("[data-access-create-name]").fill("Hermes");
    await dialog.locator("[data-access-create-submit]").click();
    const sentence = page.locator("[data-access-sentence-text]");
    await expect(sentence).toContainText("hide guide bots");
    const code = /hide bot join ([A-Za-z0-9-]+)/.exec((await sentence.textContent()) ?? "")?.[1];
    expect(code, "the sentence names a code").toBeTruthy();
    await page.locator("[data-access-sentence-close]").click();
    await expect(part.locator("[data-access-invite]")).toContainText("Waiting to connect");

    ok(stack.tool(["bot", "join", code!, "--json"]), "join");
    const row = part.locator("[data-desk-glance-connection]");
    await expect(row).toContainText("Hermes");
    await expect(part).toContainText("External connections 1");
    await expect(part.locator("[data-access-invite]")).toHaveCount(0);

    // B5: the same connection stands in Settings › 외부 연결 as `Hermes → Hide`, and its overview way leads back.
    await row.locator("[data-desk-glance-connection-open]").click();
    const listed = page.locator('[data-access-connections="bot"] [data-access-mode="bot"]');
    await expect(listed).toContainText("Hermes");
    await listed.locator("[data-access-bot-overview]").click();
    await expect(part.locator("[data-desk-glance-connection]")).toHaveCount(1);
  } finally {
    await stack.stop();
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
    await page.locator("[data-access-sentence-close]").click();
    const invite = part.locator("[data-access-invite]");
    await expect(invite).toHaveAttribute("data-access-invite-expired", "false");
    await page.clock.fastForward("11:00");
    await expect(invite).toHaveAttribute("data-access-invite-expired", "true");
    await expect(invite).toContainText("Code expired");
    await invite.locator("[data-access-invite-renew]").click();
    await expect(page.locator("[data-access-sentence-text]")).toContainText("hide bot join");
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
    await openSettings(page, "bots");
    await expect(page.locator("[data-settings-bots-lead]")).toContainText("Hide");
    await expect(page.locator("[data-desk-use]")).toHaveAttribute("data-desk-use", "true");
  } finally {
    await stack.stop();
  }
});

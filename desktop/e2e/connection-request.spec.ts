// A connection request in the isolated desktop app (PRD external-connections B21, B22): a program outside every pane
// asks through the real `hide bot request`, and the app's window shows one 내 차례 row and one notice in the corner,
// the row's press leads to the request in Settings › 외부 연결, and refusing it from the row's menu takes the row away.
// The web e2e (`web/e2e/connection-request.spec.ts`) walks the rest of the flow and the paired phone.

import { expect, type ElectronApplication } from "@playwright/test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import "../../web/src/host";
import { ok, toolRunner } from "../../web/e2e/outside-tool";
import { enterWorkspace, screenshot } from "../../web/e2e/wire";
import type { Daemon } from "../../web/e2e/hided-fixture";
import { hostLog, launchShell, startStack, test, type Stack } from "./fixture";

let stack: Stack;
let app: ElectronApplication | null = null;
let home = "";

test.beforeEach(async () => {
  stack = await startStack("connection-request");
  home = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "hde-ask-")));
});

test.afterEach(async () => {
  const info = test.info();
  if (info.status !== info.expectedStatus) console.log(hostLog(stack.run.env).map((line) => JSON.stringify(line)).join("\n"));
  await app?.close().catch(() => undefined);
  app = null;
  stack.stop();
  fs.rmSync(home, { recursive: true, force: true });
});

test("a connection request is one 내 차례 row and one notice in the desktop app, whose press opens Settings and whose menu refuses it", async () => {
  const launched = await launchShell(stack.run.env);
  app = launched.app;
  const page = launched.page;
  await enterWorkspace(page, "fixture");
  const row = page.locator("[data-connection-ask]");
  await expect(row).toHaveCount(0);

  const program = toolRunner(stack.daemon as Daemon, home);
  const id = ok(program(["bot", "request", "--name", "claude-code", "--full", "--no-wait", "--json"]), "request").id as string;
  await expect(row).toHaveAttribute("data-connection-ask", id);
  await expect(row.locator("xpath=ancestor::ul[1]")).toHaveAttribute("aria-labelledby", "raised-group-needs_you");
  await expect(page.locator("[data-connection-notice]")).toHaveCount(1);
  await screenshot(page, "connection-request-desktop-arrived");

  await row.locator("[data-connection-ask-open]").click();
  await expect(page.locator(`[data-access-pending="${id}"]`)).toBeVisible();
  await page.keyboard.press("Escape");

  await row.click({ button: "right" });
  await expect(page.getByRole("menuitem")).toHaveCount(1);
  await page.getByRole("menuitem").click();
  await expect(row).toHaveCount(0);
  await expect(page.locator("[data-connection-notice]")).toHaveCount(0);
});

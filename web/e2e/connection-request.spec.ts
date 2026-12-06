// A connection request in the operator's turn (PRD external-connections B21-B23), through the real `hide`: a program
// outside every pane asks, the request stands as one 내 차례 row with one notice in the corner and nothing on the
// paired phone, a newer request of its name takes the row without a second notice, and the row goes when the request is
// refused from its menu, cancelled by the program or approved in Settings › 외부 연결, where a press on the row leads.
// The row and notice words and the stale press are held by `components/connection-request.test.tsx`; the core's line,
// its one ring and the phone's frames by the core's and hided's tests.

import { expect, test, type BrowserContext } from "@playwright/test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { startFixture } from "./engine-fixture";
import { deskStore } from "./hide-bot-stack";
import { startHided, type Daemon } from "./hided-fixture";
import { startLoopbackRelay } from "./loopback-relay";
import { pairPhone } from "./phone-pair";
import { ok, toolRunner } from "./outside-tool";
import { screenshot } from "./wire";

test("a connection request is one 내 차례 row and one notice on the desktop, none on the phone, and goes with its answer", async ({ page, browser }) => {
  test.setTimeout(180_000); // wait-ok: a fixture, its daemon, a paired phone and several `hide` runs precede the checks.
  await page.setViewportSize({ width: 1280, height: 860 });
  const fixture = await startFixture();
  const relay = await startLoopbackRelay();
  let daemon: Daemon | null = null;
  let context: BrowserContext | null = null;
  const homes: string[] = [];
  try {
    daemon = await startHided(fixture, "connection-request", undefined, relay.env);
    // Hide Bot, on, so a program has a bot to ask to talk with; no agent of its own runs here.
    daemon = await daemon.restart((stateDir) => {
      fs.mkdirSync(path.join(stateDir, "desk"), { recursive: true });
      fs.writeFileSync(path.join(stateDir, "desk", "desk.json"), deskStore());
    });
    const live = daemon;
    // Each program has a home of its own, so two of one name are two programs.
    const program = () => {
      const home = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "hde-ask-")));
      homes.push(home);
      return toolRunner(live, home);
    };
    const paired = await pairPhone(browser, daemon, relay);
    context = paired.context;
    const phone = paired.phone;
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await expect(page.locator("[data-sidebar-overview]")).toBeVisible();
    const row = page.locator("[data-connection-ask]");
    const notice = page.locator("[data-connection-notice]");
    const ask = (run: ReturnType<typeof toolRunner>, asks: string[]) => ok(run(["bot", "request", "--name", "claude-code", ...asks, "--no-wait", "--json"]), "request").id as string;

    // Arrival: one row in 내 차례, one notice.
    const first = program();
    const firstId = ask(first, ["--bot", "hide"]);
    await expect(row).toHaveCount(1);
    await expect(row).toHaveAttribute("data-connection-ask", firstId);
    await expect(row.locator("xpath=ancestor::ul[1]")).toHaveAttribute("aria-labelledby", "raised-group-needs_you");
    await expect(row.locator("[data-session-row-head]")).toContainText("claude-code");
    await expect(row.locator("[data-connection-ask-line]")).toContainText("bot Hide");
    await expect(notice).toHaveCount(1);
    await expect(notice).toContainText("claude-code");
    await screenshot(page, "connection-request-arrived");

    // The phone's 내 차례 holds no line of it.
    await phone.locator('[data-phone-tab="attention"]').tap();
    await expect(phone.locator('[data-phone-connected="true"]')).toBeVisible();
    await expect(phone.getByText("claude-code")).toHaveCount(0);
    await screenshot(phone, "connection-request-phone");

    // A newer request of the name takes the row; the dismissed notice does not come back.
    await notice.getByRole("button", { name: "Dismiss" }).click();
    await expect(notice).toHaveCount(0);
    const second = program();
    const secondId = ask(second, ["--full"]);
    await expect(row).toHaveAttribute("data-connection-ask", secondId);
    await expect(row).toHaveCount(1);
    await expect(notice).toHaveCount(0);

    // The press leads to the request in Settings › 외부 연결.
    await row.locator("[data-connection-ask-open]").click();
    await expect(page.locator(`[data-access-pending="${secondId}"]`)).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.locator("[data-access-pending]")).toHaveCount(0);

    // The row's menu refuses and offers nothing else.
    await row.click({ button: "right" });
    await expect(page.getByRole("menuitem")).toHaveCount(1);
    await screenshot(page, "connection-request-menu");
    await page.getByRole("menuitem").click();
    await expect(row).toHaveCount(0);

    // The program's own cancel takes the row and its notice.
    const third = program();
    ask(third, ["--full"]);
    await expect(row).toHaveCount(1);
    await expect(notice).toHaveCount(1);
    ok(third(["bot", "leave", "--json"]), "leave");
    await expect(row).toHaveCount(0);
    await expect(notice).toHaveCount(0);

    // 보기 on the notice leads there too, and an approval takes the row.
    const fourth = program();
    const fourthId = ask(fourth, ["--full"]);
    await page.locator(`[data-connection-notice-see="${fourthId}"]`).click();
    await expect(notice).toHaveCount(0);
    await page.locator(`[data-access-approve="${fourthId}"]`).click();
    await expect(row).toHaveCount(0);
  } finally {
    await context?.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
    for (const home of homes) fs.rmSync(home, { recursive: true, force: true });
  }
});

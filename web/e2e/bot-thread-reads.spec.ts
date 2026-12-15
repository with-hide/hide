import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startRooms } from "./hide-bot-stack";
import { connectStateDir, useControl } from "./hided-control.mjs";
import { screenshot } from "./wire";

// mission-132 bot-reads, on an isolated engine and hided: a Hide Bot thread is a session whose parent is its bot, so
// its finished reply no window has read stands in the sidebar's 읽을 것 as one line, as a session's finished turn
// does, with the 볼 것 chip of the file its session opened; the chip opens that file at once on the thread's desk, and
// opening the thread reads it, so the line leaves. The stack runs no Hide Bot agent: thread 1 and the session it
// started are written into the stack's state, the session opens a file as a real agent's `hide file open` does, and
// the reply no window read is the one the thread is made unread through (`desk_thread_seen` with `unread`), as a
// reply that lands after the operator last read the thread is.

test("an unread finished bot reply stands in 읽을 것 with the file its thread opened, whose chip opens it, and opening the thread takes the line away @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1280, height: 860 });
  const { engine, daemon, agent } = await startRooms(page, "bot-thread-reads", true);
  try {
    // The thread's session opens a file while the operator is in the Workspace, so nobody has looked at it.
    fs.writeFileSync(path.join(engine.root, "fixture", "chapter3.md"), "# 3장\n");
    const opened = await agent!(["file", "open", "chapter3.md"]);
    expect(opened.status, opened.out).toBe(0);
    await useControl(await connectStateDir(daemon.stateDir), async (control) => {
      control.send("desk_thread_seen", { thread: 1, unread: true });
      type Rest = { navigator?: { devices?: { agent_scope?: { desk_reads?: number[] } }[] } };
      await control.until((rest: Rest) => (rest.navigator?.devices ?? []).some((device) => device.agent_scope?.desk_reads?.includes(1)) || undefined, "thread 1 a line to read on this machine's scope");
    });

    const line = page.locator('[data-desk-read="1"]');
    await expect(line).toBeVisible();
    await expect(line.locator("xpath=ancestor::ul[1]")).toHaveAttribute("aria-labelledby", "raised-group-done");
    await expect(line.locator("[data-session-row-head]")).toContainText("#1 1.3.1 릴리스 준비됐어?");
    await expect(line.locator("[data-desk-read-line]")).toContainText("세션을 띄웠어요.");
    const chip = line.locator("[data-look-chip]");
    await expect(chip).toContainText("chapter3.md");
    // 내 차례 holds no line of it.
    await expect(page.locator('[aria-labelledby="raised-group-needs_you"] [data-desk-read]')).toHaveCount(0);
    await screenshot(page, "bot-thread-reads-line");

    // The chip opens the file at once on the thread's desk.
    await chip.click();
    await expect(page.locator('[data-hide-bot-thread="1"]')).toBeVisible();
    await expect(page.locator('[data-desk-desk] [data-view-tab-bar] [role="tab"][aria-selected="true"]')).toHaveAccessibleName(/chapter3\.md/);
    await screenshot(page, "bot-thread-reads-opened");

    // The thread open on its replies is read, and the line leaves 읽을 것.
    await expect(line).toHaveCount(0);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

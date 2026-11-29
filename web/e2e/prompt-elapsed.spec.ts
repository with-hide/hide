// The row measures the running turn from the moment the core saw it begin, and
// otherwise the latest actual prompt, which a daemon restart keeps; in 내 차례 an
// ask's row measures how long the ask has waited instead.
import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startFixture } from "./engine-fixture";
import { setAgentSession, setAgentState, labelAgentPane } from "./fixture-agents";
import { claudeProjects, continueFixtureTranscript } from "./pane-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { enterWorkspace, showTasks } from "./wire";

test("prompt elapsed counts a running turn from its start, keeps the prompt time across a restart, and clears for a new session", async ({ page }) => {
  test.setTimeout(120_000);
  const engine = await startFixture();
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(engine, "prompt-elapsed");
    const pane = engine.panes[0]!;
    const at = Date.now() - 3 * 3_600_000 - 60_000;
    const session = await labelAgentPane(engine, daemon, pane, { task: "마지막 요청 시간 확인", at });
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    const projectTime = page.locator(`nav[data-sidebar] [data-checkout-agents-open] [data-pane="${pane}"] [data-agent-elapsed]`);
    await expect(projectTime).toHaveText("3h", { timeout: 30_000 });
    // The turn that begins now counts from its start, never from the last one's
    // prompt while the session read is still on its way (mission-115).
    await setAgentState(daemon, pane, "working");
    await expect(projectTime).toHaveText(/^\d+s$/);
    const tasks = await showTasks(page);
    const taskTime = tasks.locator(`[data-task-row="${pane}"] [data-agent-elapsed]`);
    await expect(taskTime).toHaveText(/^\d+s$/);
    // A restart must follow the completed asynchronous save, not just its rendered label.
    await expect.poll(() => {
      const file = path.join(daemon!.stateDir, "labels.json");
      return fs.existsSync(file) ? fs.readFileSync(file, "utf8").includes(String(at)) : false;
    }).toBe(true);
    await page.goto("about:blank");
    daemon = await daemon.restart();
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    // The new daemon did not see the running turn begin: it reads the prompt time.
    await expect(taskTime).toHaveText("3h", { timeout: 30_000 });
    continueFixtureTranscript(engine, session, { task: "마지막 요청 시간 확인", at: Date.now() - 7 * 60_000 - 5_000 });
    // At a permission prompt the row is an ask in 내 차례, timed by how long it
    // has waited, the time the asks stand by (operator decision 2026-11-14).
    await setAgentState(daemon, pane, "blocked");
    await expect(taskTime).toHaveText(/^\d+s$/);
    await setAgentState(daemon, pane, "idle");
    await expect(taskTime).toHaveText("7m", { timeout: 30_000 });
    // Metadata alone cannot manufacture a prompt time or inherit the old session's.
    fs.writeFileSync(path.join(claudeProjects(engine), "e2e", "no-prompt.jsonl"), `${JSON.stringify({ type: "system", sessionId: "no-prompt", timestamp: new Date().toISOString(), subtype: "init" })}\n`);
    await setAgentSession(engine, daemon, pane, "no-prompt");
    await expect(tasks.locator(`[data-task-row="${pane}"]`)).toBeVisible();
    await expect(taskTime).toHaveCount(0, { timeout: 30_000 });
    continueFixtureTranscript(engine, "no-prompt", { task: "새 세션 요청", at: Date.now() - 2 * 60_000 - 5_000 });
    await setAgentState(daemon, pane, "working");
    await expect(taskTime).toHaveText(/^\d+s$/, { timeout: 30_000 });
    await setAgentState(daemon, pane, "idle");
    await expect(taskTime).toHaveText("2m", { timeout: 30_000 });
  } finally {
    daemon?.stop();
    engine.stop();
  }
});

// The Hide AI tool on a real core through an isolated engine, hided and
// browser (PRD hide-ai-suggestions B1, B3). The fixture is disposable and
// never uses an operator checkout, socket, app, Memory or suggestion store.

import { expect, test } from "@playwright/test";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { openProject, untilLogged, withControl } from "./daemon-actions";
import { startEngine } from "./engine-fixture";
import { aiSettingsFile, startHided, type Daemon } from "./hided-fixture";
import { countSent, projectOpener, showProjectMemory, showProjectRow } from "./wire";

test.describe.configure({ timeout: 90_000 });

/** What Hide's own file says the operator answered of Memory. */
function memoryAnswer(daemon: Daemon): { memory?: boolean; memory_told?: number } {
  const { memory, memory_told } = JSON.parse(fs.readFileSync(aiSettingsFile(daemon.home), "utf8")) as { memory?: boolean; memory_told?: number };
  return { memory, memory_told };
}

test("Hide AI opens the front checkout's Project with its two tabs, and its head switch turns all of it off", async ({ page }) => {
  const engine = await startEngine();
  let daemon: Awaited<ReturnType<typeof startHided>> | null = null;
  try {
    const repoDir = path.join(engine.root, "hide-ai-repo");
    fs.mkdirSync(repoDir);
    const repo = fs.realpathSync(repoDir);
    execFileSync("git", ["init", "-q", "-b", "main"], { cwd: repo });

    daemon = await startHided(engine, "hide-ai-tool", undefined, {}, false, { memory: "untold" });
    await withControl(daemon, (control) => openProject(control, repo, "hide-ai-repo"));
    const last = new Map<string, Record<string, unknown>>();
    const sent = countSent(page, last);
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await (await showProjectRow(page, projectOpener(page.locator("[data-project]", { hasText: "hide-ai-repo" })))).click({ position: { x: 12, y: 8 } });
    await showProjectMemory(page);

    // One `memory_open` names the Project for both tabs; the head names it too.
    await expect.poll(() => last.get("memory_open")?.workspace_id).toBeTruthy();
    const workspaceId = last.get("memory_open")!.workspace_id;
    const tool = page.locator('aside[data-lane="memory"] [data-hide-ai-tool]');
    await expect(tool.locator("[data-lane-header]")).toContainText("Hide AI");
    await expect(tool.locator("[data-lane-header]")).toContainText("hide-ai-repo");

    // Until the operator answered, the corner and the tool say what Memory does
    // and sends, and nothing of it is on. One answer settles both and is kept,
    // and this Project's Memory turns on with no switch of its own pressed.
    await expect(tool).toHaveAttribute("data-hide-ai", "on", { timeout: 15_000 });
    await expect(page.locator("[data-notice] [data-notice-memory='keep']")).toBeVisible();
    await expect(tool.locator("[data-memory-intro]")).toContainText("your own Claude Code login");
    expect(memoryAnswer(daemon)).toEqual({ memory: undefined, memory_told: undefined });
    await tool.locator("[data-memory-intro-answer='keep']").click();
    await expect(page.locator("[data-notice-memory]")).toHaveCount(0);
    await expect.poll(() => memoryAnswer(daemon!).memory_told).toBeGreaterThan(0);
    await untilLogged(daemon, { kind: "project.on_by_default" }, 1, "the pass that turns this Project's Memory on");
    await expect(tool.locator('[data-memory="on"]')).toBeVisible();

    // A Project that was never investigated is on and opens on Memory, shows
    // the one-time line once, which it marks seen, and its suggestions say
    // when the first investigation comes.
    await expect(tool.locator('[data-hide-ai-switch="on"]')).toBeEnabled();
    await expect(tool.locator('[data-hide-ai-tool-tab="memory"]')).toHaveAttribute("aria-selected", "true");
    await tool.locator('[data-hide-ai-tool-tab="suggestions"]').click();
    await expect(tool.locator('[data-suggestions-status="first_run_pending"]')).toBeVisible();
    await expect(tool.locator("[data-hide-ai-intro]")).toBeVisible();
    await expect.poll(() => sent.get("suggestions_intro_seen") ?? 0).toBe(1);
    // Nothing to do yet: no tab number and no rail number.
    await expect(tool.locator("[data-hide-ai-tool-tab-count]")).toHaveCount(0);
    await expect(page.locator('[data-lane-tool="memory"] [data-lane-todo-count]')).toHaveCount(0);

    await tool.locator('[data-hide-ai-tool-tab="memory"]').click();
    await expect(tool.locator('[data-memory="on"]')).toBeVisible();

    // The head switch is one `hide_ai_switch`; off, the tool says so and counts nothing.
    await tool.locator("[data-hide-ai-switch]").click();
    await expect.poll(() => last.get("hide_ai_switch")).toEqual({ workspace_id: workspaceId, on: false });
    await expect(tool.locator("[data-hide-ai-off]")).toBeVisible({ timeout: 15_000 });
    await expect(tool.locator('[data-hide-ai-switch="off"]')).toBeEnabled();
    await expect(page.locator('[data-lane-tool="memory"] [data-lane-todo-count]')).toHaveCount(0);

    // On again gives each tab back as it was.
    await tool.locator("[data-hide-ai-switch]").click();
    await expect.poll(() => last.get("hide_ai_switch")).toEqual({ workspace_id: workspaceId, on: true });
    await expect(tool).toHaveAttribute("data-hide-ai", "on", { timeout: 15_000 });
    await expect(tool.locator('[data-hide-ai-tool-tab="memory"]')).toBeVisible();
    await expect(tool.locator('[data-memory="on"]')).toBeVisible();
  } finally {
    daemon?.stop();
    engine.stop();
  }
});

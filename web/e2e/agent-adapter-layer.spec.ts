// The approved Basic-chip journey against a private engine and kit HOME.
// Expected membership and words are independent of the production declaration.
import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { enterWorkspace, screenshot } from "./wire";
import { afterCleanup } from "./worker-owned";

test.skip(process.platform === "win32", "the kit installs POSIX hooks");

test("Basic chips expose three accessible groups in all four languages and return keyboard focus", async ({ page }) => {
  test.setTimeout(180_000);
  const engine = await startFixture();
  let daemon: Daemon | undefined;
  try {
    const home = path.join(fs.mkdtempSync(path.join(engine.root, "ad-")), "home");
    for (const folder of [".claude", ".codex", ".grok", ".local/bin", ".hide/kit"]) fs.mkdirSync(path.join(home, folder), { recursive: true });
    // An installed `opencode` is a terminal program like any other since Hide stopped supporting OpenCode: no row.
    for (const program of ["claude", "codex", "grok", "opencode", "pi", "omp", "agy"]) fs.writeFileSync(path.join(home, ".local/bin", program), "#!/bin/sh\n", { mode: 0o755 });
    fs.writeFileSync(path.join(home, ".hide/kit/installed.json"), JSON.stringify({ format: 1, installed: [] }));
    daemon = await startHided(engine, "adapter-groups", home, {}, true);
    await page.setViewportSize({ width: 560, height: 1000 });
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    await page.locator("[data-open-settings]").click();
    await page.locator('[data-settings-tab="agents"]').click();
    const list = page.locator(`[data-agents-machine-list="${daemon.node}"]`);
    await expect(list.locator("[data-agent-row]")).toHaveCount(6, { timeout: 60_000 });
    await expect(list.locator(`[data-agent-row^="${daemon.node}:opencode"]`)).toHaveCount(0);
    // Pi and omp take letters through Hide's extension, and Antigravity through Hide's hook block, and are
    // refused a launch, so they are not Basic (PRD pi-omp-extension, antigravity-first-class).
    await expect(list.locator("[data-agent-partial]")).toHaveCount(1);
    for (const id of ["claude-code", "codex", "pi", "omp", "antigravity"]) await expect(list.locator(`[data-agent-partial="${id}"]`)).toHaveCount(0);
    for (const [language, word, headings] of [
      ["en", "Some features", ["Basics", "Session reading", "Multi-agent collaboration"]],
      ["ko", "일부 기능", ["기본 기능", "세션 읽기", "여러 에이전트 협업"]],
      ["zh-CN", "部分功能", ["基础功能", "会话读取", "多智能体协作"]],
      ["ja", "一部の機能", ["基本機能", "セッションの読み取り", "複数エージェントの連携"]],
    ] as const) {
      for (const theme of ["light", "dark"] as const) {
        await page.locator('[data-settings-tab="general"]').click();
        await page.locator("[data-interface-language]").click();
        await page.locator(`[data-language-option="${language}"]`).click();
        await expect(page.locator("html")).toHaveAttribute("lang", language);
        await page.locator(`[data-theme-option="${theme}"]`).click();
        await expect(page.locator("[data-theme-choice]")).toHaveAttribute("data-theme-choice", theme);
        await page.locator('[data-settings-tab="agents"]').click();
        for (const id of ["grok"]) await expect(list.locator(`[data-agent-partial="${id}"]`)).toHaveText(word);
        const chip = list.locator('[data-agent-partial="grok"]');
        await chip.focus();
        await page.keyboard.press("Enter");
        const popover = page.locator('[data-agent-partial-popover="grok"]');
        await expect(popover).toBeVisible();
        await expect(popover.getByRole("heading")).toHaveText([...headings]);
        await expect(popover.locator("[data-agent-feature]")).toHaveCount(9);
        await expect(popover.locator('[data-agent-feature="start:yes"]')).toContainText("✓");
        await expect(popover.locator('[data-agent-feature="letters:no"]')).toContainText("–");
        await expect(popover.locator('[data-agent-feature="sleep:yes"]')).toContainText("✓");
        await expect(popover.locator('[data-agent-feature="fork:yes"]')).toContainText("✓");
        await expect(popover.locator('[data-agent-feature="titles:yes"]')).toContainText("✓");
        const bounds = await popover.evaluate((node) => {
          const rect = node.getBoundingClientRect();
          return { overflow: node.scrollWidth - node.clientWidth, left: rect.left, right: rect.right, width: innerWidth };
        });
        expect(bounds.overflow).toBeLessThanOrEqual(0);
        expect(bounds.left).toBeGreaterThanOrEqual(0);
        expect(bounds.right).toBeLessThanOrEqual(bounds.width);
        await screenshot(page, `adapter-groups-${language}-${theme}`);
        await page.keyboard.press("Escape");
        await expect(popover).toHaveCount(0);
        await expect(chip).toBeFocused();
        await page.keyboard.press("Space");
        await expect(popover).toBeVisible();
        await page.keyboard.press("Escape");
        await expect(chip).toBeFocused();
      }
    }
  } catch (error) {
    throw afterCleanup(afterCleanup(error, () => daemon?.stop()), () => engine.stop());
  }
  try { daemon?.stop(); } catch (error) { throw afterCleanup(error, () => engine.stop()); }
  engine.stop();
});

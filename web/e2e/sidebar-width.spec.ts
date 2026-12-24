// The sidebar's width (PRD sidebar-typography B10-B12) on an isolated
// engine and hided: the right edge drags between 220 and 440 and stops there,
// the sidebar and the center beside it follow the pointer live while the
// terminal's grid waits for the release, one ui_state_update lands the width on release, a reload keeps it, and
// a double-click returns it to 292. Captures land in HIDE_E2E_SCREENSHOT_DIR.

import { expect, test, type Locator, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { openProject, withControl } from "./daemon-actions";
import { startFixture } from "./engine-fixture";
import { startHided } from "./hided-fixture";
import { countSent, rest, screenshot, showProjectRow } from "./wire";
import { quietFor } from "./wait";

test.describe.configure({ timeout: 120_000 });

/** `--size-rail`: the always-shown device rail, which the nav and its box carry beside the content column the width names. */
const RAIL = 48;

const width = async (element: Locator) => Math.round((await element.boundingBox())!.width);

/** Presses on the edge's centre, moves by `dx` in steps, and returns the release. */
async function dragEdge(page: Page, edge: Locator, dx: number): Promise<() => Promise<void>> {
  const box = (await edge.boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx, y, { steps: 12 });
  return () => page.mouse.up();
}

test("the sidebar's edge drags between its bounds, lands once, survives a reload and resets on a double-click", async ({ page }) => {
  await page.setViewportSize({ width: 1400, height: 900 });
  const engine = await startFixture();
  const daemon = await startHided(engine, "sidebar-width");
  try {
    const folder = path.join(engine.root, "notes");
    fs.mkdirSync(folder);
    const opened = await withControl(daemon, (control) => openProject(control, folder, "notes"));

    const last = new Map<string, Record<string, unknown>>();
    const sent = countSent(page, last);
    await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
    const nav = page.locator("nav[data-sidebar]");
    const box = page.locator("[data-sidebar-box]");
    const edge = page.locator("[data-sidebar-edge]");
    const main = page.locator("main");
    // Open the folder's Workspace so a terminal sits beside the sidebar.
    await (await showProjectRow(page, page.locator("[data-project]", { hasText: /^notes/ }).locator("[data-checkout]"))).click({ position: { x: 12, y: 8 } });
    await expect(page.locator("[data-workspace-screen]")).toBeVisible();
    await expect(page.locator(".xterm").first()).toBeVisible({ timeout: 20_000 });
    // The notes shell has drawn its prompt, so the terminal is settled before the first resize count.
    await expect.poll(() => page.evaluate((id) => window.__hideProbe?.paneText(id) ?? "", opened.pane), { timeout: 20_000 }).toContain("fixture %");
    await rest(page);
    expect(await width(nav)).toBe(292 + RAIL);

    // B10: the edge shows the line under the pointer.
    const line = edge.locator("span");
    await expect(line).toHaveCSS("opacity", "0");
    await edge.hover();
    await expect(line).toHaveCSS("opacity", "1");
    await expect(edge).toHaveCSS("cursor", "col-resize");

    // B10, B12: dragged far past the maximum, the sidebar follows the pointer
    // and stops at 440, the center beside it following live, holding the
    // shell's drag mark; nothing is stored and the terminal's grid waits
    // (operator decision 2026-12-12, mission-148, Hide Bot thread 105).
    const mainBefore = (await main.boundingBox())!;
    const before = new Map(sent);
    const release = await dragEdge(page, edge, 400);
    await expect(page.locator("html")).toHaveAttribute("data-view-drag", "col-resize");
    expect(await width(nav)).toBe(440 + RAIL);
    expect(await width(box)).toBe(440 + RAIL);
    expect((await main.boundingBox())!.x, "the center moved with it").toBe(mainBefore.x + 440 - 292);
    expect((sent.get("ui_state_update") ?? 0) - (before.get("ui_state_update") ?? 0)).toBe(0);
    expect((sent.get("terminal_resize") ?? 0) - (before.get("terminal_resize") ?? 0), "the grid waits for the release").toBe(0);
    await screenshot(page, "sidebar-width-dragging");
    await release();
    // One event stores it, and the terminal's grid goes out once.
    await expect.poll(() => (sent.get("ui_state_update") ?? 0) - (before.get("ui_state_update") ?? 0)).toBe(1);
    expect(last.get("ui_state_update")?.sidebar_width).toBe(440);
    await expect.poll(() => (sent.get("terminal_resize") ?? 0) - (before.get("terminal_resize") ?? 0)).toBe(1);
    expect(await width(box)).toBe(440 + RAIL);
    expect(await width(nav)).toBe(440 + RAIL);
    await rest(page);
    await screenshot(page, "sidebar-width-440");

    // Dragged far past the minimum, it stops at 220.
    const shrink = await dragEdge(page, edge, -600);
    expect(await width(nav)).toBe(220 + RAIL);
    await shrink();
    await expect.poll(() => width(box)).toBe(220 + RAIL);
    expect(last.get("ui_state_update")?.sidebar_width).toBe(220);
    await rest(page);
    await screenshot(page, "sidebar-width-220");

    // B11: a reload keeps the width.
    await page.reload();
    await expect(nav).toBeVisible({ timeout: 20_000 });
    await expect.poll(() => width(nav)).toBe(220 + RAIL);

    // A press that does not move sends nothing; a double-click returns to 292 and keeps it.
    const quiet = new Map(sent);
    await edge.click();
    await quietFor(page, 300, "a click on the edge sends nothing");
    expect((sent.get("ui_state_update") ?? 0) - (quiet.get("ui_state_update") ?? 0)).toBe(0);
    await edge.dblclick();
    await expect.poll(() => width(box)).toBe(292 + RAIL);
    expect(last.get("ui_state_update")?.sidebar_width).toBe(292);
    await page.reload();
    await expect(nav).toBeVisible({ timeout: 20_000 });
    await expect.poll(() => width(nav)).toBe(292 + RAIL);
  } finally {
    await daemon.stop();
    await engine.stop();
  }
});

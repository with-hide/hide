import { expect, type Page } from "@playwright/test";
import { chord } from "./chords";
import type { HostKind } from "../src/host";

/**
 * Finds `pane`'s session by its pane ID in ⌘K and opens it beside the bot room (PRD desk-2-ui D-24).
 * A sidebar row's press opens the session's own tab (PRD Hide Bot 2 B22).
 */
export async function openBesideHideBot(page: Page, pane: string, host: HostKind = "browser"): Promise<void> {
  await page.keyboard.press(chord("search", host));
  const palette = page.locator('[data-palette="Search"]');
  await palette.locator("[data-palette-input]").fill(pane);
  await palette.locator(`[data-palette-row="agent:${pane}"]`).click();
  await expect(palette).toHaveCount(0);
  await expect(page.locator(`[data-desk-thread-panel="${pane}"]`)).toBeVisible();
}

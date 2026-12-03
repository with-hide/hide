import { expect, type Page } from "@playwright/test";
import { chord } from "./chords";
import type { HostKind } from "../src/host";

/**
 * Opens `pane`'s session beside Hide Bot, which is in front, through ⌘K: with the room in front the palette's empty
 * query lists the sessions, and a pick opens one beside the room (PRD desk-2-ui D-24). A sidebar row's press goes to the
 * session's own tab instead (PRD Hide Bot 2 B22).
 */
export async function openBesideHideBot(page: Page, pane: string, host: HostKind = "browser"): Promise<void> {
  await page.keyboard.press(chord("search", host));
  const palette = page.locator('[data-palette="Search"]');
  await palette.locator(`[data-palette-row="agent:${pane}"]`).click();
  await expect(palette).toHaveCount(0);
  await expect(page.locator(`[data-desk-thread-panel="${pane}"]`)).toBeVisible();
}

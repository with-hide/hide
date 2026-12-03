// The phone settings' steps a spec takes, on the screen that holds them since
// Settings › Mobile folded into Settings › Devices (UI_BEHAVIOR.md, Settings ›
// Devices' phones): the phone group and the QR window Add device › Phone opens.
import { expect, type Locator, type Page } from "@playwright/test";
import { chord } from "./chords";

/** Opens Settings on Devices and returns its phone group. */
export async function openPhoneGroup(page: Page): Promise<Locator> {
  await page.keyboard.press(chord("settings"));
  await page.locator('[data-settings-tab="devices"]').click();
  const group = page.locator('[data-mobile-tab="true"]');
  await expect(group).toBeVisible();
  return group;
}

/** Add device › Phone: the QR window, which asks for one code; returns the QR's address once the relay is up and it shows. */
export async function openPhoneQr(page: Page): Promise<string> {
  await page.locator('[data-device-add-open="true"]').click();
  await page.locator('[data-add-choice="phone"]').click();
  await expect(page.locator("[data-mobile-pair-dialog]")).toBeVisible();
  const qr = page.locator("[data-mobile-qr]");
  await expect(qr).toBeVisible();
  return (await qr.getAttribute("data-mobile-qr"))!;
}

/** Closes the QR window, which takes its code out of the page. */
export async function closePhoneQr(page: Page): Promise<void> {
  await closeLayer(page, page.locator("[data-mobile-pair-dialog]"));
}

/** ⋯ › Disconnect… on the phone named by `id`, or the only one, confirmed. */
export async function disconnectPhone(page: Page, id?: string): Promise<void> {
  await page.locator(id ? `[data-mobile-phone-menu="${id}"]` : "[data-mobile-phone-menu]").click();
  await page.locator("[data-mobile-revoke-menu]").click();
  await page.locator("[data-mobile-revoke]").click();
}

async function closeLayer(page: Page, layer: Locator): Promise<void> {
  await page.keyboard.press("Escape");
  await expect(layer).toHaveCount(0);
}

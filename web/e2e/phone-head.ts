import { expect, type Locator, type Page } from "@playwright/test";

/** Opens the sheet a press on the title of the conversation's page on view opens (`TalkHead`, `web/src/mobile/TalkHead.tsx`), where what the head leaves out stands. */
export async function openHead(phone: Page): Promise<Locator> {
  await phone.locator('[data-phone-page="top"] [data-phone-head-press]').click();
  const sheet = phone.locator('[data-phone-head-sheet][data-state="open"]');
  await expect(sheet).toBeVisible();
  return sheet;
}

/** Presses `row` of that sheet, which goes elsewhere, and waits until the sheet is out of sight. */
export async function pressHeadRow(phone: Page, row: string): Promise<void> {
  await (await openHead(phone)).locator(row).click();
  await expect(phone.locator("[data-phone-head-sheet]").filter({ visible: true })).toHaveCount(0);
}

/** 볼 것 of the agent on view. */
export const openLooks = (phone: Page): Promise<void> => pressHeadRow(phone, '[data-phone-view="looks"]');

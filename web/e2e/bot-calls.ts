// What the bot e2e specs ask the core and set in Settings as the operator does: a `desk_thread_call` and an
// `automation_call` answered to this window, and the interface language and theme.

import { expect, type Page } from "@playwright/test";
import type { Stack } from "./hide-bot-stack";
import { sendEvent } from "./wire";

export async function deskCall(stack: Pick<Stack, "page" | "daemon">, call: Record<string, unknown>): Promise<Record<string, unknown>> {
  const frame = await sendEvent(stack.page, stack.daemon, "desk_thread_call", { request_id: `e2e-${Date.now()}`, call }, "desk_thread_result");
  const answer = (frame?.payload ?? {}) as { ok?: boolean; value?: Record<string, unknown>; code?: string };
  if (!answer.ok || !answer.value) throw new Error(`the core refused ${JSON.stringify(call)}: ${answer.code}`);
  return answer.value;
}

export async function automationCall(stack: Pick<Stack, "page" | "daemon">, call: Record<string, unknown>): Promise<Record<string, unknown>> {
  const frame = await sendEvent(stack.page, stack.daemon, "automation_call", { request_id: `e2e-${Date.now()}`, call }, "automation_result");
  const answer = (frame?.payload ?? {}) as { ok?: boolean; value?: Record<string, unknown>; code?: string };
  if (!answer.ok || !answer.value) throw new Error(`the core refused ${JSON.stringify(call)}: ${answer.code}`);
  return answer.value;
}

/** Korean and `theme`, chosen in Settings › General as the operator does. */
export async function look(page: Page, theme: "light" | "dark"): Promise<void> {
  await page.locator("[data-open-settings]").click();
  await page.locator('[data-settings-tab="general"]').click();
  if ((await page.locator("html").getAttribute("lang")) !== "ko") {
    await page.locator("[data-interface-language]").click();
    await page.locator('[data-language-option="ko"]').click();
    await expect(page.locator("html")).toHaveAttribute("lang", "ko");
  }
  await page.locator(`[data-theme-option="${theme}"]`).click();
  await expect(page.locator("[data-theme-choice]")).toHaveAttribute("data-theme-choice", theme);
  await page.locator("[data-settings-close]").click();
}

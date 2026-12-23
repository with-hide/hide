// The shell's page under the policy hided serves it with (`SHELL_PAGE_POLICY`,
// hided/src/server.rs): anything the page tries that the policy refuses is a
// product fault, a file, picture or script the operator no longer gets, or a
// policy that forgot what the shell uses. Chromium reports each one on the
// page's console, so every flow that opens the shell listens for them.
import { expect, type BrowserContext, type Page } from "@playwright/test";

/** Chromium's words for a load, script or evaluation a page's policy refused. */
export const POLICY_REFUSAL = /violates the following Content Security Policy directive/i;

/** The shell itself, of this machine or of another one's screen; a page a browser display shows has its own policy. */
const SHELL = /^(?:http:\/\/127\.0\.0\.1:\d+\/(?:[?#]|$)|hide-remote:)/;

const listening = new WeakSet<Page | BrowserContext>();

/** Fails the running test for each thing the shell's policy refused in `source`, one page or every page of an app. */
export function failOnPolicyRefusal(source: Page | BrowserContext): void {
  if (listening.has(source)) return;
  listening.add(source);
  const hear = (message: { text: () => string; page: () => Page | null }) => {
    if (!POLICY_REFUSAL.test(message.text()) || !SHELL.test(message.page()?.url() ?? "")) return;
    expect.soft(message.text(), "the shell's page asked for something its policy refuses").toBe("");
  };
  // One listener for both kinds; Playwright types the event per kind.
  (source as BrowserContext).on("console", hear);
}

import type { Page } from "@playwright/test";

/**
 * Composes Korean text through the browser's input-method path into the
 * focused field, one syllable at a time, then commits it: each step is a
 * marked composition, as an input method shows it, and the last is committed.
 */
export async function composeKorean(page: Page, steps: string[][]): Promise<void> {
  const cdp = await page.context().newCDPSession(page);
  try {
    for (const syllable of steps) {
      for (const marked of syllable) await cdp.send("Input.imeSetComposition", { text: marked, selectionStart: marked.length, selectionEnd: marked.length });
      await cdp.send("Input.insertText", { text: syllable.at(-1) ?? "" });
    }
  } finally {
    await cdp.detach();
  }
}

/** Leaves Korean text composing in the focused field, as it is between two keys: `marked` is each marked text in turn, and nothing commits the last. */
export async function leaveKoreanComposing(page: Page, marked: string[]): Promise<void> {
  const cdp = await page.context().newCDPSession(page);
  try {
    for (const text of marked) await cdp.send("Input.imeSetComposition", { text, selectionStart: text.length, selectionEnd: text.length });
  } finally {
    await cdp.detach();
  }
}

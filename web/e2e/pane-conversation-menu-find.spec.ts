// mission-125 pane-menu-find: ⌘F's find bar is drawn inside the pane it
// searches, under its head over the terminal and under the turn row over its
// conversation, never across the tab; and a right-click over a pane's
// conversation opens the pane's own menu, the terminal's, without what goes to
// its program.
import { expect, test, type Locator, type Page } from "@playwright/test";
import { agentIn, sendKeys, withControl } from "./daemon-actions";
import { startFixture, type AgentFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { countSent, enterWorkspace } from "./wire";
import { chord } from "./chords";
import { afterCleanup } from "./worker-owned";

test.describe.configure({ timeout: 180_000 }); // wait-ok: two agent panes, a daemon and their sessions started and stopped whole
test.use({ actionTimeout: 15_000 });

type Split = { page: Page; daemon: Daemon; fixture: AgentFixture; panes: [string, string]; sent: Map<string, number> };

/** The fixture's split tab, both agents with history so ⌘F opens the bar rather than the agent's own search, and both sessions read. */
async function splitTab(page: Page, label: string, use: (split: Split) => Promise<void>): Promise<void> {
  await page.setViewportSize({ width: 1440, height: 900 });
  const fixture = await startFixture();
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(fixture, label);
    const panes = [fixture.panes[0]!, fixture.panes[1]!] as [string, string];
    const rows = Array.from({ length: 80 }, (_, index) => `row-${String(index + 1).padStart(3, "0")}`).join("\n");
    await withControl(daemon, async (control) => {
      for (const pane of panes) sendKeys(control, pane, `${rows}\n`);
      await control.until((rest) => panes.every((pane) => agentIn(rest, pane)?.session_id) || undefined, "both sessions known");
    });
    const sent = countSent(page);
    await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    for (const pane of panes) await expect.poll(() => page.evaluate((id) => window.__hideProbe?.paneText(id) ?? "", pane)).toContain("row-080");
    await use({ page, daemon, fixture, panes, sent });
  } catch (error) {
    throw afterCleanup(afterCleanup(error, () => daemon?.stop()), () => fixture.stop());
  }
  try { daemon?.stop(); } catch (error) { throw afterCleanup(error, () => fixture.stop()); }
  fixture.stop();
}

const view = (page: Page, pane: string) => page.locator(`[data-pane-view="${pane}"]`);

async function focusTerminal(page: Page, pane: string): Promise<void> {
  await view(page, pane).locator("[data-terminal-host]").click({ position: { x: 40, y: 60 } });
  await expect(view(page, pane)).toHaveAttribute("data-focused", "true");
}

/** The bar lies inside `inside` at its width, under `under`, and nothing of it reaches `outside`. */
async function barWithin(bar: Locator, inside: Locator, under: Locator, outside?: Locator): Promise<void> {
  const [box, pane, above] = [(await bar.boundingBox())!, (await inside.boundingBox())!, (await under.boundingBox())!];
  expect(box.x).toBeGreaterThanOrEqual(pane.x - 1);
  expect(box.x + box.width).toBeLessThanOrEqual(pane.x + pane.width + 1);
  expect(box.width).toBeGreaterThan(pane.width - 8);
  expect(box.y).toBeGreaterThanOrEqual(above.y + above.height - 1);
  expect(box.y + box.height).toBeLessThanOrEqual(pane.y + pane.height);
  if (outside) {
    const other = (await outside.boundingBox())!;
    expect(box.x + box.width <= other.x + 1 || box.x >= other.x + other.width - 1).toBe(true);
  }
  // The field gives way in a narrow pane; the count and the buttons stay whole inside it.
  for (const button of await bar.locator("button").all()) {
    const shown = (await button.boundingBox())!;
    expect(shown.x + shown.width).toBeLessThanOrEqual(pane.x + pane.width + 1);
    expect(shown.width).toBeGreaterThan(10);
  }
}

test("⌘F in a split tab draws the find bar inside the pane it searches, under its head, narrow and zoomed too", async ({ page }) => {
  await splitTab(page, "find-bar-in-pane", async ({ panes: [left, right] }) => {
    const bar = page.locator("[data-find-bar]");
    for (const [pane, other] of [[left, right], [right, left]] as const) {
      await focusTerminal(page, pane);
      await page.keyboard.press(chord("find_in_pane"));
      await expect(bar).toHaveAttribute("data-find-bar", pane);
      await expect(bar.locator("input")).toBeFocused();
      await barWithin(bar, view(page, pane), view(page, pane).locator("header"), view(page, other));
      await page.keyboard.press("Escape");
      await expect(bar).toHaveCount(0);
      await expect.poll(() => page.evaluate(() => document.activeElement?.closest("[data-pane-view]")?.getAttribute("data-pane-view") ?? null)).toBe(pane);
    }

    // A click on the other pane while the bar is open draws it there, empty, and leaves the keys with that pane.
    await focusTerminal(page, left);
    await page.keyboard.press(chord("find_in_pane"));
    await bar.locator("input").fill("row-01");
    await focusTerminal(page, right);
    await expect(bar).toHaveAttribute("data-find-bar", right);
    await expect(bar.locator("input")).toHaveValue("");
    await expect(bar.locator("input")).not.toBeFocused();
    await page.keyboard.press("Escape");
    await expect(bar).toHaveCount(0);

    // Zoomed: the bar stays the zoomed pane's.
    await view(page, left).locator("[data-terminal-host]").click({ button: "right", position: { x: 40, y: 60 } });
    await page.getByRole("menu").getByRole("menuitem", { name: /^Zoom terminal/ }).click();
    await expect(view(page, left).locator("[data-pane-zoom]")).toHaveAttribute("data-pane-zoom", "1");
    await focusTerminal(page, left);
    await page.keyboard.press(chord("find_in_pane"));
    await barWithin(bar, view(page, left), view(page, left).locator("header"));
    await page.keyboard.press("Escape");
    await view(page, left).locator('[data-pane-zoom="1"]').click();
    await expect(view(page, right)).toBeVisible();

    // Narrow: a window that leaves each pane a few hundred pixels.
    await page.setViewportSize({ width: 760, height: 900 });
    await focusTerminal(page, right);
    await page.keyboard.press(chord("find_in_pane"));
    await bar.locator("input").fill("row-0");
    await page.keyboard.press("Enter");
    await expect(bar.locator("[data-find-count]")).toHaveText(/^\d+\/\d+/);
    expect((await view(page, right).boundingBox())!.width).toBeLessThan(400);
    await barWithin(bar, view(page, right), view(page, right).locator("header"), view(page, left));
    await page.keyboard.press("Escape");
  });
});

test("over a pane's conversation, ⌘F draws the bar under its turn row inside that pane, and a right-click opens the pane's menu", async ({ page }) => {
  await splitTab(page, "conversation-menu", async ({ panes: [left, right], sent }) => {
    await page.context().grantPermissions(["clipboard-read", "clipboard-write"]);
    await view(page, left).locator(`[data-pane-conversation-toggle="${left}"]`).click();
    const cover = page.locator(`[data-pane-conversation="${left}"]`);
    await expect(cover).toContainText("Agent one 진행해줘");
    const bar = page.locator("[data-find-bar]");
    await page.keyboard.press(chord("find_in_pane"));
    await expect(bar).toHaveAttribute("data-find-bar", left);
    await expect(bar.locator("input")).toHaveAttribute("data-find-conversation", "true");
    await expect(bar.locator("input")).toBeFocused();
    // Inside the conversation, at the pane's width, under the head (and the turn row when one is drawn).
    expect(await bar.evaluate((element) => element.parentElement?.contains(document.querySelector("[data-pane-conversation]")) ?? false)).toBe(true);
    await barWithin(bar, view(page, left), view(page, left).locator("header"), view(page, right));
    await page.keyboard.press("Escape");
    await expect(bar).toHaveCount(0);
    await expect(cover.locator("[data-desk-composer-input]")).toBeFocused();

    // A right-click with no selection: Find and the terminal, the pane's layout and its items, nothing for the program.
    const words = cover.locator('[data-desk-thread-line="user"]').filter({ hasText: "Agent one 진행해줘" }).first();
    await focusTerminal(page, right);
    const sentKeys = sent.get("key") ?? 0;
    await words.click({ button: "right" });
    await expect(view(page, left)).toHaveAttribute("data-focused", "true");
    const menu = page.getByRole("menu");
    await expect(menu).toBeVisible();
    const labels = await menu.getByRole("menuitem").allInnerTexts();
    expect(labels.join("\n")).not.toMatch(/Paste|Select all|^Copy$/m);
    for (const label of ["Find", "View terminal", "Split right", "Copy name and ID"]) expect(labels.join("\n")).toContain(label);
    // Find from the menu opens this conversation's find.
    await menu.getByRole("menuitem", { name: /^Find/ }).click();
    await expect(bar).toHaveAttribute("data-find-bar", left);
    await expect(bar.locator("input")).toBeFocused();
    await page.keyboard.press("Escape");

    // Over a selection, Copy copies what ⌘C copies there, and the selection stays.
    await words.evaluate((element) => {
      const range = document.createRange();
      range.selectNodeContents(element.querySelector(".cm-content") ?? element);
      document.getSelection()?.removeAllRanges();
      document.getSelection()?.addRange(range);
    });
    await words.click({ button: "right" });
    await expect(menu.getByRole("menuitem", { name: /^Copy/ }).first()).toBeVisible();
    expect(await page.evaluate(() => document.getSelection()?.toString() ?? "")).toContain("Agent one 진행해줘");
    // The menu copies the selection the right-click found, even when the page's selection is gone by the time Copy is
    // pressed (a press or the menu's focus can collapse it).
    await page.evaluate(() => document.getSelection()?.removeAllRanges());
    await menu.getByRole("menuitem", { name: /^Copy/ }).first().click();
    await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toContain("Agent one 진행해줘");

    // 터미널로 보기 turns the pane back to its terminal; no key reached either program.
    await cover.locator(".cm-content").first().click({ button: "right" });
    await menu.getByRole("menuitem", { name: /^View terminal/ }).click();
    await expect(cover).toHaveCount(0);
    expect(sent.get("key") ?? 0).toBe(sentKeys);
  });
});


// A session pressed inside another opens as a tab of that one's desk (operator
// decision 2026-12-15): the child's own terminal moves there while its
// parent's pane stays on screen, what is typed there reaches the child, and
// nothing about it brings the child's own tab forward until ↗ does.
import { expect, test } from "@playwright/test";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { countSent, enterWorkspace, screenshot } from "./wire";

test.describe.configure({ timeout: 240_000 }); // wait-ok: an agent and the child it spawned start and report their sessions first

test("a child session opens beside its parent, takes the typing there, and goes to its own tab only by its ↗", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  const fixture = await startFixture({ family: true });
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(fixture, "session-beside");
    const [parent, child] = fixture.panes as [string, string];
    const last = new Map<string, Record<string, unknown>>();
    countSent(page, last);
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    const parentPane = page.locator(`[data-pane-view="${parent}"]`);
    const card = page.locator(`[data-session-card="${child}"]`);
    const tab = page.locator('[data-view-tab-bar] [role="tab"][data-tab-kind="card"]');
    const terminal = card.locator(`[data-terminal-host="${child}"]`);

    // From the children chip of the parent's head.
    await parentPane.locator(`[data-pane-tree="${parent}"]`).click();
    await page.locator(`[data-agent-child="${child}"]`).click();
    await expect(terminal).toBeVisible();
    await expect(terminal.locator("textarea")).toBeFocused();
    await expect(parentPane).toHaveAttribute("data-focused", "true");

    // The keys are the child's, in the View and after a click back into it, and no pane was chosen for them.
    last.delete("focus_pane");
    await terminal.click();
    await page.keyboard.type("a");
    await expect.poll(() => last.get("key")?.pane_id).toBe(child);
    expect(last.has("focus_pane")).toBe(false);
    await expect(parentPane).toHaveAttribute("data-focused", "true");

    // The list beside the desk stays the parent's, its child's line picked, and pressing the line keeps the one tab.
    const line = page.locator(`[data-thread-list-session="${child}"]`);
    await expect(page.locator("[data-pane-list-head]")).toHaveAttribute("data-pane-list-head", parent);
    await expect(line.locator('[aria-current="true"]')).toHaveCount(1);
    await line.locator('[data-slot="row-overlay-button"]').click();
    await expect(tab).toHaveCount(1);
    await screenshot(page, "session-beside");

    // Its conversation takes the terminal's place in the same tab, the box taking the keys, and gives it back.
    const toggle = card.locator(`[data-pane-conversation-toggle="${child}"]`);
    await toggle.click();
    await expect(card.locator(`[data-pane-conversation="${child}"] [data-desk-composer-input]`)).toBeFocused();
    await expect(parentPane).toHaveAttribute("data-focused", "true");
    await toggle.click();
    await expect(terminal.locator("textarea")).toBeFocused();
    expect(last.has("focus_pane")).toBe(false);

    // Focus mode keeps the parent at the left with the child's tab beside it.
    await page.locator("[data-desk-pair]").click();
    await expect(page.locator(`[data-pair-pane="${parent}"]`)).toBeVisible();
    await expect(terminal).toBeVisible();
    await screenshot(page, "session-beside-focus");

    // ↗ goes to the child's own tab, where its terminal is drawn; back on the parent the tab is as it was left.
    await card.locator("[data-session-card-own-tab]").click();
    await expect(card).toHaveCount(0);
    await expect(page.locator(`[data-pane-view="${child}"]`)).toHaveAttribute("data-focused", "true");
    await screenshot(page, "session-own-tab");
    await page.locator(`nav[data-sidebar] [data-agent-open="${parent}"]`).first().click();
    await expect(terminal).toBeVisible();

    // The tab's ✕ closes the View alone: the child runs on under its parent.
    await tab.hover();
    await tab.locator("button").click();
    await expect(card).toHaveCount(0);
    await expect(parentPane.locator(`[data-pane-tree="${parent}"]`)).toBeVisible();
  } finally {
    daemon?.stop();
    fixture.stop();
  }
});

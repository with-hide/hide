// mission-125 pane-menu-find in the desktop window: ⌘F's find bar stands inside
// the pane it searches in a split tab, over the terminal and over a
// conversation, and a right-click over a conversation opens the pane's menu.
// The captures are the window's own renderer (`captureElectronWindow`).
import { expect, type ElectronApplication, type Locator } from "@playwright/test";
import { chord } from "../../web/e2e/chords";
import { agentIn, sendKeys, withControl } from "../../web/e2e/daemon-actions";
import { enterWorkspace } from "../../web/e2e/wire";
import { fitWindow, launchShell, startStack, test } from "./fixture";
import { captureElectronWindow } from "./electron-window";
import { finishNative } from "./native-teardown";
import { withProbe, type Probe } from "./terminal-probe";

/** `bar` lies inside `pane` at its width, under its head, and clear of `other`. */
async function inside(bar: Locator, pane: Locator, other: Locator): Promise<void> {
  const [box, own, head, beside] = [(await bar.boundingBox())!, (await pane.boundingBox())!, (await pane.locator("header").boundingBox())!, (await other.boundingBox())!];
  expect(box.x).toBeGreaterThanOrEqual(own.x - 1);
  expect(box.x + box.width).toBeLessThanOrEqual(own.x + own.width + 1);
  expect(box.width).toBeGreaterThan(own.width - 8);
  expect(box.y).toBeGreaterThanOrEqual(head.y + head.height - 1);
  expect(box.x + box.width <= beside.x + 1 || box.x >= beside.x + beside.width - 1).toBe(true);
}

test("the find bar stands inside the pane it searches and a conversation's right-click opens the pane menu", async () => {
  const stack = await startStack("pane-find-bar");
  let app: ElectronApplication | undefined;
  const failures: unknown[] = [];
  try {
    const { fixture, run, daemon } = stack;
    const [left, right] = [fixture.panes[0]!, fixture.panes[1]!];
    // History in both panes, so ⌘F opens Hide's bar rather than the agent's own search.
    const rows = Array.from({ length: 60 }, (_, index) => `row-${String(index + 1).padStart(3, "0")}`).join("\n");
    await withControl(daemon, async (control) => {
      for (const pane of [left, right]) sendKeys(control, pane, `${rows}\n`);
      await control.until((rest) => [left, right].every((pane) => agentIn(rest, pane)?.session_id) || undefined, "both sessions known");
    });
    const opened = await launchShell(run.env); app = opened.app;
    const page = opened.page;
    await fitWindow(app, { width: 1440, height: 900 });
    await withProbe(page);
    await enterWorkspace(page, "fixture");
    const view = (pane: string) => page.locator(`[data-pane-view="${pane}"]`);
    for (const pane of [left, right]) await expect.poll(() => page.evaluate((id) => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneText(id), pane)).toContain("row-060");
    const facts = { panes: [left, right], state: run.env.HIDE_STATE_DIR, home: run.env.HOME };
    const bar = page.locator("[data-find-bar]");

    await view(left).locator("[data-terminal-host]").click({ position: { x: 40, y: 60 } });
    await expect(view(left)).toHaveAttribute("data-focused", "true");
    await page.keyboard.press(chord("find_in_pane", "electron"));
    await expect(bar).toBeVisible();
    await bar.locator("input").fill("row-05");
    await page.keyboard.press("Enter");
    await captureElectronWindow(app, "find-bar-terminal", facts);
    await inside(bar, view(left), view(right));
    await page.keyboard.press("Escape");

    await view(right).locator(`[data-pane-conversation-toggle="${right}"]`).click();
    const cover = page.locator(`[data-pane-conversation="${right}"]`);
    await expect(cover).toContainText("Agent two");
    await page.keyboard.press(chord("find_in_pane", "electron"));
    await expect(bar.locator("input")).toHaveAttribute("data-find-conversation", "true");
    await captureElectronWindow(app, "find-bar-conversation", facts);
    await inside(bar, view(right), view(left));
    await page.keyboard.press("Escape");

    await cover.locator('[data-desk-thread-line="user"]').first().click({ button: "right" });
    const menu = page.getByRole("menu");
    await expect(menu.getByRole("menuitem", { name: /^View terminal/ })).toBeVisible();
    await captureElectronWindow(app, "conversation-menu", facts);
    await page.keyboard.press("Escape");
    await expect(menu).toHaveCount(0);
  } catch (error) { failures.push(error); }
  await finishNative(failures, [["close the app", () => app?.close()], ["stop the stack", () => stack.stop()]]);
});

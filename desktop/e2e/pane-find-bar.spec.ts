// mission-125 pane-menu-find in the desktop window: ⌘F's find bar stands inside
// the pane it searches in a split tab, over the terminal and over a
// conversation, and a right-click over a conversation opens the pane's menu;
// the same on another computer's screen, two candidates paired on loopback.
// The captures are the window's own renderer (`captureElectronWindow`).
import { expect, type ElectronApplication, type Locator, type Page } from "@playwright/test";
import { chord } from "../../web/e2e/chords";
import { agentIn, sendKeys, withControl } from "../../web/e2e/daemon-actions";
import { enterWorkspace } from "../../web/e2e/wire";
import { pairCandidates } from "./device-lan-fixture";
import { connectHome, fitWindow, isolate, launch, launchShell, screenshot, shellPage, startStack, test, type Isolated, type Stack } from "./fixture";
import { captureElectronWindow } from "./electron-window";
import { finishNative } from "./native-teardown";
import { withProbe, type Probe } from "./terminal-probe";

/** Pairs by link on loopback only: a direct peer address and a relay no one answers. */
function onLoopback(run: Isolated, machine: string): void {
  run.env.HIDE_MACHINE_ID = machine;
  run.env.HIDE_PEER_DIRECT = "127.0.0.1:0";
}

/** Both fixture agents with history, so ⌘F opens Hide's bar rather than the agent's own search, and their sessions known. */
async function withHistory(stack: Stack): Promise<[string, string]> {
  const panes: [string, string] = [stack.fixture.panes[0]!, stack.fixture.panes[1]!];
  const rows = Array.from({ length: 60 }, (_, index) => `row-${String(index + 1).padStart(3, "0")}`).join("\n");
  await withControl(stack.daemon, async (control) => {
    for (const pane of panes) sendKeys(control, pane, `${rows}\n`);
    await control.until((rest) => panes.every((pane) => agentIn(rest, pane)?.session_id) || undefined, "both sessions known");
  });
  return panes;
}

/** `bar` lies inside `pane` at its width, under its head, and clear of `other`. */
async function inside(bar: Locator, pane: Locator, other: Locator): Promise<void> {
  const [box, own, head, beside] = [(await bar.boundingBox())!, (await pane.boundingBox())!, (await pane.locator("header").boundingBox())!, (await other.boundingBox())!];
  expect(box.x).toBeGreaterThanOrEqual(own.x - 1);
  expect(box.x + box.width).toBeLessThanOrEqual(own.x + own.width + 1);
  expect(box.width).toBeGreaterThan(own.width - 8);
  expect(box.y).toBeGreaterThanOrEqual(head.y + head.height - 1);
  expect(box.x + box.width <= beside.x + 1 || box.x >= beside.x + beside.width - 1).toBe(true);
}

/**
 * The terminal's bar in the left pane, the conversation's in the right, each closed by × with the keyboard back where
 * it searched, then the conversation's right-click menu; `capture` names each state for the window's capture.
 */
async function findAndMenu(page: Page, [left, right]: [string, string], capture: (name: string) => Promise<void>): Promise<void> {
  const view = (pane: string) => page.locator(`[data-pane-view="${pane}"]`);
  const bar = page.locator("[data-find-bar]");
  await view(left).locator("[data-terminal-host]").click({ position: { x: 40, y: 60 } });
  await expect(view(left)).toHaveAttribute("data-focused", "true");
  await page.keyboard.press(chord("find_in_pane", "electron"));
  await expect(bar).toHaveAttribute("data-find-bar", left);
  await bar.locator("input").fill("row-05");
  await page.keyboard.press("Enter");
  await capture("find-bar-terminal");
  await inside(bar, view(left), view(right));
  await bar.getByRole("button", { name: "Close find" }).click();
  await expect(bar).toHaveCount(0);
  await expect(view(left).locator("[data-terminal-host] textarea")).toBeFocused();

  await view(right).locator(`[data-pane-conversation-toggle="${right}"]`).click();
  const cover = page.locator(`[data-pane-conversation="${right}"]`);
  await expect(cover).toContainText("Agent two");
  await page.keyboard.press(chord("find_in_pane", "electron"));
  await expect(bar).toHaveAttribute("data-find-bar", right);
  await expect(bar.locator("input")).toHaveAttribute("data-find-conversation", "true");
  await capture("find-bar-conversation");
  await inside(bar, view(right), view(left));
  await bar.getByRole("button", { name: "Close find" }).click();
  await expect(bar).toHaveCount(0);
  await expect(cover.locator("[data-desk-composer-input]")).toBeFocused();

  await cover.locator('[data-desk-thread-line="user"]').first().click({ button: "right" });
  const menu = page.getByRole("menu");
  await expect(menu.getByRole("menuitem", { name: /^View terminal/ })).toBeVisible();
  await expect(menu.getByRole("menuitem", { name: /^Paste/ })).toHaveCount(0);
  await capture("conversation-menu");
  await page.keyboard.press("Escape");
  await expect(menu).toHaveCount(0);
}

test("the find bar stands inside the pane it searches and a conversation's right-click opens the pane menu", async () => {
  const stack = await startStack("pane-find-bar");
  let app: ElectronApplication | undefined;
  const failures: unknown[] = [];
  try {
    const panes = await withHistory(stack);
    const opened = await launchShell(stack.run.env); app = opened.app;
    const page = opened.page;
    await fitWindow(app, { width: 1440, height: 900 });
    await withProbe(page);
    await enterWorkspace(page, "fixture");
    for (const pane of panes) await expect.poll(() => page.evaluate((id) => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneText(id), pane)).toContain("row-060");
    const facts = { panes, state: stack.run.env.HIDE_STATE_DIR, home: stack.run.env.HOME };
    await findAndMenu(page, panes, (name) => captureElectronWindow(app!, name, facts));
  } catch (error) { failures.push(error); }
  await finishNative(failures, [["close the app", () => app?.close()], ["stop the stack", () => stack.stop()]]);
});

test("on another computer's screen the find bar stands inside that computer's pane and its conversation opens the same menu", async () => {
  test.setTimeout(180_000); // wait-ok: two candidates start, pair and load the host's screen
  const host = await startStack("find-host", { prepare: (_fixture, run) => onLoopback(run, "find-host") });
  const guest = isolate({}, "find-guest");
  onLoopback(guest, "find-guest");
  let app: ElectronApplication | undefined;
  const failures: unknown[] = [];
  try {
    const panes = await withHistory(host);
    await connectHome(guest);
    await pairCandidates(host.daemon, guest);
    ({ app } = await launch(guest.env));
    await fitWindow(app, { width: 1440, height: 900 });
    // The shell drawn, the paired machine listed, then connected, each on its
    // own wait (with-hide/hide#3434), as in remote-phones.spec.ts.
    const window = await shellPage(app);
    const tile = window.locator('[data-rail-tile="find-host"]');
    await expect(tile).toBeVisible();
    await expect(tile).toHaveAttribute("data-rail-connected", "true");
    await tile.click();
    await expect.poll(() => app!.context().pages().some((page) => page.url() === "hide-remote://find-host/")).toBe(true);
    const screen = app.context().pages().find((page) => page.url() === "hide-remote://find-host/")!;
    await enterWorkspace(screen, "fixture");
    for (const pane of panes) await expect(screen.locator(`[data-pane-view="${pane}"]`)).toBeVisible();
    const facts = { panes, host: host.run.env.HIDE_STATE_DIR, guest: guest.env.HIDE_STATE_DIR, screen: "hide-remote://find-host/" };
    // That screen is a page of its own in the window, so it is captured as that page.
    await findAndMenu(screen, panes, (name) => screenshot(screen, `device-${name}`));
    expect(facts.screen).toBe(screen.url());
  } catch (error) { failures.push(error); }
  await finishNative(failures, [["close the app", () => app?.close()], ["clean the guest", () => guest.cleanup()], ["stop the host", () => host.stop()]]);
});

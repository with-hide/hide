// Tabs, splits, zoom, closes, a closed tab given back and resizes (PRD
// engine-bundle-3-core-owns D-14, D-24, B37): each test starts its own
// checkout of two shell panes made through the daemon (`engine-fixture.ts`).

import { expect, test, type Page } from "@playwright/test";
import { chord, SYSTEM } from "./chords";
import { openLayout, startLayoutStack, type LayoutStack } from "./engine-fixture";
import { shownTab, corePaneFocus } from "./daemon-actions";
import { panePrompt, paneSizeCommand, type PaneShell } from "./pane-fixture";
import { countSent, screenshot } from "./wire";

test.describe.configure({ timeout: 90_000 });

type Open = { stack: LayoutStack; sent: Map<string, number> };

/** A stack, the page counting what it sends, open on the stack's checkout. */
async function startOpen(page: Page): Promise<Open> {
  await page.setViewportSize({ width: 1680, height: 900 });
  const stack = await startLayoutStack();
  try {
    const sent = countSent(page);
    await openLayout(page, stack);
    return { stack, sent };
  } catch (error) {
    stack.stop();
    throw error;
  }
}

const probePane = (page: Page) => page.evaluate(() => window.__hideProbe?.paneId() ?? null);
const paneText = (page: Page, pane: string) => page.evaluate((id) => window.__hideProbe?.paneText(id) ?? "", pane);
const paneIds = (page: Page) => page.locator("[data-pane-view]").evaluateAll((views) => views.map((view) => view.getAttribute("data-pane-view")!));

/** Puts the keyboard in `pane` and waits until the page and the core both hold it there. */
async function focusPane(page: Page, stack: LayoutStack, pane: string): Promise<void> {
  await page.locator(`[data-pane-view="${pane}"] .xterm-helper-textarea`).focus();
  await expect.poll(() => probePane(page)).toBe(pane);
  await stack.control.until((rest) => corePaneFocus(rest) === pane, `the core's focus on ${pane}`);
}

/**
 * The split chord on the second pane, or on `target`: a third pane running
 * the fixture shell, which the core focuses. Returns once it has its prompt
 * and the keyboard.
 */
async function splitShell(page: Page, { stack, sent }: Open, target = stack.panes[1]!): Promise<string> {
  await focusPane(page, stack, target);
  const before = await paneIds(page);
  await page.keyboard.press(chord("split_right"));
  await expect(page.locator("[data-pane-view]")).toHaveCount(3);
  await expect.poll(() => sent.get("create_pane")).toBe(1);
  const created = (await paneIds(page)).filter((id) => !before.includes(id));
  expect(created).toHaveLength(1);
  const shellPaneId = created[0]!;
  await expect.poll(() => probePane(page)).toBe(shellPaneId);
  await expect(page.locator(`[data-pane-view="${shellPaneId}"]`)).toHaveAttribute("data-transport", /connected|controlling|idle/, { timeout: 15_000 });
  await expect.poll(() => paneText(page, shellPaneId), { timeout: 15_000 }).toMatch(panePrompt(stack.server.shell));
  await focusPane(page, stack, shellPaneId);
  return shellPaneId;
}

/**
 * The size the pane's own program reads from its terminal, printed after
 * `marker`: `stty` in the Unix fixture shell, the console window PowerShell
 * reads directly or as a child of the Windows CMD pane.
 */
async function programSize(page: Page, pane: string, shell: PaneShell, marker: string): Promise<{ rows: number; cols: number }> {
  await page.keyboard.type(paneSizeCommand(shell, marker));
  await page.keyboard.press("Enter");
  // The probe's screen text pads each row with spaces to the grid's width.
  const pattern = new RegExp(`^${marker} (\\d+) (\\d+) *$`, "m");
  await expect.poll(() => paneText(page, pane), { timeout: 10_000 }).toMatch(pattern);
  const [, rows, cols] = pattern.exec(await paneText(page, pane))!;
  return { rows: Number(rows), cols: Number(cols) };
}

test("⌘D splits the focused pane, a divider drag moves the divider under the pointer, and ⌥⇧W closes the focused idle pane without a confirmation", { tag: "@platform" }, async ({ page }) => {
  const open = await startOpen(page);
  try {
    const { sent } = open;
    // Splitting the first pane nests the new split inside the first side: ((A|B)|C).
    await splitShell(page, open, open.stack.panes[0]!);
    await expect(page.locator("[data-split]")).toHaveCount(2);
    // Panes sit as rounded cards across a 6px gap with no 1px pane hairlines.
    await expect(page.locator("[data-pane-boundary]")).toHaveCount(0);
    await expect(page.locator("[data-pane-focus-outline]")).toHaveCount(0);
    const gap = await page.evaluate(() => Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--size-pane-gap")));
    const cardBoxes = await page.locator("[data-pane-view]").evaluateAll((els) =>
      els.map((el) => ({ rect: el.getBoundingClientRect(), radius: getComputedStyle(el).borderTopLeftRadius })),
    );
    expect(cardBoxes).toHaveLength(3);
    for (const card of cardBoxes) expect(Number.parseFloat(card.radius)).toBeGreaterThan(0);
    // Adjacent split cards sit `--size-pane-gap` apart horizontally with no hairline.
    const sortedX = [...cardBoxes].sort((a, b) => a.rect.left - b.rect.left);
    expect(Math.abs(sortedX[1]!.rect.left - sortedX[0]!.rect.right - gap)).toBeLessThan(2);
    expect(Math.abs(sortedX[2]!.rect.left - sortedX[1]!.rect.right - gap)).toBeLessThan(2);
    await screenshot(page, "layout-two-splits");

    // A drag of the divider between B and C sends one resize_pane on release
    // and lands that divider where the pointer let go; the one between A and
    // B keeps its share of the first side (issue 2346).
    const outer = page.locator("[data-split=right]").first();
    const inner = outer.locator("[data-split=right]");
    const divider = outer.locator("> [data-divider]");
    const box = (await divider.boundingBox())!;
    const columns = (split: typeof outer) => split.evaluate((el) => (el as HTMLElement).style.gridTemplateColumns);
    const innerBefore = await columns(inner);
    const release = box.x + box.width / 2 - 120;
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width / 2 - 60, box.y + box.height / 2, { steps: 6 });
    await expect(page.locator("[data-resize-guide]")).toHaveCount(1);
    await page.mouse.move(release, box.y + box.height / 2, { steps: 6 });
    await page.mouse.up();
    await expect(page.locator("[data-resize-guide]")).toHaveCount(0);
    await expect.poll(() => sent.get("resize_pane")).toBe(1);
    await expect
      .poll(async () => {
        const moved = (await divider.boundingBox())!;
        return Math.abs(moved.x + moved.width / 2 - release);
      }, { timeout: 10_000 })
      .toBeLessThan(3);
    expect(await columns(inner)).toBe(innerBefore);

    // ⌥⇧W closes the focused idle pane; the engine's new geometry redraws the
    // grid, and the closed pane's terminal is disposed, not parked (D-05).
    const closingPane = (await probePane(page))!;
    await page.keyboard.press(chord("close_pane"));
    await expect(page.locator("[data-pane-view]")).toHaveCount(2);
    await expect.poll(() => sent.get("close_pane")).toBe(1);
    await expect(page.locator("[data-confirm-close]")).toHaveCount(0);
    await expect.poll(() => page.evaluate(() => window.__hideProbe?.liveTerminals() ?? [])).not.toContain(closingPane);
  } finally {
    open.stack.stop();
  }
});

test("of three panes only the unfocused two are veiled, and zoom hides them behind a chip", { tag: "@platform" }, async ({ page }) => {
  const open = await startOpen(page);
  try {
    const { sent } = open;
    const shellPane = page.locator(`[data-pane-view="${await splitShell(page, open)}"]`);

    // Of three panes, the keyboard pane is unveiled and the other two wear the focus veil; no lime outline or 1px boundaries.
    await expect(page.locator("[data-pane-focus-outline]")).toHaveCount(0);
    await expect(page.locator("[data-pane-boundary]")).toHaveCount(0);
    await expect(page.locator('[data-pane-veil="false"]')).toHaveCount(1);
    await expect(page.locator('[data-pane-veil="true"]')).toHaveCount(2);
    await expect(shellPane.locator('[data-pane-veil="false"]')).toHaveCount(1);

    await page.keyboard.press(chord("toggle_zoom"));
    await expect(page.locator("[data-canvas]")).toHaveAttribute("data-zoomed", "true");
    await expect(page.locator("[data-pane-boundary]")).toHaveCount(0);
    await expect.poll(() => sent.get("toggle_zoom")).toBe(1);
    // ⇧⌘↩ on a pane is the tab's zoom, never focus mode, which only ⌘. turns on (D-65).
    await expect(page.locator("[data-pair-layer]")).toHaveCount(0);
    expect(sent.get("pair_view") ?? 0).toBe(0);
    // Zoom keeps the keyboard pane unveiled and names the two panes it hides.
    await expect(page.locator("[data-pane-zoom]")).toHaveAttribute("data-pane-zoom", "2");
    await expect(page.locator('[data-pane-veil="false"]')).toHaveCount(1);
    await expect(page.locator('[data-pane-veil="true"]')).toHaveCount(0);
    await expect(shellPane.locator('[data-pane-veil="false"]')).toHaveCount(1);
    await screenshot(page, "layout-zoom-chip");
    await page.locator("[data-pane-zoom]").click();
    await expect(page.locator("[data-canvas]")).toHaveAttribute("data-zoomed", "false");
    await expect(page.locator('[data-pane-veil="true"]')).toHaveCount(2);
    await expect.poll(() => sent.get("toggle_zoom")).toBe(2);
    await expect(page.locator('[data-pane-zoom]:not([data-pane-zoom="false"])')).toHaveCount(0);
  } finally {
    open.stack.stop();
  }
});

test("a right-click focuses its pane and opens the terminal menu, whose Zoom pane fills the canvas", { tag: "@platform" }, async ({ page }) => {
  const open = await startOpen(page);
  try {
    const { stack, sent } = open;
    const shellPaneId = await splitShell(page, open);
    const shellPane = page.locator(`[data-pane-view="${shellPaneId}"]`);
    const otherPane = stack.panes[0]!;

    // A right-click selects its pane, but the menu holds the keyboard until
    // it closes, so no canvas carries input emphasis (no pane veiled) while it is open.
    const otherView = page.locator(`[data-pane-view="${otherPane}"]`);
    await otherView.locator("[data-terminal-host]").click({ button: "right", position: { x: 40, y: 40 } });
    await expect(page.getByRole("menu")).toBeVisible();
    await expect(otherView).toHaveAttribute("data-focused", "true");
    await expect(page.locator('[data-pane-veil="true"]')).toHaveCount(0);
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu")).toHaveCount(0);
    await stack.control.until((rest) => corePaneFocus(rest) === otherPane, `the core's focus on ${otherPane}`);
    await expect(otherView.locator('[data-pane-veil="false"]')).toHaveCount(1);
    await expect(page.locator('[data-pane-veil="true"]')).toHaveCount(2);
    await focusPane(page, stack, shellPaneId);

    // A right-click in the terminal opens the editing, layout and pane menu.
    await shellPane.locator("[data-terminal-host]").click({ button: "right", position: { x: 40, y: 40 } });
    const menu = page.getByRole("menu");
    await expect(menu).toBeVisible();
    for (const item of ["Paste", "Select all", "Find", "Split right", "Split down", "Zoom terminal", "Copy name and ID"]) {
      await expect(menu.getByRole("menuitem", { name: item, exact: false }).first()).toBeVisible();
    }
    await expect(page.locator('[data-pane-veil="true"]')).toHaveCount(0);
    await screenshot(page, "layout-terminal-menu");
    await menu.getByRole("menuitem", { name: /^Zoom terminal/ }).click();
    await expect(page.locator("[data-canvas]")).toHaveAttribute("data-zoomed", "true");
    await expect.poll(() => sent.get("toggle_zoom")).toBe(1);
    // The zoomed pane card fills the canvas inside its outer pane gap, not just its own split cell.
    const gap = await page.evaluate(() => Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--size-pane-gap")) || 0);
    const canvasBox = (await page.locator("[data-canvas]").boundingBox())!;
    const zoomedBox = (await page.locator('[data-pane-view][data-focused="true"]').boundingBox())!;
    expect(Math.abs(zoomedBox.width - (canvasBox.width - gap * 2))).toBeLessThan(2);
    expect(Math.abs(zoomedBox.height - (canvasBox.height - gap * 2))).toBeLessThan(2);
    expect(Math.abs(zoomedBox.x - (canvasBox.x + gap))).toBeLessThan(2);
    await page.keyboard.press(chord("toggle_zoom"));
    await expect(page.locator("[data-canvas]")).toHaveAttribute("data-zoomed", "false");
    await expect(page.locator("[data-pane-view]")).toHaveCount(3);
  } finally {
    open.stack.stop();
  }
});

/** New tab from the second pane: returns the tab, once its shell has drawn its prompt in front. */
async function newTab(page: Page, { stack, sent }: Open): Promise<string> {
  await focusPane(page, stack, stack.panes[1]!);
  await page.keyboard.press(chord("new_tab"));
  await expect(page.locator("[data-tab]")).toHaveCount(2);
  await expect.poll(() => sent.get("agent_group.new_tab")).toBe(1);
  const tab = (await page.locator("[data-tab]").evaluateAll((tabs) => tabs.map((el) => el.getAttribute("data-tab")!))).find((id) => id !== stack.tab)!;
  await expect(page.locator("[data-canvas]")).toHaveAttribute("data-canvas", tab);
  await expect(page.locator("[data-pane-view]")).toHaveCount(1);
  const pane = (await paneIds(page))[0]!;
  await expect.poll(() => paneText(page, pane), { timeout: 15_000 }).toMatch(panePrompt(stack.server.shell));
  return tab;
}

test("New tab opens a terminal in front, a tab click switches back, and its close control closes it", { tag: "@platform" }, async ({ page }) => {
  const open = await startOpen(page);
  try {
    const { stack, sent } = open;
    const tab = await newTab(page, open);

    await page.locator(`[data-tab="${stack.tab}"]`).click();
    await expect(page.locator("[data-canvas]")).toHaveAttribute("data-canvas", stack.tab);
    await expect(page.locator("[data-pane-view]")).toHaveCount(2);
    await page.locator(`[data-tab="${tab}"]`).click();
    await expect(page.locator("[data-canvas]")).toHaveAttribute("data-canvas", tab);

    // The tab close control closes the visible tab (an idle pane needs no confirmation).
    await page.locator(`[data-tab="${tab}"] button`).click();
    await expect.poll(() => sent.get("close_tab")).toBe(1);
    await expect(page.locator("[data-tab]")).toHaveCount(1);
    await expect(page.locator(`[data-tab="${tab}"]`)).toHaveCount(0);
    await expect(page.locator("[data-canvas]")).toHaveAttribute("data-canvas", stack.tab);
    await expect(page.locator("[data-pane-view]")).toHaveCount(2);
  } finally {
    open.stack.stop();
  }
});

test("Reopen closed tab gives back the tab just closed with a working shell", { tag: "@platform" }, async ({ page }) => {
  const open = await startOpen(page);
  try {
    const { stack, sent } = open;
    const tab = await newTab(page, open);
    await page.locator(`[data-tab="${tab}"] button`).click();
    await expect(page.locator("[data-tab]")).toHaveCount(1);
    // Reopen does nothing until the core offers a close to reopen.
    await stack.control.until((rest) => (rest.recent_closed as { can_reopen?: boolean } | undefined)?.can_reopen === true, "a closed tab to reopen");
    await focusPane(page, stack, stack.panes[1]!);

    await page.keyboard.press(chord("reopen_closed_tab"));
    await expect.poll(() => sent.get("reopen_closed")).toBe(1);
    await expect(page.locator("[data-tab]")).toHaveCount(2);
    const reopened = (await page.locator("[data-tab]").evaluateAll((tabs) => tabs.map((el) => el.getAttribute("data-tab")!))).find((id) => id !== stack.tab)!;
    // The reopened tab takes the screen by itself.
    await expect(page.locator("[data-canvas]")).toHaveAttribute("data-canvas", reopened);
    await expect(page.locator("[data-pane-view]")).toHaveCount(1);
    const pane = (await paneIds(page))[0]!;
    await expect.poll(() => paneText(page, pane), { timeout: 15_000 }).toMatch(panePrompt(stack.server.shell));
    await focusPane(page, stack, pane);
    expect(await programSize(page, pane, stack.server.shell, "reopened")).toEqual(await page.evaluate((id) => window.__hideProbe!.paneGrid(id), pane));
  } finally {
    open.stack.stop();
  }
});

test("a narrower window reaches each pane's program as a narrower terminal", { tag: "@platform" }, async ({ page }) => {
  const open = await startOpen(page);
  try {
    const { stack } = open;
    const [left, right] = stack.panes as [string, string];
    const grid = (pane: string) => page.evaluate((id) => window.__hideProbe!.paneGrid(id), pane);
    await focusPane(page, stack, left);
    const wide = await programSize(page, left, stack.server.shell, "wide");
    expect(wide).toEqual(await grid(left));

    await page.setViewportSize({ width: 1200, height: 900 });
    await expect.poll(async () => (await grid(left))!.cols).toBeLessThan(wide.cols);
    await expect.poll(async () => (await grid(right))!.cols).toBeLessThan(wide.cols);
    // The engine sizes the program's terminal to the grid the screen drew.
    expect(await programSize(page, left, stack.server.shell, "narrow")).toEqual(await grid(left));
    await focusPane(page, stack, right);
    expect(await programSize(page, right, stack.server.shell, "narrow")).toEqual(await grid(right));
  } finally {
    open.stack.stop();
  }
});

test("directional chords keep terminal input inside the drawn tab and preserve zoom and sheets", { tag: "@platform" }, async ({ page }) => {
  const { stack, sent } = await startOpen(page);
  try {
    // Browser zoom produces independently rounded shared edges.
    await page.evaluate(() => { document.documentElement.style.zoom = "1.25"; });
    const [left, right] = stack.panes as [string, string];
    await focusPane(page, stack, right);
    await page.keyboard.press(chord("split_down"));
    await expect(page.locator("[data-pane-view]")).toHaveCount(3);
    const bottom = (await paneIds(page)).find((id) => id !== left && id !== right)!;
    await expect.poll(() => probePane(page)).toBe(bottom);
    for (const [command, destination] of [
      ["focus_pane_up", right], ["focus_pane_left", left],
      ["focus_pane_right", right], ["focus_pane_down", bottom],
    ] as const) {
      await page.keyboard.press(chord(command));
      await expect.poll(() => probePane(page)).toBe(destination);
      await stack.control.until((rest) => corePaneFocus(rest) === destination && shownTab(rest) === stack.tab || undefined, "focus in the original tab");
    }
    await page.keyboard.type("echo NAVIGATION_INPUT");
    await page.keyboard.press("Enter");
    await expect.poll(() => paneText(page, bottom)).toContain("NAVIGATION_INPUT");
    const focusEvents = sent.get("focus_pane") ?? 0;
    await page.keyboard.press(chord("focus_pane_down"));
    await page.keyboard.press(chord("focus_pane_right"));
    await page.keyboard.press(chord("toggle_zoom"));
    await expect(page.locator("[data-canvas][data-zoomed=true]")).toBeVisible();
    await page.keyboard.press(chord("focus_pane_left"));
    await page.keyboard.press(chord("toggle_zoom"));
    await expect(page.locator("[data-canvas][data-zoomed=false]")).toBeVisible();
    await page.keyboard.press(chord("shortcuts"));
    await expect(page.getByRole("dialog")).toBeVisible();
    await page.keyboard.press(chord("focus_pane_up"));
    await expect(page.getByRole("dialog")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toHaveCount(0);
    expect(sent.get("focus_pane") ?? 0).toBe(focusEvents);
    await expect.poll(() => probePane(page)).toBe(bottom);
    await page.locator("[data-open-settings]").click();
    const field = page.getByRole("textbox", { name: "Terminal font", exact: true });
    await field.fill("alpha beta");
    await field.press("End");
    await field.press(SYSTEM === "mac" ? "Alt+Shift+ArrowLeft" : "Control+Shift+ArrowLeft");
    expect(await field.evaluate((element: HTMLInputElement) => element.value.slice(element.selectionStart!, element.selectionEnd!))).toBe("beta");
  } finally {
    stack.stop();
  }
});

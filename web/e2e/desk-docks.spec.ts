import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { agentPane } from "./agent-pane";
import { fixtureExecutable } from "./platform-fixture";
import { runInPane } from "./daemon-actions";
import { startFixture, type AgentFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { chord } from "./chords";
import { quietFor } from "./wait";
import { countSent, enterWorkspace, screenshot, showExplorer, showTool, TREE } from "./wire";

// PRD lane-desk-pair-view D-50: the desk takes its place on the right and
// the tab's panes narrow beside it; a tool floats over the panes and moves
// none; a file opened while a tool floats floats with it, and settles when
// the tool closes; the file tree stands in the desk's list column, so it and
// what it opens stand with the desk (mission-152). Each test starts one stack
// of two panes side by side.

const screen = (page: Page) => page.locator("[data-workspace-screen]");
const railTool = (page: Page, tool: string) => page.locator(`[data-lane-tool="${tool}"]`);
const paneBox = async (page: Page, id: string) => (await page.locator(`[data-pane-view="${id}"]`).boundingBox())!;
const laneBox = async (page: Page) => (await page.locator("[data-lane-frame]").boundingBox())!;

type Stack = { page: Page; fixture: AgentFixture; daemon: Daemon; sent: Map<string, number> };

async function startStack(page: Page, name: string): Promise<Stack> {
  const fixture = await startFixture({ agents: false });
  const folder = path.join(fixture.root, "fixture");
  for (const file of ["a.md", "b.md"]) fs.writeFileSync(path.join(folder, file), `# ${file}\n`);
  const daemon = await startHided(fixture, name);
  const sent = countSent(page);
  await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
  await enterWorkspace(page, "fixture");
  for (const pane of fixture.panes) await expect(page.locator(`[data-pane-view="${pane}"]`)).toBeVisible();
  await quietFor(page, 500, "the first fit has landed");
  return { page, fixture, daemon, sent };
}

const resizes = (stack: Stack) => stack.sent.get("terminal_resize") ?? 0;

/** `hide file open <file>` run in `pane`, the operator's watched pane: it calls an open lane (desk_views B1). */
async function openFromPane(stack: Stack, pane: string, file: string): Promise<void> {
  const hide = path.resolve("..", "target", "debug", fixtureExecutable("hide"));
  const ran = await runInPane(stack.fixture, stack.daemon, pane, file, { env: { HIDE_STATE_DIR: stack.daemon.stateDir }, argv: [hide, "file", "open", file] });
  expect(ran.status, ran.stderr).toBe(0);
}

/** Both panes' widths, left then right. */
const widths = async (stack: Stack) => Promise.all(stack.fixture.panes.map(async (pane) => Math.round((await paneBox(stack.page, pane)).width)));

test("the desk takes its place on the right, both panes narrowing beside it once, its divider lands once, and ⌘E gives the width back (D-50) @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const stack = await startStack(page, "desk-docks-stand");
  try {
    const [left, right] = stack.fixture.panes;
    const full = await widths(stack);
    const hide = path.resolve("..", "target", "debug", fixtureExecutable("hide"));
    const ran = await runInPane(stack.fixture, stack.daemon, left, "a.md", { env: { HIDE_STATE_DIR: stack.daemon.stateDir }, argv: [hide, "file", "open", "a.md"] });
    expect(ran.status, ran.stderr).toBe(0);
    await expect(railTool(page, "documents")).toBeEnabled();
    const before = resizes(stack);

    await railTool(page, "documents").click();
    await expect(screen(page)).toHaveAttribute("data-lane-mode", "docked");
    await expect(screen(page)).toHaveAttribute("data-lane-view", "documents");
    // Nothing covers a pane: the right pane ends where the desk's divider begins.
    const lane = await laneBox(page);
    const rightPane = await paneBox(page, right);
    expect(rightPane.x + rightPane.width).toBeLessThanOrEqual(lane.x);
    const narrowed = await widths(stack);
    expect(narrowed[0]).toBeLessThan(full[0]!);
    expect(narrowed[1]).toBeLessThan(full[1]!);
    // Each terminal follows its drawn width with one resize.
    await expect.poll(() => resizes(stack)).toBe(before + 2);
    // The desk's way into pair view is ◧, the pane head's mark.
    await expect(page.locator("[data-desk-pair]")).toBeVisible();
    await expect(page.locator("[data-desk-pin]")).toHaveCount(0);
    await screenshot(page, "desk-docks-standing");

    // The divider drags a guide and lands once, narrowing the panes once more.
    const grip = page.locator('[data-lane-frame="docked"] [data-lane-divider="lane"]');
    const gripBox = (await grip.boundingBox())!;
    const dragged = resizes(stack);
    await page.mouse.move(gripBox.x + gripBox.width / 2, gripBox.y + 200);
    await page.mouse.down();
    await page.mouse.move(gripBox.x + gripBox.width / 2 - 120, gripBox.y + 200, { steps: 6 });
    await expect(page.locator("[data-lane-guide]")).toHaveCount(1);
    expect(resizes(stack)).toBe(dragged);
    await page.mouse.up();
    await expect.poll(async () => Math.round((await laneBox(page)).width - lane.width)).toBeGreaterThanOrEqual(119);
    await expect.poll(() => resizes(stack)).toBe(dragged + 2);
    const wider = await widths(stack);
    expect(wider[1]).toBeLessThan(narrowed[1]!);

    // ⌘E closes the desk and the panes take the body back.
    await page.locator(`[data-pane-view="${left}"]`).click();
    await page.keyboard.press(chord("toggle_lane"));
    await expect(screen(page)).toHaveAttribute("data-lane-mode", "closed");
    await expect.poll(() => widths(stack)).toEqual(full);
  } finally {
    stack.daemon.stop();
    stack.fixture.stop();
  }
});

test("a tool floats over the panes; a file opened while it floats floats with it, and settles beside the panes when Escape closes the tool; the file tree stands with the desk (D-50; mission-152) @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const stack = await startStack(page, "desk-docks-float");
  try {
    const [left, right] = stack.fixture.panes;
    const full = await widths(stack);
    const before = resizes(stack);

    await showTool(page, "project");
    await expect(screen(page)).toHaveAttribute("data-lane-mode", "overlay");
    // The floating tool moves no pane.
    expect(await widths(stack)).toEqual(full);

    await openFromPane(stack, left!, "a.md");
    await expect(page.locator("[data-editor-body] .cm-content")).toBeVisible();
    await expect(screen(page)).toHaveAttribute("data-lane-view", "documents");
    await expect(screen(page)).toHaveAttribute("data-lane-shows", "project");
    // The desk floats on the tool's left, the two one layer over the panes.
    await expect(screen(page)).toHaveAttribute("data-lane-mode", "overlay");
    const viewColumn = (await page.locator('[data-lane-column="view"]').boundingBox())!;
    const toolColumn = (await page.locator('[data-lane-column="tool"]').boundingBox())!;
    expect(viewColumn.x + viewColumn.width).toBeLessThanOrEqual(toolColumn.x);
    expect(await widths(stack)).toEqual(full);
    await quietFor(page, 300, "nothing resized while the desk floats");
    expect(resizes(stack)).toBe(before);
    await screenshot(page, "desk-docks-floating-with-tool");

    // Escape closes the tool; the desk settles and the panes narrow once.
    await page.locator('[data-lane-tool-close="project"]').focus();
    await page.keyboard.press("Escape");
    await expect(screen(page)).toHaveAttribute("data-lane-shows", "none");
    await expect(screen(page)).toHaveAttribute("data-lane-mode", "docked");
    const lane = await laneBox(page);
    const rightPane = await paneBox(page, right!);
    expect(rightPane.x + rightPane.width).toBeLessThanOrEqual(lane.x);
    await expect.poll(() => resizes(stack)).toBe(before + 2);
    await screenshot(page, "desk-docks-settled");

    // The file tree stands in the desk's list column, the desk keeping its width, so it moves no pane; a file it
    // opens moves nothing either (mission-152).
    const standing = await widths(stack);
    const deskWidth = Math.round(lane.width);
    await showExplorer(page);
    await expect(screen(page)).toHaveAttribute("data-lane-mode", "docked");
    expect(Math.round((await laneBox(page)).width)).toBe(deskWidth);
    await page.locator(`${TREE} [data-explorer-row$="/b.md"]`).click();
    await expect(page.locator('[data-view-tab-bar] [role="tab"][aria-selected="true"]')).toHaveAttribute("aria-label", /\/b\.md/);
    expect(await widths(stack)).toEqual(standing);
    expect(resizes(stack)).toBe(before + 2);

    // A tool opened beside the standing desk floats at the right edge with the
    // desk on its left, one layer, and moves no pane; a press on a pane closes
    // it and the desk takes its place again, its tree with it.
    await showTool(page, "project");
    await expect(screen(page)).toHaveAttribute("data-lane-mode", "docked");
    const desk = (await page.locator('[data-lane-column="view"]').boundingBox())!;
    const tool = (await page.locator('[data-lane-column="tool"]').boundingBox())!;
    expect(desk.x + desk.width).toBeLessThanOrEqual(tool.x);
    expect(await widths(stack)).toEqual(standing);
    await screenshot(page, "desk-docks-tool-beside-standing-desk");
    await page.locator(`[data-pane-view="${left}"]`).click();
    await expect(screen(page)).toHaveAttribute("data-lane-shows", "none");
    await expect(screen(page)).toHaveAttribute("data-lane-mode", "docked");
    await expect(page.locator(TREE)).toBeVisible();
    expect(await widths(stack)).toEqual(standing);
    expect(resizes(stack)).toBe(before + 2);
  } finally {
    stack.daemon.stop();
    stack.fixture.stop();
  }
});

test("a press outside the floating desk and tool lands on what was pressed before the desk takes its place (D-50) @platform", async ({ page }) => {
  test.setTimeout(120_000);
  // Wide enough that the left pane's zoom button stays outside the floating desk and tool (400 + 520).
  await page.setViewportSize({ width: 2400, height: 900 });
  const stack = await startStack(page, "desk-docks-press");
  try {
    const [left] = stack.fixture.panes;
    await showTool(page, "project");
    await openFromPane(stack, left!, "a.md");
    await expect(screen(page)).toHaveAttribute("data-lane-view", "documents");
    await expect(screen(page)).toHaveAttribute("data-lane-mode", "overlay");

    // The left pane's zoom button is outside the floating layer; while the
    // press is held the desk still floats, so the button stays under it.
    const zoom = page.locator(`[data-pane-view="${left}"] [data-pane-zoom="false"]`);
    const box = (await zoom.boundingBox())!;
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    await quietFor(page, 300, "a desk that stood on the press would have been drawn by now");
    await expect(screen(page)).toHaveAttribute("data-lane-mode", "overlay");
    await page.mouse.up();
    // The press zoomed the pane, then the tool closed and the desk stood.
    await expect(page.locator('[data-canvas][data-zoomed="true"]')).toHaveCount(1);
    await expect(screen(page)).toHaveAttribute("data-lane-shows", "none");
    await expect(screen(page)).toHaveAttribute("data-lane-mode", "docked");
  } finally {
    stack.daemon.stop();
    stack.fixture.stop();
  }
});

test("coming back to a Workspace whose desk stands fits each terminal to its narrowed width only, never to the whole body first (D-50) @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const stack = await startStack(page, "desk-docks-return");
  try {
    // The tree stands the desk with it, and a file it opens keeps it standing (mission-152).
    await showExplorer(page);
    await page.locator(`${TREE} [data-explorer-row$="/a.md"]`).click();
    await expect(screen(page)).toHaveAttribute("data-lane-view", "documents");
    await expect(screen(page)).toHaveAttribute("data-lane-mode", "docked");
    await quietFor(page, 500, "the panes narrowed beside the desk");
    const standing = await widths(stack);

    await page.locator("[data-sidebar-missions]").click();
    await expect(page.locator("[data-mission-screen-view]")).toBeVisible();
    await expect(screen(page)).toHaveCount(0);
    const before = resizes(stack);
    await page.locator("nav[data-sidebar] [data-project]").first().locator("[data-project-row], button[data-checkout]").first().click({ position: { x: 12, y: 8 } });
    await expect(screen(page)).toHaveAttribute("data-lane-mode", "docked");
    await expect.poll(() => widths(stack)).toEqual(standing);
    await quietFor(page, 500, "every terminal's fit has landed");
    // Pins the count: each terminal attaches again with one fit at its narrowed width.
    expect(resizes(stack)).toBe(before + stack.fixture.panes.length);
  } finally {
    stack.daemon.stop();
    stack.fixture.stop();
  }
});

test("the pane head's eye stands the desk with the View to look at, both panes in sight, and does not enter pair view (D-52) @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const stack = await startStack(page, "desk-docks-eye");
  try {
    const [left, right] = stack.fixture.panes;
    const agent = await agentPane(stack.fixture, stack.daemon.stateDir, left!);
    // With the keyboard in the other pane, the agent's open waits as a View to look at.
    await page.locator(`[data-pane-view="${right}"] .xterm-screen`).click();
    await expect(page.locator(`[data-pane-view="${right}"]`)).toHaveAttribute("data-focused", "true");
    const full = await widths(stack);
    const answer = await agent(["file", "open", "a.md"]);
    expect(answer.status, answer.out).toBe(0);
    const eye = page.locator(`[data-pane-view="${left}"] button[data-pane-status-mark="look"]`);
    await expect(eye).toBeVisible();

    await eye.click();
    await expect(screen(page)).toHaveAttribute("data-lane-mode", "docked");
    await expect(page.locator('[data-view-tab-bar] [role="tab"][aria-selected="true"]')).toHaveAttribute("aria-label", /\/a\.md/);
    // Both panes stay in sight, narrowed beside the desk.
    const lane = await laneBox(page);
    const rightPane = await paneBox(page, right!);
    expect(rightPane.x + rightPane.width).toBeLessThanOrEqual(lane.x);
    const narrowed = await widths(stack);
    expect(narrowed[0]).toBeLessThan(full[0]!);
    expect(narrowed[1]).toBeLessThan(full[1]!);
    await expect(page.locator("[data-pair-pane]")).toHaveCount(0);
  } finally {
    stack.daemon.stop();
    stack.fixture.stop();
  }
});

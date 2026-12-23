// A Hide Bot thread's list column (operator decision 2026-12-10, thread80 mockup ②, ③) on an isolated engine and
// hided, thread 1 holding the sessions it started (`hide-bot-stack.ts`): the column's box follows its edge live, holding the
// shell's drag mark, and the core stores its width once on release, by the sidebar's rule (operator decision 2026-12-12,
// mission-148, Hide Bot thread 105); past the floor it folds to the icon rail live, one line per group; a
// reload keeps the width and the fold; a double-click on the rail's edge unfolds it to the width it had, and so does a
// press on 작업's line. A View the thread's session opened and no one looked at wears the 볼 것 dot in the list's left
// column, where a session's state mark stands, and in the rail on the files mark's corner.
// Captures land in HIDE_E2E_SCREENSHOT_DIR.

import { expect, test, type Locator, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startRooms } from "./hide-bot-stack";
import { countSent, rest, screenshot } from "./wire";

const width = async (element: Locator) => Math.round((await element.boundingBox())!.width);

/** Presses on the edge's centre, moves by `dx` in steps, and returns the release. */
async function dragEdge(page: Page, edge: Locator, dx: number): Promise<() => Promise<void>> {
  const box = (await edge.boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx, y, { steps: 12 });
  return () => page.mouse.up();
}

/**
 * Thread 1's left open on an isolated engine and hided, its live session having opened a file as an agent does; the
 * desk_lane events counted from the start, and a way to open the left again after a reload.
 */
async function threadLeft(page: Page) {
  await page.setViewportSize({ width: 1440, height: 900 });
  const last = new Map<string, Record<string, unknown>>();
  const sent = countSent(page, last);
  const { engine, daemon, agent } = await startRooms(page, "hide-bot-list-column", true);
  const openLeft = async () => {
    // A press on the bot's tile while its room is in front leaves the room, so the tile is pressed only from outside it.
    if ((await page.locator("[data-desk-room]").count()) === 0) await page.locator('[data-sidebar-bot="hide"]').click();
    // The room comes back with thread 1 at its right once it stood there.
    if ((await page.locator('[data-hide-bot-thread="1"]').count()) === 0) await page.locator('[data-desk-line="1"] [data-desk-line-open]').click();
    const toggle = page.locator('[data-hide-bot-thread="1"] [data-desk-thread-toggle]');
    await toggle.click();
    await expect(toggle).toHaveAttribute("data-desk-thread-toggle", "open");
  };
  const stop = () => {
    daemon.stop();
    engine.stop();
  };
  try {
    // The live session opens a file as an agent does, while the operator is in Hide Bot's room.
    await page.locator('[data-sidebar-bot="hide"]').click();
    fs.writeFileSync(path.join(engine.root, "fixture", "install-check.md"), "# install check\n");
    const opened = await agent!(["file", "open", "install-check.md"]);
    expect(opened.status, opened.out).toBe(0);
    await openLeft();
  } catch (error) {
    stop();
    throw error;
  }
  const column = page.locator("[data-desk-tab-panel] [data-desk-tool-column='list']");
  await expect(column.locator("[data-thread-list-session]").first()).toBeVisible();
  const lands = (before: Map<string, number>) => (sent.get("desk_lane") ?? 0) - (before.get("desk_lane") ?? 0);
  return { column, edge: column.locator("[data-desk-list-edge]"), sent, last, lands, openLeft, stop };
}

test("a thread's list column follows its edge live and stores its width once on release, stopping at its floor (operator decisions 2026-12-10, 2026-12-12) @platform", async ({ page }) => {
  test.setTimeout(150_000);
  const { column, edge, sent, last, lands, stop } = await threadLeft(page);
  try {
    // What the left shows beside the column: the thread's desk, the View its session opened.
    const content = page.locator("[data-desk-tab-panel] [data-desk-left] > div").nth(1);
    // The 볼 것 dot stands in the left column a session's state mark stands in, and on no kind mark.
    await expect(column.locator("[data-thread-list-view] [data-thread-list-mark]")).toHaveAttribute("data-thread-list-mark", "look");
    await expect(column.locator("[data-thread-list] [data-corner-dot]")).toHaveCount(0);
    await rest(page);
    // Its first width is the floor, so what the left shows beside it takes the most (operator, 2026-12-11).
    expect(await width(column), "the first width is the floor").toBe(165);

    // Wider: the column follows the pointer and what the left shows follows it live, the shell's drag mark freezing any
    // page; the core stores the width on release.
    const contentBefore = (await content.boundingBox())!;
    let before = new Map(sent);
    const widen = await dragEdge(page, edge, 120);
    await expect(page.locator("html")).toHaveAttribute("data-view-drag", "col-resize");
    expect(await width(column)).toBe(285);
    expect((await content.boundingBox())!.x, "what the left shows moved with it").toBe(contentBefore.x + 120);
    expect(lands(before)).toBe(0);
    await widen();
    await expect(page.locator("html")).not.toHaveAttribute("data-view-drag", /.*/);
    await expect.poll(() => lands(before)).toBe(1);
    expect(last.get("desk_lane")).toEqual({ list_width: 285 });
    await expect.poll(() => width(column)).toBe(285);
    await rest(page);
    await screenshot(page, "list-column-wide");

    // Past the floor it stops there, at 165, narrower than the 285 it was fixed at.
    before = new Map(sent);
    const narrow = await dragEdge(page, edge, -170);
    expect(await width(column)).toBe(165);
    await narrow();
    await expect.poll(() => width(column)).toBe(165);
    expect(last.get("desk_lane")).toEqual({ list_width: 165 });
    expect(lands(before)).toBe(1);
    await rest(page);
    await screenshot(page, "list-column-narrow");
  } finally {
    stop();
  }
});

test("a thread's list column folds to its rail of one line per group past the floor, keeps it through a reload, unfolds on a double-click and from 작업's line, and folds and unfolds from its head (operator decisions 2026-12-10, 2026-12-12, 2026-12-19) @platform", async ({ page }) => {
  test.setTimeout(150_000);
  const { column, edge, sent, last, lands, openLeft, stop } = await threadLeft(page);
  try {
    await rest(page);
    // Past halfway to the rail the column is the rail at once, and the release stores the fold, keeping the width it
    // unfolds to.
    let before = new Map(sent);
    const fold = await dragEdge(page, edge, -100);
    await expect(column).toHaveAttribute("data-desk-list-column", "rail");
    expect(lands(before)).toBe(0);
    await fold();
    // The list rail is its own, 40 wide (operator, 2026-12-12, mission-148 mockup v2).
    await expect.poll(() => width(column)).toBe(40);
    expect(last.get("desk_lane")).toEqual({ list_folded: true });
    expect(lands(before)).toBe(1);
    // Each group is one line: 볼 것 with its count and its dot on the mark's corner, 작업 with its sessions' count.
    await expect(column.locator("[data-thread-list-rail-views] [data-mark]")).toHaveAttribute("data-mark", "look");
    await expect(column.locator("[data-thread-list-rail-views] [data-thread-list-rail-number]")).toHaveText("1");
    await expect(column.locator("[data-thread-list-rail-views] [data-corner-dot] [data-mark='look']")).toHaveCount(1);
    const work = column.locator("[data-thread-list-rail-work]");
    await expect(work).toHaveCount(1);
    const sessions = await work.getAttribute("data-thread-list-rail-work");
    await expect(work.locator("[data-thread-list-rail-number]")).toHaveText(sessions!);
    expect(await column.locator("[data-thread-list]").count(), "the list's words wait for it to unfold").toBe(0);
    // The line is named by its group's words, shown on hover.
    await work.hover();
    await expect(page.getByRole("tooltip")).toHaveText((await work.getAttribute("aria-label"))!);
    await screenshot(page, "list-column-rail");

    // A reload keeps the fold.
    await page.reload();
    await openLeft();
    await expect.poll(() => width(column)).toBe(40);
    await expect(column).toHaveAttribute("data-desk-list-column", "rail");

    // A double-click on the rail's edge unfolds it to the width it had.
    before = new Map(sent);
    await edge.dblclick();
    await expect.poll(() => width(column)).toBe(165);
    expect(last.get("desk_lane")).toEqual({ list_folded: false });
    expect(lands(before)).toBe(1);

    // Folded again, a press on 작업's line unfolds the column, where each session has its line.
    const again = await dragEdge(page, edge, -100);
    await again();
    await expect.poll(() => width(column)).toBe(40);
    before = new Map(sent);
    await work.click();
    await expect.poll(() => width(column)).toBe(165);
    expect(last.get("desk_lane")).toEqual({ list_folded: false });
    expect(lands(before)).toBe(1);
    await expect(column.locator("[data-thread-list-session]").first()).toBeVisible();

    // The head's fold beside its folder folds the column, and the unfold that stands in its place on the rail, the
    // folder under it, unfolds it (operator, 2026-12-19).
    before = new Map(sent);
    await column.locator("[data-desk-list-head='list'] [data-list-fold='fold']").click();
    await expect.poll(() => width(column)).toBe(40);
    expect(last.get("desk_lane")).toEqual({ list_folded: true });
    expect(lands(before)).toBe(1);
    await expect(column.locator("[data-list-head-files] [data-desk-list-files]")).toHaveCount(1);
    before = new Map(sent);
    await column.locator("[data-desk-list-head='rail'] [data-list-fold='unfold']").click();
    await expect.poll(() => width(column)).toBe(165);
    expect(last.get("desk_lane")).toEqual({ list_folded: false });
    expect(lands(before)).toBe(1);
  } finally {
    stop();
  }
});

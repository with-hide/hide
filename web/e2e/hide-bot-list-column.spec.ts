// A Hide Bot thread's list column (operator decision 2026-12-10, thread80 mockup ②, ③) on an isolated engine and
// hided, thread 1 holding the sessions it started (`hide-bot-stack.ts`): the column's edge moves a guide alone, holding the
// shell's drag mark, and lands its width once on release, by the sidebar's rule (operator decision 2026-12-12, mission-148);
// past the floor the guide stands at the rail's edge and the release folds it to the icon rail of the rows' marks; a reload keeps the width and the fold; opening a session from the rail leaves it folded; and
// a double-click on the rail's edge unfolds it to the width it had. A View the thread's session opened and no one looked
// at wears the 볼 것 dot in the list's left column, where a session's state mark stands, and in the rail the same.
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

test("a thread's list column drags its width, folds to its rail past the floor, keeps both through a reload and unfolds on a double-click (operator decision 2026-12-10) @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const last = new Map<string, Record<string, unknown>>();
  const sent = countSent(page, last);
  const { engine, daemon, agent } = await startRooms(page, "hide-bot-list-column", true);
  const openLeft = async () => {
    // A press on the bot's tile while its room is in front leaves the room, so the tile is pressed only from outside it.
    if ((await page.locator("[data-desk-room]").count()) === 0) await page.locator('[data-sidebar-bot="hide"]').click();
    // The room comes back with thread 1 at its right once it stood there.
    if ((await page.locator('[data-hide-bot-thread="1"]').count()) === 0) await page.locator('[data-desk-thread-open="1"]').click();
    const toggle = page.locator('[data-hide-bot-thread="1"] [data-desk-thread-toggle]');
    await toggle.click();
    await expect(toggle).toHaveAttribute("data-desk-thread-toggle", "open");
  };
  const lands = (before: Map<string, number>) => (sent.get("desk_lane") ?? 0) - (before.get("desk_lane") ?? 0);
  try {
    // The live session opens a file as an agent does, while the operator is in Hide Bot's room.
    await page.locator('[data-sidebar-bot="hide"]').click();
    fs.writeFileSync(path.join(engine.root, "fixture", "install-check.md"), "# install check\n");
    const opened = await agent!(["file", "open", "install-check.md"]);
    expect(opened.status, opened.out).toBe(0);
    await openLeft();
    const column = page.locator("[data-desk-tab-panel] [data-desk-tool-column='list']");
    const guide = async () => Number(await column.locator("[data-column-guide]").getAttribute("data-column-guide"));
    const edge = column.locator("[data-desk-list-edge]");
    // What the left shows beside the column: the thread's desk, the View its session opened.
    const content = page.locator("[data-desk-tab-panel] [data-desk-left] > div").nth(1);
    await expect(column.locator("[data-thread-list-session]").first()).toBeVisible();
    // The 볼 것 dot stands in the left column a session's state mark stands in, and on no kind mark.
    await expect(column.locator("[data-thread-list-view] [data-thread-list-mark]")).toHaveAttribute("data-thread-list-mark", "look");
    await expect(column.locator("[data-thread-list] [data-corner-dot]")).toHaveCount(0);
    await rest(page);
    // Its first width is the floor, so what the left shows beside it takes the most (operator, 2026-12-11).
    expect(await width(column), "the first width is the floor").toBe(165);

    // Wider: a guide alone follows the pointer, the shell's drag mark freezing any page, and the column and what the
    // left shows take the width on release.
    const contentBefore = await content.boundingBox();
    let before = new Map(sent);
    const widen = await dragEdge(page, edge, 120);
    expect(await guide()).toBe(285);
    await expect(page.locator("html")).toHaveAttribute("data-view-drag", "col-resize");
    expect(await width(column)).toBe(165);
    expect(await content.boundingBox()).toEqual(contentBefore);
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
    expect(await guide()).toBe(165);
    expect(await width(column), "the column waits for the release").toBe(285);
    await narrow();
    await expect.poll(() => width(column)).toBe(165);
    expect(last.get("desk_lane")).toEqual({ list_width: 165 });
    expect(lands(before)).toBe(1);
    await rest(page);
    await screenshot(page, "list-column-narrow");

    // Past halfway to the rail the guide stands at the rail's edge, and the release folds the column to the rail of the
    // rows' marks, keeping the width it unfolds to.
    before = new Map(sent);
    const fold = await dragEdge(page, edge, -100);
    expect(await guide()).toBe(48);
    await expect(column).toHaveAttribute("data-desk-list-column", "list");
    await fold();
    await expect(column).toHaveAttribute("data-desk-list-column", "rail");
    await expect.poll(() => width(column)).toBe(48);
    expect(last.get("desk_lane")).toEqual({ list_folded: true });
    expect(lands(before)).toBe(1);
    const items = column.locator("[data-thread-list-rail-session]");
    await expect(items.first()).toBeVisible();
    await expect(column.locator("[data-thread-list-rail-views] [data-mark]")).toHaveAttribute("data-mark", "look");
    // 볼 것's count stands beside its mark, the dot on the mark's corner.
    await expect(column.locator("[data-thread-list-rail-views] [data-thread-list-rail-number]")).toHaveText("1");
    await expect(column.locator("[data-thread-list-rail-views] [data-corner-dot] [data-mark='look']")).toHaveCount(1);
    expect(await column.locator("[data-thread-list]").count(), "the list's words wait for it to unfold").toBe(0);
    // Each item is named by its row's words, shown on hover.
    await items.last().hover();
    await expect(page.getByRole("tooltip")).toHaveText((await items.last().getAttribute("aria-label"))!);
    await screenshot(page, "list-column-rail");

    // A reload keeps both.
    await page.reload();
    await openLeft();
    await expect.poll(() => width(column)).toBe(48);
    await expect(column).toHaveAttribute("data-desk-list-column", "rail");

    // Opening a session from the rail leaves the column folded.
    await items.last().click();
    await expect(page.locator("[data-desk-tab-panel] [data-desk-left-session]")).toBeVisible();
    await expect(items.last()).toHaveAttribute("aria-current", "true");
    expect(await width(column)).toBe(48);
    await rest(page);
    await screenshot(page, "list-column-rail-session");

    // A double-click on the rail's edge unfolds it to the width it had.
    before = new Map(sent);
    await edge.dblclick();
    await expect.poll(() => width(column)).toBe(165);
    expect(last.get("desk_lane")).toEqual({ list_folded: false });
    expect(lands(before)).toBe(1);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { deskCall } from "./bot-calls";
import { chord } from "./chords";
import { startRooms } from "./hide-bot-stack";
import { enterWorkspace, screenshot } from "./wire";

// Each Hide Bot thread has its own desk (operator decision 2026-12-04), on an
// isolated engine and hided with two threads written into the stack's state:
// a file the operator opens in one thread stands on that thread's desk only,
// and moving to another thread and back finds each desk as it was left,
// folded or shown. Only a live core and window together show that the
// window's thread reaches the core and the desk the core puts in front comes
// back for that thread. Closing a desk's last tab folds a left the file
// opened, while one ⌘E opened stays on the thread's list with nothing in it
// (operator, thread #94, 2026-12-11).

async function openFile(page: Page, name: string) {
  await page.keyboard.press(chord("open_file"));
  const palette = page.locator('[data-palette="Open file"]');
  await palette.locator("[data-palette-input]").fill(name);
  await expect(palette.locator("[data-palette-row]")).toHaveCount(1);
  await page.keyboard.press("Enter");
  await expect(palette).toHaveCount(0);
}

// Only the window and daemon together can prove that the palette, the room change and the keyboard all use the same
// desk before either bot has a conversation row. Restart the daemon after both tabs have reached its private store.
test("two bots keep separate files before the first message, including after restart @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const stack = await startRooms(page, "unspoken-room-desks", false);
  try {
    expect(await deskCall(stack, { bot_create: { name: "Notes", agent: "claude" } })).toEqual({ bot: "b1" });
    const tabs = page.locator('[data-desk-tab-panel] [role="tab"]');
    const rooms = [["b1", "beta-notes"], ["hide", "alpha-notes"]] as const;
    for (const [, name] of rooms) fs.writeFileSync(path.join(stack.engine.root, "fixture", `${name}.md`), name);
    for (const [bot, name] of rooms) {
      await page.locator(`[data-sidebar-bot="${bot}"]`).click();
      await openFile(page, name);
      await expect(tabs).toHaveCount(1);
      await expect(tabs).toContainText(`${name}.md`);
      await page.keyboard.press(chord("toggle_lane"));
      await expect(tabs).toHaveCount(0);
    }
    const store = path.join(stack.daemon.stateDir, "desk", "desk.json");
    await expect.poll(() => JSON.parse(fs.readFileSync(store, "utf8")).thread_views?.length).toBe(2);
    stack.daemon = await stack.daemon.restart();
    await page.goto("about:blank");
    const frames: string[] = [];
    page.on("websocket", (ws) => ws.on("framereceived", (frame) => frames.push(String(frame.payload))));
    await page.goto(`${stack.daemon.origin}/?probe=1#token=${stack.daemon.token}`);
    await enterWorkspace(page, "fixture");
    for (const [bot, name] of rooms) {
      const number = 2 ** 52 + (bot === "hide" ? 0 : 1);
      const since = frames.length;
      await page.locator(`[data-sidebar-bot="${bot}"]`).click();
      await expect.poll(() => frames.slice(since).some((frame) => frame.includes(`"path":"hide:desk/thread/${number}"`))).toBe(true);
      await page.keyboard.press(chord("toggle_lane"));
      await expect(tabs).toHaveCount(1);
      await expect(tabs).toContainText(`${name}.md`);
      await page.keyboard.press(chord("toggle_lane"));
      await expect(tabs).toHaveCount(0);
    }
  } finally {
    stack.daemon.stop();
    stack.engine.stop();
  }
});

test("each thread keeps its own desk: a file opened in one stands only on its desk, and coming back finds it folded as it was left (operator decision 2026-12-04) @platform", async ({ page }) => {
  // Before the first press the stack starts an engine, two stand-in agents and hided twice (the restart that writes the
  // two threads into its state): about 5 s here, and the budget hide-bot-rooms.spec.ts gives the same stack on a loaded
  // runner; every step after it waits for a state with the default expect timeout.
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  // What the core sends the window, to wait for the desk it puts in front when the window moves to a thread.
  const frames: string[] = [];
  page.on("websocket", (ws) => ws.on("framereceived", (frame) => frames.push(String(frame.payload))));
  const { engine, daemon } = await startRooms(page, "hide-bot-thread-desks", true, true);
  try {
    const folder = path.join(engine.root, "fixture");
    fs.writeFileSync(path.join(folder, "alpha-notes.md"), "# alpha\n");
    fs.writeFileSync(path.join(folder, "beta-notes.md"), "# beta\n");
    const panel = page.locator("[data-desk-tab-panel]");
    const tabs = panel.locator('[role="tab"]');
    /** Opens thread `number` and waits for the core to put its desk in front. */
    const toThread = async (number: number) => {
      const since = frames.length;
      await page.locator(`[data-desk-line="${number}"] [data-desk-line-open]`).click();
      await expect(page.locator(`[data-hide-bot-thread="${number}"]`)).toBeVisible();
      await expect.poll(() => frames.slice(since).some((frame) => frame.includes(`"path":"hide:desk/thread/${number}"`))).toBe(true);
    };

    await page.locator('[data-sidebar-bot="hide"]').click();
    await toThread(1);
    await openFile(page, "alpha-notes");
    await expect(tabs).toHaveCount(1);
    await expect(tabs).toContainText("alpha-notes.md");
    // ⌘E folds thread 1's desk with its tab kept.
    await page.keyboard.press(chord("toggle_lane"));
    await expect(panel).toHaveCount(0);

    // Thread 2's desk is its own: what it opens stands there alone, and thread 1's tab is not among them.
    await toThread(2);
    await expect(panel).toHaveCount(0);
    await openFile(page, "beta-notes");
    await expect(tabs).toHaveCount(1);
    await expect(tabs).toContainText("beta-notes.md");
    await screenshot(page, "hide-bot-thread-desk-2");
    // Its last tab closing folds the left the file opened: the core's desk of thread 2 holds no tab now.
    await page.keyboard.press(chord("close_tab"));
    await expect(panel).toHaveCount(0);

    // Back in thread 1, its desk is folded, as it was left, and holds its own tab only; ⌘E shows it.
    await toThread(1);
    await expect(panel).toHaveCount(0);
    await page.keyboard.press(chord("toggle_lane"));
    await expect(tabs).toHaveCount(1);
    await expect(tabs).toContainText("alpha-notes.md");
    await screenshot(page, "hide-bot-thread-desk-1");
    // Opened by ⌘E, the left stays once its last tab closes, an empty desk beside the thread's list.
    await page.keyboard.press(chord("close_tab"));
    await expect(tabs).toHaveCount(0);
    await expect(panel.locator("[data-desk-panel-empty]")).toBeVisible();
    await expect(page.locator('[data-hide-bot-thread="1"] [data-desk-thread-toggle]')).toHaveAttribute("data-desk-thread-toggle", "open");
    // Scenario S13 (mission-168): the left opened while the 스레드 tab holds the keyboard (pressed, then ⌘E or a chip that
    // takes none), another panel tab pressed comes in front and folds the left; the keyboard going back to the 스레드 tab
    // as the left folds selects no tab, so neither the thread nor its left comes back over it. 스레드 brings both back.
    const left = page.locator("[data-desk-thread-left]");
    const front = page.locator("[data-room-panel]");
    // 스레드 pressed while it is in front would go back to its list, so each round comes to it from another tab.
    await page.locator('[data-room-panel-tab="files"]').click();
    for (const other of ["overview", "files", "automations"]) {
      await page.locator('[data-room-panel-tab="threads"]').click();
      await expect(left).toHaveCount(1);
      await page.keyboard.press(chord("toggle_lane"));
      await expect(left).toHaveCount(0);
      await page.keyboard.press(chord("toggle_lane"));
      await expect(left).toHaveCount(1);
      // 자동화 by the keyboard: the arrow lands on it picking nothing, Enter opens it and the keyboard stays there.
      const tab = page.locator(`[data-room-panel-tab="${other}"]`);
      if (other === "automations") {
        await page.locator('[data-room-panel-tab="files"]').focus();
        await page.keyboard.press("ArrowRight");
        await expect(tab).toBeFocused();
        await expect(front).toHaveAttribute("data-room-panel", "threads");
        await page.keyboard.press("Enter");
      } else {
        await tab.click();
      }
      await expect(front).toHaveAttribute("data-room-panel", other);
      await expect(left).toHaveCount(0);
      await expect(tab).toBeFocused();
    }
    await page.locator('[data-room-panel-tab="threads"]').click();
    await expect(left).toHaveCount(1);

    // With no thread at the right the room's desk is the bot's conversation's, its own too: a file opened there stands on
    // it alone, and ⌘E folds and shows it (Q-11). The stack's bot has a conversation the threads were started from.
    const closedAt = frames.length;
    await page.locator('[data-hide-bot-thread="1"] [data-desk-thread-back]').click();
    await expect(page.locator("[data-hide-bot-thread]")).toHaveCount(0);
    const conversation = `"path":"hide:desk/thread/${2 ** 52}"`;
    await expect.poll(() => frames.slice(closedAt).some((frame) => frame.includes(conversation))).toBe(true);
    await openFile(page, "beta-notes");
    await expect(tabs).toHaveCount(1);
    await expect(tabs).toContainText("beta-notes.md");
    await page.keyboard.press(chord("toggle_lane"));
    await expect(panel).toHaveCount(0);
    await page.keyboard.press(chord("toggle_lane"));
    await expect(tabs).toContainText("beta-notes.md");
    await screenshot(page, "hide-bot-conversation-desk");
    // Folded, since it lies over the threads' lines; thread 2's desk holds nothing of it.
    await page.keyboard.press(chord("toggle_lane"));
    await expect(panel).toHaveCount(0);
    await toThread(2);
    await page.keyboard.press(chord("toggle_lane"));
    await expect(panel.locator("[data-desk-panel-empty]")).toBeVisible();
    await expect(tabs).toHaveCount(0);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

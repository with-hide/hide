// Bot contract B19 and B20, mission-168 T1, on a real engine and hided: what goes on now stands at 개요's top, and the
// 스레드 tab lists every thread in 진행 중 and 끝남 by when it last moved, 50 at a time, and finds one by its title, by its
// number and by words written deep in a thread no window holds; ‹ comes back to the list as it was left. No bot runs: the threads are written into the stack's state before it starts, as the core
// keeps them. What only the running core and its files can show is here; the list's own rules are its unit test's.
import { expect, test, type Page } from "@playwright/test";
import { startRooms, threadOf, type ThreadFiles } from "./hide-bot-stack";
import { screenshot } from "./wire";

/** Past two pages, and past the fifty rows the window is sent. */
const THREADS = 120;
const APP = { id: "w-studio", label: "video-studio" };

/** Thread `n` last moved `THREADS - n` hours ago, but the first one opened, which moved just now and waits to be read; every third one worked in the project. */
function files(now: number): ThreadFiles {
  const made = Array.from({ length: THREADS }, (_, at) => {
    const number = at + 1;
    const one = threadOf(number, number === 1 ? "가장 먼저 연 일" : `글 ${number}`, number === 40 ? "첫 줄은 다른 말이에요.\n지난 썸네일은 글자가 작았어요." : `답 ${number}`, [], []);
    const moved = number === 1 ? now - 60_000 : now - (THREADS - at) * 60 * 60 * 1000;
    Object.assign(one.line as object, { at_ms: moved - 60_000, last_at_ms: moved, last_reply_at_ms: moved, seen: number === 1 ? 0 : 2, projects: number % 3 === 0 ? [APP] : [] });
    return one;
  });
  return { index: JSON.stringify({ schema_version: 1, next_number: THREADS + 1, lines: made.map((one) => one.line) }), bodies: made.map((one) => JSON.stringify(one.body)) };
}

const rows = (page: Page) => page.locator("[data-desk-threads-list] [data-desk-thread-row]");
const numbers = (page: Page) => rows(page).evaluateAll((all) => all.map((one) => Number((one as HTMLElement).dataset.deskThreadRow)));

test("개요 lists what goes on now, and the 스레드 tab reads every thread by when it last moved, finds one by words deep in it and keeps one project's @platform", async ({ page }) => {
  test.setTimeout(150_000); // wait-ok: an engine and a daemon started twice, the second on 120 written threads, then eight reads of them and a search over every file
  await page.setViewportSize({ width: 1440, height: 900 });
  const { engine, daemon } = await startRooms(page, "bot-all-threads", false, false, files(Date.now()));
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    const reads = page.locator('[data-desk-now-group="done"]');
    await expect(reads.locator("[data-desk-thread-row]")).toHaveAttribute("data-desk-thread-row", "1");
    await expect(reads.locator("[data-desk-thread-row-title]")).toHaveText("가장 먼저 연 일");
    const tab = page.locator('[data-room-panel-tab="threads"]');
    await expect(tab).toHaveText(`Threads${THREADS}`);
    await screenshot(page, "bot-overview-now");

    // Thread 1, the oldest by number and the one to read, leads 진행 중; the rest stand in 끝남, read 50 at a time.
    await tab.click();
    await expect(rows(page)).toHaveCount(51);
    const over = Array.from({ length: THREADS - 1 }, (_, at) => THREADS - at);
    expect(await numbers(page)).toEqual([1, ...over.slice(0, 50)]);
    const counts = () => page.locator("[data-desk-threads-group] [data-desk-glance-group-count]").evaluateAll((all) => all.map((one) => Number(one.textContent)));
    // The core counts each group before every page was read.
    expect(await counts()).toEqual([1, THREADS - 1]);
    await screenshot(page, "bot-all-threads");
    const list = page.locator("[data-desk-glance-page-scroll]");
    for (const count of [101, THREADS]) {
      await list.hover();
      await page.mouse.wheel(0, 100_000);
      await expect(rows(page)).toHaveCount(count);
    }
    expect(await numbers(page)).toEqual([1, ...over]);
    expect(await counts()).toEqual([1, THREADS - 1]);

    // Words in a reply of a thread on disk alone: its line stands under the title, lit, and the press opens it there.
    const field = page.locator("[data-desk-threads-find]");
    await field.fill("썸네일은");
    await expect(rows(page)).toHaveCount(1);
    const found = rows(page).locator('[data-desk-thread-row-words="found"]');
    await expect(found).toHaveText("지난 썸네일은 글자가 작았어요.");
    await expect(found.locator("[data-markdown-lit]")).toHaveText("썸네일은");
    await screenshot(page, "bot-all-threads-found");
    await rows(page).click();
    await expect(page.locator('[data-hide-bot-thread="40"]').getByText("지난 썸네일은 글자가 작았어요.")).toBeInViewport();

    // ‹ gives the list back with its words.
    await page.locator("[data-desk-thread-back]").click();
    await expect(field).toHaveValue("썸네일은");
    await expect(rows(page)).toHaveCount(1);
    await field.fill("#40");
    await expect.poll(() => numbers(page)).toEqual([40]);
    await field.fill("가장 먼저");
    await expect.poll(() => numbers(page)).toEqual([1]);
    await field.fill("없는 말");
    await expect(page.locator('[data-desk-threads-empty="find"]')).toBeVisible();
    await page.locator("[data-desk-threads-clear]").click();
    await expect(rows(page)).toHaveCount(51);
    await expect(field).toBeFocused();

    await page.locator("[data-desk-threads-filter]").click();
    await page.locator('[data-desk-threads-project="w-studio"]').click();
    await expect(rows(page)).toHaveCount(THREADS / 3);
    expect((await numbers(page)).every((number) => number % 3 === 0)).toBe(true);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

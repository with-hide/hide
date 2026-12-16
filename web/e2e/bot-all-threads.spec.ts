// Bot contract B19 and B20 on a real engine and hided: what goes on now stands at 개요's top, and 모든 스레드 lists every
// thread by when it last moved, 50 at a time, and finds one by its title, by its number and by words written deep in a
// thread no window holds. No bot runs: the threads are written into the stack's state before it starts, as the core
// keeps them. What only the running core and its files can show is here; the list's own rules are its unit test's.
import { expect, test, type Page } from "@playwright/test";
import { startRooms, threadOf, type ThreadFiles } from "./hide-bot-stack";
import { screenshot } from "./wire";

/** Past two pages, and past the fifty rows the window is sent. */
const THREADS = 120;
const DAY = 24 * 60 * 60 * 1000;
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

const rows = (page: Page) => page.locator("[data-desk-all-threads] [data-desk-thread-row]");
const numbers = (page: Page) => rows(page).evaluateAll((all) => all.map((one) => Number((one as HTMLElement).dataset.deskThreadRow)));

test("개요 unfolds what goes on now, and 모든 스레드 reads every thread by when it last moved, finds one by words deep in it and keeps one project's @platform", async ({ page }) => {
  test.setTimeout(150_000); // wait-ok: an engine and a daemon started twice, the second on 120 written threads, then eight reads of them and a search over every file
  await page.setViewportSize({ width: 1440, height: 900 });
  const { engine, daemon } = await startRooms(page, "bot-all-threads", false, false, files(Date.now()));
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    const reads = page.locator('[data-desk-now-group="done"]');
    await expect(reads.locator("[data-desk-thread-row]")).toHaveAttribute("data-desk-thread-row", "1");
    await expect(reads.locator("[data-desk-thread-row-title]")).toHaveText("가장 먼저 연 일");
    const line = page.locator('[data-desk-glance-line="threads"]');
    await expect(line).toHaveText(`All threads${THREADS}`);
    await screenshot(page, "bot-overview-now");

    // Thread 1 is the oldest by number, so no row of it is among the fifty the window is sent; it moved last, so it leads.
    await line.click();
    await expect(rows(page)).toHaveCount(50);
    const expected = [1, ...Array.from({ length: THREADS - 1 }, (_, at) => THREADS - at)];
    expect(await numbers(page)).toEqual(expected.slice(0, 50));
    await screenshot(page, "bot-all-threads");
    const list = page.locator("[data-desk-glance-page-scroll]");
    for (const count of [100, THREADS]) {
      await list.hover();
      await page.mouse.wheel(0, 100_000);
      await expect(rows(page)).toHaveCount(count);
    }
    expect(await numbers(page)).toEqual(expected);
    // Each day's count is of its threads, and they add up to every thread.
    const counts = await page.locator("[data-desk-threads-day] [data-desk-glance-group-count]").evaluateAll((all) => all.map((one) => Number(one.textContent)));
    expect(counts.reduce((sum, one) => sum + one, 0)).toBe(THREADS);
    expect(counts.length).toBeGreaterThanOrEqual(Math.floor((THREADS * 60 * 60 * 1000) / DAY));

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

    await page.locator("[data-desk-thread-close]").click();
    await line.click();
    await field.fill("#40");
    await expect.poll(() => numbers(page)).toEqual([40]);
    await field.fill("가장 먼저");
    await expect.poll(() => numbers(page)).toEqual([1]);
    await field.fill("없는 말");
    await expect(page.locator('[data-desk-threads-empty="find"]')).toBeVisible();
    await page.locator("[data-desk-threads-clear]").click();
    await expect(rows(page)).toHaveCount(50);
    await expect(field).toBeFocused();

    await page.locator("[data-desk-threads-filter]").getByText("video-studio").click();
    await expect(rows(page)).toHaveCount(THREADS / 3);
    expect((await numbers(page)).every((number) => number % 3 === 0)).toBe(true);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

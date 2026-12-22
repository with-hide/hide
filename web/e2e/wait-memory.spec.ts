// A wait on free memory through the real CLI on an isolated hided
// (mission-151), its machine's reading from `HIDE_TEST_MEMORY_PRESSURE_FILE`
// (ADR 0020). A worker's `hide wait memory 4GB` waits while 2 GB are
// available and puts it to sleep at its next rest, its row saying what it
// waits on; 6 GB at normal pressure ends it and its notice wakes the worker.
// The core keeps a short minute (`shortMinute`), so each pass is waited for
// without a real one.
// Its plain `hide wait memory` then waits at warning beside a mission's
// waiting node on `{"memory": "4GB"}`, which says it cannot read the memory
// available while the machine gives none; at normal pressure with 6 GB the
// two go one a minute, oldest first (operator decision D1), and the node's
// done wakes its Conductor with the news.

import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import type { HideAnswer } from "./agent-pane";
import { agentIn, chooseCoreLanguage, closePane, withControl } from "./daemon-actions";
import { startFixture } from "./engine-fixture";
import { spawnChild } from "./fixture-agents";
import { claudeProjects, writeFixtureTranscript } from "./pane-fixture";
import { FIXTURE_MINUTE_MS, shortMinute, startHided, type Daemon } from "./hided-fixture";
import { enterWorkspace, screenshot } from "./wire";

test.describe.configure({ timeout: 180_000 }); // wait-ok: two agent starts, the short minute's passes and the D1 minute, each waited for below

type Hide = (args: string[]) => Promise<HideAnswer>;
type Answer = { ok: boolean; value?: Record<string, unknown>; error?: { code?: string; message?: string } };

/** The last JSON line one `hide` command printed. */
async function answer(hide: Hide, args: string[]): Promise<Answer> {
  const ran = await hide(args);
  const line = ran.out.trim().split("\n").at(-1) ?? "";
  if (!line) return ran.status === 0 ? { ok: true } : { ok: false, error: { code: `exit ${ran.status}` } };
  return JSON.parse(line) as Answer;
}

async function ok(hide: Hide, args: string[]): Promise<Answer> {
  const got = await answer(hide, args);
  expect(got.ok, `${args.join(" ")}: ${JSON.stringify(got)}`).toBe(true);
  return got;
}

/** Every record of `kind` the daemon's diagnostic logs hold. */
function diagnostics(daemon: Daemon, kind: string): Record<string, unknown>[] {
  const found: Record<string, unknown>[] = [];
  const walk = (dir: string) => {
    if (!fs.existsSync(dir)) return;
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const file = path.join(dir, entry.name);
      if (entry.isDirectory() && !entry.isSymbolicLink()) walk(file);
      else if (entry.isFile() && entry.name.endsWith(".jsonl")) {
        for (const line of fs.readFileSync(file, "utf8").split("\n")) {
          if (!line.includes(kind)) continue;
          try { found.push(JSON.parse(line) as Record<string, unknown>); } catch { /* a line being written */ }
        }
      }
    }
  };
  walk(daemon.stateDir);
  walk(daemon.home);
  return found;
}

test("a worker's memory waits sleep it until its machine has the memory, and a sized waiting node wakes its Conductor a minute after it", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  const fixture = await startFixture({ family: true });
  const pressure = path.join(fs.realpathSync(fixture.root), "memory-pressure");
  const reading = (words: string) => fs.writeFileSync(pressure, `${words} total_gb=16\n`);
  reading("level=normal available_gb=2");
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(fixture, "wait-memory", undefined, { HIDE_TEST_MEMORY_PRESSURE_FILE: pressure, ...shortMinute(fixture) });
    const live = daemon;
    const [lead, beside] = fixture.panes;
    await withControl(live, (control) => closePane(control, beside));
    const conductor = fixture.runAs(lead);
    const repo = fs.realpathSync(path.join(fixture.root, "fixture"));
    const session = `memory-worker-${process.pid}`;
    writeFixtureTranscript(claudeProjects(fixture), session, { task: "Run the test suite", at: Date.now() });
    const workerPane = await spawnChild(fixture, live, lead, { name: "worker", repo, branch: "worker-task", session });
    const worker = fixture.runAs(workerPane);
    const listed = (await ok(conductor, ["agent", "list"])).value as { items: { id: string; pane: string }[] };
    const workerId = listed.items.find((agent) => agent.pane === workerPane)!.id;
    const lifecycle = async () => ((await answer(conductor, ["agent", "show", workerId])).value as { state?: { lifecycle?: string } } | undefined)?.state?.lifecycle;
    const records = () => JSON.stringify([...diagnostics(live, "agent_sleep."), ...diagnostics(live, '"waits"')].slice(-16));
    const ended = () => diagnostics(live, '"wait.ended"').filter((record) => record.outcome === "memory_free").length;

    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    await expect(page.locator(`[data-pane-view="${lead}"]`)).toBeVisible({ timeout: 20_000 }); // wait-ok: the fixture daemon's first snapshot drawing the lead pane

    // A wait is taken once the machine's first reading lands; before it the machine is unread and the wait refused.
    let made: Answer = { ok: false };
    await expect.poll(async () => {
      made = await answer(worker, ["wait", "memory", "4GB", "--for", "2h"]);
      return made.ok ? "taken" : made.error?.code ?? JSON.stringify(made);
    }, { timeout: 40_000, intervals: [250] }).toBe("taken"); // wait-ok: the machine's first memory reading
    expect(made.value?.target).toEqual({ memory: "4GB" });
    expect(made.value?.words).toBe("free memory · 4GB available");
    expect(made.value?.ended, "with 2 GB available the wait does not end at once").toBeUndefined();

    // At rest and off the operator's screen, the waiting worker sleeps within the minute pass.
    await expect.poll(lifecycle, { message: `the waiting worker sleeps; ${records()}`, timeout: 60_000, intervals: [500] }).toBe("asleep"); // wait-ok: the minute sleep pass that sleeps a marked agent at rest
    // The worker is the lead's child, folded under its row until shown.
    await page.locator("nav[data-sidebar]").getByRole("button", { name: /^Show the children of / }).first().click();
    // The sleeping row says what it waits on in its hover card, beside its moon.
    const row = page.locator(`nav[data-sidebar] [data-pane="${workerPane}"]`);
    await expect(row.locator('[data-agent-status="sleeping"]')).toBeVisible({ timeout: 20_000 }); // wait-ok: the sleeping row's moon once the snapshot carries the sleep
    const hover = async (words: string, shot: string) => {
      await page.mouse.move(800, 500);
      await row.locator("[data-agent-open]").hover();
      await expect(page.getByRole("tooltip")).toContainText(words, { timeout: 20_000 }); // wait-ok: the row's hover card after the pointer rests on it
      await screenshot(page, shot);
    };
    await hover("waiting for free memory · 4GB available", "wait-memory-worker-asleep");
    await withControl(live, (control) => chooseCoreLanguage(control, "ko"));
    await hover("메모리 여유 · 4GB 이상 기다림", "wait-memory-worker-asleep-ko");
    await withControl(live, (control) => chooseCoreLanguage(control, "en"));
    await page.mouse.move(800, 500);

    // 6 GB at normal pressure ends the wait as met, and its notice wakes the worker into its own conversation.
    reading("level=normal available_gb=6");
    await expect.poll(ended, { message: records(), timeout: 60_000 }).toBe(1); // wait-ok: the next reading and the wait tick that ends the wait
    await expect.poll(lifecycle, { message: `the notice wakes the worker; ${records()}`, timeout: 90_000, intervals: [500] }).not.toBe("asleep"); // wait-ok: the notice's wake resuming the worker in its pane
    await withControl(live, (control) => control.until((rest) => (agentIn(rest, workerPane)?.session_id === session ? true : undefined), "the woken worker's own conversation", 30_000));

    // At warning the worker's plain wait waits, and so does the Conductor's sized waiting node beside it. A read that fails first is
    // logged as the core takes it, so the wait below is judged by the warning and never by the normal reading before it.
    const failedReads = () => diagnostics(live, '"agent_sleep.pressure_unread"').length;
    const failedBefore = failedReads();
    reading("changing");
    await expect.poll(failedReads, { timeout: 40_000 }).toBeGreaterThan(failedBefore); // wait-ok: the failed reading taken by the core
    reading("level=warning available_gb=6");
    let plain: Answer = { ok: false };
    await expect.poll(async () => {
      plain = await answer(worker, ["wait", "memory"]);
      return plain.ok ? "taken" : plain.error?.code ?? JSON.stringify(plain);
    }, { timeout: 40_000, intervals: [250] }).toBe("taken"); // wait-ok: the warning reading, before which the machine is unread and the wait refused
    expect(plain.value?.ended, "at warning the wait does not end at once").toBeUndefined();
    await expect.poll(async () => (await conductor(["mission", "create", "--title", "메모리 기다려 빌드"])).out, { timeout: 20_000 }).toContain('"ok":true'); // wait-ok: the core's first read of this machine's projects
    await ok(conductor, ["mission", "plan", "--inline", JSON.stringify({ scope: "pr", nodes: [
      { key: "room", title: "빌드 전 메모리", kind: "wait", wait: { memory: "4GB" } },
      { key: "build", title: "전체 빌드", kind: "general", criteria: ["빌드가 통과한다"], depends_on: ["room"] },
    ] })]);
    await ok(conductor, ["mission", "start"]);
    const shown = async () => (await conductor(["mission", "show"])).out;
    await expect.poll(shown, { timeout: 30_000 }).toMatch(/room · working.*waits on free memory · 4GB available/); // wait-ok: the waiting node starting at the plan's save
    const paneChip = page.locator("[data-pane-mission-chip]");
    await paneChip.click();
    const card = page.locator('[data-card="mission"] [data-mission-node="room"]');
    await expect(card).toContainText("if memory is free · 4GB available", { timeout: 20_000 }); // wait-ok: the mission card drawn after the chip's press
    await card.screenshot({ path: test.info().outputPath("wait-memory-node-waiting.png") });
    await screenshot(page, "wait-memory-node-waiting");
    await withControl(live, (control) => chooseCoreLanguage(control, "ko"));
    await expect(card).toContainText("메모리 여유 · 4GB 이상 쓸 수 있으면", { timeout: 20_000 }); // wait-ok: the card drawn again in the core's new language
    await card.screenshot({ path: test.info().outputPath("wait-memory-node-waiting-ko.png") });

    // A reading with no memory available: still waiting, and the card and `mission show` say the machine cannot give it.
    reading("level=warning");
    await expect(card.locator('[data-wait-unread="available"]')).toContainText("쓸 수 있는 메모리를 읽을 수 없음", { timeout: 40_000 }); // wait-ok: the next reading reaching the card
    await card.screenshot({ path: test.info().outputPath("wait-memory-node-unread-ko.png") });
    await withControl(live, (control) => chooseCoreLanguage(control, "en"));
    await expect(card.locator('[data-wait-unread="available"]')).toContainText("can't read available memory", { timeout: 20_000 }); // wait-ok: the card drawn again in the core's new language
    await card.screenshot({ path: test.info().outputPath("wait-memory-node-unread.png") });
    await expect.poll(shown, { timeout: 20_000 }).toMatch(/room · working.*cannot read available memory/); // wait-ok: the same reading in the mission view
    // The worker sleeps on its plain wait meanwhile.
    await expect.poll(lifecycle, { message: `the waiting worker sleeps again; ${records()}`, timeout: 60_000, intervals: [500] }).toBe("asleep"); // wait-ok: the minute sleep pass that sleeps a marked agent at rest
    await hover("waiting for free memory", "wait-memory-worker-asleep-plain");

    // Normal with 6 GB: the worker's older plain wait goes first, the node a minute later, and its Conductor is told.
    reading("level=normal available_gb=6");
    await expect.poll(ended, { message: records(), timeout: 60_000 }).toBe(2); // wait-ok: the next reading and the wait tick
    await expect.poll(shown, { timeout: 120_000, intervals: [500] }).toMatch(/room · done/); // wait-ok: the D1 minute since the worker's release
    const settled = diagnostics(live, '"mission.wait_settled"').filter((record) => record.node === "room" && record.outcome === "memory_free");
    expect(settled.length, records()).toBe(1);
    const releases = diagnostics(live, '"wait.memory_released"').map((record) => Number(record.at_unix_ms));
    expect(releases.length, records()).toBe(3);
    expect(releases[2]! - releases[1]!).toBeGreaterThanOrEqual(FIXTURE_MINUTE_MS);
    await expect.poll(async () => (await conductor(["inbox"])).out, { timeout: 60_000 }).toContain("The wait for free memory · 4GB available is met"); // wait-ok: the Conductor's status cell for the met node
    await expect(card).toHaveAttribute("data-node-status", "done", { timeout: 20_000 }); // wait-ok: the card's done after the snapshot carries it
    await card.screenshot({ path: test.info().outputPath("wait-memory-node-done.png") });
    await withControl(live, (control) => chooseCoreLanguage(control, "ko"));
    await expect(card).toContainText("끝남", { timeout: 20_000 }); // wait-ok: the card drawn again in the core's new language
    await card.screenshot({ path: test.info().outputPath("wait-memory-node-done-ko.png") });
  } finally {
    daemon?.stop();
    fixture.stop();
  }
});

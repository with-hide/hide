// A wait on free memory through the real CLI on an isolated hided
// (mission-151): with the machine's memory pressure at warning
// (`HIDE_TEST_MEMORY_PRESSURE_FILE`, ADR 0020), a worker's `hide wait memory`
// waits and puts it to sleep at its next rest, its row saying what it waits
// on; normal pressure ends the wait and its notice wakes the worker. A
// mission's waiting node on `{"memory": true}` waits at warning and turns
// done at normal, which wakes its Conductor with the news, a minute after the
// worker's wait was met (operator decision D1).

import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import type { HideAnswer } from "./agent-pane";
import { agentIn, chooseCoreLanguage, closePane, withControl } from "./daemon-actions";
import { startFixture } from "./engine-fixture";
import { spawnChild } from "./fixture-agents";
import { claudeProjects, writeFixtureTranscript } from "./pane-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { enterWorkspace, screenshot } from "./wire";

test.describe.configure({ timeout: 420_000 }); // wait-ok: the minute sleep pass, the 15 s pressure read and the D1 minute, each waited for below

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

test("a worker's memory wait sleeps it at warning and its notice wakes it at normal; a memory waiting node wakes its Conductor", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  const fixture = await startFixture({ family: true });
  const pressure = path.join(fs.realpathSync(fixture.root), "memory-pressure");
  fs.writeFileSync(pressure, "warning\n");
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(fixture, "wait-memory", undefined, { HIDE_TEST_MEMORY_PRESSURE_FILE: pressure });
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

    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    await expect(page.locator(`[data-pane-view="${lead}"]`)).toBeVisible({ timeout: 20_000 }); // wait-ok: the fixture daemon's first snapshot drawing the lead pane

    const made = await ok(worker, ["wait", "memory", "--for", "2h"]);
    expect(made.value?.target).toEqual({ memory: true });
    expect(made.value?.words).toBe("free memory");
    expect(made.value?.ended, "at warning the wait does not end at once").toBeUndefined();

    // At rest and off the operator's screen, the waiting worker sleeps within the minute pass.
    await expect.poll(lifecycle, { message: `the waiting worker sleeps; ${records()}`, timeout: 150_000, intervals: [2_000] }).toBe("asleep"); // wait-ok: the minute sleep pass that sleeps a marked agent at rest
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
    await hover("waiting for free memory", "wait-memory-worker-asleep");
    await withControl(live, (control) => chooseCoreLanguage(control, "ko"));
    await hover("메모리 여유 기다림", "wait-memory-worker-asleep-ko");
    await withControl(live, (control) => chooseCoreLanguage(control, "en"));
    await page.mouse.move(800, 500);

    // Normal pressure ends the wait as met, and its notice wakes the worker into its own conversation.
    fs.writeFileSync(pressure, "normal\n");
    await expect.poll(() => diagnostics(live, '"wait.ended"').filter((record) => record.outcome === "memory_free").length, { message: records(), timeout: 60_000 }).toBe(1); // wait-ok: the next 15 s pressure read and the 10 s wait tick that ends the wait
    await expect.poll(lifecycle, { message: `the notice wakes the worker; ${records()}`, timeout: 90_000, intervals: [2_000] }).not.toBe("asleep"); // wait-ok: the notice's wake resuming the worker in its pane
    await withControl(live, (control) => control.until((rest) => (agentIn(rest, workerPane)?.session_id === session ? true : undefined), "the woken worker's own conversation", 30_000));
    expect(JSON.stringify((await ok(worker, ["wait", "list"])).value)).toBe(JSON.stringify({ waits: [] }));

    // The Conductor's waiting node on free memory waits at warning.
    fs.writeFileSync(pressure, "warning\n");
    await expect.poll(async () => (await conductor(["mission", "create", "--title", "메모리 기다려 빌드"])).out, { timeout: 20_000 }).toContain('"ok":true'); // wait-ok: the core's first read of this machine's projects
    await ok(conductor, ["mission", "plan", "--inline", JSON.stringify({ scope: "pr", nodes: [
      { key: "room", title: "메모리 여유", kind: "wait", wait: { memory: true } },
      { key: "build", title: "전체 빌드", kind: "general", criteria: ["빌드가 통과한다"], depends_on: ["room"] },
    ] })]);
    await ok(conductor, ["mission", "start"]);
    const shown = async () => (await conductor(["mission", "show"])).out;
    await expect.poll(shown, { timeout: 30_000 }).toMatch(/room · working.*waits on free memory/); // wait-ok: the waiting node starting at the plan's save
    const paneChip = page.locator("[data-pane-mission-chip]");
    await paneChip.click();
    const card = page.locator('[data-card="mission"] [data-mission-node="room"]');
    await expect(card).toContainText("if memory is free", { timeout: 20_000 }); // wait-ok: the mission card drawn after the chip's press
    await card.screenshot({ path: test.info().outputPath("wait-memory-node-waiting.png") });
    await screenshot(page, "wait-memory-node-waiting");

    // Normal again: the node is met, at least a minute after the worker's wait went, and its Conductor is told.
    fs.writeFileSync(pressure, "normal\n");
    await expect.poll(shown, { timeout: 120_000, intervals: [2_000] }).toMatch(/room · done/); // wait-ok: the 15 s pressure read and the D1 minute since the worker's release
    const settled = diagnostics(live, '"mission.wait_settled"').filter((record) => record.node === "room" && record.outcome === "memory_free");
    expect(settled.length, records()).toBe(1);
    // D1: the second release on this machine came a minute or more after the first.
    const releases = diagnostics(live, '"wait.memory_released"').map((record) => Number(record.at_unix_ms));
    expect(releases.length, records()).toBe(2);
    expect(releases[1]! - releases[0]!).toBeGreaterThanOrEqual(60_000);
    await expect.poll(async () => (await conductor(["inbox"])).out, { timeout: 60_000 }).toContain("The wait for free memory is met"); // wait-ok: the Conductor's status cell for the met node
    await expect(card).toHaveAttribute("data-node-status", "done", { timeout: 20_000 }); // wait-ok: the card's done after the snapshot carries it
    await card.screenshot({ path: test.info().outputPath("wait-memory-node-done.png") });
  } finally {
    daemon?.stop();
    fixture.stop();
  }
});

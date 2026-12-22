// A wait on a command line through the real CLI on an isolated hided
// (mission-151). A worker's `hide wait run "test -f <file>"` runs in its
// checkout every ten seconds, waits while the file is not there and puts it
// to sleep at its next rest, its row saying what it waits on and how its last
// run ended; creating the file ends the wait with its notice, which wakes the
// worker. A mission's waiting node on `{"run": "test -f <file>"}` shows its
// last run on the map card, its command whole only in the node's panel and in
// `hide mission show <node>` (operator decision d1), and turns done once the
// file is there, which wakes its Conductor.

import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import type { HideAnswer } from "./agent-pane";
import { agentIn, chooseCoreLanguage, closePane, corePaneFocus, withControl } from "./daemon-actions";
import { startFixture } from "./engine-fixture";
import { spawnChild } from "./fixture-agents";
import { claudeProjects, writeFixtureTranscript } from "./pane-fixture";
import { shortMinute, startHided, type Daemon } from "./hided-fixture";
import { enterWorkspace, screenshot } from "./wire";

test.describe.configure({ timeout: 180_000 }); // wait-ok: two agent starts and the ten-second runs, each waited for below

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

test("a worker's run wait sleeps it until its command exits 0, and a run waiting node wakes its Conductor", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  const fixture = await startFixture({ family: true });
  const root = fs.realpathSync(fixture.root);
  const workerFile = path.join(root, "worker-done");
  const nodeFile = path.join(root, "node-done");
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(fixture, "wait-run", undefined, shortMinute(fixture));
    const live = daemon;
    const [lead, beside] = fixture.panes;
    await withControl(live, (control) => closePane(control, beside));
    const conductor = fixture.runAs(lead);
    const repo = fs.realpathSync(path.join(fixture.root, "fixture"));
    const session = `run-worker-${process.pid}`;
    writeFixtureTranscript(claudeProjects(fixture), session, { task: "Go on once the parser's tests are done", at: Date.now() });
    const workerPane = await spawnChild(fixture, live, lead, { name: "worker", repo, branch: "worker-task", session });
    const worker = fixture.runAs(workerPane);
    const listed = (await ok(conductor, ["agent", "list"])).value as { items: { id: string; pane: string }[] };
    const workerId = listed.items.find((agent) => agent.pane === workerPane)!.id;
    const lifecycle = async () => ((await answer(conductor, ["agent", "show", workerId])).value as { state?: { lifecycle?: string } } | undefined)?.state?.lifecycle;
    const records = () => JSON.stringify([...diagnostics(live, "agent_sleep."), ...diagnostics(live, '"waits"')].slice(-16));
    const met = () => diagnostics(live, '"wait.ended"').filter((record) => record.outcome === "run_succeeded").length;

    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    await expect(page.locator(`[data-pane-view="${lead}"]`)).toBeVisible({ timeout: 20_000 }); // wait-ok: the fixture daemon's first snapshot drawing the lead pane

    // The operator watches the worker, so its wait does not sleep it while it asks about that wait below.
    await page.locator("nav[data-sidebar]").getByRole("button", { name: /^Show the children of / }).first().click();
    const row = page.locator(`nav[data-sidebar] [data-pane="${workerPane}"]`);
    await row.locator("[data-agent-open]").click();
    await expect(page.locator(`[data-pane-view="${workerPane}"]`)).toBeVisible({ timeout: 20_000 }); // wait-ok: the worker's pane drawn after its row's press
    await withControl(live, (control) => control.until((rest) => corePaneFocus(rest) === workerPane || undefined, "the core showing the worker's pane", 20_000));

    // The worker's checkout is read once the core's catalog has it; before then the wait is refused as a folder Hide does not read.
    const command = `test -f ${workerFile}`;
    let made: Answer = { ok: false };
    await expect.poll(async () => {
      made = await answer(worker, ["wait", "run", command, "--every", "10s", "--for", "2h"]);
      return made.ok ? "taken" : made.error?.code ?? JSON.stringify(made);
    }, { timeout: 40_000, intervals: [500] }).toBe("taken"); // wait-ok: the catalog's first read of the worker's checkout
    expect(made.value?.target).toEqual({ run: { command, every_secs: 10, timeout_secs: 300 } });
    expect(made.value?.ended, "with no file the wait does not end at once").toBeUndefined();
    // Its first run starts at once and exits 1; the list says so.
    await expect.poll(async () => JSON.stringify((await answer(worker, ["wait", "list"])).value), { timeout: 30_000 }).toContain("· exit 1)"); // wait-ok: the first run on the coordinator's next quarter second
    expect(diagnostics(live, '"run.ended"').some((record) => record.subject === "wait-1" && record.code === 1), records()).toBe(true);

    // At rest and off the operator's screen, the waiting worker sleeps within the minute pass.
    await page.locator(`nav[data-sidebar] [data-pane="${lead}"] [data-agent-open]`).click();
    await expect(page.locator(`[data-pane-view="${lead}"]`)).toBeVisible({ timeout: 20_000 }); // wait-ok: the lead's pane drawn after its row's press
    await expect.poll(lifecycle, { message: `the waiting worker sleeps; ${records()}`, timeout: 60_000, intervals: [500] }).toBe("asleep"); // wait-ok: the minute sleep pass that sleeps a marked agent at rest
    await expect(row.locator('[data-agent-status="sleeping"]')).toBeVisible({ timeout: 20_000 }); // wait-ok: the sleeping row's moon once the snapshot carries the sleep
    const hover = async (words: string, shot: string) => {
      await page.mouse.move(800, 500);
      await row.locator("[data-agent-open]").hover();
      await expect(page.getByRole("tooltip")).toContainText(words, { timeout: 20_000 }); // wait-ok: the row's hover card after the pointer rests on it
      await screenshot(page, shot);
    };
    // The row names the command on one short line, its start of 48 columns and `…` (operator decision d1).
    const cut = command.length > 48 ? `${command.slice(0, 48)}…` : command;
    await hover(`waiting on a command · ${cut} · last run`, "wait-run-worker-asleep");
    await withControl(live, (control) => chooseCoreLanguage(control, "ko"));
    await hover(`명령 기다림 · ${cut} · 마지막 실행`, "wait-run-worker-asleep-ko");
    await withControl(live, (control) => chooseCoreLanguage(control, "en"));
    await page.mouse.move(800, 500);

    // The file is made. The worker's next run comes ten seconds after its last, and the Conductor starts its mission meanwhile.
    fs.writeFileSync(workerFile, "");

    // A mission's waiting node on the same kind of command waits, shows its last run on the card and its command whole in its detail, and turns done once the file is there.
    await expect.poll(async () => (await conductor(["mission", "create", "--title", "파서 테스트 끝나면 이어서"])).out, { timeout: 20_000 }).toContain('"ok":true'); // wait-ok: the core's first read of this machine's projects
    const nodeCommand = `test -f ${nodeFile}`;
    await ok(conductor, ["mission", "plan", "--inline", JSON.stringify({ scope: "pr", nodes: [
      { key: "ready", title: "파서 테스트 끝남", kind: "wait", wait: { run: nodeCommand, every: "10s" } },
      { key: "go", title: "이어서 작업", kind: "general", criteria: ["이어서 한다"], depends_on: ["ready"] },
    ] })]);
    await ok(conductor, ["mission", "start"]);

    // The worker's next run exits 0, the wait is met, and its notice wakes the worker into its own conversation.
    await expect.poll(met, { message: records(), timeout: 40_000 }).toBe(1); // wait-ok: the next run ten seconds after the last
    await expect.poll(lifecycle, { message: `the notice wakes the worker; ${records()}`, timeout: 90_000, intervals: [500] }).not.toBe("asleep"); // wait-ok: the notice's wake resuming the worker in its pane
    await withControl(live, (control) => control.until((rest) => (agentIn(rest, workerPane)?.session_id === session ? true : undefined), "the woken worker's own conversation", 30_000));

    const shown = async () => (await conductor(["mission", "show"])).out;
    await expect.poll(shown, { timeout: 40_000 }).toMatch(/waits on command `test -f .*` · every 10s, timeout 5m · last run .* · exit 1/); // wait-ok: the node's first run after the plan's save
    const shownNode = (await conductor(["mission", "show", "ready"])).out;
    expect(shownNode).toContain(`waits on command \`${nodeCommand}\` · every 10s, timeout 5m · last run`);
    const paneChip = page.locator("[data-pane-mission-chip]");
    await paneChip.click();
    // The map draws its cards in columns to measure them, then places them, which draws each card anew in the same box; a press
    // between the two lands on a card that is gone, so the card is pressed once the map has placed it.
    await expect(page.locator('[data-card="mission"] [data-dependency-layout="layered"]')).toBeVisible({ timeout: 20_000 }); // wait-ok: the map's placed layout after the chip's press
    const card = page.locator('[data-card="mission"] [data-mission-node="ready"]');
    await expect(card.locator("[data-wait-last-run]")).toContainText("exit 1", { timeout: 20_000 }); // wait-ok: the card's last run once the snapshot carries it
    await expect(card).not.toContainText(nodeCommand);
    await card.screenshot({ path: test.info().outputPath("wait-run-node-waiting.png") });
    await card.click();
    const panel = page.locator('[data-mission-panel="ready"]');
    await expect(panel.locator("[data-panel-run-command]")).toHaveText(nodeCommand, { timeout: 20_000 }); // wait-ok: the node's panel drawn after the card's press
    await panel.screenshot({ path: test.info().outputPath("wait-run-node-panel.png") });
    await panel.locator("[data-panel-close]").click();
    await expect(page.locator("[data-mission-panel]")).toHaveCount(0);
    await withControl(live, (control) => chooseCoreLanguage(control, "ko"));
    await expect(card.locator("[data-wait-last-run]")).toContainText("종료 코드 1", { timeout: 20_000 }); // wait-ok: the card drawn again in the core's new language
    await card.screenshot({ path: test.info().outputPath("wait-run-node-waiting-ko.png") });
    await withControl(live, (control) => chooseCoreLanguage(control, "en"));

    fs.writeFileSync(nodeFile, "");
    await expect.poll(shown, { timeout: 60_000, intervals: [500] }).toMatch(/ready · done/); // wait-ok: the next run ten seconds after the last
    const settled = diagnostics(live, '"mission.wait_settled"').filter((record) => record.node === "ready" && record.outcome === "run_succeeded");
    expect(settled.length, records()).toBe(1);
    await expect.poll(async () => (await conductor(["inbox"])).out, { timeout: 60_000 }).toContain("is met"); // wait-ok: the Conductor's status cell for the met node
    await expect(card).toHaveAttribute("data-node-status", "done", { timeout: 20_000 }); // wait-ok: the card's done after the snapshot carries it
    await card.screenshot({ path: test.info().outputPath("wait-run-node-done.png") });
  } finally {
    daemon?.stop();
    fixture.stop();
  }
});

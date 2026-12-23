// A pane's holder killed while the daemon runs (docs/ARCHITECTURE.md, The
// pane holder): the daemon restarts itself once, the next one starts the lost
// pane's agent again on its own conversation, and the programs of every other
// pane run on.
// @platform: the helper that restarts the daemon and the holders that outlive it are started and ended by each system's own processes.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { expect, test } from "@playwright/test";
import { agentIn, withControl } from "./daemon-actions";
import { paneArguments, startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { endWindowsProcesses, fixtureExecutable, fixtureHomeEnv } from "./platform-fixture";

type Identity = { pid: number; started: string };
type PaneRecord = { holder: Identity; program: Identity };

/** The holder and the program of `pane`, from the record the daemon's node keeps under the pane's id as a file name. */
function recordOf(daemon: Daemon, pane: string): PaneRecord | undefined {
  const folder = path.join(daemon.stateDir, "holders", "records");
  for (const name of fs.readdirSync(folder).filter((entry) => entry.endsWith(".json"))) {
    // A start time can be past what a number holds exactly, so it is kept as written.
    const record = JSON.parse(fs.readFileSync(path.join(folder, name), "utf8"), (key, value, context?: { source: string }) => (key === "started" ? context!.source : value)) as Partial<PaneRecord> & { pane?: string };
    if (record.pane === pane.replaceAll(":", "_") && record.holder && record.program) return record as PaneRecord;
  }
  return undefined;
}

/** The daemon the state folder names now, or undefined while one replaces another. */
function running(daemon: Daemon): { pid: number; origin: string; token: string } | undefined {
  try {
    const state = JSON.parse(fs.readFileSync(path.join(daemon.stateDir, "hided.json"), "utf8")) as { pid: number; port: number; token: string };
    return { pid: state.pid, origin: `http://127.0.0.1:${state.port}`, token: state.token };
  } catch {
    return undefined;
  }
}

test.describe.configure({ timeout: 150_000 }); // wait-ok: a daemon starts, ends itself and is replaced, then an agent starts again

test("a pane holder killed while Hide runs restarts the daemon once, which starts that pane's agent again and leaves every other program running", { tag: "@platform" }, async () => {
  const fixture = await startFixture();
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(fixture, "holder-lost", undefined, {}, false, { tied: false });
    const first = daemon;
    const [lost, kept] = fixture.panes;
    const before = { lost: recordOf(first, lost)!, kept: recordOf(first, kept)! };
    const starts = paneArguments(fixture.root, lost).length;

    if (process.platform === "win32") endWindowsProcesses([{ id: before.lost.holder.pid, created: before.lost.holder.started }]);
    else process.kill(before.lost.holder.pid, "SIGKILL");

    await expect.poll(() => running(first)?.pid ?? first.pid, { timeout: 60_000, message: "the daemon that replaced the first one" }).not.toBe(first.pid); // wait-ok: the state file names the next daemon, after the old one's own bound to stop
    const next = running(first)!;
    // The agent runs again, on the conversation it had.
    await expect.poll(() => paneArguments(fixture.root, lost).slice(starts), { timeout: 30_000 }).toEqual([expect.arrayContaining(["--resume", "fixture-one"])]); // wait-ok: the agent's own start writes its arguments
    await withControl(next, async (control) => {
      for (const pane of [lost, kept]) await control.until((rest) => agentIn(rest, pane), `the agent in ${pane}`, 30_000);
    });
    // The other pane's holder and program are the ones that ran before.
    expect(recordOf(first, kept)).toEqual(before.kept);
    expect(() => process.kill(before.kept.program.pid, 0), "the other pane's program still runs").not.toThrow();
    expect(running(first)?.pid).toBe(next.pid);
  } finally {
    // The daemon that runs now is no child of this test, so it is stopped by name.
    if (daemon) spawnSync(path.resolve("..", "target", "debug", fixtureExecutable("hide")), ["stop"], { env: { ...process.env, ...fixtureHomeEnv(daemon.home), HIDE_STATE_DIR: daemon.stateDir }, timeout: 20_000 }); // wait-ok: `hide stop` returns once the daemon ended
    daemon?.stop();
    fixture.stop();
  }
});

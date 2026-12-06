// A program outside every pane as the access specs run it: the built `hide` with a home of its own and no pane
// identity (PRD hide-external-control B1).
import { expect } from "@playwright/test";
import { spawnSync } from "node:child_process";
import path from "node:path";
import type { Daemon } from "./hided-fixture";
import { fixtureExecutable } from "./platform-fixture";

export type Answer = { ok: boolean; value?: Record<string, unknown>; error?: { code?: string; message?: string } };

/**
 * The built `hide` as a tool runs it: in its own home, with that home as
 * HOME, no `HIDE_*` of this process but the daemon's state folder, and so no
 * pane to run as.
 */
export function toolRunner(daemon: Daemon, home: string): (args: string[]) => Answer {
  const env: NodeJS.ProcessEnv = {};
  for (const [key, value] of Object.entries(process.env)) {
    if (!key.toUpperCase().startsWith("HIDE_") && key !== "XDG_STATE_HOME") env[key] = value;
  }
  // The home the platform names: `USERPROFILE` on Windows.
  Object.assign(env, { [process.platform === "win32" ? "USERPROFILE" : "HOME"]: home, HIDE_STATE_DIR: daemon.stateDir });
  const hide = path.resolve("..", "target", "debug", fixtureExecutable("hide"));
  return (args) => {
    const ran = spawnSync(hide, args, { cwd: home, env, encoding: "utf8", timeout: 30_000 }); // wait-ok: one hide command's answer, bounded so a hung daemon fails the spec
    const line = `${ran.stdout ?? ""}`.trim().split("\n").at(-1) ?? "";
    try {
      return JSON.parse(line) as Answer;
    } catch {
      return { ok: false, error: { code: `exit ${ran.status}`, message: `${ran.stdout}${ran.stderr}` } };
    }
  };
}

export function ok(answer: Answer, what: string): Record<string, unknown> {
  expect(answer.ok, `${what}: ${JSON.stringify(answer)}`).toBe(true);
  return answer.value as Record<string, unknown>;
}

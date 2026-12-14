import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ChildResult } from "../spawn";
import { AgentDesktop, AgentDesktopError, readEnvelope, readerEnvironment } from "./agentDesktop";

const answer = (stdout: string, extra: Partial<ChildResult> = {}): ChildResult => ({ code: 0, signal: null, stdout, stderr: "", timedOut: false, truncated: false, spawnError: null, ...extra });
const dirs: string[] = [];
afterEach(() => {
  for (const dir of dirs.splice(0)) fs.rmSync(dir, { recursive: true, force: true });
});

describe("the reader", () => {
  it("reads an envelope's data, names a permission refusal, and refuses an answer cut at the cap", () => {
    expect(readEnvelope(answer('{"ok":true,"data":[1]}'))).toEqual([1]);
    expect(() => readEnvelope(answer('{"ok":false,"error":{"code":"PERM_DENIED"}}'))).toThrow(expect.objectContaining({ reason: "permission", code: "PERM_DENIED" }));
    // Cut JSON can still parse (a truncated array closed by chance); a cut answer is never read.
    expect(() => readEnvelope(answer('{"ok":true,"data":[]}', { truncated: true }))).toThrow(expect.objectContaining({ code: "too_large" }));
  });

  it("gets the account's folders, PATH and language, and nothing of Hide's or another tool's", () => {
    expect(readerEnvironment({ PATH: "/usr/bin", HOME: "/Users/a", LANG: "ko_KR.UTF-8", HIDE_STATE_DIR: "/s", HIDE_INSTALL_CLI: "/x", AGENT_DESKTOP_SESSION: "s1", AGENT_DESKTOP_HOME: "/shared" })).toEqual({ PATH: "/usr/bin", HOME: "/Users/a", LANG: "ko_KR.UTF-8" });
  });

  // A shell script stands in for agent-desktop; Windows runs no shebang, and the rule under test is the same there.
  it.skipIf(process.platform === "win32")("ends the read in flight and refuses the queued ones on cancel, removes that pick's state after its child exits and never the next pick's, and on stop waits for its child and starts nothing after", async () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "reader-"));
    dirs.push(dir);
    const file = path.join(dir, "agent-desktop");
    // Writes into the state folder it is given, then answers after a second.
    fs.writeFileSync(file, '#!/bin/sh\necho read > "$AGENT_DESKTOP_HOME/refs"\nsleep 1\necho \'{"ok":true,"data":[]}\'\n', { mode: 0o755 });
    const home = path.join(dir, "home");
    // A run that crashed left a pick's state behind; the next start removes it.
    fs.mkdirSync(path.join(home, "7"), { recursive: true });
    const reader = new AgentDesktop(file, () => ({ PATH: process.env.PATH }), home);
    expect(fs.existsSync(home)).toBe(false);
    const first = reader.listWindows();
    const queued = reader.listWindows();
    // The child has started once it wrote into its pick's state folder.
    await vi.waitFor(() => expect(fs.existsSync(path.join(home, "0", "refs"))).toBe(true), { timeout: 5_000 });
    reader.cancel();
    const next = reader.listWindows();
    await expect(first).rejects.toBeInstanceOf(AgentDesktopError);
    await expect(queued).rejects.toMatchObject({ code: "cancelled" });
    await expect(next).resolves.toEqual([]);
    expect(fs.existsSync(path.join(home, "0"))).toBe(false);
    expect(fs.existsSync(path.join(home, "1", "refs"))).toBe(true);
    // Stopping during a read answers only once that child has exited and its pick's folder is gone (a quit waits for this).
    fs.rmSync(path.join(home, "1", "refs"));
    const reading = reader.listWindows();
    await vi.waitFor(() => expect(fs.existsSync(path.join(home, "1", "refs"))).toBe(true), { timeout: 5_000 });
    await reader.stop();
    await expect(reading).rejects.toBeInstanceOf(AgentDesktopError);
    expect(fs.existsSync(path.join(home, "1"))).toBe(false);
    await expect(reader.listWindows()).rejects.toMatchObject({ code: "stopped" });
  });
});

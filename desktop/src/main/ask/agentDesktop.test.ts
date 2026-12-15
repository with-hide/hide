import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ChildResult } from "../spawn";
import { AgentDesktop, AgentDesktopError, parseSnapshot, readEnvelope, readerEnvironment } from "./agentDesktop";

const answer = (stdout: string, extra: Partial<ChildResult> = {}): ChildResult => ({ code: 0, signal: null, stdout, stderr: "", timedOut: false, truncated: false, spawnError: null, ...extra });
const dirs: string[] = [];
afterEach(() => {
  for (const dir of dirs.splice(0)) fs.rmSync(dir, { recursive: true, force: true });
});

describe("the reader", () => {
  // agent-desktop 1.4.1's `press` declares no `--timeout-ms` and refuses it; the verbs of a ref (click, set-value, clear, scroll-to, scroll, type) take it.
  it.skipIf(process.platform === "win32")("gives an act verb the time it has, and press only its child's deadline", async () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "reader-args-"));
    dirs.push(dir);
    const file = path.join(dir, "agent-desktop");
    fs.writeFileSync(file, '#!/bin/sh\nprintf \'{"ok":true,"data":"%s"}\' "$*"\n', { mode: 0o755 });
    const reader = new AgentDesktop(file, () => ({ PATH: process.env.PATH }), path.join(dir, "home"), { cleanupFailed: () => undefined });
    const home = reader.actFolder(1);
    expect(await reader.actPress("escape", home, { windowId: "w-1" }, 3_000)).toBe("press --window-id w-1 -- escape");
    expect(await reader.actClick("@s1:e2", home, 3_000)).toBe("click --timeout-ms 3000 -- @s1:e2");
    fs.writeFileSync(file, '#!/bin/sh\nprintf \'{"ok":true,"data":{"value":"%s"}}\' "$*"\n', { mode: 0o755 });
    expect(await reader.actValue("@s1:e2", home, 3_000)).toBe("get --property value --timeout-ms 3000 -- @s1:e2");
    // A password box, and one that has no value, answer none, which is not an empty one's answer.
    fs.writeFileSync(file, '#!/bin/sh\nprintf \'{"ok":true,"data":{"value":null}}\'\n', { mode: 0o755 });
    expect(await reader.actValue("@s1:e2", home, 3_000)).toBeNull();
    await reader.stop();
  });

  it("calls a page's dialog a dialog where Windows reads it as a window inside the page, and no other window", () => {
    const { tree } = parseSnapshot({ complete: true, tree: { role: "window", name: "A", children: [{ role: "window", name: "문서" }, { role: "document", children: [{ role: "group", children: [{ role: "window", name: "확인" }] }] }] } });
    expect([tree.role, tree.children![0]!.role, tree.children![1]!.children![0]!.children![0]!.role]).toEqual(["window", "window", "dialog"]);
  });

  it("reads an envelope's data, names a permission refusal, and refuses an answer cut at the cap", () => {
    expect(readEnvelope(answer('{"ok":true,"data":[1]}'))).toEqual([1]);
    expect(() => readEnvelope(answer('{"ok":false,"error":{"code":"PERM_DENIED"}}'))).toThrow(expect.objectContaining({ reason: "permission", code: "PERM_DENIED" }));
    // Cut JSON can still parse (a truncated array closed by chance); a cut answer is never read.
    expect(() => readEnvelope(answer('{"ok":true,"data":[]}', { truncated: true }))).toThrow(expect.objectContaining({ code: "too_large" }));
  });

  it("gets the account's folders, PATH and language, and nothing of Hide's or another tool's", () => {
    expect(readerEnvironment({ PATH: "/usr/bin", HOME: "/account-home", LANG: "ko_KR.UTF-8", HIDE_STATE_DIR: "/s", HIDE_INSTALL_CLI: "/x", AGENT_DESKTOP_SESSION: "s1", AGENT_DESKTOP_HOME: "/shared" })).toEqual({ PATH: "/usr/bin", HOME: "/account-home", LANG: "ko_KR.UTF-8" });
  });

  // A shell script stands in for agent-desktop; Windows runs no shebang, and the rule under test is the same there.
  it.skipIf(process.platform === "win32")("ends the read in flight and refuses the queued ones on cancel, removes that pick's state after its child exits and never the next pick's, and on stop waits for its child and starts nothing after", async () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "reader-"));
    dirs.push(dir);
    const file = writeStandIn(dir);
    const home = path.join(dir, "agent-desktop");
    // A run that crashed left a pick's state behind, and an older version its one folder; the next start removes both and nothing else.
    fs.mkdirSync(`${home}-7`, { recursive: true });
    fs.mkdirSync(home);
    fs.mkdirSync(`${home}-notes`);
    const failed: unknown[] = [];
    const reader = new AgentDesktop(file, () => ({ PATH: process.env.PATH }), home, { cleanupFailed: (fields) => failed.push(fields) });
    expect([fs.existsSync(`${home}-7`), fs.existsSync(home), fs.existsSync(`${home}-notes`)]).toEqual([false, false, true]);
    const first = reader.listWindows();
    const queued = reader.listWindows();
    // The child has started once it wrote into its pick's state folder.
    await vi.waitFor(() => expect(fs.existsSync(`${home}-0/refs`)).toBe(true), { timeout: 5_000 });
    reader.cancel();
    const next = reader.listWindows();
    await expect(first).rejects.toBeInstanceOf(AgentDesktopError);
    await expect(queued).rejects.toMatchObject({ code: "cancelled" });
    await expect(next).resolves.toEqual([]);
    expect(fs.existsSync(`${home}-0`)).toBe(false);
    expect(fs.existsSync(`${home}-1/refs`)).toBe(true);
    // Stopping during a read answers only once that child has exited and its pick's folder is gone (a quit waits for this).
    fs.rmSync(`${home}-1/refs`);
    const reading = reader.listWindows();
    await vi.waitFor(() => expect(fs.existsSync(`${home}-1/refs`)).toBe(true), { timeout: 5_000 });
    await reader.stop();
    await expect(reading).rejects.toBeInstanceOf(AgentDesktopError);
    expect(fs.existsSync(`${home}-1`)).toBe(false);
    await expect(reader.listWindows()).rejects.toMatchObject({ code: "stopped" });
    expect(failed).toEqual([]);
  });

  it.skipIf(process.platform === "win32")("tries a held pick folder again and removes it, keeps the running pick's, and on a lasting hold says so without the path at quit and leaves it to the next start", async () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "reader-"));
    dirs.push(dir);
    const file = writeStandIn(dir);
    const home = path.join(dir, "agent-desktop");
    const real = (folder: string) => fs.rmSync(folder, { recursive: true, force: true });

    // Once: the cancelled pick's folder is held at the first try only.
    let holds = 1;
    const failed: unknown[] = [];
    const busy = Object.assign(new Error("resource busy"), { code: "EBUSY" });
    const once = new AgentDesktop(file, () => ({ PATH: process.env.PATH }), home, {
      cleanupFailed: (fields) => failed.push(fields),
      removeFolder: (folder) => {
        if (folder === `${home}-0` && holds-- > 0) throw busy;
        real(folder);
      },
    });
    const first = once.listWindows();
    await vi.waitFor(() => expect(fs.existsSync(`${home}-0/refs`)).toBe(true), { timeout: 5_000 });
    once.cancel();
    await expect(first).rejects.toBeInstanceOf(AgentDesktopError);
    const running = once.listWindows();
    await vi.waitFor(() => expect(fs.existsSync(`${home}-1/refs`)).toBe(true), { timeout: 5_000 });
    // The retry removed the held folder while the next pick's read went on in its own.
    await vi.waitFor(() => expect(fs.existsSync(`${home}-0`)).toBe(false), { timeout: 5_000 });
    expect(fs.existsSync(`${home}-1/refs`)).toBe(true);
    await expect(running).resolves.toEqual([]);
    await once.stop();
    expect(fs.readdirSync(dir).filter((name) => name.startsWith("agent-desktop-"))).toEqual([]);
    expect(failed).toEqual([]);

    // Lasting: the folder stays held through the retries and the quit.
    const lasting = new AgentDesktop(file, () => ({ PATH: process.env.PATH }), home, {
      cleanupFailed: (fields) => failed.push(fields),
      removeFolder: (folder) => {
        if (folder === `${home}-0`) throw busy;
        real(folder);
      },
    });
    await expect(lasting.listWindows()).resolves.toEqual([]);
    await expect(lasting.stop()).rejects.toThrow("reader_state_left");
    expect(failed).toEqual([{ code: "EBUSY", tries: 3, at: "stop" }]);
    expect(JSON.stringify(failed)).not.toContain(dir);
    expect(fs.existsSync(`${home}-0/refs`)).toBe(true);
    // The next start removes it.
    new AgentDesktop(file, () => ({ PATH: process.env.PATH }), home, { cleanupFailed: (fields) => failed.push(fields) });
    expect(fs.existsSync(`${home}-0`)).toBe(false);
  }, 20_000);
});

describe("a quit with nothing left", () => {
  it.skipIf(process.platform === "win32")("is a clean stop: before any pick, and after a pick whose folder Esc's cleanup already removed", async () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "reader-"));
    dirs.push(dir);
    const file = writeStandIn(dir);
    const home = path.join(dir, "agent-desktop");
    const failed: unknown[] = [];
    const tries: string[] = [];
    const options = { cleanupFailed: (fields: unknown) => failed.push(fields), removeFolder: (folder: string) => (tries.push(folder), fs.rmSync(folder, { recursive: true, force: true })) };
    await new AgentDesktop(file, () => ({ PATH: process.env.PATH }), home, options).stop();
    const picked = new AgentDesktop(file, () => ({ PATH: process.env.PATH }), home, options);
    await expect(picked.listWindows()).resolves.toEqual([]);
    picked.cancel();
    await vi.waitFor(() => expect(fs.existsSync(`${home}-0`)).toBe(false), { timeout: 5_000 });
    tries.length = 0;
    await picked.stop();
    expect([failed, tries]).toEqual([[], []]);
  });
});

/** A shell script standing in for agent-desktop: makes the state folder it is given, as the reader does, writes into it, and answers after a second. */
function writeStandIn(dir: string): string {
  const file = path.join(dir, "bin", "agent-desktop");
  fs.mkdirSync(path.dirname(file));
  fs.writeFileSync(file, '#!/bin/sh\nmkdir -p "$AGENT_DESKTOP_HOME"\necho read > "$AGENT_DESKTOP_HOME/refs"\nsleep 1\necho \'{"ok":true,"data":[]}\'\n', { mode: 0o755 });
  return file;
}

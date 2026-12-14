import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { execFileSync } from "node:child_process";
import { checkOutput, extractArchive, holdsPinned, pinnedTarget, tarProgram } from "./agent-desktop.mjs";

const contract = JSON.parse(fs.readFileSync(path.resolve(import.meta.dirname, "..", "..", "contracts", "agent-desktop.json"), "utf8"));
const dirs = [];
afterEach(() => {
  for (const dir of dirs.splice(0)) fs.rmSync(dir, { recursive: true, force: true });
});

describe("the pinned agent-desktop", () => {
  it("is pinned for macOS and Windows on both architectures, each file by its digest, and refused for Linux", () => {
    for (const target of ["darwin-arm64", "darwin-x64", "win32-x64", "win32-arm64"]) {
      const entry = pinnedTarget(contract, target);
      expect(entry.source_url).toMatch(new RegExp(`^https://github\\.com/vercel-labs/agent-desktop/releases/download/v${contract.version.replaceAll(".", "\\.")}/`));
      expect(Object.values(entry.files).every((sha) => /^[0-9a-f]{64}$/.test(sha))).toBe(true);
    }
    expect(() => pinnedTarget(contract, "linux-x64")).toThrow(/pins no agent-desktop for linux-x64/);
  });

  it("keeps a folder only when every file has its pinned digest", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "agent-desktop-pin-"));
    dirs.push(dir);
    fs.writeFileSync(path.join(dir, "agent-desktop"), "reader");
    const sha = crypto.createHash("sha256").update("reader").digest("hex");
    expect(holdsPinned(dir, { "agent-desktop": sha })).toBe(true);
    expect(holdsPinned(dir, { "agent-desktop": "0".repeat(64) })).toBe(false);
    expect(holdsPinned(dir, { "agent-desktop": sha, "agent-desktop-macos-helper": sha })).toBe(false);
  });

  it("refuses an output folder holding anything but the reader's files, and takes an empty or a reader-only one", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "agent-desktop-out-"));
    dirs.push(dir);
    const files = { "agent-desktop": "0".repeat(64) };
    expect(() => checkOutput(path.join(dir, "missing"), files)).not.toThrow();
    fs.writeFileSync(path.join(dir, "agent-desktop"), "old");
    expect(() => checkOutput(dir, files)).not.toThrow();
    fs.writeFileSync(path.join(dir, "notes.md"), "mine");
    expect(() => checkOutput(dir, files)).toThrow(/notes\.md/);
    expect(fs.readFileSync(path.join(dir, "notes.md"), "utf8")).toBe("mine");
  });

  it("unpacks with the system's own tar, on Windows by its full path rather than the first on PATH", () => {
    expect(tarProgram("win32", "C:\\Windows")).toBe("C:\\Windows\\System32\\tar.exe");
    expect(tarProgram("darwin", undefined)).toBe("tar");
  });

  // On a Windows runner Git's GNU tar read `C:\…`, the archive's path and then the destination's, as a remote host and the package failed.
  it("unpacks an archive given by its absolute path into a destination with a drive letter on Windows, on every system", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "agent-desktop-tar-"));
    dirs.push(dir);
    fs.mkdirSync(path.join(dir, "src"));
    fs.writeFileSync(path.join(dir, "src", "agent-desktop"), "reader");
    execFileSync("tar", ["-czf", "reader.tar.gz", "-C", "src", "agent-desktop"], { cwd: dir });
    const into = path.join(dir, "out");
    fs.mkdirSync(into);
    if (process.platform === "win32") expect(into).toMatch(/^[A-Za-z]:\\/);
    extractArchive(path.resolve(dir, "reader.tar.gz"), into);
    expect(fs.readFileSync(path.join(into, "agent-desktop"), "utf8")).toBe("reader");
  });
});

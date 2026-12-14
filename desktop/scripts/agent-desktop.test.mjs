import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { holdsPinned, pinnedTarget } from "./agent-desktop.mjs";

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
});

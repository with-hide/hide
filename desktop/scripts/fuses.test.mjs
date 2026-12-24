import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { applyFuses, assertFuses, DRIVEN_FUSES } from "./fuses.mjs";

// An Electron binary as the fuses see it (electronjs.org, Electron Fuses): the
// sentinel, the wire's version and length, then one byte per fuse in Electron's
// order, '1' for on. Every fuse starts on.
const SENTINEL = "dL7pKGdnNz796PbbjQWNKmHXBZaB9tsX";
const HEAD = `program${SENTINEL}\u0001\u0008`;

let folder;
let electron;
beforeEach(() => {
  folder = fs.mkdtempSync(path.join(os.tmpdir(), "hide-fuses-"));
  electron = path.join(folder, "electron");
  fs.writeFileSync(electron, `${HEAD}11111111rest`, "latin1");
});
afterEach(() => fs.rmSync(folder, { recursive: true, force: true }));

const wire = () => fs.readFileSync(electron, "latin1").slice(HEAD.length, HEAD.length + 8);

describe("the shipped fuses", () => {
  it("turn off Node mode, NODE_OPTIONS, the debugger and the file: privileges, and nothing else", async () => {
    await applyFuses(electron);
    expect(wire()).toBe("01001110");
    await assertFuses(electron);
  });

  it("fail a package that has any one of them on", async () => {
    for (const shipped of ["11001110", "01101110", "01011110", "01001111"]) {
      fs.writeFileSync(electron, `${HEAD}${shipped}rest`, "latin1");
      await expect(assertFuses(electron), shipped).rejects.toThrow(/fuse is not off/);
    }
  });

  it("open only the debugger for a copy a test drives, which then fails as a package", async () => {
    await applyFuses(electron, { fuses: DRIVEN_FUSES });
    expect(wire()).toBe("01011110");
    await expect(assertFuses(electron)).rejects.toThrow(/EnableNodeCliInspectArguments/);
  });
});

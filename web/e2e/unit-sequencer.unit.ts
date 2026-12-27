// Every unit test file runs in one shard and no other, and the largest are dealt apart (`unit-sequencer.ts`).
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { expect, onTestFinished, test } from "vitest";
import type { TestSpecification, Vitest } from "vitest/node";
import UnitSequencer from "./unit-sequencer";

test("deals each file to one shard, the largest apart, whatever order they are listed in", async () => {
  const dir = mkdtempSync(path.join(tmpdir(), "unit-shards-"));
  onTestFinished(() => rmSync(dir, { recursive: true, force: true }));
  const sizes = { a: 900, b: 800, c: 700, d: 300, e: 200, f: 100, g: 100 };
  const files = Object.entries(sizes).map(([name, bytes]) => {
    const moduleId = path.join(dir, name);
    writeFileSync(moduleId, "x".repeat(bytes));
    return { moduleId } as TestSpecification;
  });
  const dealt = async (index: number, listed: TestSpecification[]) => {
    const shard = await new UnitSequencer({ config: { shard: { index, count: 3 } } } as Vitest).shard(listed);
    return shard.map((file) => path.basename(file.moduleId)).join("");
  };
  const listed = [files, [...files].reverse(), files];
  expect(await Promise.all([1, 2, 3].map((index) => dealt(index, listed[index - 1]!)))).toEqual(["afg", "be", "cd"]);
});

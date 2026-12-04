import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { testLines } from "./e2e-test-lines.mjs";

// A spec's shape as the e2e suite writes them: tests at the top, in a describe, in a loop,
// with options and a modifier, beside the calls that declare no test.
const SPEC = [
  'import { expect, test } from "./platform-fixture";', // 1
  "", // 2
  "test.beforeEach(async ({ page }) => {", // 3
  '  await page.goto("/");', // 4
  "});", // 5
  "", // 6
  'test("a plain test", async ({ page }) => {', // 7
  '  test.skip(process.platform === "win32", "not on Windows");', // 8
  '  await test.step("a step", async () => {', // 9
  "    await expect(page).toHaveTitle(/hide/);", // 10
  "  });", // 11
  "});", // 12
  "", // 13
  'test.describe("a group", () => {', // 14
  '  test("a test with options", { tag: "@platform" }, async () => {', // 15
  "    expect(1).toBe(1);", // 16
  "  });", // 17
  '  for (const name of ["a", "b"]) {', // 18
  "    test(`a looped test ${name}`, async () => {", // 19
  "      expect(name).toBeTruthy();", // 20
  "    });", // 21
  "  }", // 22
  "});", // 23
  "", // 24
  'test.fixme("a test to fix", async () => {});', // 25
  "", // 26
].join("\n");

describe("the lines each test of a spec spans", () => {
  it("names each test call from the line Playwright lists it on to its closing line", () => {
    expect(testLines(SPEC)).toEqual([[7, 12], [15, 17], [19, 21], [25, 25]]);
  });

  it("prints every named spec's tests as JSON when run as the repeat lane runs it", () => {
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), "e2e-test-lines-"));
    try {
      const spec = path.join(folder, "a.spec.ts");
      fs.writeFileSync(spec, SPEC);
      const script = fileURLToPath(new URL("./e2e-test-lines.mjs", import.meta.url));
      const printed = JSON.parse(execFileSync(process.execPath, [script, spec], { encoding: "utf8" }));
      expect(printed).toEqual({ [spec]: [[7, 12], [15, 17], [19, 21], [25, 25]] });
    } finally {
      fs.rmSync(folder, { recursive: true, force: true });
    }
  });
});

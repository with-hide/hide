// The busiest processes a failed unit test logs, run against the real runner
// in the Windows check lane. Windows only, declared so Vitest lists them only there.
import { describe, expect, test } from "vitest";
import { windowsBusiestProcesses } from "./platform-fixture";

describe.runIf(process.platform === "win32")("on Windows", () => {
  test("the busiest Windows processes are named with their processor seconds and memory", { timeout: 30_000 }, () => {
    const [busiest, available, ...rest] = windowsBusiestProcesses();
    expect(busiest).toMatch(/^busiest: [^,]+ \d+ s \d+ MB(, [^,]+ \d+ s \d+ MB){7}$/);
    expect(available).toMatch(/^available memory: \d+ MB$/);
    expect(rest).toEqual([]);
  });
});

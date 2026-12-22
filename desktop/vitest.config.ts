import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    // Outside CI a unit run leaves most processors to the person at the computer;
    // a caller's `--maxWorkers` still wins (docs/build/entrypoints.md).
    maxWorkers: process.env.CI ? undefined : "25%",
    include: ["src/**/*.test.ts", "scripts/**/*.test.mjs", "e2e/fixture-cleanup.unit.ts", "e2e/native-teardown.unit.ts", "e2e/windows-processes.unit.ts"],
  },
});

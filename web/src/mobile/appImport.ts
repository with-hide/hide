// The first import of the phone app in a test file, for the phone's own tests.

import { beforeAll, vi } from "vitest";

/**
 * How long a test file's first import of the phone app may take: it transforms the app's whole module graph, which on a Windows
 * runner beside the other test files ran past vitest's 10 s default for a hook, in a file that took 18 to 38 s there as a whole.
 * A hang guard for that import, above the slowest whole file seen, not a bound on how fast it should be.
 */
const FIRST_IMPORT_BUDGET_MS = 60_000;

/**
 * The app's modules that hold no state, only tables built from data at import: the file icons, whose 1252 pictures are one module
 * each. Each test's `vi.resetModules()` would read them all again, half of every import's cost, which on a slow Windows runner ran
 * a test past vitest's 5 s (issue 4070 of with-hide/hide). A module mocked with its own exports is kept across
 * `vi.resetModules()`, so they are read once per file and every test still draws the real ones. The message catalogs are not
 * kept: i18next writes into the objects it is handed, so a kept catalog would carry one test's resources into the next.
 */
const STATELESS = ["../fileIcons"] as const;

/**
 * Imports the phone app once before the file's tests, with `socket` as the page's `WebSocket`, so the first test's budget is for
 * what it asserts and the import's cost is paid here, under a budget of its own; the `STATELESS` modules it imports stay for the
 * file's later imports.
 */
export function importAppFirst(socket: unknown): void {
  beforeAll(async () => {
    for (const path of STATELESS) vi.doMock(path, (original) => original());
    vi.stubGlobal("WebSocket", socket);
    try {
      await import("./App");
    } finally {
      vi.unstubAllGlobals();
    }
  }, FIRST_IMPORT_BUDGET_MS);
}

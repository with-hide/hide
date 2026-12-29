// What a spec reads at the moment one of its waits gives up, kept with the failure.
// A wait that times out says only what it saw last; for a flake that does not reproduce
// the other side of the race (what the engine holds, what the page drew) is gone by the time
// anyone looks, so the spec records both when it throws. The step's own error is rethrown
// unchanged: this explains a failure and never absorbs one.
import { test, type Page } from "@playwright/test";

/**
 * Runs `step`; if it throws, logs and attaches `read()`'s answer under `label`, then rethrows the same error.
 * A read nests page and daemon reads in one object, and a nested read left unawaited would serialize as `{}`;
 * every promise inside the answer is settled first, and one that rejects is kept as its reason.
 */
export async function dumpOnFailure<T>(label: string, read: () => unknown, step: () => Promise<T>): Promise<T> {
  try {
    return await step();
  } catch (error) {
    let dump: string;
    try { dump = JSON.stringify(await settled(read())); } catch (reading) { dump = JSON.stringify({ unavailable: String(reading) }); }
    console.log(`[failure dump] ${label}: ${dump}`);
    try { await test.info().attach(label, { body: dump, contentType: "application/json" }); } catch { /* no test is running: the log line above stands */ }
    throw error;
  }
}

/** `value` with every promise in it, at any depth of arrays and plain objects, replaced by what it resolved to. */
async function settled(value: unknown): Promise<unknown> {
  let resolved: unknown;
  try { resolved = await value; } catch (reading) { return { unavailable: String(reading) }; }
  if (Array.isArray(resolved)) return Promise.all(resolved.map(settled));
  if (resolved !== null && typeof resolved === "object" && Object.getPrototypeOf(resolved) === Object.prototype) {
    return Object.fromEntries(await Promise.all(Object.entries(resolved).map(async ([key, field]) => [key, await settled(field)])));
  }
  return resolved;
}

/** The agent tab strip as the page drew it: each tab's id, label and whether it is selected. */
export function pageTabs(page: Page): Promise<unknown> {
  return page.locator("[data-agent-tab-bar] [role=tab]").evaluateAll((tabs) =>
    tabs.map((tab) => ({ tab: tab.getAttribute("data-tab"), selected: tab.getAttribute("aria-selected"), text: (tab.textContent ?? "").trim() })),
  );
}

/** Failed requests one page keeps for its dump; past it only the count grows. */
export const FAILED_REQUESTS_KEPT = 32;

type FailedRequests = { kept: string[]; past: number };
const failedRequests = new WeakMap<Page, FailedRequests>();

/**
 * Keeps the requests `page` makes that end without an answer, the first
 * `FAILED_REQUESTS_KEPT` of them with Chromium's reason, for `pageSide` to
 * report when a wait gives up. A lost request raises no page error, and an
 * asset lost this way leaves the shell unmounted; a passing test prints
 * nothing, and the record goes with the page when it closes. Paths only: the
 * page address's hash carries the daemon's token.
 */
export function keepFailedRequests(page: Page): void {
  if (failedRequests.has(page)) return;
  const record: FailedRequests = { kept: [], past: 0 };
  failedRequests.set(page, record);
  page.on("requestfailed", (request) => {
    if (record.kept.length < FAILED_REQUESTS_KEPT) record.kept.push(`${new URL(request.url()).pathname} ${request.failure()?.errorText ?? ""}`);
    else record.past += 1;
  });
  page.once("close", () => failedRequests.delete(page));
}

/**
 * How far the page got toward the shell: its load state, whether the app
 * mounted and which screen it shows, the projects its sidebar lists, each
 * request it made with the status it got (0 for one that never answered) and
 * the failed requests `keepFailedRequests` kept, so a shell that never drew
 * says whether an asset, the socket or the snapshot stopped it. Paths only:
 * the address's hash carries the daemon's token.
 */
export async function pageSide(page: Page): Promise<unknown> {
  const failed = failedRequests.get(page) ?? null;
  const drawn = await page.evaluate(() => {
    const requests = performance.getEntriesByType("resource").map((entry) => {
      const timing = entry as PerformanceResourceTiming;
      return { path: new URL(timing.name).pathname, status: timing.responseStatus, ms: Math.round(timing.duration) };
    });
    const navigation = performance.getEntriesByType("navigation")[0] as PerformanceNavigationTiming | undefined;
    return {
      path: location.pathname,
      readyState: document.readyState,
      document: navigation?.responseStatus ?? null,
      mounted: (document.getElementById("root")?.childElementCount ?? 0) > 0,
      center: document.querySelector("[data-center-screen]")?.getAttribute("data-center-screen") ?? null,
      main: document.querySelector("[data-main-screen]") !== null,
      connection: (window as Window & { __hideProbe?: { connection: () => string } }).__hideProbe?.connection() ?? null,
      projects: [...document.querySelectorAll("nav[data-sidebar] [data-project] [data-row-name]")].map((row) => row.textContent?.trim() ?? ""),
      renderFailures: [...document.querySelectorAll("[data-render-failed]")].map((node) => node.getAttribute("data-render-failed")),
      renderDiagnostics: (window as Window & { __hideProbe?: { diagnostics: () => string[] } }).__hideProbe?.diagnostics().filter((line) => line.startsWith("render_failed ")).slice(-8) ?? [],
      requests,
    };
  });
  return { ...drawn, failed: failed && { kept: [...failed.kept], past: failed.past } };
}

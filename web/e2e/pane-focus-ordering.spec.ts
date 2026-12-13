import { expect, test, type CDPSession, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { corePaneFocus, withControl } from "./daemon-actions";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { dumpOnFailure, pageSide } from "./failure-dump";
import { enterWorkspace, screenshot } from "./wire";

type Diagnostic = { kind: string; message: string; occurred_at: number };

/** The diagnostics list the page is sent, with a count of every frame. */
function observeDiagnostics(page: Page): (() => Diagnostic[]) & { frames: () => number } {
  let diagnostics: Diagnostic[] = [];
  let frames = 0;
  page.on("websocket", (socket) => socket.on("framereceived", ({ payload }) => {
    frames += 1;
    const frame = JSON.parse(String(payload)) as {
      type: string; payload?: { rest?: { status?: { diagnostics?: Diagnostic[] } } };
    };
    if ((frame.type === "snapshot" || frame.type === "delta") && frame.payload?.rest?.status?.diagnostics) {
      diagnostics = frame.payload.rest.status.diagnostics;
    }
  }));
  return Object.assign(() => diagnostics, { frames: () => frames });
}

/**
 * How many pane focus requests the core made for focus changes it was sent,
 * counted in its own log, which it writes in order under the runtime's lock.
 * The core also tells the engine again on its own when a layout frame from
 * before its last move names another pane (`pane.focus.corrected`,
 * hide-core/AGENTS.md, Runtime Architecture): that record comes right before
 * the `pane.focus.requested` it makes, so it is taken off. Counting every
 * request equated those corrections with clicks: the count passed the page's
 * changes and the wait failed (with-hide/hide#3375), or reached it before the
 * last click's request and the wait ended early.
 */
function focusRequestsAsked(daemon: Daemon): number {
  const records = ["core.previous.jsonl", "core.jsonl"].flatMap((name) => {
    const file = path.join(daemon.stateDir, "Logs", name);
    if (!fs.existsSync(file)) return [];
    // The writer may be appending the last record; only complete lines count.
    return fs.readFileSync(file, "utf8").split("\n").slice(0, -1).map((line) => JSON.parse(line) as { kind?: string });
  });
  const count = (kind: string) => records.filter((record) => record.kind === kind).length;
  return count("pane.focus.requested") - count("pane.focus.corrected");
}

/** Passive evidence only: retain the last 64 outgoing focus messages without
 * changing the page's send, focus actions, or the test's behavior assertions. */
function observeFocusFrames(page: Page) {
  const limit = 64;
  const records: { occurred_at: number; kind: string; pane_id: string }[] = [];
  let evicted = 0;
  let lastPane: string | undefined;
  let changes = 0;
  let completedClicks = 0;
  page.on("websocket", (socket) => socket.on("framesent", ({ payload }) => {
    if (typeof payload !== "string") return;
    let frame: { kind?: string; payload?: { pane_id?: string; action?: string } };
    try {
      const parsed: unknown = JSON.parse(payload);
      if (!parsed || typeof parsed !== "object") return;
      frame = parsed as typeof frame;
    } catch {
      // Unstructured traffic supplies no focus evidence.
      return;
    }
    const kind = frame.kind;
    if (kind === "terminal_mouse" && frame.payload?.action === "release") {
      completedClicks += 1;
      return;
    }
    const paneId = frame.payload?.pane_id;
    if (kind !== "focus_pane" && kind !== "remote_control") return;
    if (kind === "remote_control" && frame.payload?.action !== "focus_pane") return;
    if (typeof paneId !== "string") return;
    if (paneId !== lastPane) {
      changes += 1;
      lastPane = paneId;
    }
    if (records.length === limit) {
      records.shift();
      evicted += 1;
    }
    records.push({ occurred_at: Date.now(), kind, pane_id: paneId });
  }));
  return {
    completedClicks: () => completedClicks,
    changes: () => changes,
    lastPane: () => lastPane,
    save: () => test.info().attach("pane-focus-sent", {
      contentType: "application/json",
      body: Buffer.from(JSON.stringify({ record_limit: limit, evicted, records })),
    }),
  };
}

/** The page on `daemon`'s two panes, with the clicks and the facts the burst tests read: the same on either engine. */
async function focusHarness(page: Page, daemon: Daemon, panes: readonly string[], focusFrames: ReturnType<typeof observeFocusFrames>, mark: (stage: string) => void) {
  const diagnostics = observeDiagnostics(page);
  await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
  await enterWorkspace(page, "fixture");
  const [first] = panes as [string, string];
  const views = panes.map((pane) => page.locator(`[data-pane-view="${pane}"]`));
  // A run on Windows once found no `[data-pane-view]` for the first pane five
  // seconds after the workspace was open (with-hide/hide-private#442); the dump
  // says what the page drew instead, which the daemon's log cannot.
  await dumpOnFailure("fixture panes", () => pageSide(page), async () => {
    for (const pane of views) await expect(pane).toHaveAttribute("data-transport", "controlling");
  });
  const boxes = await Promise.all(views.map((pane) => pane.boundingBox()));
  // These polls read captured diagnostics in memory or the core's small log
  // file, without browser or engine I/O. Observe acceptance promptly within
  // the unchanged timeout.
  const focusObservation = { intervals: [25] };
  let lastClickAt = 0;
  const click = async (index: number) => {
    const box = boxes[index]!;
    lastClickAt = Date.now();
    await page.mouse.click(box.x + 100, box.y + 100);
  };
  const clickBurst = async (mouse: CDPSession) => {
    const completedAfter = focusFrames.completedClicks() + 40;
    const inputs: Promise<unknown>[] = [];
    lastClickAt = Date.now();
    // Use the same trusted Chromium input as page.mouse, queued in order.
    // Awaiting 40 separate browser round trips can outlast the held
    // request's real five-second deadline on a loaded macOS runner.
    for (let i = 0; i < 20; i += 1) {
      for (const index of [1, 0]) {
        const box = boxes[index]!;
        const point = { x: box.x + 100, y: box.y + 100 };
        inputs.push(mouse.send("Input.dispatchMouseEvent", { ...point, type: "mouseMoved", buttons: 0 }));
        inputs.push(mouse.send("Input.dispatchMouseEvent", { ...point, type: "mousePressed", button: "left", buttons: 1, clickCount: 1 }));
        inputs.push(mouse.send("Input.dispatchMouseEvent", { ...point, type: "mouseReleased", button: "left", buttons: 0, clickCount: 1 }));
      }
    }
    mark("cdp.inputs.before");
    await Promise.all(inputs);
    mark("cdp.inputs.after");
    // ACKs from the separate CDP session do not fence frame observation.
    // Each real mouseup sends a terminal_mouse release after its focus event on the
    // same WebSocket. The last click fences every earlier focus frame.
    mark("cdp.processed.before");
    await expect.poll(() => focusFrames.completedClicks(), focusObservation).toBe(completedAfter);
    mark("cdp.processed.after");
  };
  const requested = () => diagnostics().filter((entry) => entry.kind === "pane.focus.requested");
  const confirmed = () => {
    const last = diagnostics().filter((entry) => entry.kind.startsWith("pane.focus")).at(-1);
    return last?.kind === "pane.focus"
      && last.message.startsWith(`Pane ${first} focus confirmed`)
      && last.occurred_at >= lastClickAt;
  };
  return { diagnostics, views, focusObservation, click, clickBurst, requested, confirmed };
}

test("keys typed after rapid pane clicks reach the last pane", { tag: "@platform" }, async ({ page }) => {
  const fixture = await startFixture();
  const focusFrames = observeFocusFrames(page);
  let daemon: Daemon | undefined;
  let mouse: CDPSession | undefined;
  try {
    daemon = await startHided(fixture, "focus-keys");
    const live = daemon;
    const [first] = fixture.panes;
    const { diagnostics, views: panes, focusObservation, clickBurst, confirmed } = await focusHarness(page, live, fixture.panes, focusFrames, () => {});
    await withControl(live, (control) => control.until((rest) => corePaneFocus(rest) === first || undefined, `the focus of ${first}`, 20_000));
    mouse = await page.context().newCDPSession(page);
    // The page has sent every click when the burst returns, not hided accepted
    // them: confirming a request that was not the last one is not the burst's
    // end. Every focus change the page sent is observed asked of the engine,
    // once each, so the last confirmation is the last click's.
    const askedBefore = focusRequestsAsked(live);
    const sentBefore = focusFrames.changes();
    await clickBurst(mouse);
    await expect.poll(() => focusRequestsAsked(live), focusObservation).toBe(askedBefore + focusFrames.changes() - sentBefore);
    await expect.poll(confirmed, focusObservation).toBe(true);
    // Playwright sees a frame on the wire before the page's handler runs it, so
    // every frame seen has to have reached the page before its focus is read.
    await expect.poll(() => page.evaluate(() => window.__hideProbe?.arrivals() ?? 0), focusObservation).toBeGreaterThanOrEqual(diagnostics.frames());
    // The keys go to the terminal that holds the keyboard, which follows the snapshot.
    await expect(panes[0].locator(".xterm-helper-textarea")).toBeFocused();
    await expect(panes[0]).toHaveAttribute("data-focused", "true");
    await withControl(live, (control) => control.until((rest) => corePaneFocus(rest) === first || undefined, `the focus of ${first}`, 20_000));
    const marker = "FOCUS_ORDERING_INPUT";
    await page.keyboard.type(marker);
    await expect.poll(() => fs.readFileSync(fixture.inputLogs[0], "utf8")).toContain(marker);
    expect(fs.readFileSync(fixture.inputLogs[1], "utf8")).not.toContain(marker);
    await screenshot(page, "pane-focus-ordering-last-click");
  } finally {
    try {
      await mouse?.detach();
    } finally {
      try {
        daemon?.stop();
      } finally {
        try {
          fixture.stop();
        } finally {
          await focusFrames.save();
        }
      }
    }
  }
});

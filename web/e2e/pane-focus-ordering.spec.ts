import { expect, test, type CDPSession, type Page } from "@playwright/test";
import fs from "node:fs";
import { corePaneFocus, coreRecords, withControl } from "./daemon-actions";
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
 * Read acceptance and confirmation from the same ordered log. The page can
 * still be showing an earlier confirmation. The core also requests focus
 * itself after a stale layout, logging pane.focus.corrected just before
 * pane.focus.requested. Counting those as clicks ends the wait early or
 * overshoots the expected count (with-hide/hide#3375).
 */
function focusProgress(daemon: Daemon, target: string) {
  const records = coreRecords(daemon);
  const count = (kind: string) => records.filter((record) => record.kind === kind).length;
  const last = records.filter(({ kind }) => kind === "pane.focus" || kind === "pane.focus.requested").at(-1);
  return {
    changes: count("pane.focus.requested") - count("pane.focus.corrected"),
    confirmed: last?.kind === "pane.focus" && last.message?.startsWith(`Pane ${target} focus confirmed`),
  };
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
    save: () => test.info().attach("pane-focus-sent", {
      contentType: "application/json",
      body: Buffer.from(JSON.stringify({ record_limit: limit, evicted, records })),
    }),
  };
}

/** The page on `daemon`'s two panes, with the clicks and the observations needed to check the result. */
async function focusHarness(page: Page, daemon: Daemon, panes: readonly string[], focusFrames: ReturnType<typeof observeFocusFrames>) {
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
  const clickBurst = async (mouse: CDPSession) => {
    const completedAfter = focusFrames.completedClicks() + 40;
    const inputs: Promise<unknown>[] = [];
    lastClickAt = Date.now();
    // Use the same trusted Chromium input as page.mouse, queued in order.
    // Queue the whole burst without waiting for a round trip per click.
    for (let i = 0; i < 20; i += 1) {
      for (const index of [1, 0]) {
        const box = boxes[index]!;
        const point = { x: box.x + 100, y: box.y + 100 };
        inputs.push(mouse.send("Input.dispatchMouseEvent", { ...point, type: "mouseMoved", buttons: 0 }));
        inputs.push(mouse.send("Input.dispatchMouseEvent", { ...point, type: "mousePressed", button: "left", buttons: 1, clickCount: 1 }));
        inputs.push(mouse.send("Input.dispatchMouseEvent", { ...point, type: "mouseReleased", button: "left", buttons: 0, clickCount: 1 }));
      }
    }
    await Promise.all(inputs);
    // ACKs from the separate CDP session do not fence frame observation.
    // Each real mouseup sends a terminal_mouse release after its focus event on the
    // same WebSocket. The last click fences every earlier focus frame.
    await expect.poll(() => focusFrames.completedClicks(), focusObservation).toBe(completedAfter);
  };
  const confirmed = () => {
    const last = diagnostics().filter((entry) => entry.kind.startsWith("pane.focus")).at(-1);
    return last?.kind === "pane.focus"
      && last.message.startsWith(`Pane ${first} focus confirmed`)
      && last.occurred_at >= lastClickAt;
  };
  return { diagnostics, views, focusObservation, clickBurst, confirmed };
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
    const { diagnostics, views: panes, focusObservation, clickBurst, confirmed } = await focusHarness(page, live, fixture.panes, focusFrames);
    await withControl(live, (control) => control.until((rest) => corePaneFocus(rest) === first || undefined, `the focus of ${first}`, 20_000));
    mouse = await page.context().newCDPSession(page);
    const before = focusProgress(live, first).changes;
    const sentBefore = focusFrames.changes();
    await clickBurst(mouse);
    // The daemon must process the burst and confirm its final target before
    // the page and keyboard checks. An earlier confirmation cannot satisfy both.
    await expect.poll(() => focusProgress(live, first), focusObservation).toEqual({
      changes: before + focusFrames.changes() - sentBefore,
      confirmed: true,
    });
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

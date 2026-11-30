// Another computer's screen in this window runs this window's shortcuts
// (UI_BEHAVIOR.md, Device rail, Another computer's screen): two candidates
// paired by link on this Mac, the guest's window showing the host's screen.
// A chord the operator rebinds in the window's own Settings › Shortcuts
// works on that screen, and neither the window's old chord nor the host
// core's own browser chord does; nothing is written to the host's core.
// An e2e because the flow crosses the window's Settings, the host, the
// preload, the page and the host's core, which no unit test sees together.
import { expect, type ElectronApplication } from "@playwright/test";
import { spawnSync } from "node:child_process";
import { connectControl, useControl } from "../../web/e2e/hided-control.mjs";
import { quietFor } from "../../web/e2e/wait";
import { pairCandidates } from "./device-lan-fixture";
import { connectHome, HIDE_CLI, isolate, launch, screenshot, test, type Isolated } from "./fixture";
import { finishNative } from "./native-teardown";

test.describe.configure({ timeout: 120_000 }); // wait-ok: two candidates start, pair and load a screen
test.skip(process.platform !== "darwin", "the chords are macOS's; the window's key system on Windows and Linux is held by keyboard.remote.test.ts");

/** A candidate that pairs by link on loopback only. */
function candidate(label: string, machine: string): Isolated {
  const run = isolate({}, label);
  run.env.HIDE_MACHINE_ID = machine;
  run.env.HIDE_PEER_DIRECT = "127.0.0.1:0";
  run.env.HIDE_RELAY_URL = "ws://127.0.0.1:9/ws";
  return run;
}

test("a chord rebound in the window's Settings works on another computer's screen, and the old ones do not", async () => {
  const host = candidate("keys-host", "keys-host");
  const guest = candidate("keys-guest", "keys-guest");
  // The window speaks Korean, which the screen speaks too while its own operator chose none.
  guest.env.HIDE_DESKTOP_SYSTEM_LANGUAGE = "ko-KR";
  let app: ElectronApplication | null = null;
  const failures: unknown[] = [];
  try {
    const hostDaemon = await connectHome(host);
    await connectHome(guest);
    await pairCandidates(hostDaemon, guest);
    // Both candidates run on this Mac; the window names the other one as an operator would.
    const renamed = spawnSync(HIDE_CLI, ["device", "rename", "keys-host", "Studio Mac"], { env: guest.env, encoding: "utf8", timeout: 20_000 }); // wait-ok: a local rename answers at once
    expect(renamed.status, renamed.stderr).toBe(0);
    const launched = await launch(guest.env);
    app = launched.app;
    const window = launched.page;

    // The window's own Settings: the sidebar list switch moves from ⇧⌘B to ⇧⌘Y.
    await window.locator("[data-open-settings]").click();
    await window.locator('[data-settings-tab="shortcuts"]').click();
    await window.locator('[data-shortcut-record="toggle_sidebar_lens"]').click();
    await window.keyboard.press("Meta+Shift+KeyY");
    await expect(window.locator('[data-shortcut-effective="toggle_sidebar_lens"]')).toHaveText("⇧⌘Y");
    await window.keyboard.press("Escape");

    const tile = window.locator('[data-rail-tile="keys-host"]');
    await expect(tile).toHaveAttribute("data-rail-connected", "true");
    await tile.click();
    await expect.poll(() => app!.context().pages().some((page) => page.url() === "hide-remote://keys-host/")).toBe(true);
    const screen = app.context().pages().find((page) => page.url() === "hide-remote://keys-host/")!;
    await expect(screen.locator("[data-sidebar]").first()).toBeVisible();

    type HostState = { ui_state?: { sidebar_lens?: string; shortcut_bindings?: Record<string, string> } };
    await useControl(await connectControl(hostDaemon), async (control) => {
      const lens = () => control.until((rest) => ({ now: (rest as HostState).ui_state?.sidebar_lens }), "the host's snapshot");
      const before = (await lens()).now;
      // A fresh core shows the Projects list; the switch steps Projects, Tasks, PRs.
      expect(before ?? "projects").toBe("projects");
      // Neither the window's old chord nor the host core's own browser chord moves the list.
      await screen.keyboard.press("Meta+Shift+KeyB");
      await screen.keyboard.press("Alt+Shift+KeyB");
      await quietFor(screen, 600, "neither old chord moves the list");
      expect((await lens()).now).toBe(before);
      // The window's new chord moves it one step.
      await screen.keyboard.press("Meta+Shift+KeyY");
      const moved = await control.until((rest) => ((rest as HostState).ui_state?.sidebar_lens !== before ? (rest as HostState) : false), "the screen's list switch");
      expect(moved.ui_state?.sidebar_lens).toBe("tasks");
      // The app menu holds the same chord; it must not run the step a second time.
      await quietFor(screen, 600, "the chord is handled once, by the page");
      expect((await lens()).now).toBe("tasks");
      // The window's set did not reach that computer's core.
      expect(moved.ui_state?.shortcut_bindings ?? {}).toEqual({});
    });

    // That screen's Settings › Shortcuts lists the window's chords and edits nothing.
    await screen.locator("[data-open-settings]").click();
    await screen.locator('[data-settings-tab="shortcuts"]').click();
    await expect(screen.locator("[data-shortcut-follows]")).toContainText("Studio Mac");
    await expect(screen.locator('[data-shortcut-effective="toggle_sidebar_lens"]')).toHaveText("⇧⌘Y");
    await expect(screen.locator("[data-shortcut-record]")).toHaveCount(0);
    await screenshot(screen, "remote-shortcuts-follow-window");
  } catch (error) {
    failures.push(error);
  }
  await finishNative(failures, [
    ["close the window", async () => { await app?.close(); }],
    ["clean the guest", () => guest.cleanup()],
    ["clean the host", () => host.cleanup()],
  ]);
});

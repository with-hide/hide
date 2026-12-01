// Another computer's Settings copy this window's computer's settings there,
// once (docs/ui-behavior/settings.md, Copying settings from the window's
// computer; mission-121): two candidates paired by link on this Mac, the
// window's computer showing the server's screen. The header's button asks the
// window's computer, the preview dims what is already the same, the copy
// writes the chosen items into the server's own settings, and the result
// says how it ended. The window's own Settings have no such button.
// An e2e because the flow crosses the screen, the server's core, the two
// cores' own stream and the window's computer's core, which no unit test
// sees together.
import { expect, type ElectronApplication } from "@playwright/test";
import { spawnSync } from "node:child_process";
import { connectControl, useControl } from "../../web/e2e/hided-control.mjs";
import { pairCandidates } from "./device-lan-fixture";
import { connectHome, HIDE_CLI, isolate, launch, screenshot, test, type Isolated } from "./fixture";
import { finishNative } from "./native-teardown";

test.describe.configure({ timeout: 120_000 }); // wait-ok: two candidates start, pair and load a screen

/** A candidate that pairs by link on loopback only. */
function candidate(label: string, machine: string): Isolated {
  const run = isolate({}, label);
  run.env.HIDE_MACHINE_ID = machine;
  run.env.HIDE_PEER_DIRECT = "127.0.0.1:0";
  run.env.HIDE_RELAY_URL = "ws://127.0.0.1:9/ws";
  return run;
}

/** Both candidates run on this Mac; each names the other as an operator would. */
function rename(run: Isolated, device: string, name: string): void {
  const renamed = spawnSync(HIDE_CLI, ["device", "rename", device, name], { env: run.env, encoding: "utf8", timeout: 20_000 }); // wait-ok: a local rename answers at once
  expect(renamed.status, renamed.stderr).toBe(0);
}

type Mission = { ui_state?: { conductor_settings?: { concurrency?: number; default_strength?: string }; agent_sleep_after_hours?: number | null } };

test("the window's computer copies its settings onto the server whose Settings it shows", async () => {
  const server = candidate("copy-server", "copy-server");
  const window = candidate("copy-window", "copy-window");
  window.env.HIDE_DESKTOP_SYSTEM_LANGUAGE = "ko-KR";
  let app: ElectronApplication | null = null;
  const failures: unknown[] = [];
  try {
    const serverDaemon = await connectHome(server);
    const windowDaemon = await connectHome(window);
    await pairCandidates(serverDaemon, window);
    rename(window, "copy-server", "Mac mini");
    rename(server, "copy-window", "MacBook Pro");
    // The window's computer starts missions differently from the server's defaults.
    await useControl(await connectControl(windowDaemon), async (control) => {
      control.send("conductor_settings_set", { concurrency: 4, default_strength: "thorough" });
      control.send("agent_sleep_set", { after_hours: 2 });
      await control.until((rest) => (rest as Mission).ui_state?.conductor_settings?.concurrency === 4 && (rest as Mission).ui_state?.agent_sleep_after_hours === 2, "the window's computer's mission and sleep settings");
    });
    const launched = await launch(window.env);
    app = launched.app;

    // The window's own Settings copy nothing.
    await launched.page.locator("[data-open-settings]").click();
    await expect(launched.page.locator("[data-settings-page]")).toBeVisible();
    await expect(launched.page.locator("[data-settings-copy-open]")).toHaveCount(0);
    await launched.page.keyboard.press("Escape");

    const tile = launched.page.locator('[data-rail-tile="copy-server"]');
    await expect(tile).toHaveAttribute("data-rail-connected", "true");
    await tile.click();
    await expect.poll(() => app!.context().pages().some((page) => page.url() === "hide-remote://copy-server/")).toBe(true);
    const screen = app.context().pages().find((page) => page.url() === "hide-remote://copy-server/")!;
    await expect(screen.locator("[data-sidebar]").first()).toBeVisible();

    await screen.locator("[data-open-settings]").click();
    await screen.locator('[data-settings-tab="conductor"]').click();
    const button = screen.locator("[data-settings-copy-open]");
    await expect(button).toHaveText("MacBook Pro에서 설정 복사");
    await screenshot(screen, "settings-copy-button");
    await button.click();

    // The preview: the mission differs, the appearance is the same on two fresh candidates.
    const dialog = screen.locator('[data-settings-copy="preview"]');
    await expect(dialog.locator('[data-settings-copy-row="mission"]')).toContainText("동시 4개");
    await expect(dialog.locator('[data-settings-copy-row="sleep_after"]')).toHaveAttribute("data-settings-copy-same", "false");
    await expect(dialog.locator('[data-settings-copy-row="appearance"]')).toHaveAttribute("data-settings-copy-same", "true");
    await expect(dialog.locator('[data-settings-copy-group="not_copied"]')).toContainText("에이전트 로그인");
    const apply = dialog.locator("[data-settings-copy-apply]");
    await expect(apply).not.toHaveAttribute("data-settings-copy-apply", "0");
    await screenshot(screen, "settings-copy-preview");
    await apply.click();

    // The result: one success line, and the server's own settings now read as the window's computer's.
    const result = screen.locator('[data-settings-copy="result"][data-settings-copy-state="applied"]');
    await expect(result.locator("[data-settings-copy-copied]")).toContainText("복사됨");
    await expect(result.locator("[data-settings-copy-failed-item]")).toHaveCount(0);
    await screenshot(screen, "settings-copy-result");
    await useControl(await connectControl(serverDaemon), async (control) => {
      const copied = await control.until((rest) => ((rest as Mission).ui_state?.conductor_settings?.concurrency === 4 ? (rest as Mission) : false), "the server's mission settings after the copy");
      expect(copied.ui_state?.conductor_settings?.default_strength).toBe("thorough");
      expect(copied.ui_state?.agent_sleep_after_hours).toBe(2);
    });
  } catch (error) {
    failures.push(error);
  }
  await finishNative(failures, [
    ["close the window", async () => { await app?.close(); }],
    ["clean the window's computer", () => window.cleanup()],
    ["clean the server", () => server.cleanup()],
  ]);
});

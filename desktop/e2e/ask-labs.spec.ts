// Ask with a hotkey is a person's own switch in Settings › Labs (UI_BEHAVIOR, Ask with a hotkey): off, the app has
// nothing of it, and on, the chord, its windows and its menu item are there until it is turned off again. Only the app
// itself, its page and the system's shortcuts together show that nothing is left behind.

import { expect, type ElectronApplication } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { enterWorkspace } from "../../web/e2e/wire";
import { hostLog, launchShell, startStack, test } from "./fixture";

const CHORD = process.platform === "darwin" ? "Command+Shift+Space" : "Control+Shift+Space";

/** What of the feature the app has now: its windows beside the main one, the chord, and its items in the app menu. */
const traces = (app: ElectronApplication) =>
  app.evaluate(({ BrowserWindow, globalShortcut, Menu }, chord) => {
    const item = Menu.getApplicationMenu()?.getMenuItemById("ask_hotkey");
    return { windows: BrowserWindow.getAllWindows().length - 1, chord: globalShortcut.isRegistered(chord), item: item ? item.checked : null, arrow: Boolean(Menu.getApplicationMenu()?.getMenuItemById("ask_arrow")) };
  }, CHORD);
const NONE = { windows: 0, chord: false, item: null, arrow: false };

// @platform: the chord and where the page is: macOS and Windows have the feature, Linux has no Labs page at all.
test("Ask with a hotkey leaves nothing in the app until it is turned on in Labs, and nothing after it is turned off", { tag: "@platform" }, async () => {
  const stack = await startStack("ask-labs", { agents: false });
  let app: ElectronApplication | null = null;
  try {
    // A stand-in for the screen reader the app ships: the feature is there, and a run of it would leave a file.
    const reader = path.join(stack.run.root, "agent-desktop");
    fs.writeFileSync(reader, `#!/bin/sh\ntouch "${reader}.ran"\n`, { mode: 0o755 });
    const launched = await launchShell({ ...stack.run.env, HIDE_AGENT_DESKTOP_PATH: reader });
    app = launched.app;
    const page = launched.page;
    // Settings asks for the switch on every system; one without the feature answers none rather than refusing.
    const failed: string[] = [];
    page.on("pageerror", (error) => failed.push(error.message));
    await enterWorkspace(page, "fixture");
    expect(await traces(app)).toEqual(NONE);

    await page.locator("[data-open-settings]").click();
    await expect(page.locator('[data-settings-tab="shortcuts"]')).toBeVisible();
    const labs = page.locator('[data-settings-tab="labs"]');
    if (process.platform === "linux") {
      await expect(labs).toHaveCount(0);
      expect(failed).toEqual([]);
      return;
    }
    await labs.click();
    const toggle = page.locator("[data-ask-hotkey-switch]");
    await expect(toggle).toHaveAttribute("aria-checked", "false");
    expect(hostLog(stack.run.env).filter((line) => line.event.startsWith("ask."))).toEqual([]);

    // What an earlier run learned about an app: not shown while the switch is off, and the person's to forget while it is on.
    const kept = path.join(await app.evaluate(({ app: host }) => host.getPath("userData")), "ask-app-notes.json");
    const learned = { key: "app.chat", name: "Chat", version: null, tries: [], reads: [], lines: [{ text: "the + button opens a box", version: null }] };
    fs.writeFileSync(kept, JSON.stringify({ v: 1, apps: [learned] }));
    const notes = page.locator("[data-app-notes]");
    await expect(notes).toHaveCount(0);

    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-checked", "true");
    await notes.locator("summary").click();
    await expect(notes.locator("[data-app-notes-app]")).toContainText("the + button opens a box");
    await notes.locator("[data-app-notes-all]").dblclick();
    await expect(notes).toHaveCount(0);
    expect(JSON.parse(fs.readFileSync(kept, "utf8"))).toEqual({ v: 1, apps: [] });

    // One overlay for each display and the small window, made ahead and not on the screen.
    const displays = await app.evaluate(({ screen }) => screen.getAllDisplays().length);
    await expect.poll(() => traces(app!)).toEqual({ windows: displays + 1, chord: true, item: true, arrow: true });

    // Turned off in the menu, which then has no such item, and Settings follows.
    await app.evaluate(({ Menu }) => Menu.getApplicationMenu()!.getMenuItemById("ask_hotkey")!.click());
    await expect(toggle).toHaveAttribute("aria-checked", "false");
    await expect.poll(() => traces(app!)).toEqual(NONE);
    expect(fs.existsSync(`${reader}.ran`)).toBe(false);
  } finally {
    await app?.close().catch(() => undefined);
    stack.stop();
  }
});

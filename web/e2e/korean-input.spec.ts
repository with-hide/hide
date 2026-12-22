// Korean typed through the browser's input-method path, on an isolated
// engine and hided: a pane's program reads the syllables before a ⇧↩ pressed
// right after them, a jamo the input method replaces after an input source
// switch reaches it as Backspace and the syllable, a syllable still composing
// when the operator presses somewhere else reaches the pane it was typed in,
// and an Escape the input method answers while a dialog's field is composing
// leaves that dialog open.

import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { newTab, openProject, withControl } from "./daemon-actions";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { composeKorean, leaveKoreanComposing } from "./ime";
import { enterWorkspace } from "./wire";
import { chord } from "./chords";
import { animationsFinished } from "./wait";

test.describe.configure({ timeout: 120_000 });

/** What the pane's program has read since the log held `from` bytes, as text. */
function heard(log: string, from: number): string {
  return fs.readFileSync(log).subarray(from).toString("utf8");
}

// @platform: Hangul bytes reach the agent's PTY through the platform's engine.
test("⇧↩ right after a Hangul syllable reaches the program after that syllable", { tag: "@platform" }, async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const engine = await startFixture();
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(engine, "korean-terminal");
    const [agent] = engine.panes;
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    // This pane was focused when the fixture made it; a click would send
    // the agent a mouse report, so the pane is not clicked.
    const view = page.locator(`[data-pane-view="${agent}"]`);
    await expect(view).toHaveAttribute("data-focused", "true", { timeout: 20_000 });
    const textarea = view.locator(".xterm-helper-textarea");
    await textarea.focus();
    const before = fs.readFileSync(engine.inputLogs[0]).length;

    // While a syllable is marked, the terminal draws it in its own colours,
    // not xterm's white on black.
    const cdp = await page.context().newCDPSession(page);
    try {
      await cdp.send("Input.imeSetComposition", { text: "ㅎ", selectionStart: 1, selectionEnd: 1 });
      const colours = (selector: string) => view.locator(selector).evaluate((node) => [getComputedStyle(node).backgroundColor, getComputedStyle(node).color]);
      const [background] = await colours(".xterm-viewport");
      const [, foreground] = await colours(".xterm-rows");
      await expect.poll(() => colours(".composition-view.active")).toEqual([background, foreground]);
    } finally {
      await cdp.detach();
    }

    // Two syllables, so the second's start reads where the first ended. Exactly
    // ed959c eab880 reaches the program; JSON keeps a control byte readable in a failure.
    await composeKorean(page, [["하", "한"], ["ㄱ", "그", "글"]]);
    await expect.poll(() => JSON.stringify(heard(engine.inputLogs[0], before)), { timeout: 10_000 }).toBe(JSON.stringify("한글"));

    // macOS Chromium ends the last syllable with `compositionend` and then
    // delivers the ⇧↩ that ended it as a second keydown, before xterm sends
    // the syllable a task later. The page dispatches that order itself in
    // one task, so the test decides it rather than the scheduler.
    await textarea.evaluate((node: HTMLTextAreaElement) => {
      node.dispatchEvent(new CompositionEvent("compositionstart", { data: "" }));
      node.value += "로";
      node.dispatchEvent(new CompositionEvent("compositionupdate", { data: "로" }));
      node.dispatchEvent(new CompositionEvent("compositionend", { data: "로" }));
      node.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", shiftKey: true, bubbles: true, cancelable: true }));
    });
    // ⇧↩ is ESC CR, the newline Claude Code and Codex read without sending;
    // a Unix tty hands the program the CR as LF, the Windows console as CR.
    await expect.poll(() => JSON.stringify(heard(engine.inputLogs[0], before)), { timeout: 10_000 }).toMatch(/^"한글로\\u001b\\[rn]"$/);
  } finally {
    daemon?.stop();
    engine.stop();
  }
});

// with-hide/hide issue 3788: right after an input source switch the macOS
// Korean input method commits the first jamo on its own, then replaces it
// with the syllable on the next key; the program read every syllable of the
// line again after the lone jamo.
test("a jamo the input method replaces after an input source switch reaches the program as Backspace, not the line again", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const engine = await startFixture();
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(engine, "korean-switch");
    const [agent] = engine.panes;
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    const view = page.locator(`[data-pane-view="${agent}"]`);
    await expect(view).toHaveAttribute("data-focused", "true");
    const textarea = view.locator(".xterm-helper-textarea");
    await textarea.focus();
    const before = fs.readFileSync(engine.inputLogs[0]).length;
    const read = () => JSON.stringify(heard(engine.inputLogs[0], before));

    await composeKorean(page, [["하", "한"], ["ㄱ", "그", "글"]]);
    await page.keyboard.type("fable");
    await expect.poll(read).toBe(JSON.stringify("한글fable"));

    // A key the input method takes (229) with no composition open, and the
    // text it writes over the last `replace` characters, in one task as the
    // browser delivers them.
    const inputMethodKey = (text: string, replace: number) => textarea.evaluate((node: HTMLTextAreaElement, [text, replace]) => {
      const key = (type: string) => {
        const event = new KeyboardEvent(type, { key: "Process", code: "KeyF", bubbles: true, cancelable: true });
        Object.defineProperty(event, "keyCode", { value: 229 });
        return event;
      };
      node.dispatchEvent(key("keydown"));
      node.setSelectionRange(node.value.length - replace, node.value.length);
      document.execCommand("insertText", false, text);
      node.dispatchEvent(key("keyup"));
    }, [text, replace] as const);
    await inputMethodKey("ㄹ", 0);
    await expect.poll(read).toBe(JSON.stringify("한글fableㄹ"));
    await inputMethodKey("로", 1);
    await expect.poll(read).toBe(JSON.stringify("한글fableㄹ\x7f로"));
  } finally {
    daemon?.stop();
    engine.stop();
  }
});

// The press ends the composition and takes the keyboard in one browser task,
// and xterm empties its textarea in between: only a browser gives that order.
// The last syllable was lost each time.
test("a syllable still composing when another tab, split, project or the bot is pressed reaches its own pane, once", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const engine = await startFixture();
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(engine, "korean-leave");
    const [origin, split] = engine.panes;
    const other = path.join(engine.root, "other");
    fs.mkdirSync(other);
    const tab = await withControl(daemon, async (control) => {
      const made = await newTab(control, engine, "second");
      await openProject(control, other, "other");
      return made.tab;
    });
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    const project = (name: string) => page.locator("nav[data-sidebar] [data-project]", { has: page.locator("[data-row-name]", { hasText: new RegExp(`^${name}$`) }) }).locator("[data-project-row], button[data-checkout]").first();
    const terminal = page.locator(`[data-terminal="${origin}"]`);
    const typing = terminal.locator(".xterm-helper-textarea");
    const ownTab = page.locator(`[data-tab="${engine.tab}"][role="tab"]`);
    const presses = {
      split: page.locator(`[data-terminal="${split}"]`),
      tab: page.locator(`[data-tab="${tab}"][role="tab"]`),
      project: project("other"),
      bot: page.locator('[data-sidebar-bot="hide"]'),
    };
    for (const [where, target] of Object.entries(presses)) {
      await project("fixture").click();
      await ownTab.click();
      await expect(terminal, where).toBeVisible();
      await typing.focus();
      await expect(typing, where).toBeFocused();
      const before = engine.inputLogs.map((log) => fs.readFileSync(log).length);
      await composeKorean(page, [["ㅎ", "하", "한"]]);
      await leaveKoreanComposing(page, ["ㄱ", "그", "글"]);
      await target.click();
      await expect(typing, where).not.toBeFocused();
      await expect.poll(() => heard(engine.inputLogs[0], before[0]!), { message: where }).toBe("한글");
      // The next key goes to what was pressed, and neither pane hears the syllable again.
      if (where === "split") {
        await page.keyboard.type("x");
        await expect.poll(() => heard(engine.inputLogs[1], before[1]!)).toBe("x");
      }
      expect(heard(engine.inputLogs[0], before[0]!), where).toBe("한글");
    }
  } finally {
    daemon?.stop();
    engine.stop();
  }
});

test("Escape while Hangul is composing in the search field keeps ⌘K open, and closes it once the syllable is in", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const engine = await startFixture();
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(engine, "korean-escape");
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    const palette = page.locator('[data-palette="Search"]');
    const input = palette.locator("[data-palette-input]");
    await page.keyboard.press(chord("search"));
    await expect(input).toBeFocused();

    // An Escape pressed while the input method holds "하" is the input
    // method's, which Blink marks `isComposing`.
    const cdp = await page.context().newCDPSession(page);
    try {
      await cdp.send("Input.imeSetComposition", { text: "하", selectionStart: 1, selectionEnd: 1 });
      await cdp.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
      await cdp.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
      // A close would have started its exit animation by now; once the
      // animations and two frames have run, the palette is still there.
      await animationsFinished(page);
      await expect(palette).toHaveCount(1);
      await cdp.send("Input.insertText", { text: "하" });
    } finally {
      await cdp.detach();
    }
    await expect(input).toHaveValue("하");

    // With nothing composing, Escape is the operator's and closes it.
    await page.keyboard.press("Escape");
    await expect(palette).toHaveCount(0);
  } finally {
    daemon?.stop();
    engine.stop();
  }
});

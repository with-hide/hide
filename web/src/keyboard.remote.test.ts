// @vitest-environment jsdom
// Another computer's screen in a desktop window runs that window's shortcuts,
// not its own core's (UI_BEHAVIOR.md, Device rail, Another computer's
// screen): the window sends its stored set with its language and name, and
// the screen matches presses with it, as the window's own screen would. An
// older desktop app sends none, and the screen keeps its own core's set. The
// page hears the showing window once per load, so the stand-in bridge is on
// the page before any module loads, and the tests tell it in turn.
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Actions } from "./actions";
import { installKeyboard } from "./keyboard";
import { agentPeekKey, screenShortcuts } from "./shortcutLabels";
import { useShellStore } from "./store";

const bridge = vi.hoisted(() => {
  const heard: { tell: ((viewer: { language: string; name: string | null; bindings?: unknown }) => void) | null } = { tell: null };
  (window as unknown as { hideRemote: unknown }).hideRemote = { bridge: 1, onViewer: (listener: typeof heard.tell) => { heard.tell = listener; }, onMenuCommand: () => undefined };
  return heard;
});

/** The actions a press reaches, recorded by name. */
function recorder(): { actions: Actions; ran: string[] } {
  const ran: string[] = [];
  const actions = new Proxy({}, { get: (_target, name) => (...args: unknown[]) => { ran.push(`${String(name)}${args.length && typeof args[0] === "string" ? `:${args[0]}` : ""}`); } }) as Actions;
  return { actions, ran };
}

function press(init: KeyboardEventInit): void {
  window.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init }));
}

let stop: (() => void) | null = null;
beforeEach(() => {
  // The showing window is module state of the page: each test starts from one that has sent no set.
  bridge.tell?.({ language: "en", name: "Mac mini" });
  // That computer's own core keeps a browser set of its own: Split right on ⌥⇧D.
  useShellStore.setState({ connection: "live", rest: { ui_state: { browser_shortcut_bindings: { split_right: "alt+shift+KeyD" } } } } as never);
});
afterEach(() => {
  stop?.();
  stop = null;
  vi.unstubAllGlobals();
});

/** The keyboard of a screen whose window runs on `platform`. */
function screen(platform: string): string[] {
  vi.stubGlobal("navigator", { platform, userAgent: "" });
  const { actions, ran } = recorder();
  stop = installKeyboard(actions);
  ran.length = 0;
  return ran;
}

it("keeps its own core's set while the window has said nothing, and from a desktop app that sends no set", () => {
  const ran = screen("MacIntel");
  press({ code: "KeyD", altKey: true, shiftKey: true });
  expect(ran).toEqual(["split:right"]);
  bridge.tell!({ language: "en", name: "Mac mini" });
  press({ code: "KeyD", altKey: true, shiftKey: true });
  expect(ran).toEqual(["split:right", "split:right"]);
  expect(screenShortcuts(useShellStore.getState().rest?.ui_state, "mac")).toMatchObject({ host: "browser", follows: false });
});

it("runs the window's set once the window sends it: the chord the window bound works and the old ones do nothing", () => {
  const ran = screen("MacIntel");
  bridge.tell!({ language: "en", name: "Mac mini", bindings: { split_right: "command+shift+y" } });
  press({ code: "KeyY", metaKey: true, shiftKey: true });
  expect(ran).toEqual(["split:right"]);
  // Neither this window's default ⌘D nor that computer's own ⌥⇧D splits any more.
  press({ code: "KeyD", metaKey: true });
  press({ code: "KeyD", altKey: true, shiftKey: true });
  expect(ran).toEqual(["split:right"]);
  expect(screenShortcuts(useShellStore.getState().rest?.ui_state, "mac")).toMatchObject({ host: "electron", follows: true, diagnostic: null });
  // Holding the Agents modifier peeks at the logos there too, the desktop column's ⌥.
  expect(agentPeekKey()).toBe("⌥");
  // A set this build cannot read is no set: the screen goes back to its own.
  bridge.tell!({ language: "en", name: "Mac mini", bindings: ["command+shift+y"] });
  press({ code: "KeyD", altKey: true, shiftKey: true });
  expect(ran).toEqual(["split:right", "split:right"]);
  // ... and one diagnostic says why, once for the same refusal.
  bridge.tell!({ language: "en", name: "Mac mini", bindings: ["command+shift+y"] });
  expect(useShellStore.getState().diagnostics.filter((line) => line.includes("shortcut set was refused"))).toHaveLength(1);
});

it("matches the window's set by the keys of the window's system, Alt+Shift for ⇧⌘ on Windows and Linux", () => {
  const ran = screen("Win32");
  bridge.tell!({ language: "en", name: "build-box", bindings: { split_right: "command+shift+y" } });
  press({ code: "KeyY", altKey: true, shiftKey: true });
  expect(ran).toEqual(["split:right"]);
  press({ code: "KeyY", metaKey: true, shiftKey: true });
  expect(ran).toEqual(["split:right"]);
  expect(agentPeekKey()).toBe("Alt");
});

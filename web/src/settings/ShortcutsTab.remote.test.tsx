// @vitest-environment jsdom
// Settings › Shortcuts on another computer's screen in a desktop window
// (UI_BEHAVIOR.md, Device rail, Another computer's screen): its keys are the
// window's, edited in that window, so the page says so in one line naming
// the computer as the window does and lists the window's chords with no
// control; from an older desktop app, which sends no set, it is its own
// editor as before. The page hears the showing window once per load, so the
// stand-in bridge is on the page before any module loads.
import { act } from "react";
import { createRoot } from "react-dom/client";
import { beforeAll, expect, it, vi } from "vitest";
import { createActions } from "../actions";
import { TooltipProvider } from "../components/ui/tooltip";
import { initializeInterfaceI18n } from "../i18n/instance";
import { useShellStore } from "../store";
import { ShortcutsTab } from "./ShortcutsTab";

const bridge = vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
  const heard: { tell: ((viewer: { language: string; name: string | null; bindings?: unknown }) => void) | null } = { tell: null };
  (window as unknown as { hideRemote: unknown }).hideRemote = { bridge: 1, onViewer: (listener: typeof heard.tell) => { heard.tell = listener; } };
  return heard;
});

beforeAll(() => initializeInterfaceI18n("en"));

it("lists the showing window's chords read-only under one line naming the computer, and is its own editor from a desktop app that sends none", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  vi.stubGlobal("navigator", { platform: "MacIntel", userAgent: "" });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => {
    useShellStore.setState({ connection: "live", rest: { status: {}, ui_state: { browser_shortcut_bindings: { split_right: "alt+shift+KeyD" } } } } as never);
    root.render(<TooltipProvider><ShortcutsTab actions={createActions(() => true)} /></TooltipProvider>);
  });
  const q = (selector: string) => container.querySelector(selector);
  const drawn = () => ({
    follows: q("[data-shortcut-follows]")?.textContent ?? null,
    editors: container.querySelectorAll("[data-shortcut-record]").length,
    resetAll: q("[data-shortcut-reset-all]") !== null,
    splitRight: q('[data-shortcut-effective="split_right"]')?.textContent ?? null,
  });

  // An older desktop app says who shows the screen but sends no set.
  await act(async () => bridge.tell!({ language: "en", name: "Mac mini" }));
  expect(drawn()).toMatchObject({ follows: null, resetAll: true, splitRight: "⌥⇧D" });
  expect(drawn().editors).toBeGreaterThan(0);

  await act(async () => bridge.tell!({ language: "en", name: "Mac mini", bindings: { split_right: "command+shift+y" } }));
  expect(drawn()).toEqual({
    follows: "Mac mini's screen here follows this window's shortcuts. Change them in Settings › Shortcuts on this window's own computer.",
    editors: 0,
    resetAll: false,
    splitRight: "⇧⌘Y",
  });

  // The window rebinds it while the page is open: the list follows at once.
  await act(async () => bridge.tell!({ language: "en", name: "Mac mini", bindings: { split_right: "command+shift+i" } }));
  expect(drawn().splitRight).toBe("⇧⌘I");

  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});

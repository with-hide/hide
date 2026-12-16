// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "../actions";
import { TooltipProvider } from "../components/ui/tooltip";
import { useShellStore } from "../store";
import type { DispatchFn } from "../ws";
import { ShortcutsTab } from "./ShortcutsTab";

// The shell's modules reach xterm, which asks jsdom for a canvas it lacks.
vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

afterEach(() => {
  document.body.innerHTML = "";
});

const publish = (patch: Record<string, unknown>) =>
  act(async () => {
    const rest = useShellStore.getState().rest;
    useShellStore.setState({ rest: { ...rest, ...patch, status: { ...rest?.status, ...(patch.status as object) } } } as never);
  });

// The core clears `last_error` at its next event of any kind, so a refusal that only lived there would
// make the tab read "no error yet" as "still saving" (code-web 3, `useRefusalSince`).
it("keeps a refused save visible, and not as saving, after the core clears last_error", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  const events: Parameters<DispatchFn>[0][] = [];
  const actions = createActions((event) => { events.push(event); return true; });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const saved = useShellStore.getState();
  await act(async () => {
    useShellStore.setState({ connection: "live", rest: { status: {}, ui_state: { browser_shortcut_bindings: { toggle_sidebar: "Ctrl+B" } } } } as never);
    root.render(<TooltipProvider><ShortcutsTab actions={actions} /></TooltipProvider>);
  });
  const q = (selector: string) => container.querySelector(selector) as HTMLElement | null;
  const saving = () => container.textContent?.includes("Saving") ?? false;

  await act(async () => { q("[data-shortcut-reset-all]")?.click(); });
  expect(events.filter((event) => event.kind === "ui_state_update")).toHaveLength(1);
  expect(saving()).toBe(true);

  const refused = { kind: "ui_state.shortcuts_invalid", message: "Shortcuts were not saved: too many or too long", retryable: false, occurred_at: Date.now() + 1000 };
  await publish({ status: { last_error: refused } });
  expect(q("[data-shortcut-save-error]")?.textContent).toBe("The shortcuts were not saved: there are too many, or one is too long.");
  expect(saving()).toBe(false);

  await publish({ status: { last_error: null } });
  expect(q("[data-shortcut-save-error]")?.textContent).toBe("The shortcuts were not saved: there are too many, or one is too long.");
  expect(saving()).toBe(false);
  expect(q("[data-shortcut-reset-all]")?.hasAttribute("disabled")).toBe(false);

  await act(async () => root.unmount());
  useShellStore.setState(saved, true);
});

// Operator, 2026-12-16 (mockup peek-key): Hide & Peek's chord is listed here once and changed on its Labs row.
it("lists Hide & Peek's chord on one line that goes to its row in Labs, and nothing where the app has none", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  vi.resetModules();
  const { ShortcutsTab: Tab } = await import("./ShortcutsTab");
  const { useUiStore } = await import("../ui");
  const { useShellStore: store } = await import("../store");
  const { TooltipProvider: Tips } = await import("../components/ui/tooltip");
  const actions = createActions(() => true);
  const draw = async () => {
    const container = document.body.appendChild(document.createElement("div"));
    const root = createRoot(container);
    await act(async () => {
      store.setState({ connection: "live", rest: { status: {}, ui_state: {} } } as never);
      root.render(<Tips><Tab actions={actions} /></Tips>);
    });
    return { container, root };
  };

  const plain = await draw();
  expect(plain.container.querySelector("[data-shortcut-peek]")).toBeNull();
  await act(async () => plain.root.unmount());

  const status = { on: false, chord: "Ctrl+Shift+Space", keys: { code: "Space", ctrl: true, shift: true }, custom: false, taken: null };
  (window as { hideHost?: unknown }).hideHost = { kind: "electron", platform: "win32", askHotkey: { onStatus: (listener: (value: typeof status) => void) => { listener(status); return () => undefined; }, set: () => undefined, choose: () => undefined } };
  try {
    const app = await draw();
    const row = app.container.querySelector<HTMLElement>("[data-shortcut-peek]")!;
    expect(row.textContent).toBe("Hide & PeekIn any appCtrl+Shift+Space");
    await act(async () => row.click());
    expect([useUiStore.getState().overlay, useUiStore.getState().settingsTab]).toEqual(["settings", "labs"]);
    await act(async () => app.root.unmount());
  } finally {
    delete (window as { hideHost?: unknown }).hideHost;
  }
});

// Review of PR 4083: a window chord on Hide & Peek's would never run, since the app takes that key first.
it("refuses a window chord that Hide & Peek's key holds, and takes it once Hide & Peek has another", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  vi.resetModules();
  const { ShortcutsTab: Tab } = await import("./ShortcutsTab");
  const { useShellStore: store } = await import("../store");
  const { TooltipProvider: Tips } = await import("../components/ui/tooltip");
  const { createActions: fresh } = await import("../actions");
  const sent: Parameters<DispatchFn>[0][] = [];
  const actions = fresh((event) => { sent.push(event); return true; });
  let tell: (status: unknown) => void = () => undefined;
  const status = (keys: object, chord: string) => ({ on: true, chord, keys, custom: true, taken: null });
  (window as { hideHost?: unknown }).hideHost = { kind: "electron", platform: "darwin", askHotkey: { onStatus: (listener: typeof tell) => { tell = listener; listener(status({ code: "KeyK", meta: true, alt: true }, "⌥⌘K")); return () => undefined; }, set: () => undefined, choose: () => undefined } };
  try {
    const container = document.body.appendChild(document.createElement("div"));
    const root = createRoot(container);
    await act(async () => {
      store.setState({ connection: "live", rest: { status: {}, ui_state: {} } } as never);
      root.render(<Tips><Tab actions={actions} /></Tips>);
    });
    const chip = container.querySelector<HTMLElement>('[data-shortcut-record="overview"]')!;
    const press = async () => {
      await act(async () => chip.click());
      await act(async () => chip.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, key: "k", code: "KeyK", metaKey: true, altKey: true })));
    };
    await press();
    expect(container.querySelector('[data-shortcut-problem="overview"]')!.textContent).toBe("⌥⌘K is Hide & Peek's key. ⇧⌘O stays.");
    expect(sent.filter((event) => event.kind === "ui_state_update")).toHaveLength(0);

    await act(async () => tell(status({ code: "Space", ctrl: true, alt: true }, "⌃⌥Space")));
    await press();
    expect(container.querySelector('[data-shortcut-problem="overview"]')).toBeNull();
    expect(sent.filter((event) => event.kind === "ui_state_update")).toHaveLength(1);
    await act(async () => root.unmount());
  } finally {
    delete (window as { hideHost?: unknown }).hideHost;
  }
});

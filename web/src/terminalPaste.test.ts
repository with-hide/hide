// @vitest-environment jsdom
import { afterAll, afterEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { useShellStore } from "./store";
import type { SnapshotRest } from "./snapshot";
import { armKeyTarget, disarmKeyTarget } from "./keyTarget";
import { attachTerminal, pasteClipboard, pasteExplorerFile, pasteText, terminalFor, typeText } from "./terminals";

// jsdom has no canvas: answer xterm's capability probe at the browser
// boundary and keep real terminals.
const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());

let detach = () => {};
afterEach(() => {
  detach();
  disarmKeyTarget();
  useShellStore.setState({ rest: null });
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

/** A real terminal for `pane`, and the `key` events it sends, their bytes read back as text. */
function terminal(pane: string, actions = createActions(() => true)) {
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} });
  vi.stubGlobal("matchMedia", () => ({ matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} }));
  document.documentElement.style.setProperty("--text-terminal-base", "14px");
  document.body.innerHTML = `<div data-pane-view="${pane}"></div>`;
  useShellStore.setState({ rest: { terminal: { panes: [{ pane_id: pane, transport_state: "attached" }] } } as unknown as SnapshotRest });
  const events: { kind: string; payload: Record<string, unknown> }[] = [];
  detach = attachTerminal(pane, document.querySelector<HTMLElement>(`[data-pane-view="${pane}"]`)!, (event) => {
    events.push(event as (typeof events)[number]);
    return true;
  }, actions, 1);
  return () => events
    .filter((event) => event.kind === "key")
    .map(({ payload }) => ({ ...payload, bytes_base64: new TextDecoder().decode(Uint8Array.from(atob(String(payload.bytes_base64)), (char) => char.charCodeAt(0))) }));
}

// with-hide/hide issue 2952: the terminal never sees the program turn bracketed
// paste on, so a paste goes marked as one for the pane's holder to wrap, its
// line breaks carriage returns as a terminal sends them, never as keys.
it("a paste goes to the pane marked as one, its line breaks carriage returns", () => {
  const sent = terminal("w1:p1");
  pasteText("w1:p1", "one\ntwo\r\nthree");
  expect(sent()).toEqual([{ pane_id: "w1:p1", bytes_base64: "one\rtwo\rthree", paste: true }]);
});

it("typed text goes as unmarked keys, each carriage return an Enter", () => {
  const sent = terminal("w1:p1");
  typeText("w1:p1", "\x15hi\r");
  expect(sent()).toEqual([{ pane_id: "w1:p1", bytes_base64: "\x15hi\r" }]);
});


function devicePane(pane: string, connected: boolean) {
  useShellStore.setState({ rest: { status: { remote: [{ target_id: "other", state: connected ? "connected" : "stale", session: {
    agents: [{ pane_id: pane, device_id: "other", device_pane_id: "w1:p1" }], workspaces: [],
  } }] } } as unknown as SnapshotRest });
}

it("an already offline device pane takes no keys or text paste and adds no refusal", async () => {
  const pane = "remote:other:pane:w1:p1";
  const readClipboard = vi.fn(async () => ({ kind: "text" as const, text: "clipboard" }));
  const sent = terminal(pane, { ...createActions(() => true), readClipboard });
  devicePane(pane, false);
  await pasteClipboard(pane, "terminal");
  expect(readClipboard).not.toHaveBeenCalled();
  typeText(pane, "lost");
  terminalFor(pane)!.input("ordinary xterm input");
  pasteText(pane, "lost paste");
  const textarea = document.querySelector<HTMLTextAreaElement>("textarea")!;
  textarea.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", code: "ArrowUp", bubbles: true }));
  expect(sent()).toEqual([]);
  devicePane(pane, true);
  typeText(pane, "arrived");
  expect(sent()).toEqual([{ pane_id: pane, bytes_base64: "arrived" }]);
});

it("a key accepted behind composition still sends after the device goes offline and its terminal detaches", async () => {
  const pane = "remote:other:pane:w1:p1";
  const sent = terminal(pane);
  devicePane(pane, true);
  document.querySelector<HTMLTextAreaElement>("textarea")!.dispatchEvent(new CompositionEvent("compositionend", { data: "녕", bubbles: true }));
  typeText(pane, "\r");
  expect(sent()).toEqual([]);
  devicePane(pane, false);
  detach();
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(sent()).toEqual([{ pane_id: pane, bytes_base64: "\r" }]);
});

it("a local creation receives keys while its old DOM focus is on an offline device", () => {
  const pane = "remote:other:pane:w1:p1";
  const sent = terminal(pane);
  devicePane(pane, false);
  armKeyTarget("new-local-pane");
  typeText(pane, "new");
  expect(sent()).toEqual([{ pending_request: "new-local-pane", bytes_base64: "new" }]);
});

it("a local creation receives clipboard paste while its old DOM focus is offline", async () => {
  const pane = "remote:other:pane:w1:p1";
  const sent = terminal(pane, { ...createActions(() => true), readClipboard: async () => ({ kind: "text", text: "new\npaste" }) });
  devicePane(pane, false);
  armKeyTarget("new-local-pane");
  await pasteClipboard(pane, "terminal");
  expect(sent()).toEqual([{ pending_request: "new-local-pane", bytes_base64: "new\rpaste", paste: true }]);
});

it.each([null, "first-local-pane"])("an accepted clipboard paste keeps target %s after focus changes, offline and detach", async (request) => {
  const pane = "remote:other:pane:w1:p1";
  let finish!: (content: { kind: "text"; text: string }) => void;
  const clipboard = new Promise<{ kind: "text"; text: string }>((resolve) => { finish = resolve; });
  const sent = terminal(pane, { ...createActions(() => true), readClipboard: () => clipboard });
  devicePane(pane, true);
  if (request) armKeyTarget(request);
  const pasting = pasteClipboard(pane, "terminal");
  disarmKeyTarget();
  armKeyTarget("later-local-pane");
  devicePane(pane, false);
  detach();
  finish({ kind: "text", text: "first" });
  await pasting;
  expect(sent()).toEqual([{ ...(request ? { pending_request: request } : { pane_id: pane }), bytes_base64: "first", paste: true }]);
});

it("a local creation receives an Explorer path while its old DOM focus is offline", () => {
  const pane = "remote:other:pane:w1:p1";
  const sent = terminal(pane);
  devicePane(pane, false);
  armKeyTarget("new-local-pane");
  pasteExplorerFile(pane, { path: "/work/file.txt", directory: false, device: "", root: "/work" });
  expect(sent()).toEqual([{ pending_request: "new-local-pane", bytes_base64: '"/work/file.txt" ', paste: true }]);
});

it("xterm commits the composed syllable before the custom Shift+Enter waiting for it", async () => {
  const sent = terminal("w1:p1");
  vi.useFakeTimers();
  const textarea = document.querySelector<HTMLTextAreaElement>("textarea")!;
  textarea.value = "";
  textarea.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  textarea.value = "녕";
  textarea.dispatchEvent(new CompositionEvent("compositionupdate", { data: "녕", bubbles: true }));
  textarea.dispatchEvent(new CompositionEvent("compositionend", { data: "녕", bubbles: true }));
  textarea.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", shiftKey: true, bubbles: true }));
  await vi.advanceTimersByTimeAsync(1);
  expect(sent()).toEqual([
    { pane_id: "w1:p1", bytes_base64: "녕" },
    { pane_id: "w1:p1", bytes_base64: "\x1b\r" },
  ]);
});

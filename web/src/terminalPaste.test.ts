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
function terminal(pane: string, actions = createActions(() => true), accepted?: (payload: Record<string, unknown>) => void) {
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} });
  vi.stubGlobal("matchMedia", () => ({ matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} }));
  document.documentElement.style.setProperty("--text-terminal-base", "14px");
  document.body.innerHTML = `<div data-pane-view="${pane}"></div>`;
  useShellStore.setState({ rest: { terminal: { panes: [{ pane_id: pane, transport_state: "attached" }] } } as unknown as SnapshotRest });
  const events: { kind: string; payload: Record<string, unknown> }[] = [];
  detach = attachTerminal(pane, document.querySelector<HTMLElement>(`[data-pane-view="${pane}"]`)!, (event) => {
    events.push(event as (typeof events)[number]);
    if (event.kind === "key") accepted?.(event.payload);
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

it.each([
  { key: "Enter", code: "Enter", keyCode: 13, bytes: "\r" },
  { key: "Backspace", code: "Backspace", keyCode: 8, bytes: "\x7f" },
  { key: "a", code: "KeyA", keyCode: 65, bytes: "a" },
])("xterm keeps ordinary $key behind the Shift+Enter already waiting for composition", async ({ key, code, keyCode, bytes }) => {
  const sent = terminal("w1:p1");
  vi.useFakeTimers();
  const textarea = document.querySelector<HTMLTextAreaElement>("textarea")!;
  textarea.value = "";
  textarea.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  textarea.value = "녕";
  textarea.dispatchEvent(new CompositionEvent("compositionupdate", { data: "녕", bubbles: true }));
  // Browsers finish this earlier update task before the final composition
  // event; the following keys arrive together before its send task runs.
  await vi.advanceTimersByTimeAsync(1);
  textarea.dispatchEvent(new CompositionEvent("compositionend", { data: "녕", bubbles: true }));
  textarea.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", keyCode: 13, shiftKey: true, bubbles: true }));
  textarea.dispatchEvent(new KeyboardEvent("keydown", { key, code, keyCode, bubbles: true }));
  await vi.advanceTimersByTimeAsync(1);
  expect(sent()).toEqual([
    { pane_id: "w1:p1", bytes_base64: "녕" },
    { pane_id: "w1:p1", bytes_base64: "\x1b\r" },
    { pane_id: "w1:p1", bytes_base64: bytes },
  ]);
});

// The same page owns input order for both local and connected-device panes.
it.each(["w1:p1", "remote:other:pane:w1:p1"])("keeps chords, paste and typed text in order behind composition on %s", async (pane) => {
  const sent = terminal(pane);
  if (pane.startsWith("remote:")) devicePane(pane, true);
  vi.useFakeTimers();
  const textarea = document.querySelector<HTMLTextAreaElement>("textarea")!;
  textarea.value = "";
  textarea.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  textarea.value = "녕";
  textarea.dispatchEvent(new CompositionEvent("compositionupdate", { data: "녕", bubbles: true }));
  await vi.advanceTimersByTimeAsync(1);
  textarea.dispatchEvent(new CompositionEvent("compositionend", { data: "녕", bubbles: true }));
  for (let i = 0; i < 2; i += 1) {
    textarea.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", keyCode: 13, shiftKey: true, bubbles: true }));
  }
  pasteText(pane, "paste");
  typeText(pane, "typed");
  textarea.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", keyCode: 13, bubbles: true }));
  await vi.advanceTimersByTimeAsync(1);
  expect(sent()).toEqual([
    { pane_id: pane, bytes_base64: "녕" },
    { pane_id: pane, bytes_base64: "\x1b\r" },
    { pane_id: pane, bytes_base64: "\x1b\r" },
    { pane_id: pane, bytes_base64: "paste", paste: true },
    { pane_id: pane, bytes_base64: "typed" },
    { pane_id: pane, bytes_base64: "\r" },
  ]);
});

it("keeps the ordinary key behind a held chord even when the composition commits no text", async () => {
  const sent = terminal("w1:p1");
  vi.useFakeTimers();
  const textarea = document.querySelector<HTMLTextAreaElement>("textarea")!;
  textarea.value = "";
  textarea.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  textarea.dispatchEvent(new CompositionEvent("compositionend", { data: "", bubbles: true }));
  textarea.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", keyCode: 13, shiftKey: true, bubbles: true }));
  textarea.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", keyCode: 13, bubbles: true }));
  await vi.advanceTimersByTimeAsync(1);
  // An empty composition may emit an empty packet; the program's bytes
  // still have to contain the chord before the ordinary Enter.
  expect(sent().map((payload) => payload.bytes_base64).join("")).toBe("\x1b\r\r");
});

it("a terminal query reply before the composition flush does not move the syllable behind the held chord", async () => {
  const sent = terminal("w1:p1");
  vi.useFakeTimers();
  // The first write after user input is parsed synchronously by xterm.
  terminalFor("w1:p1")!.input("x", true);
  const textarea = document.querySelector<HTMLTextAreaElement>("textarea")!;
  textarea.value = "";
  textarea.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  textarea.value = "녕";
  textarea.dispatchEvent(new CompositionEvent("compositionupdate", { data: "녕", bubbles: true }));
  await vi.advanceTimersByTimeAsync(1);
  textarea.dispatchEvent(new CompositionEvent("compositionend", { data: "녕", bubbles: true }));
  textarea.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", keyCode: 13, shiftKey: true, bubbles: true }));
  // A real parser reply arrives while the composition and chord wait.
  terminalFor("w1:p1")!.write("\x1b[6n");
  expect(sent()).toEqual([
    { pane_id: "w1:p1", bytes_base64: "x" },
    { pane_id: "w1:p1", bytes_base64: "\x1b[1;1R" },
  ]);
  await vi.advanceTimersByTimeAsync(1);
  expect(sent()).toEqual([
    { pane_id: "w1:p1", bytes_base64: "x" },
    { pane_id: "w1:p1", bytes_base64: "\x1b[1;1R" },
    { pane_id: "w1:p1", bytes_base64: "녕" },
    { pane_id: "w1:p1", bytes_base64: "\x1b\r" },
  ]);
});

it.each([1, 2])("a key emitted while held input drains follows all %s accepted sends", async (count) => {
  const sent = terminal("w1:p1", createActions(() => true), (payload) => {
    // The current send has reached its caller before that caller generates
    // another key, in the same task, with zero or one send still waiting.
    if (payload.bytes_base64 === btoa("first")) {
      textarea.dispatchEvent(new KeyboardEvent("keydown", { key: "a", code: "KeyA", keyCode: 65, bubbles: true }));
    }
  });
  vi.useFakeTimers();
  const textarea = document.querySelector<HTMLTextAreaElement>("textarea")!;
  textarea.value = "";
  textarea.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  textarea.value = "녕";
  textarea.dispatchEvent(new CompositionEvent("compositionupdate", { data: "녕", bubbles: true }));
  await vi.advanceTimersByTimeAsync(1);
  textarea.dispatchEvent(new CompositionEvent("compositionend", { data: "녕", bubbles: true }));
  typeText("w1:p1", "first");
  if (count === 2) typeText("w1:p1", "second");
  expect(sent()).toEqual([]);
  await vi.advanceTimersByTimeAsync(2);
  expect(sent()).toEqual([
    { pane_id: "w1:p1", bytes_base64: "녕" },
    { pane_id: "w1:p1", bytes_base64: "first" },
    ...(count === 2 ? [{ pane_id: "w1:p1", bytes_base64: "second" }] : []),
    { pane_id: "w1:p1", bytes_base64: "a" },
  ]);
});

/** The textarea, with one Hangul syllable after another composed into it and sent, as the input method writes them. */
async function composed(syllables: string[]) {
  const textarea = document.querySelector<HTMLTextAreaElement>("textarea")!;
  textarea.value = "";
  for (const syllable of syllables) {
    textarea.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
    textarea.value += syllable;
    textarea.dispatchEvent(new CompositionEvent("compositionupdate", { data: syllable, bubbles: true }));
    await vi.advanceTimersByTimeAsync(1);
    textarea.dispatchEvent(new CompositionEvent("compositionend", { data: syllable, bubbles: true }));
    await vi.advanceTimersByTimeAsync(1);
  }
  return textarea;
}

/** A key the input method takes (229) outside a composition, writing `value` into the textarea as it does, and the moment before the next key. */
async function inputMethodKey(textarea: HTMLTextAreaElement, value: string, data: string) {
  textarea.dispatchEvent(new KeyboardEvent("keydown", { key: "Process", code: "KeyF", keyCode: 229, bubbles: true }));
  textarea.value = value;
  // A browser's own input event crosses shadow roots (`composed`), which is how xterm tells it from a pasted one.
  textarea.dispatchEvent(new InputEvent("input", { inputType: "insertText", data, bubbles: true, composed: true }));
  textarea.dispatchEvent(new KeyboardEvent("keyup", { key: "Process", code: "KeyF", keyCode: 229, bubbles: true }));
  await vi.advanceTimersByTimeAsync(1);
}

// with-hide/hide issue 3788: right after an input source switch the macOS
// Korean input method commits the first jamo on its own, then replaces it with
// the syllable on the next key; the program read every syllable of the line
// again after the lone jamo.
it("an input method replacing the jamo it committed reaches the program as Backspace and the syllable", async () => {
  const sent = terminal("w1:p1");
  vi.useFakeTimers();
  const textarea = await composed(["한", "글"]);
  await inputMethodKey(textarea, "한글ㄹ", "ㄹ");
  await inputMethodKey(textarea, "한글로", "로");
  expect(sent().map((payload) => payload.bytes_base64).join("")).toBe("한글ㄹ\x7f로");
});

it("a composition an input method key starts is sent once, with the space that ends it", async () => {
  const sent = terminal("w1:p1");
  vi.useFakeTimers();
  const textarea = await composed(["한"]);
  textarea.dispatchEvent(new KeyboardEvent("keydown", { key: "Process", code: "KeyR", keyCode: 229, bubbles: true }));
  textarea.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  textarea.value = "한글";
  textarea.dispatchEvent(new CompositionEvent("compositionupdate", { data: "글", bubbles: true }));
  textarea.dispatchEvent(new CompositionEvent("compositionend", { data: "글", bubbles: true }));
  textarea.value = "한글 ";
  textarea.dispatchEvent(new InputEvent("input", { inputType: "insertText", data: " ", bubbles: true, composed: true }));
  textarea.dispatchEvent(new KeyboardEvent("keyup", { key: "Process", code: "KeyR", keyCode: 229, bubbles: true }));
  await vi.advanceTimersByTimeAsync(1);
  expect(sent().map((payload) => payload.bytes_base64).join("")).toBe("한글 ");
});

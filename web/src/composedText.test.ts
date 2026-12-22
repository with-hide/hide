// @vitest-environment jsdom
import { afterAll, afterEach, beforeEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { useShellStore } from "./store";
import type { SnapshotRest } from "./snapshot";
import { armKeyTarget, disarmKeyTarget } from "./keyTarget";
import { attachTerminal } from "./terminals";

// jsdom has no canvas: answer xterm's capability probe at the browser
// boundary and keep real terminals.
const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());

/** Every `key` event sent, in order: the pane or the request it went to, and its text. */
let sent: [string, string][] = [];
let detach: (() => void)[] = [];

const panes = (...ids: string[]) => useShellStore.setState({ rest: { terminal: { panes: ids.map((pane_id) => ({ pane_id, transport_state: "attached" })) } } as unknown as SnapshotRest });

/** A real terminal for `pane`; its textarea, holding the keyboard. */
function terminal(pane: string) {
  const host = document.createElement("div");
  document.body.append(host);
  detach.push(attachTerminal(pane, host, (event) => {
    const { kind, payload } = event as { kind: string; payload: Record<string, string> };
    if (kind === "key") sent.push([(payload.pending_request ?? payload.pane_id)!, new TextDecoder().decode(Uint8Array.from(atob(payload.bytes_base64!), (char) => char.charCodeAt(0)))]);
    return true;
  }, createActions(() => true), 1));
  const area = host.querySelector<HTMLTextAreaElement>("textarea")!;
  area.focus();
  return area;
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} });
  vi.stubGlobal("matchMedia", () => ({ matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} }));
  document.documentElement.style.setProperty("--text-terminal-base", "14px");
  panes("w1:p1", "w1:p2");
});
afterEach(() => {
  for (const end of detach) end();
  detach = [];
  sent = [];
  disarmKeyTarget();
  useShellStore.setState({ rest: null });
  document.body.replaceChildren();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

/** What an input method writes as `text` is composed after what the textarea holds, one marked text after another. */
async function compose(area: HTMLTextAreaElement, ...marked: string[]) {
  const before = area.value;
  area.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  for (const text of marked) {
    area.value = before + text;
    area.dispatchEvent(new CompositionEvent("compositionupdate", { data: text, bubbles: true }));
    await vi.advanceTimersByTimeAsync(1);
  }
}
const end = (area: HTMLTextAreaElement) => area.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true }));

it("the syllable a press elsewhere ends reaches its pane once, before the next pane's first key", async () => {
  const other = terminal("w1:p2");
  const area = terminal("w1:p1");
  await compose(area, "ㅎ", "하", "한");
  end(area);
  await vi.advanceTimersByTimeAsync(1);
  await compose(area, "ㄱ", "그", "글");
  // The browser ends the composition and moves the keyboard in one task.
  end(area);
  other.focus();
  other.dispatchEvent(new KeyboardEvent("keydown", { key: "a", code: "KeyA", keyCode: 65, bubbles: true }));
  await vi.advanceTimersByTimeAsync(5);
  expect(sent).toEqual([["w1:p1", "한"], ["w1:p1", "글"], ["w1:p2", "a"]]);
});

it("two syllables finished in one task both reach the pane left in it, in order", async () => {
  const area = terminal("w1:p1");
  await compose(area, "한");
  end(area);
  area.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  area.value += "글";
  end(area);
  area.blur();
  await vi.advanceTimersByTimeAsync(5);
  expect(sent).toEqual([["w1:p1", "한"], ["w1:p1", "글"]]);
});

it("a terminal losing the keyboard before its composition ends sends it once and stops drawing it", async () => {
  const area = terminal("w1:p1");
  await compose(area, "글");
  const drawn = document.querySelector(".composition-view")!;
  expect(drawn.classList.contains("active")).toBe(true);
  // A window that loses the keyboard ends no composition of its own on macOS.
  area.blur();
  await vi.advanceTimersByTimeAsync(5);
  expect(sent).toEqual([["w1:p1", "글"]]);
  expect(drawn.classList.contains("active")).toBe(false);
  // The pane types on when the keyboard comes back.
  area.focus();
  await compose(area, "말");
  end(area);
  await vi.advanceTimersByTimeAsync(5);
  expect(sent).toEqual([["w1:p1", "글"], ["w1:p1", "말"]]);
});

it("a terminal parked while a syllable composes sends it, and one whose pane closed does not", async () => {
  const kept = terminal("w1:p1");
  await compose(kept, "글");
  detach.shift()!();
  await vi.advanceTimersByTimeAsync(5);
  expect(sent).toEqual([["w1:p1", "글"]]);
  const closed = terminal("w1:p2");
  await compose(closed, "말");
  panes("w1:p1");
  detach.shift()!();
  await vi.advanceTimersByTimeAsync(5);
  expect(sent).toEqual([["w1:p1", "글"]]);
});

it.each(["leaving", "staying"])("a syllable begun before a new tab was asked for goes to its own pane, %s", async (where) => {
  const area = terminal("w1:p1");
  await compose(area, "그", "글");
  armKeyTarget("new-tab");
  end(area);
  if (where === "leaving") area.blur();
  await vi.advanceTimersByTimeAsync(5);
  expect(sent).toEqual([["w1:p1", "글"]]);
});

it("a syllable begun after a new tab was asked for goes to the new tab", async () => {
  const area = terminal("w1:p1");
  armKeyTarget("new-tab");
  await compose(area, "글");
  end(area);
  area.blur();
  await vi.advanceTimersByTimeAsync(5);
  expect(sent).toEqual([["new-tab", "글"]]);
});

it("a composition the input method cancelled sends nothing when the terminal is left", async () => {
  const area = terminal("w1:p1");
  await compose(area, "ㄱ", "");
  end(area);
  area.blur();
  await vi.advanceTimersByTimeAsync(5);
  expect(sent).toEqual([]);
});

it("text xterm already sent for the key behind it is not sent again when the terminal is left", async () => {
  const area = terminal("w1:p1");
  await compose(area, "글");
  end(area);
  area.dispatchEvent(new KeyboardEvent("keydown", { key: "Backspace", code: "Backspace", keyCode: 8, bubbles: true }));
  area.blur();
  await vi.advanceTimersByTimeAsync(5);
  expect(sent).toEqual([["w1:p1", "글"], ["w1:p1", "\x7f"]]);
});

it("⌘ and a chord pressed while a syllable composes leave it to the input method, which composes it on", async () => {
  const area = terminal("w1:p1");
  await compose(area, "그");
  area.dispatchEvent(new KeyboardEvent("keydown", { key: "Meta", code: "MetaLeft", keyCode: 91, metaKey: true, isComposing: true, bubbles: true }));
  area.dispatchEvent(new KeyboardEvent("keydown", { key: "k", code: "KeyK", keyCode: 75, metaKey: true, isComposing: true, bubbles: true }));
  area.value = "글";
  area.dispatchEvent(new CompositionEvent("compositionupdate", { data: "글", bubbles: true }));
  end(area);
  await vi.advanceTimersByTimeAsync(5);
  expect(sent).toEqual([["w1:p1", "글"]]);
});

/** One syllable begun and ended before any task runs, as on a page too busy to run one between two keys. */
const quickly = (area: HTMLTextAreaElement, syllable: string) => {
  area.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  area.value += syllable;
  area.dispatchEvent(new CompositionEvent("compositionupdate", { data: syllable, bubbles: true }));
  end(area);
};

it("a syllable begun by the key that ends the one before it goes only once it is whole", async () => {
  const area = terminal("w1:p1");
  await compose(area, "한");
  end(area);
  await compose(area, "ㄱ", "그", "글");
  end(area);
  await vi.advanceTimersByTimeAsync(5);
  expect(sent.map(([, text]) => text)).toEqual(["한", "글"]);
});

it("syllables ended before any task runs all go ahead of the Enter behind them", async () => {
  const area = terminal("w1:p1");
  for (const syllable of "가나다") quickly(area, syllable);
  area.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", keyCode: 13, bubbles: true }));
  await vi.advanceTimersByTimeAsync(5);
  expect(sent.map(([, text]) => text).join("")).toBe("가나다\r");
});

/** Collects the tasks queued from here on, so one runs at a time: fake timers run all that are due together, and a browser may handle an input between any two. */
function queued() {
  const tasks: (() => void)[] = [];
  const queue = vi.spyOn(globalThis, "setTimeout").mockImplementation(((task: () => void) => tasks.push(task)) as never);
  return {
    run: (most = Infinity) => { for (let ran = 0; ran < most && tasks.length > 0; ran += 1) tasks.shift()!(); },
    restore: () => queue.mockRestore(),
  };
}
const press = (area: HTMLTextAreaElement, key: string, keyCode: number, more: KeyboardEventInit = {}) => area.dispatchEvent(new KeyboardEvent("keydown", { key, code: key, keyCode, bubbles: true, ...more }));

it("two syllables and an Enter go once each, in order, whichever tasks run between them", () => {
  const heard: string[] = [];
  for (let first = 0; first <= 4; first += 1) for (let second = 0; second <= 4; second += 1) {
    const area = terminal("w1:p1");
    const tasks = queued();
    quickly(area, "가");
    tasks.run(first);
    quickly(area, "나");
    tasks.run(second);
    press(area, "Enter", 13);
    tasks.run();
    tasks.restore();
    heard.push(sent.splice(0).map(([, text]) => text).join(""));
    detach.pop()!();
  }
  expect(heard).toEqual(Array(25).fill("가나\r"));
});

it("a paste goes behind the text composed before it, and one much later is kept whole, whichever tasks run between them", () => {
  const paste = (area: HTMLTextAreaElement, text: string) => area.dispatchEvent(Object.assign(new Event("paste", { bubbles: true }), { clipboardData: { getData: () => text } }));
  for (let ran = 0; ran <= 4; ran += 1) {
    const area = terminal("w1:p1");
    const tasks = queued();
    quickly(area, "글");
    tasks.run(ran);
    // The pasted text is already in the line, as a copied word is.
    paste(area, "글");
    quickly(area, "말");
    tasks.run(ran);
    press(area, "Meta", 91, { metaKey: true });
    tasks.run();
    paste(area, "말");
    tasks.restore();
    expect(sent.splice(0).map(([, text]) => text), `${ran} tasks`).toEqual(["글", "글", "말", "말"]);
    detach.pop()!();
  }
});

it("a chord the shell takes keeps its place between two syllables", async () => {
  const area = terminal("w1:p1");
  quickly(area, "가");
  press(area, "Enter", 13, { shiftKey: true });
  quickly(area, "나");
  press(area, "Enter", 13);
  await vi.advanceTimersByTimeAsync(5);
  expect(sent.map(([, text]) => text)).toEqual(["가", "\x1b\r", "나", "\r"]);
});

it.each(["mousedown", "contextmenu"])("a %s in the terminal, which may write over the textarea, sends what is composed first", async (type) => {
  const area = terminal("w1:p1");
  await compose(area, "글");
  end(area);
  document.querySelector(".xterm-screen")!.dispatchEvent(new MouseEvent(type, { button: 2, bubbles: true, cancelable: true }));
  expect(sent).toEqual([["w1:p1", "글"]]);
  await vi.advanceTimersByTimeAsync(5);
  expect(sent).toEqual([["w1:p1", "글"]]);
});

it("a composition the input method ends only after a press in its own terminal is sent once", async () => {
  const area = terminal("w1:p1");
  await compose(area, "글");
  document.querySelector(".xterm-screen")!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
  end(area);
  await vi.advanceTimersByTimeAsync(5);
  expect(sent).toEqual([["w1:p1", "글"]]);
});

it("a key that ends a composition ahead of the input method sends it once, and what is composed on after it", async () => {
  const area = terminal("w1:p1");
  await compose(area, "글");
  area.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", code: "ArrowLeft", keyCode: 37, isComposing: true, bubbles: true }));
  end(area);
  await vi.advanceTimersByTimeAsync(5);
  await compose(area, "말");
  end(area);
  await vi.advanceTimersByTimeAsync(5);
  expect(sent.map(([, text]) => text)).toEqual(["글", "\x1b[D", "말"]);
});

it("an ordinary key whose letter is already in the line reaches the program behind a composition", async () => {
  const area = terminal("w1:p1");
  area.value = "ab";
  await compose(area, "글");
  end(area);
  for (const key of ["a", "b"]) area.dispatchEvent(new KeyboardEvent("keydown", { key, code: `Key${key.toUpperCase()}`, keyCode: key.toUpperCase().charCodeAt(0), bubbles: true }));
  await vi.advanceTimersByTimeAsync(5);
  expect(sent.map(([, text]) => text)).toEqual(["글", "a", "b"]);
});

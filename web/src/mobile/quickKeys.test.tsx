// @vitest-environment jsdom
// The keys over the terminal's reply (with-hide/hide issue 3978): the rows of a computer whose hello says `terminal_keys`, the five
// keys of one before it, keys held for the next one and the choice of keys on one that says `terminal_chords`, and keys tapped faster
// than the computer answers.
import { act } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { layOutConversation, watchResizes } from "../components/desk/thread-test-layout";
import { answersPing, freshPage, importPhoneApp, pageRoot, pairOn, onView } from "./testPage";
import type { PhoneAgent, ServerFrame } from "./protocol";

vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

importPhoneApp();

class FakeSocket {
  static CONNECTING = 0;
  static OPEN = 1;
  static instances: FakeSocket[] = [];
  readyState = 1;
  sent: Record<string, unknown>[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  constructor() {
    FakeSocket.instances.push(this);
  }
  send(data: string) {
    if (!answersPing(this, data)) this.sent.push(JSON.parse(data) as Record<string, unknown>);
  }
  close() {}
}

const agent = (pane: string): PhoneAgent => ({ device_id: "local", pane_id: pane, root_pane_id: pane, group: "seen", mark: "going", wait: null, descendants_working: 0, agent_kind: "claude", title: `리뷰 ${pane}`, place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "idle", demand: "none", emphasized: false, holds_notification: false });

/** The list with both agents, the first at work or at rest. */
const listing = (working = false): ServerFrame => ({ type: "agents", groups: [{ group: "seen", count: 2, rows: [{ kind: "agent", ...agent("w1:p1"), ...(working ? { status_code: "working" } : {}) }, { kind: "agent", ...agent("w1:p2") }] }], devices: [], interface_language: "en", color_theme: null });

let end: (() => Promise<void>) | null = null;

/** A phone connected to a computer that says `terminal_keys` or does not, on the terminal of the first of its two agents. */
async function onTerminal(terminalKeys: boolean, hello: { answer?: boolean; queue?: boolean; terminal_chords?: boolean } = {}) {
  await freshPage();
  FakeSocket.instances = [];
  const { App } = await import("./App");
  const connection = await import("./connection");
  const container = document.createElement("div");
  document.body.append(container);
  const root = pageRoot(container);
  await pairOn(connection);
  const socket = () => FakeSocket.instances.at(-1)!;
  const serve = (frame: ServerFrame) => act(async () => socket().onmessage?.({ data: JSON.stringify(frame) }));
  const greet = async (says: boolean) => {
    await act(async () => socket().onopen?.());
    await serve({ type: "hello", mac_name: "Mac", phone_id: "p", name: null, vapid_public_key: "k", notifications: "off", ...hello, ...(says ? { terminal_keys: true } : {}) });
    await serve(listing());
  };
  /** The connection drops, and the page's own retry greets the computer again, which says `terminal_keys` or does not. */
  const reconnect = async (says: boolean) => {
    vi.useFakeTimers();
    const lost = socket();
    await act(async () => { lost.readyState = 3; lost.onclose?.(); });
    // The retry opens one socket; the clock stops there, before the page would give that one up too.
    await act(async () => { await vi.advanceTimersToNextTimerAsync(); });
    expect(socket()).not.toBe(lost);
    vi.useRealTimers();
    await greet(says);
  };
  const open = async (pane: string) => {
    await act(async () => connection.openDetail({ device_id: "local", pane_id: pane }, "terminal"));
    await serve({ type: "conversation", device_id: "local", pane_id: pane, state: "none", mode: "reset", messages: [], before: null });
    await serve({ type: "rows", device_id: "local", pane_id: pane, state: "ok", text: "❯ 1. 이메일\n", lines: 1, more: false });
  };
  await greet(terminalKeys);
  await act(async () => root.render(<App />));
  await open("w1:p1");
  end = () => act(async () => { root.unmount(); connection.stop(); container.remove(); });
  const key = (name: string) => container.querySelector<HTMLButtonElement>(`[data-phone-key="${name}"]`)!;
  const tap = (...names: string[]) => act(async () => { for (const name of names) key(name).click(); });
  // Every key and stop sent to any pane on any of the page's connections, in order.
  const pressed = () => FakeSocket.instances.flatMap((one) => one.sent).filter((message) => message.type === "input").map((message) => `${String(message.pane_id)} ${message.interrupt ? "stop" : String(message.key)}`);
  /** The computer's answer to the last key it was sent. */
  const answer = (ok = true, reason: string | null = null) => serve({ type: "input_result", request_id: String(socket().sent.findLast((message) => message.type === "input")!.request_id), ok, reason });
  const names = () => [...container.querySelectorAll<HTMLButtonElement>("[data-phone-key], [data-phone-arrows]")].filter((one) => onView(one) && !one.closest("[hidden]")).map((one) => one.getAttribute("aria-label"));
  return { container, connection, serve, open, reconnect, key, tap, pressed, answer, names, arrows: () => container.querySelector<HTMLButtonElement>("[data-phone-arrows]")! };
}

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("WebSocket", FakeSocket);
  // The conversation draws the rows its viewport reaches, and a test window lays out none.
  watchResizes();
  layOutConversation();
});

afterEach(async () => {
  await end?.();
  end = null;
  window.localStorage.clear();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const ROW = ["Escape", "Tab", "Shift+Tab", "Ctrl-C", "Arrow keys", "Enter"];
const ARROWS = ["Left arrow", "Up arrow", "Down arrow", "Right arrow"];
const FIVE = ["Enter", "Escape", "Up arrow", "Down arrow", "Ctrl-C"];

it("opens with the arrow row unfolded, folds it with a key that sends nothing, and keeps that for the next terminal and the next load", async () => {
  const first = await onTerminal(true);
  expect(first.names()).toEqual([...ARROWS, ...ROW]);
  expect(first.arrows().getAttribute("aria-expanded")).toBe("true");
  await act(async () => first.arrows().click());
  expect(first.names()).toEqual(ROW);
  expect(first.arrows().getAttribute("aria-expanded")).toBe("false");
  expect(first.pressed()).toEqual([]);
  await first.open("w1:p2");
  expect(first.names()).toEqual(ROW);
  await end!();
  // A load of the page reads what this phone kept, and unfolding is kept the same way.
  const second = await onTerminal(true);
  expect(second.names()).toEqual(ROW);
  await act(async () => second.arrows().click());
  await end!();
  const third = await onTerminal(true);
  expect(third.names()).toEqual([...ARROWS, ...ROW]);
});

it("sends each new key by the name the computer takes", async () => {
  const { tap, answer, pressed } = await onTerminal(true);
  for (const name of ["tab", "shift_tab", "left", "right"]) {
    await tap(name);
    await answer();
  }
  expect(pressed()).toEqual(["w1:p1 tab", "w1:p1 shift_tab", "w1:p1 left", "w1:p1 right"]);
});

it("keeps the five keys for a computer that does not say it takes more, judged again on each connection", async () => {
  const { container, names, reconnect } = await onTerminal(false);
  expect(names()).toEqual(FIVE);
  expect(container.querySelector("[data-phone-arrow-row]")).toBeNull();
  await reconnect(true);
  expect(names()).toEqual([...ARROWS, ...ROW]);
  await reconnect(false);
  expect(names()).toEqual(FIVE);
});

it("sends keys tapped ahead of the answers once each and in order, each after the one before was taken", async () => {
  const { tap, answer, pressed } = await onTerminal(true);
  await tap("down", "down", "enter");
  expect(pressed()).toEqual(["w1:p1 down"]);
  await answer();
  expect(pressed()).toEqual(["w1:p1 down", "w1:p1 down"]);
  await answer();
  await answer();
  expect(pressed()).toEqual(["w1:p1 down", "w1:p1 down", "w1:p1 enter"]);
  // Nothing is left behind them.
  await answer();
  expect(pressed()).toHaveLength(3);
});

it("takes eight keys behind the one on its way, draws the keys off past them, and takes more once one went", async () => {
  const { container, tap, key, answer, pressed } = await onTerminal(true);
  await tap(...Array.from({ length: 9 }, () => "down"));
  expect([...container.querySelectorAll<HTMLButtonElement>("[data-phone-key]")].every((one) => one.disabled)).toBe(true);
  await tap("enter");
  await answer();
  expect(key("enter").disabled).toBe(false);
  for (let left = 0; left < 8; left += 1) await answer();
  expect(pressed()).toEqual(Array.from({ length: 9 }, () => "w1:p1 down"));
});

it("forgets the keys that wait when one is refused, the detail closes, another pane opens or the connection drops", async () => {
  const { container, connection, tap, answer, open, pressed, reconnect } = await onTerminal(true);
  await tap("down", "enter");
  await answer(false, "in_flight");
  expect(container.querySelector("[data-phone-input-error]")).not.toBeNull();
  expect(pressed()).toEqual(["w1:p1 down"]);

  // As many as may wait, so one left behind would keep the next pane's keys drawn off.
  const full = Array.from({ length: 8 }, () => "enter");
  await tap("up", ...full);
  await open("w1:p2");
  await answer();
  expect(pressed().slice(1)).toEqual(["w1:p1 up"]);

  await tap("left", "enter");
  await act(async () => connection.closeDetail());
  await answer();
  await open("w1:p2");
  await answer();
  expect(pressed().slice(2)).toEqual(["w1:p2 left"]);

  await tap("right", ...full);
  await reconnect(true);
  expect(pressed().slice(3)).toEqual(["w1:p2 right"]);
  await tap("tab");
  expect(pressed().slice(4)).toEqual(["w1:p2 tab"]);
});

it("draws an ask's Answer off until the last key that waits was taken, so its press is never lost", async () => {
  const { container, connection, tap, answer, pressed, serve } = await onTerminal(true, { answer: true });
  await serve({ type: "conversation", device_id: "local", pane_id: "w1:p1", state: "ok", mode: "reset", messages: [{ id: 1, who: "agent", text: "빌드할까요?", truncated: false, at_ms: 1 }], before: null });
  await serve({ type: "ask", device_id: "local", pane_id: "w1:p1", ask: { kind: "permission", turn: "100", since_ms: 100, command: "pnpm build", command_truncated: false, answerable: true, choices: [{ id: "allow" }, { id: "deny" }] } });
  await tap("left", "right");
  await act(async () => connection.setTab("conversation"));
  const send = () => container.querySelector<HTMLButtonElement>("[data-phone-ask-send]")!;
  // A choice can be marked meanwhile.
  await act(async () => container.querySelector<HTMLElement>("[data-phone-ask-choice='allow']")!.click());
  expect(send().closest("[inert]")).toBeNull();
  expect(send().disabled).toBe(true);
  await answer();
  expect(send().disabled).toBe(true);
  await answer();
  expect(send().disabled).toBe(false);
  expect(pressed()).toHaveLength(2);
});

/** A working agent's terminal with a key on its way and `waiting` more behind it, then ■ pressed. */
async function stopped(waiting: number) {
  const phone = await onTerminal(true, { answer: true, queue: true });
  await phone.serve(listing(true));
  const stop = () => phone.container.querySelector<HTMLButtonElement>("[data-phone-stop]")!;
  await phone.tap("left", ...Array.from({ length: waiting }, () => "right"));
  expect(stop().disabled).toBe(false);
  await act(async () => stop().click());
  return { ...phone, stop };
}

it.each([1, 8])("takes ■ ahead of %i keys that wait: it goes once, right after the one key on its way, and they go nowhere", async (waiting) => {
  const { stop, key, tap, answer, pressed } = await stopped(waiting);
  // Taken, though nothing more has left the phone; the keys are drawn off behind it, and a second press is the same stop.
  expect(stop().getAttribute("aria-pressed")).toBe("true");
  expect(key("down").disabled).toBe(true);
  await act(async () => stop().click());
  await tap("down");
  expect(pressed()).toEqual(["w1:p1 left"]);
  await answer();
  expect(pressed()).toEqual(["w1:p1 left", "w1:p1 stop"]);
  await act(async () => stop().click());
  await answer();
  expect(pressed()).toEqual(["w1:p1 left", "w1:p1 stop"]);
  expect(stop().getAttribute("aria-pressed")).toBeNull();
  expect(key("down").disabled).toBe(false);
});

it("sends ■ though the key before it was refused, and keeps that refusal's line", async () => {
  const { container, answer, pressed } = await stopped(1);
  await answer(false, "uncertain");
  expect(pressed()).toEqual(["w1:p1 left", "w1:p1 stop"]);
  await answer();
  expect(container.querySelector("[data-phone-input-error]")!.textContent).toContain("We couldn't confirm whether it was sent");
});

it("never sends a ■ that waited to another pane or after its detail closed, and says one the connection dropped was not sent", async () => {
  const { container, connection, stop, tap, open, reconnect, answer, pressed, serve } = await stopped(1);
  const press = () => act(async () => stop().click());
  await open("w1:p2");
  await answer();
  expect(pressed()).toEqual(["w1:p1 left"]);

  await open("w1:p1");
  await tap("up");
  await press();
  await act(async () => connection.closeDetail());
  await answer();
  await open("w1:p1");
  await answer();
  expect(pressed().slice(1)).toEqual(["w1:p1 up"]);

  await tap("down");
  await press();
  await reconnect(true);
  expect(container.querySelector("[data-phone-input-error]")!.textContent).toBe("The stop wasn't sent. Press it again once hide on your computer is connected.");
  expect(pressed().slice(2)).toEqual(["w1:p1 down"]);
  await serve(listing(true));
  expect(stop().getAttribute("aria-pressed")).toBeNull();
});

// The desktop's input-lost notice on the phone: a pane can refuse a key after the computer took it.
it("says under the reply that keys typed here were lost, in the desktop's words, until the next key goes", async () => {
  const { container, serve, tap, answer, pressed } = await onTerminal(true);
  const said = () => container.querySelector("[data-phone-input-error]")?.textContent ?? null;
  const lost = (pane: string, kind: string) => serve({ type: "input_lost", device_id: "local", pane_id: pane, kind });
  await tap("tab", "down");
  await lost("w1:p1", "terminal.input_unconfirmed");
  expect(said()).toBe("The connection ended before anything came back after your last keys, so they may not have arrived. Check the terminal before typing them again.");
  // The key behind it was tapped over a screen the lost one never changed, and the lost one's own answer takes no line away.
  await answer();
  expect(pressed()).toEqual(["w1:p1 tab"]);
  expect(said()).toContain("may not have arrived");
  await tap("down");
  expect(said()).toBeNull();
  await answer();
  await lost("w1:p2", "terminal.input_discarded");
  expect(said()).toBeNull();
  await lost("w1:p1", "terminal.input_discarded");
  expect(said()).toBe("Queued input could not be delivered. Type it again once the terminal is ready.");
  await lost("w1:p1", "terminal.input_overflow");
  expect(said()).toContain("more than the terminal can take at once");
});

const CHORDS = { answer: true, terminal_chords: true };
/** Puts `text` in the field the keyboard is up for, as the phone's keyboard does. */
const write = (container: HTMLElement, text: string) => act(async () => {
  const field = document.activeElement as HTMLTextAreaElement;
  expect(container.contains(field)).toBe(true);
  Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(field, text);
  field.dispatchEvent(new Event("input", { bubbles: true }));
});

it("holds Ctrl, Alt and ⇧ for the next key alone, tapped or typed, and types nothing into the reply", async () => {
  const { container, key, tap, answer, pressed, names } = await onTerminal(true, CHORDS);
  const reply = () => container.querySelector<HTMLTextAreaElement>("[data-phone-reply]")!;
  const field = () => document.activeElement as HTMLTextAreaElement;
  expect(names()).toEqual(["Ctrl", "Alt", ...ARROWS, ...ROW]);
  await tap("ctrl");
  expect([key("ctrl").getAttribute("aria-pressed"), field().placeholder]).toEqual(["true", "Character to press with Ctrl"]);
  await write(container, "r");
  await answer();
  expect([reply().value, key("ctrl").getAttribute("aria-pressed"), field() === reply()]).toEqual(["", "false", true]);
  await tap("ctrl", "alt", "left");
  await answer();
  // Pressed again it is let go, and a key with no such chord sends nothing.
  await tap("alt", "alt", "tab");
  await answer();
  await tap("ctrl");
  await write(container, "1");
  expect([field().value, reply().value]).toEqual(["", ""]);
  await tap("ctrl");
  await write(container, "1");
  expect(reply().value).toBe("1");
  expect(pressed()).toEqual(["w1:p1 ctrl+r", "w1:p1 ctrl+alt+left", "w1:p1 tab"]);
});

// A Korean keyboard joins a letter to the syllable before the cursor, so "아" and ㅊ are "앛" with nothing added.
it("sends a held key's Korean letter and leaves the words written in the reply as they were", async () => {
  const { container, tap, answer, pressed } = await onTerminal(true, CHORDS);
  const reply = container.querySelector<HTMLTextAreaElement>("[data-phone-reply]")!;
  const joined = (letter: string, over: Record<string, string>) => { const { value } = document.activeElement as HTMLTextAreaElement; return write(container, over[value] ?? value + letter); };
  reply.focus();
  await write(container, "아");
  await tap("ctrl");
  await joined("ㅊ", { 아: "앛" });
  await answer();
  expect([pressed(), reply.value, document.activeElement === reply]).toEqual([["w1:p1 ctrl_c"], "아", true]);
  // The letter that went is no part of the next one.
  await joined("ㅏ", { ㅊ: "차" });
  expect(reply.value).toBe("아ㅏ");
});

it("sends nothing for several characters that come at once with a key held, and keeps it held", async () => {
  const { container, key, tap, pressed } = await onTerminal(true, CHORDS);
  await tap("ctrl");
  // Pasted, dictated or a suggested word: its last letter would be Ctrl-D, which ends a shell.
  await write(container, "hello world");
  expect([pressed(), key("ctrl").getAttribute("aria-pressed")]).toEqual([[], "true"]);
  await write(container, "r");
  expect(pressed()).toEqual(["w1:p1 ctrl+r"]);
});

it("shows a screen reader one field at a time, the held key's while one is held", async () => {
  const { container, tap } = await onTerminal(true, CHORDS);
  const reply = container.querySelector<HTMLTextAreaElement>("[data-phone-reply]")!;
  const shown = () => [reply.hasAttribute("inert"), container.querySelector("[data-phone-held-key]")!.getAttribute("aria-hidden")];
  await tap("ctrl");
  expect(shown()).toEqual([true, "false"]);
  await tap("ctrl");
  expect(shown()).toEqual([false, "true"]);
});

it("leaves the field a held key is typed in once the reply is switched off, so nothing is typed unseen", async () => {
  const { container, serve, tap, pressed } = await onTerminal(true, CHORDS);
  const reply = container.querySelector<HTMLTextAreaElement>("[data-phone-reply]")!;
  await tap("ctrl");
  await serve({ type: "agents", groups: [], devices: [], interface_language: "en", color_theme: null });
  expect([reply.disabled, document.activeElement, pressed()]).toEqual([true, document.body, []]);
});

it("keeps a modifier held when its key cannot go yet, and lets it go when another agent's terminal opens", async () => {
  const { container, key, tap, open, serve, connection, pressed } = await onTerminal(true, CHORDS);
  const held = () => key("ctrl").getAttribute("aria-pressed");
  await tap("ctrl");
  await act(async () => { connection.sendReply("go on"); });
  await write(container, "r");
  expect([pressed(), held()]).toEqual([["w1:p1 undefined"], "true"]);
  await serve({ type: "input_result", request_id: String(FakeSocket.instances.at(-1)!.sent.findLast((message) => message.type === "input")!.request_id), ok: true, reason: null });
  // The reply that was taken moves no cursor, on the next frame either: the held key's character would go into the words.
  await act(async () => { await new Promise(requestAnimationFrame); });
  await write(container, "r");
  expect([pressed().slice(1), held()]).toEqual([["w1:p1 ctrl+r"], "false"]);
  await tap("ctrl");
  await open("w1:p2");
  expect(held()).toBe("false");
});

it("chooses the keys and their order from a held key, makes one of its own, and keeps them for the next load", async () => {
  const phone = await onTerminal(true, CHORDS);
  const sheet = (selector: string) => document.body.querySelector<HTMLButtonElement>(`[data-phone-key-chooser] ${selector}`)!;
  const click = (selector: string) => act(async () => sheet(selector).click());
  await act(async () => phone.key("ctrl_c").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })));
  expect(sheet('[data-phone-chosen-key="ctrl_c"]').getAttribute("aria-pressed")).toBe("true");
  await click('[data-phone-key-move="forward"]');
  await click('[data-phone-key-remove]');
  await click('[data-phone-offered-key="pageup"]');
  await act(async () => {
    const field = sheet("[data-phone-make-key]") as unknown as HTMLInputElement;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, "ㄱ");
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
  expect(sheet("[data-phone-make-add]").textContent).toBe("Add Ctrl-R");
  await click("[data-phone-make-add]");
  const chosen = ["Ctrl", "Alt", ...ARROWS, "Escape", "Tab", "Shift+Tab", "Arrow keys", "Enter", "Page Up", "Ctrl+R"];
  expect(phone.names()).toEqual(chosen);
  expect(phone.pressed()).toEqual([]);
  await end!();
  const next = await onTerminal(true, CHORDS);
  expect(next.names()).toEqual(chosen);
  await next.tap("ctrl+r");
  expect(next.pressed()).toEqual(["w1:p1 ctrl+r"]);
  await end!();
  // A computer that takes no chords is drawn the keys it takes, and holding one opens nothing.
  const older = await onTerminal(true);
  expect(older.names()).toEqual([...ARROWS, "Escape", "Tab", "Shift+Tab", "Arrow keys", "Enter"]);
  await act(async () => older.key("tab").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })));
  expect(document.body.querySelector("[data-phone-key-chooser]")).toBeNull();
});

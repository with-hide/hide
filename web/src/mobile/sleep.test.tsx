// @vitest-environment jsdom
// The phone's detail of an agent whose process is ended (docs/UI_BEHAVIOR.md,
// The phone app): the pane under it is a bare shell, so the detail says the
// agent's state in the desktop's words, offers Wake in the same pane, and
// leaves the reply bar and the quick keys off.
import { act } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { layOutConversation, scrollConversation, watchResizes } from "../components/desk/thread-test-layout";
import type { DrawnSleep } from "../sleep";
import type { PhoneAgent, ServerFrame } from "./protocol";
import { freshPage, importPhoneApp, openHead, pageRoot, pairOn } from "./testPage";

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
  onerror: (() => void) | null = null;
  constructor() {
    FakeSocket.instances.push(this);
  }
  send(data: string) {
    this.sent.push(JSON.parse(data) as Record<string, unknown>);
  }
  close() {}
}

function agent(over: Partial<PhoneAgent>): PhoneAgent {
  return { device_id: "local", pane_id: "w1:p1", root_pane_id: "w1:p1", group: "seen", mark: "asleep", wait: null, descendants_working: 0, agent_kind: "claude", title: "파서 나누기", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "sleeping", demand: "none", emphasized: false, holds_notification: false, ...over };
}

const sleeping: DrawnSleep = { state: "sleeping", since_unix_ms: 1, progress: "파서를 나눴어요" };

/** A phone paired and connected to a fake hided, with one agent listed and its detail open. */
async function openDetail(listed: PhoneAgent) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("WebSocket", FakeSocket);
  FakeSocket.instances = [];
  await freshPage();
  const { App } = await import("./App");
  const connection = await import("./connection");
  const container = document.createElement("div");
  const root = pageRoot(container);
  await pairOn(connection);
  // This page's own socket, the only one: another would be a connection an earlier test left running.
  expect(FakeSocket.instances).toHaveLength(1);
  const socket = FakeSocket.instances[0]!;
  const serve = (frame: ServerFrame) => act(async () => socket.onmessage?.({ data: JSON.stringify(frame) }));
  await act(async () => socket.onopen?.());
  await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off" });
  await serve({ type: "agents", groups: [{ group: "seen", count: 1, rows: [{ kind: "agent", ...listed }] }], devices: [], interface_language: "en", color_theme: null });
  await act(async () => root.render(<App />));
  // Its row stands in 쉬는 중, on the 에이전트 tab (mission-131).
  await act(async () => container.querySelector<HTMLElement>('[data-phone-tab="agents"]')!.click());
  await act(async () => container.querySelector<HTMLElement>('[data-phone-agent="local|w1:p1"]')!.click());
  // Unmounting ends the connection's timers and socket too: a reconnect left running would open its socket in the next test's
  // page, which would then serve frames to it.
  const unmount = () =>
    act(async () => {
      root.unmount();
      connection.stop();
    });
  return { container, socket, serve, root, unmount };
}

// The conversation is the desktop's (`ThreadView`), which draws the rows its viewport reaches: a test window lays out none, so
// it is given one, as the desktop's conversation tests give it.
beforeEach(() => {
  watchResizes();
  layOutConversation();
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

const replyBarOff = (container: HTMLElement) => {
  const keys = [...container.querySelectorAll<HTMLButtonElement>("[data-phone-key]")];
  expect(keys).toHaveLength(5);
  expect(keys.every((key) => key.disabled)).toBe(true);
  expect(container.querySelector<HTMLInputElement>("[data-phone-reply]")!.disabled).toBe(true);
};

it("shows a sleeping agent as Sleeping with Wake instead of its shell, and Wake sends the pane's own wake", async () => {
  const { container, socket, serve, unmount } = await openDetail(agent({ sleep: sleeping }));
  try {
    const state = container.querySelector('[data-phone-sleep="sleeping"]')!;
    expect(state.textContent).toContain("Sleeping");
    expect(state.textContent).toContain("파서를 나눴어요");
    // The shell's rows are not drawn, and the conversation switch is not offered over them.
    expect(container.querySelector("[data-phone-scrollback]")).toBeNull();
    expect(container.querySelector("[data-phone-conversation]")).toBeNull();
    expect(container.querySelector("[data-phone-view]")).toBeNull();
    replyBarOff(container);

    await act(async () => container.querySelector<HTMLElement>('[data-phone-wake="wake"]')!.click());
    const wake = socket.sent.find((message) => message.type === "wake_agent");
    expect(wake).toMatchObject({ type: "wake_agent", device_id: "local", pane_id: "w1:p1" });
    expect(wake).not.toHaveProperty("fresh");
    // One wake waits for its answer at a time; the answer frees the button.
    expect(container.querySelector<HTMLButtonElement>('[data-phone-wake="wake"]')!.disabled).toBe(true);
    await serve({ type: "sleep_result", request_id: wake!.request_id as string, sleep_id: "local|w1:p1", ok: true, reason: null });
    expect(container.querySelector<HTMLButtonElement>('[data-phone-wake="wake"]')!.disabled).toBe(false);

    // The core's next list says it is waking: the state follows, with no Wake to press twice.
    await serve({ type: "agents", groups: [{ group: "seen", count: 1, rows: [{ kind: "agent", ...agent({ status_code: "waking", sleep: { state: "waking", since_unix_ms: Date.now() - 3 * 3_600_000 } }) }] }], devices: [], interface_language: "en", color_theme: null });
    const waking = container.querySelector('[data-phone-sleep="waking"]')!;
    expect(waking.textContent).toContain("Waking");
    expect(waking.textContent).toContain("Resuming the conversation from");
    expect(container.querySelector("[data-phone-wake]")).toBeNull();
    replyBarOff(container);
  } finally {
    await unmount();
  }
});

it("offers the Views a sleeping agent left open beside its sleep state, and no conversation", async () => {
  const { container, serve, unmount } = await openDetail(agent({ sleep: sleeping }));
  try {
    await serve({ type: "looks", device_id: "local", pane_id: "w1:p1", views: [{ id: "v1", kind: "html", name: "notes.html", unseen: true, at: Date.now() - 60_000 }], omitted: 0 });
    // The sleep stands in the terminal's place; 볼 것 is the one other place, since the shell's conversation is not the agent's.
    expect(container.querySelector("[data-phone-view]")).toBeNull();
    expect(container.querySelector('[data-phone-sleep="sleeping"]')).not.toBeNull();
    expect(container.querySelector("[data-phone-head-unseen]")!.textContent).toBe("1");
    const sheet = await openHead(container);
    await act(async () => sheet.querySelector<HTMLElement>('[data-phone-view="looks"]')!.click());
    expect(container.querySelector('[data-phone-look="v1"]')).not.toBeNull();
    expect(container.querySelector("[data-phone-sleep]")).toBeNull();
    // Its way back is to where it sleeps.
    expect([...container.querySelectorAll("[data-phone-view]")].map((press) => press.getAttribute("data-phone-view"))).toEqual(["terminal"]);
    // 볼 것 has no quick keys for any agent; the reply stays off, as nothing reaches the shell under a sleeping agent.
    expect(container.querySelector<HTMLInputElement>("[data-phone-reply]")!.disabled).toBe(true);
  } finally {
    await unmount();
  }
});

it("says why a resume failed and offers Retry and Start new session in the same pane", async () => {
  const failed: DrawnSleep = { state: "failed", reason: "The conversation file is gone", since_unix_ms: 1 };
  const { container, socket, unmount } = await openDetail(agent({ status_code: "sleep_failed", sleep: failed }));
  try {
    const state = container.querySelector('[data-phone-sleep="failed"]')!;
    expect(state.textContent).toContain("Couldn’t resume this conversation");
    expect(state.textContent).toContain("The conversation file is gone");
    replyBarOff(container);

    await act(async () => container.querySelector<HTMLElement>('[data-phone-wake="fresh"]')!.click());
    expect(socket.sent.find((message) => message.type === "wake_agent")).toMatchObject({ pane_id: "w1:p1", fresh: true });
  } finally {
    await unmount();
  }
});

it("keeps the reply bar for an agent that is awake, and names a refusal that still comes back", async () => {
  const { container, socket, serve, unmount } = await openDetail(agent({ mark: "going", status_code: "idle" }));
  try {
    expect(container.querySelector("[data-phone-sleep]")).toBeNull();
    expect(container.querySelector<HTMLInputElement>("[data-phone-reply]")!.disabled).toBe(false);
    await act(async () => container.querySelector<HTMLElement>('[data-phone-view="terminal"]')!.click());
    const keys = [...container.querySelectorAll<HTMLButtonElement>("[data-phone-key]")];
    expect(keys.some((key) => key.disabled)).toBe(false);

    // The agent fell asleep just as the key was sent: hided refuses it and the phone says why.
    await act(async () => keys[0]!.click());
    const sent = socket.sent.find((message) => message.type === "input")!;
    await serve({ type: "input_result", request_id: sent.request_id as string, ok: false, reason: "asleep" });
    expect(container.querySelector("[data-phone-input-error]")!.textContent).toContain("asleep");
  } finally {
    await unmount();
  }
});

// Doop 02 and 09: an awake agent's detail says where it stands under its head from the row the phone already has, and while it
// works the foot of its conversation says it thinks, counted on the phone from its last word; no new frame field carries either.
it("says where the agent stands on the head's second line, from the row, and a thinking line while the agent works, which goes once it stops", async () => {
  // The clock is held, so the line counts four seconds however long the runner takes to draw it.
  const now = Date.parse("2026-11-23T09:00:00Z");
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(now);
  const working = agent({ group: "working", mark: "going", status_code: "working", changed_at_unix_ms: now - 60_000, turn: { phase: "working", started_at_unix_ms: now - 30_000, left: { background: 0, children: 0, subagents: 0 } }, line: { text: "Reading holder.log", mode: "kept", tone: "subtle" } });
  const { container, serve, unmount } = await openDetail(working);
  try {
    await serve({ type: "conversation", device_id: "local", pane_id: "w1:p1", state: "ok", mode: "reset", before: null, messages: [
      { id: 1, who: "you", text: "Compare the logs", truncated: false, at_ms: now - 30_000 },
      { id: 2, who: "agent", text: "Reading them now.", truncated: false, at_ms: now - 4_000 },
    ] });
    const line = () => container.querySelector<HTMLElement>("[data-phone-status]")!;
    expect(line().dataset.phoneStatus).toBe("Working");
    // The second line counts from the turn's one start while it works (`agentSince`), not the row's older change.
    expect(line().textContent).toContain("30s");
    // The working line, the desktop's, names what the turn does after the agent's last word and counts from the turn's
    // start the row carries, as the desktop's does, not from that word or the row's older change.
    expect(container.querySelector('[data-working-line="answering"]')!.textContent).toBe("Answering30s");
    // Stopped while a shell it started runs: the turn waits on it and keeps its start, so the line goes on at 30s
    // rather than over at 0s from the engine's newer change.
    await serve({ type: "agents", groups: [{ group: "working", count: 1, rows: [{ kind: "agent", ...working, status_code: "done", changed_at_unix_ms: now, turn: { phase: "waiting", waits_on: "background", started_at_unix_ms: now - 30_000, left: { background: 1, children: 0, subagents: 0 } } }] }], devices: [], interface_language: "en", color_theme: null });
    expect(line().textContent).toContain("30s");
    await serve({ type: "agents", groups: [{ group: "done", count: 1, rows: [{ kind: "agent", ...working, group: "done", mark: "done", status_code: "done", changed_at_unix_ms: now, turn: { phase: "resting", ended: "done", left: { background: 0, children: 0, subagents: 0 } } }] }], devices: [], interface_language: "en", color_theme: null });
    expect(container.querySelector("[data-working-line]")).toBeNull();
    expect(line().dataset.phoneStatus).toBe("Done");
  } finally {
    await unmount();
  }
});

// The phone's keyboard shrinks the conversation while the cards over the reply fold and grow it (mission-186): the scroll the browser
// made for the one is told once the other has happened, and is no reader leaving the end.
it("keeps a conversation at its end through its box growing and shrinking before the scroll of either is told, and leaves a reader further up in place", async () => {
  const view = { height: 400 };
  const frame = watchResizes();
  layOutConversation({ viewport: () => view.height, row: 40 });
  const now = Date.now();
  const { container, serve, unmount } = await openDetail(agent({ mark: "quiet", status_code: "idle" }));
  try {
    await serve({ type: "conversation", device_id: "local", pane_id: "w1:p1", state: "ok", mode: "reset", before: null, messages: Array.from({ length: 30 }, (_, at) => ({ id: at + 1, who: at % 2 ? "agent" : "you", text: `Message ${at + 1}`, truncated: false, at_ms: now - (40 - at) * 60_000 })) });
    await frame.laidOut();
    const box = container.querySelector<HTMLElement>("[data-desk-thread-conversation]")!;
    const left = () => box.scrollHeight - box.scrollTop - box.clientHeight;
    /** The cards fold by `by`, so the browser moves the end down with them; then the keyboard takes its part, and only then is the scroll told. */
    const keyboard = async (by: number, to: number) => {
      const top = box.scrollTop;
      view.height += by;
      box.scrollTop = Math.min(top, box.scrollHeight - view.height);
      view.height = to;
      await act(async () => { box.dispatchEvent(new Event("scroll")); });
      await frame.laidOut();
    };
    expect(left()).toBe(0);
    await keyboard(30, 200);
    expect(left()).toBe(0);
    // The iPhone's first step takes the home bar's room and as much of the page, so the box is as tall as before and no resize tells of it.
    const top = box.scrollTop;
    box.scrollTop = top - 26;
    await act(async () => { box.dispatchEvent(new Event("scroll")); });
    await keyboard(0, 180);
    expect(left()).toBe(0);
    await scrollConversation(container, 100);
    await keyboard(30, 150);
    expect(box.scrollTop).toBe(100);
  } finally {
    await unmount();
  }
});

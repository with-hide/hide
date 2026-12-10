// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { App } from "./App";
import type { PhoneAgent, PhoneBot } from "./protocol";
import { applyFrame, patch, usePhone } from "./store";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
const initial = usePhone.getState();
afterEach(() => {
  usePhone.setState(initial, true);
  vi.unstubAllGlobals();
});

function agent(pane: string, over: Partial<PhoneAgent>): PhoneAgent {
  return { device_id: "local", pane_id: pane, root_pane_id: pane, group: "seen", mark: "quiet", wait: null, descendants_working: 0, agent_kind: "claude", title: `작업 ${pane}`, place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "idle", demand: "none", emphasized: false, holds_notification: false, ...over };
}

// The phone dims an agent whose state is unknown, and only that one, as the desktop lists do (status-marks B16).
it("dims an unknown row on the phone's list and leaves a sleeping one bright", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  patch({ screen: "app", tab: "agents", groups: [{ group: "seen", count: 3, rows: [
    agent("unknown", { mark: "unknown", status_code: "unknown", line: { text: "", mode: "kept", tone: "subtle" } }),
    agent("asleep", { mark: "asleep", status_code: "sleeping" }),
    agent("idle", {}),
  ].map((row) => ({ kind: "agent" as const, ...row })) }] });
  const container = document.createElement("div");
  const root = createRoot(container);
  await act(async () => root.render(<App />));
  try {
    const item = (pane: string) => container.querySelector(`[data-phone-agent="local|${pane}"]`)!.closest("[data-phone-row]")!;
    expect(item("unknown").className).toContain("opacity-(--opacity-dimmed)");
    expect(item("asleep").className).not.toContain("opacity-(--opacity-dimmed)");
    expect(item("idle").className).not.toContain("opacity-(--opacity-dimmed)");
  } finally {
    await act(async () => root.unmount());
  }
});

// PRD external-connections D-12 (mission-87): an agent a full connection started is the operator's, and its row's second
// line leads with the connection's name as the desktop's sidebar row does; the operator's own row names no one.
it("leads a connection's row's second line with the connection's name, and the operator's row with none", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  patch({ screen: "app", groups: [{ group: "needs_you", count: 3, rows: [
    agent("asking", { group: "needs_you", mark: "turn", tool: "nightly", place: "fixture · main", project: "fixture" }),
    agent("look", { group: "needs_you", mark: "look", tool: "nightly" }),
    agent("own", { group: "needs_you", mark: "turn", place: "fixture · main" }),
  ].map((row) => ({ kind: "agent" as const, ...row })) }] });
  const container = document.createElement("div");
  const root = createRoot(container);
  await act(async () => root.render(<App />));
  try {
    const row = (pane: string) => container.querySelector<HTMLElement>(`[data-phone-row="local|${pane}"]`)!;
    const second = (pane: string) => row(pane).querySelector("[data-phone-tool]")?.parentElement?.textContent ?? null;
    // The list's row names the project alone (Doop 01); a Mac that predates the project field has its row name the whole place.
    expect(second("asking")).toBe("nightly·fixture");
    expect(second("look")).toBe("nightly");
    expect(row("own").querySelector("[data-phone-tool]")).toBeNull();
    expect(row("own").querySelector("[data-phone-place]")?.textContent).toBe("fixture · main");
    expect(container.querySelector(`[data-phone-agent="local|asking"]`)!.getAttribute("aria-label")).toContain("nightly, fixture · main");
  } finally {
    await act(async () => root.unmount());
  }
});

// Operator 2026-12-10: a mission's Conductor a bot's thread handed off wears that bot's face in its logo's place, as the
// desktop's board row does, and a press opens that thread's page; any other row keeps its logo and opens the agent.
it("draws a Conductor a bot's thread handed off with the bot's face and opens that thread when pressed", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  const bot = (id: string, over: Partial<PhoneBot> = {}): PhoneBot => ({ id, name: id, default: false, look: null, agent: null, model: null, effort: null, unread: false, turn: false, counts: { asking: 0, active: 0 }, more: false, ...over });
  patch({ screen: "app", tab: "agents", bots: { bots: [bot("hide", { default: true }), bot("planner")], rows: [] }, groups: [{ group: "working", count: 2, rows: [
    agent("conductor", { group: "working", mark: "going", bot_conductor: { bot: "planner", thread: 7 } }),
    agent("own", { group: "working", mark: "going" }),
  ].map((row) => ({ kind: "agent" as const, ...row })) }] });
  const container = document.createElement("div");
  const root = createRoot(container);
  await act(async () => root.render(<App />));
  try {
    const row = (pane: string) => container.querySelector<HTMLElement>(`[data-phone-row="local|${pane}"]`)!;
    expect(row("conductor").querySelector('[data-phone-thread-bot="planner"] [data-bot-face]')).not.toBeNull();
    expect(row("own").querySelector("[data-phone-thread-bot]")).toBeNull();
    await act(async () => container.querySelector<HTMLButtonElement>('[data-phone-agent="local|conductor"]')!.click());
    expect([usePhone.getState().botOpen, usePhone.getState().threadOpen]).toEqual(["planner", 7]);
  } finally {
    await act(async () => root.unmount());
  }
});

// Operator decision 2026-12-10: a session a bot's thread started wears that bot's face in its logo's place, as the desktop's
// row does, and a press opens the session itself, as any row's does.
it("draws a bot thread's session with the bot's face and opens the session when pressed", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  const bot = (id: string, over: Partial<PhoneBot> = {}): PhoneBot => ({ id, name: id, default: false, look: null, agent: null, model: null, effort: null, unread: false, turn: false, counts: { asking: 0, active: 0 }, more: false, ...over });
  patch({ screen: "app", tab: "agents", threadOpen: null, botOpen: null, bots: { bots: [bot("hide", { default: true }), bot("planner")], rows: [] }, groups: [{ group: "working", count: 1, rows: [
    { kind: "agent" as const, ...agent("session", { group: "working", mark: "going", bot_work: { bot: "planner", thread: 7 } }) },
  ] }] });
  const container = document.createElement("div");
  const root = createRoot(container);
  await act(async () => root.render(<App />));
  try {
    const row = container.querySelector<HTMLElement>('[data-phone-row="local|session"]')!;
    expect(row.querySelector('[data-phone-thread-bot="planner"] [data-bot-face]')).not.toBeNull();
    await act(async () => container.querySelector<HTMLButtonElement>('[data-phone-agent="local|session"]')!.click());
    expect(usePhone.getState().threadOpen).toBeNull();
    expect(usePhone.getState().detail?.key).toMatchObject({ device_id: "local", pane_id: "session" });
  } finally {
    await act(async () => root.unmount());
  }
});

// A list hided cut to fit one relay message says how many agents it left out, in the PR list's line.
it("says under the list how many agents the Mac left out of the frame", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const rows = [{ kind: "agent" as const, ...agent("idle", {}) }];
  patch({ screen: "app", interfaceLanguage: "en", tab: "agents" });
  applyFrame({ type: "agents", groups: [{ group: "seen", count: 40, rows }], omitted: 39, devices: [], interface_language: "en", color_theme: null });
  const container = document.createElement("div");
  const root = createRoot(container);
  await act(async () => root.render(<App />));
  try {
    expect(container.querySelector("[data-phone-agents-omitted]")!.textContent).toBe("39 more agents are not shown here · see them on the desktop");
    await act(async () => applyFrame({ type: "agents", groups: [{ group: "seen", count: 1, rows }], devices: [], interface_language: "en", color_theme: null }));
    expect(container.querySelector("[data-phone-agents-omitted]")).toBeNull();
  } finally {
    await act(async () => root.unmount());
  }
});

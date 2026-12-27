// @vitest-environment jsdom
// The operator's stop of a whole mission on its map (operator decision
// 2026-12-24; docs/ui-behavior/mission-halt.md): what the head and the box
// show in each state the core publishes, and the one event each press sends.
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { missionsAsking } from "../test/notices";
import { createActions } from "./actions";
import { blankMission, blankMissionNode } from "./blankRows";
import { TooltipProvider } from "./components/ui/tooltip";
import { initializeInterfaceI18n } from "./i18n/instance";
import { MissionMap } from "./MissionMap";
import { WORDS_LIMIT } from "./MissionHalt";
import type { Mission, MissionHalt, SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import type { DispatchFn } from "./ws";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
const savedShell = useShellStore.getState();
afterEach(() => {
  useShellStore.setState(savedShell, true);
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

const SINCE = Date.now() - 60_000;
const halt = (extra: Partial<MissionHalt> = {}): MissionHalt => ({ key: 9, since_unix_ms: SINCE, stage: { at: "stopped" }, moving: [], ...extra });

/** A running mission of one worker, at work unless the core's stop rests it. */
function mission(stop?: MissionHalt, conductor: Partial<Mission["conductor"]> = {}): Mission {
  const blank = blankMission();
  const rests = stop && stop.moving.length === 0;
  return {
    ...blank, id: "mission-1", title: "Fix the bug", device_id: "mac", status: "running", started_at_unix_ms: SINCE - 60_000,
    conductor: { ...blank.conductor, pane_id: "p1", name: "conductor", present: true, takes_answers: true, ...conductor },
    nodes: [{ ...blankMissionNode(), key: "api", title: "Node api", status: "working", work: rests ? { state: "stopped", cause: null, since_unix_ms: SINCE } : { state: "working" } }],
    running: stop ? stop.moving.filter((agent) => agent.why !== "device_disconnected").length : 1,
    ...(stop ? { halt: stop } : {}),
  };
}

async function mount(first: Mission) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  vi.stubGlobal("CSS", { escape: (value: string) => value });
  initializeInterfaceI18n("en");
  const show = (one: Mission) => useShellStore.setState({ agents: [], rest: { missions: { items: [one] }, navigator: { devices: [{ id: "mac", kind: "local", label: "This Mac" }], workspaces: [], notices: missionsAsking([]) }, status: { remote: [] }, overview_graph: { sessions: [] } } as unknown as SnapshotRest });
  show(first);
  const events: Parameters<DispatchFn>[0][] = [];
  const actions = createActions((event) => { events.push(event); return true; });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><MissionMap missionId="mission-1" actions={actions} /></TooltipProvider>));
  const q = (selector: string) => container.querySelector<HTMLElement>(selector);
  return {
    q,
    sent: () => events.filter((event) => event.kind.startsWith("mission_")).map((event) => [event.kind, event.payload]),
    press: async (selector: string) => { await act(async () => q(selector)!.click()); },
    core: async (next: Mission) => { await act(async () => show(next)); },
    write: async (text: string) => {
      const field = q("[data-mission-halt-input]") as HTMLTextAreaElement;
      await act(async () => {
        Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(field, text);
        field.dispatchEvent(new Event("input", { bubbles: true }));
      });
    },
    key: async (init: KeyboardEventInit) => { await act(async () => { q("[data-mission-halt-input]")!.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init })); }); },
    unmount: async () => { await act(async () => root.unmount()); },
  };
}

it("stops everyone from the head with one press and no question, then asks in place what to change with the keyboard in the field", async () => {
  const map = await mount(mission());
  try {
    expect(map.q("[data-mission-halt]")).toBeNull();
    await map.press("[data-mission-halt-stop]");
    expect(map.sent()).toEqual([["mission_halt", { mission: "mission-1" }]]);
    // Nothing is drawn stopped before the core says so.
    expect(map.q("[data-mission-pill]")?.textContent).toBe("Running");
    await map.core(mission(halt()));
    expect(map.q("[data-mission-pill]")?.textContent).toBe("Stopped");
    expect(map.q("[data-mission-halt-stop]")).toBeNull();
    expect(document.activeElement).toBe(map.q("[data-mission-halt-input]"));
    expect(map.q('[data-mission-summary-row="stopped"]')?.textContent).toContain("Stopped 1");
    expect(map.q('[data-mission-summary-row="workers"]')?.textContent).toContain("All resting");
    // The resting step's card says no cause of its own, and its cell is the stopped grey.
    expect(map.q("[data-mission-summary] [data-progress-cells]")?.getAttribute("data-progress-cells")).toBe("stopped");
  } finally { await map.unmount(); }
});

it("goes on with what is written, once per stop, on the button or Enter, and with nothing on the button alone", async () => {
  const map = await mount(mission(halt()));
  try {
    // Another window stopped it, so this one keeps its keyboard.
    expect(document.activeElement).not.toBe(map.q("[data-mission-halt-input]"));
    await map.key({ key: "Enter" });
    expect(map.sent()).toEqual([]);
    await map.press("[data-mission-halt-go-on]");
    await map.write("Skip the search screen");
    await map.key({ key: "Enter", shiftKey: true });
    await map.key({ key: "Enter", isComposing: true });
    await map.key({ key: "Enter" });
    expect(map.sent()).toEqual([
      ["mission_go_on", { mission: "mission-1", key: 9, text: "" }],
      ["mission_go_on", { mission: "mission-1", key: 9, text: "Skip the search screen" }],
    ]);
    expect((map.q("[data-mission-halt-input]") as HTMLTextAreaElement).maxLength).toBe(WORDS_LIMIT);
  } finally { await map.unmount(); }
});

it("shows the words on their way, brings them back into the field to write again, and offers another send only when the delivery is unconfirmed", async () => {
  const telling = (extra: object) => mission(halt({ stage: { at: "telling", words: "Skip the search screen", ...extra } }));
  const map = await mount(telling({ state: "waiting", hold: "typing" }));
  try {
    expect(map.q("[data-mission-pill]")?.textContent).toBe("Stopped");
    expect(map.q("[data-mission-halt-words]")?.textContent).toBe("Skip the search screen");
    expect(map.q("[data-mission-halt-resend]")).toBeNull();
    await map.press("[data-mission-halt-now]");
    await map.core(telling({ state: "unconfirmed" }));
    await map.press("[data-mission-halt-resend]");
    await map.press("[data-mission-halt-rewrite]");
    expect(map.sent()).toEqual([
      ["mission_answer", { mission: "mission-1", key: 9, now: true }],
      ["mission_go_on", { mission: "mission-1", key: 9, text: "Skip the search screen" }],
      ["mission_halt", { mission: "mission-1" }],
    ]);
    await map.core(mission(halt({ key: 10, failed: "session_unreadable", unsent: "Skip the search screen" })));
    expect((map.q("[data-mission-halt-input]") as HTMLTextAreaElement).value).toBe("Skip the search screen");
    expect(map.q("[data-mission-halt-failed]")).not.toBeNull();
  } finally { await map.unmount(); }
});

it("runs again while the Conductor changes the plan, saying what the others wait on, and a new stop starts with an empty field", async () => {
  const planning = (waits_on: "conductor" | "question") => mission(halt({ stage: { at: "planning", waits_on } }));
  const map = await mount(mission(halt()));
  try {
    await map.write("Skip the search screen");
    await map.core(planning("conductor"));
    expect(map.q("[data-mission-pill]")?.textContent).toBe("Running");
    expect(map.q("[data-mission-halt-stop]")).not.toBeNull();
    expect(map.q("[data-mission-halt-plan]")?.textContent).toBe("The Conductor is changing the plan · everyone goes on after that");
    // The others still rest, so the summary counts their steps as stopped.
    expect(map.q('[data-mission-summary-row="stopped"]')?.textContent).toContain("Stopped 1");
    expect(map.q('[data-mission-summary-row="working"]')).toBeNull();
    await map.core(planning("question"));
    expect(map.q("[data-mission-halt-plan]")?.textContent).toBe("Everyone goes on once you answer the Conductor");
    await map.core(mission(halt({ stage: { at: "planning", waits_on: "end" }, unsent: "Skip the search screen" })));
    expect(map.q("[data-mission-halt-plan]")?.textContent).toBe("The Conductor is ending the mission · to keep it instead, stop everyone, then go on");
    expect(map.q("[data-mission-halt-unsent]")?.textContent).toBe("Not sent: Skip the search screen");
    await map.core(mission(halt({ key: 10 })));
    expect((map.q("[data-mission-halt-input]") as HTMLTextAreaElement).value).toBe("");
    await map.core(mission());
    expect(map.q("[data-mission-halt]")).toBeNull();
  } finally { await map.unmount(); }
});

it("names each agent that is not at rest with why and tries them again on one press, never drawing its step stopped", async () => {
  const moving = (why: "device_disconnected" | "background") => mission(halt({ moving: [{ agent_id: "agent-2", name: "API worker", pane_id: "p2", conductor: false, why }] }));
  const map = await mount(moving("device_disconnected"));
  try {
    expect(map.q("[data-mission-halt-agent]")?.textContent).toBe("API worker· its device isn't connected");
    expect(map.q("[data-mission-summary] [data-progress-cells]")?.getAttribute("data-progress-cells")).toBe("working");
    expect(map.q('[data-mission-summary-row="stopped"]')).toBeNull();
    // Not at work as far as the core knows, and not at rest either.
    expect(map.q('[data-mission-summary-row="workers"]')?.textContent).toContain("0 working");
    await map.press("[data-mission-halt-again]");
    expect(map.sent()).toEqual([["mission_halt", { mission: "mission-1" }]]);
    // No key ends work left in the background, so nothing is offered for it.
    await map.core(moving("background"));
    expect(map.q('[data-mission-summary-row="workers"]')?.textContent).toContain("1 working");
    expect(map.q("[data-mission-halt-again]")).toBeNull();
  } finally { await map.unmount(); }
});

it("says of an answer given meanwhile that it goes when the mission does, with nothing to press for it", async () => {
  const map = await mount({
    ...mission(halt()), decision: "Which mail service?", question: { key: 8, why: null, options: ["SES", "Postmark"], recommend: null, node: null, asked_at_unix_ms: SINCE },
    answer: { key: 8, text: "SES", option: 1, state: "waiting", hold: "halted" },
  });
  try {
    expect(map.q("[data-mission-banner-hold]")?.textContent).toBe("· Goes when the mission goes on");
    expect(map.q("[data-mission-now]")).toBeNull();
  } finally { await map.unmount(); }
});

it("goes on without words where Hide cannot type to the Conductor", async () => {
  const map = await mount(mission(halt(), { takes_answers: false }));
  try {
    expect(map.q("[data-mission-halt-input]")).toBeNull();
    expect(map.q("[data-mission-halt-talk]")).not.toBeNull();
    await map.press("[data-mission-halt-go-on]");
    expect(map.sent()).toEqual([["mission_go_on", { mission: "mission-1", key: 9, text: "" }]]);
  } finally { await map.unmount(); }
});

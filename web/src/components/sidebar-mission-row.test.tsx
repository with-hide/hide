// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterAll, afterEach, expect, it, vi } from "vitest";
import { createActions } from "../actions";
import { fixtureAsks, missionFixture } from "../gallery/MissionScene";
import { clientI18n } from "../i18n/translator";
import { missionAsks } from "../missions";
import { useShellStore } from "../store";
import { SidebarMissionRow } from "./sidebar-mission-row";
import { TooltipProvider } from "./ui/tooltip";

// The row's module chain loads xterm; answer its canvas probe at the browser boundary before it imports.
const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());

// PRD mission-node-simple B14, mission-126 A1 and the approved mockups: a
// mission is its own Needs You row for everything it asks, with 이어받기 and
// 확인하기 under the line that says what it asked first and how much more;
// the node's choices wait in the mission's 내 차례 card.
afterEach(async () => {
  await clientI18n.changeLanguage("en");
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

it("offers take over and 확인하기 on the mission's own Needs You item, and 확인하기 opens the mission without settling anything", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  await clientI18n.changeLanguage("ko");
  const { mission, rest } = missionFixture("no-conductor", Date.UTC(2026, 10, 1));
  useShellStore.setState({ rest, connection: "live" });
  const [ask] = missionAsks([mission], [mission.id]);
  expect(ask).toBeDefined();
  const sent: unknown[] = [];
  const opened: string[] = [];
  const actions = { ...createActions((event) => sent.push(event)), openMission: (id: string) => { opened.push(id); } };
  const container = document.createElement("ul");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><SidebarMissionRow ask={ask!} inset="0" actions={actions} /></TooltipProvider>));
  try {
    const row = container.querySelector<HTMLElement>(`[data-mission-ask="${mission.id}"]`)!;
    const buttons = [...row.querySelectorAll<HTMLButtonElement>("[data-mission-ask-choices] button")].map((button) => button.textContent);
    expect(buttons).toEqual(["지휘 다시 열기", "확인하기"]);
    expect(row.querySelector("[data-attention-choice]")).toBeNull();
    await act(async () => row.querySelector<HTMLButtonElement>("[data-mission-ask-look]")!.click());
    expect(opened).toEqual([mission.id]);
    expect(sent.filter((event) => (event as { kind: string }).kind === "mission_attention")).toEqual([]);
  } finally {
    await act(async () => root.unmount());
  }
});

// A mission whose Conductor is at work offers no 지휘 다시 열기: there it read as a second, unrelated thing to do (operator report on M41).
// From an older core, which lists no choice on the net, its safety net offers the Conductor's terminal, as it always did.
it("offers no take over while a Conductor holds the mission, and from an older core its terminal for a safety net it left unsettled", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  await clientI18n.changeLanguage("ko");
  const { mission, rest } = missionFixture("no-conductor", Date.UTC(2026, 10, 1));
  const present = { ...mission, decision: null, question: null, conductor: { ...mission.conductor, present: true }, safety_net: { ...mission.safety_net!, conductor_present: true } };
  const held = { ...present, asks: fixtureAsks(present) };
  useShellStore.setState({ rest, connection: "live" });
  const [ask] = missionAsks([held], [held.id]);
  const container = document.createElement("ul");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><SidebarMissionRow ask={ask!} inset="0" actions={createActions(() => true)} /></TooltipProvider>));
  try {
    const buttons = [...container.querySelectorAll<HTMLButtonElement>("[data-mission-ask-choices] button")].map((button) => button.textContent);
    expect(buttons).toEqual(["터미널로 이동", "확인하기"]);
    expect(container.querySelector("[data-mission-ask-net]")?.textContent).toContain("걸린 일 1건 · Conductor가 아직 풀지 못했어요");
  } finally {
    await act(async () => root.unmount());
  }
});


// mission-144 E3: the row carries the card's one way out, `Conductor에게 다시 맡기기`, where 터미널로 이동 stood, and no node's choice
// (M41); its line names the parent that got the net first. A press is the card's one `hand_back` event, and nothing else.
it("hands the safety net back to its Conductor in one press from the row, which names the parent told first and offers no node's choice", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  await clientI18n.changeLanguage("ko");
  const { mission, rest } = missionFixture("no-conductor", Date.UTC(2026, 10, 1));
  const net = { ...mission.safety_net!, conductor_present: true, choices: ["hand_back" as const], nodes: mission.safety_net!.nodes.map((held) => ({ ...held, choices: ["resume" as const, "drop" as const] })), parent_told: { agent_id: "agent-86", name: "#86", thread: 86, told_at_unix_ms: 1 } };
  const present = { ...mission, decision: null, question: null, conductor: { ...mission.conductor, present: true }, safety_net: net };
  const held = { ...present, asks: fixtureAsks(present) };
  useShellStore.setState({ rest, connection: "live" });
  const [ask] = missionAsks([held], [held.id]);
  const sent: { kind: string; payload: unknown }[] = [];
  const container = document.createElement("ul");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><SidebarMissionRow ask={ask!} inset="0" actions={createActions((event) => sent.push(event as { kind: string; payload: unknown }))} /></TooltipProvider>));
  try {
    const buttons = [...container.querySelectorAll<HTMLButtonElement>("[data-mission-ask-choices] button")];
    expect(buttons.map((button) => button.textContent)).toEqual(["Conductor에게 다시 맡기기", "확인하기"]);
    expect(container.querySelector("[data-mission-held-more]")).toBeNull();
    expect(container.querySelector("[data-mission-ask-net]")?.textContent).toContain(`걸린 일 ${net.nodes.length}건 · 봇 스레드 #86에서 먼저 받았지만 풀리지 않았어요`);
    await act(async () => buttons[0]!.click());
    await act(async () => buttons[0]!.click());
    expect(sent.map((event) => [event.kind, event.payload])).toEqual([["mission_attention", { mission: held.id, node: "", action: "hand_back", since_unix_ms: net.since_unix_ms }]]);
    expect(buttons[0]!.disabled).toBe(true);
  } finally {
    await act(async () => root.unmount());
  }
});

// The Conductor's ruling (letter-62365): the agent told first is named by the title its row shows, found by its registration name.
it("names the agent told first by the title its row shows, and by its registration name while it is not listed", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  await clientI18n.changeLanguage("ko");
  const { mission, rest } = missionFixture("no-conductor", Date.UTC(2026, 10, 1));
  const net = { ...mission.safety_net!, conductor_present: true, choices: ["hand_back" as const], parent_told: { agent_id: "agent-1", name: "hide-codex-h1-p2", told_at_unix_ms: 1 } };
  const present = { ...mission, decision: null, question: null, conductor: { ...mission.conductor, present: true }, safety_net: net };
  const held = { ...present, asks: fixtureAsks(present) };
  const [ask] = missionAsks([held], [held.id]);
  const line = async (agents: unknown[]) => {
    useShellStore.setState({ rest, connection: "live", agents: agents as never });
    const container = document.createElement("ul");
    document.body.append(container);
    const root = createRoot(container);
    await act(async () => root.render(<TooltipProvider><SidebarMissionRow ask={ask!} inset="0" actions={createActions(() => true)} /></TooltipProvider>));
    try { return container.querySelector("[data-ask-line]")?.textContent ?? ""; } finally { await act(async () => root.unmount()); }
  };
  expect(await line([{ id: "hide-codex-h1-p2", pane_id: "p9", identity_label: "릴리스 정리" }])).toContain("릴리스 정리 에이전트가 먼저 받았지만 풀리지 않았어요");
  expect(await line([])).toContain("hide-codex-h1-p2 에이전트가 먼저 받았지만 풀리지 않았어요");
  useShellStore.setState({ agents: [] });
});

// PRD mission-destination B21, D-22: a ready pull request the plan left to the operator makes the mission its own
// Needs You item, its line naming the node and the pull request to merge, with 확인하기 opening the mission.
it("says which node's pull request is the operator's to merge on the mission's own Needs You item", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  await clientI18n.changeLanguage("ko");
  const { mission, rest } = missionFixture("no-conductor", Date.UTC(2026, 10, 1));
  const [first] = mission.nodes;
  const ready = { ...first!, status: "done" as const, pr: 37, pr_state: "merged" as const, finished_at_unix_ms: 1, attention: null, merge: { by: "operator" as const, why: "DB는 직접", state: "due" as const, prs: [31, 33] } };
  const present = { ...mission, decision: null, question: null, conductor: { ...mission.conductor, present: true }, safety_net: null, nodes: [ready], landing_order: [ready.key] };
  const due = { ...present, asks: fixtureAsks(present) };
  useShellStore.setState({ rest, connection: "live" });
  const [ask] = missionAsks([due], [due.id]);
  expect(ask?.lead.kind).toBe("landing");
  const container = document.createElement("ul");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><SidebarMissionRow ask={ask!} inset="0" actions={createActions(() => true)} /></TooltipProvider>));
  try {
    const row = container.querySelector<HTMLElement>(`[data-mission-ask="${due.id}"]`)!;
    expect(row.dataset.missionAskNode).toBe(ready.key);
    expect(row.querySelector("[data-ask-line]")?.textContent).toContain("머지할 차례 · #33 +1");
    const buttons = [...row.querySelectorAll<HTMLButtonElement>("[data-mission-ask-choices] button")].map((button) => button.textContent);
    expect(buttons).toEqual(["확인하기"]);
  } finally {
    await act(async () => root.unmount());
  }
});

// Every row in 내 차례 can be put away by the operator (operator decision 2026-11-20): a right-click on the
// mission's own row offers what its buttons do and 치우기, which asks the core to keep the row out.
it("offers 확인하기, the Conductor's terminal and 치우기 on a right-click, and 치우기 sends one put-away for the mission", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  await clientI18n.changeLanguage("ko");
  const { mission, rest } = missionFixture("no-conductor", Date.UTC(2026, 10, 1));
  const present = { ...mission, decision: null, question: null, conductor: { ...mission.conductor, present: true }, safety_net: { ...mission.safety_net!, conductor_present: true } };
  const held = { ...present, asks: fixtureAsks(present) };
  useShellStore.setState({ rest, connection: "live" });
  const [ask] = missionAsks([held], [held.id]);
  const sent: { kind: string; payload: unknown }[] = [];
  const container = document.createElement("ul");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><SidebarMissionRow ask={ask!} inset="0" actions={createActions((event) => sent.push(event as { kind: string; payload: unknown }))} /></TooltipProvider>));
  try {
    const row = container.querySelector<HTMLElement>(`[data-mission-ask="${held.id}"]`)!;
    await act(async () => { row.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
    const items = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')];
    expect(items.map((item) => item.textContent)).toEqual(["확인하기", "터미널로 이동", "치우기"]);
    await act(async () => items[2]!.click());
    expect(sent.filter((event) => event.kind === "mission_put_away").map((event) => event.payload)).toEqual([{ mission: held.id }]);
  } finally {
    await act(async () => root.unmount());
  }
});

// Mission-126 A1: everything a mission asks stands on its one row, the first asked leading and the rest counted with the next named,
// as the approved mockup draws `걸린 일 1건 · … · 외 1건 (bots 승인 기다림)`.
it("leads the mission's one row with what it asked first and counts the rest with the next named", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  await clientI18n.changeLanguage("ko");
  const { mission, rest } = missionFixture("no-conductor", Date.UTC(2026, 10, 1));
  const net = { ...mission.safety_net!, conductor_present: true };
  const [worker] = mission.nodes;
  const both = { ...mission, decision: null, question: null, conductor: { ...mission.conductor, present: true }, safety_net: net, asks: [{ kind: "safety_net" as const, since_unix_ms: net.since_unix_ms }, { kind: "worker_blocked" as const, node: worker!.key, cause: "child_blocked" as const, since_unix_ms: net.since_unix_ms + 1 }] };
  useShellStore.setState({ rest, connection: "live" });
  const [ask] = missionAsks([both], [both.id]);
  const container = document.createElement("ul");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><SidebarMissionRow ask={ask!} inset="0" actions={createActions(() => true)} /></TooltipProvider>));
  try {
    const line = container.querySelector<HTMLElement>("[data-ask-line]")!;
    expect(line.dataset.missionAskLead).toBe("safety_net");
    expect(line.textContent).toBe(`걸린 일 ${net.nodes.length}건 · Conductor가 아직 풀지 못했어요· 외 1건 (${worker!.title} · 승인 기다림)`);
    expect(container.querySelectorAll("[data-mission-ask]")).toHaveLength(1);
  } finally {
    await act(async () => root.unmount());
  }
});

// @vitest-environment jsdom
import { act } from "react";
import { NOTHING_UNDER_WAY } from "./pairing";
import { createRoot } from "react-dom/client";
import { afterAll, afterEach, expect, it, vi } from "vitest";
import { emptyScope } from "../test/legacyAgentScope";
import { legacyAgentRow } from "../test/legacyAgentRow";
import { createActions } from "./actions";
import type { AgentScope, TaskCardScope, TaskGroup, TaskState } from "./agentScope";
import { formatElapsed } from "./components/elapsed";
import { TooltipProvider } from "./components/ui/tooltip";
import { withMissionAsk } from "./gallery/MissionScene";
import { clientI18n } from "./i18n/translator";
import type { AgentRow, Automation, AutomationRecord, AutomationsSection, Checkout, DeskSection, DeskThreadRow, DeskThreadsSection, SessionPull, SnapshotRest, TaskView, Workspace } from "./snapshot";
import { notice, noticesOf } from "../test/notices";
import { numberedTarget, openNumberedLine } from "./keyboard";
import { useShellStore } from "./store";
import { SidebarLensSwitch, TaskLens } from "./TaskLens";
import { useUiStore } from "./ui";

// The sidebar's 태스크 list over a device scope the core already decided
// (PRD sidebar-task-lens B4-B18). Expected groups, order and lines come from
// the PRD, not from the list's own code.

const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());

type Sent = { kind: string; payload: Record<string, unknown> };

function row(id: string, over: Partial<AgentRow> = {}, session: Partial<AgentRow["state"]["session"]> = {}): AgentRow {
  const base = legacyAgentRow({ id, pane_id: id, identity_label: `작업 ${id}`, agent_kind: "claude", mark: "going", group: "working", demand: "none", unread: false, status_code: "working", emphasized: false, changed_at_unix_ms: 1, session_id: `s-${id}`, ...over });
  return { ...base, state: { ...base.state, session: { group: "working", line: null, unfinished: false, ...session } } } as AgentRow;
}

/** A card in `group`, whose state is the group's own unless a block or a wait says otherwise. */
function card(root: string, group: TaskGroup, checkout: string, members: string[] = [root], state: TaskState = group): TaskCardScope {
  return { root, state, group, members, checkouts: [checkout], recency: "" };
}

/** Two projects on this Mac, each with one checkout, and the device's tasks in the core's order. */
function snapshot(agents: AgentRow[], cards: TaskCardScope[], view: TaskView = "status", folds: string[] = []): SnapshotRest {
  const scope: AgentScope = { ...emptyScope(), tasks: { cards, needs_you: cards.filter((entry) => entry.state === "needs_you").length, recency: "" } };
  const checkout = (id: string, project: string) => ({ id, workspace_id: project, label: "main", branch: "main", path: `/${project}`, agent_scope: emptyScope(), tabs: [{ id: `${id}-tab`, panes: agents.map((agent) => ({ id: agent.pane_id })) }] }) as unknown as Checkout;
  const project = (id: string, label: string) => ({ id, device_id: "local", label, path: `/${id}`, is_git: true, agent_scope: emptyScope(), checkouts: [checkout(`${id}-main`, id)] }) as unknown as Workspace;
  return {
    navigator: { siblings_shown: 5, devices: [{ id: "local", kind: "local", label: "Local", agent_scope: scope }], focused_device_id: "local", focused_checkout_id: "hide-main", workspaces: [project("hide", "herdr-ide"), project("site", "site")], agents },
    ui_state: { task_view: view, sessions_expanded_agent_pane_ids: folds, left_sidebar_visible: true },
  } as unknown as SnapshotRest;
}

let cleanup: (() => Promise<void>) | null = null;
afterEach(async () => {
  await cleanup?.();
  cleanup = null;
});

async function render(rest: SnapshotRest, agents: AgentRow[], focused: string | null = null) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  await clientI18n.changeLanguage("ko");
  const shell = useShellStore.getState();
  const ui = useUiStore.getState();
  // This computer's own window, the one that hided sends its pairing frame to.
  useShellStore.setState({ rest, agents, connection: "live", focusedPaneId: focused, pairing: NOTHING_UNDER_WAY });
  useUiStore.setState({ screen: { kind: "workspace" }, overviewOpen: false });
  const sent: Sent[] = [];
  const actions = createActions((event) => { sent.push(event as Sent); return true; });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><TaskLens actions={actions} /></TooltipProvider>));
  cleanup = async () => {
    await act(async () => root.unmount());
    container.remove();
    useShellStore.setState(shell, true);
    useUiStore.setState(ui, true);
    await clientI18n.changeLanguage("en");
    vi.unstubAllGlobals();
  };
  return { container, sent };
}

const heads = (container: HTMLElement) => [...container.querySelectorAll("[data-task-group-head]")].map((head) => head.textContent);
const rows = (container: HTMLElement) => [...container.querySelectorAll("[data-task-row]")].map((element) => element.getAttribute("data-task-row"));

// The core orders 쉬는 중 by the time each row shows (`tasks::Standing`, the phone's order too); the list keeps that order.
it.each(["status", "project"] as const)("in %s draws 쉬는 중 in the core's order, which no time a row shows moves", async (view) => {
  const agents = [row("recent", { last_prompt_at_unix_ms: 100, changed_at_unix_ms: 1 }), row("middle", { last_prompt_at_unix_ms: 300 }), row("old", { last_prompt_at_unix_ms: 200, changed_at_unix_ms: 900 }), row("unknown", { last_prompt_at_unix_ms: undefined })];
  const cards = agents.map((agent) => card(agent.pane_id, "resting", "hide-main"));
  const { container } = await render(snapshot(agents, cards, view), agents);
  await act(async () => container.querySelector<HTMLButtonElement>("[data-task-fold] > button")!.click());
  expect(rows(container)).toEqual(["recent", "middle", "old", "unknown"]);
  const refreshed = agents.map((agent) => ({ ...agent, changed_at_unix_ms: agent.pane_id === "old" ? 10_000 : 1 }));
  await act(async () => useShellStore.setState({ agents: refreshed, rest: snapshot(refreshed, cards, view) }));
  expect(rows(container)).toEqual(["recent", "middle", "old", "unknown"]);
});

// Operator decision 2026-11-23: a finish over a read question counts it behind its news, even with no sentence of its own
// (Hide AI off, or its answer not in yet); a finish with nothing behind it has no line.
it("says 외 N건 on a finished row with no sentence of its own", async () => {
  // The core gives such a finish its empty news line (`agentRow.test.ts`), which still counts what waits behind it.
  const finished = (id: string, asks: number) => {
    const agent = row(id, { status_code: "stopped", mark: "done", group: "done", unread: true, activity: "stopped", asks_behind: asks } as Partial<AgentRow>, { group: "done" });
    return { ...agent, state: { ...agent.state, line: { text: "", mode: "news" as const, tone: { kind: "news" as const, read: false } } } };
  };
  const agents = [finished("behind", 1), finished("bare", 0)];
  const { container } = await render(snapshot(agents, [card("behind", "done", "hide-main"), card("bare", "done", "hide-main")]), agents);
  const parts = (pane: string) => [...container.querySelectorAll(`[data-task-row="${pane}"] [data-task-line] [data-line-part]`)].map((part) => part.textContent);
  expect(parts("behind")).toEqual(["외 1건"]);
  expect(parts("bare")).toEqual([]);
});

it("groups the device's tasks as 내 차례 (a block included), 읽을 것 and 작업 중 (a wait included, under the working ones), drops empty groups, names each row's project, and folds the resting and cleanup ones (B4, B5, B9; status-marks B32)", async () => {
  const agents = [
    row("ask", { status_code: "question", state: undefined as never }, { group: "needs_you" }),
    row("stuck", { status_code: "error", demand: "error", mark: "turn", detail: "API 서버에 닿지 못해 멈춤" }, { group: "needs_you", line: "API 서버에 닿지 못해 멈춤" }),
    row("waits"), row("works", {}, { line: "테스트 돌리는 중" }), row("done"), row("rest"), row("clean"),
  ];
  agents[0] = { ...agents[0]!, state: { ...agents[0]!.state, ask: { verb: "answer", what: "새 언어로 다시 쓸까요?", more: 0 } } };
  // The core's order (`tasks::Standing`): by state, a block after an ask and a wait after the work.
  const cards = [card("ask", "needs_you", "hide-main"), card("stuck", "needs_you", "hide-main", ["stuck"], "blocked"), card("works", "working", "hide-main"), card("waits", "working", "site-main", ["waits"], "waiting"), card("done", "done", "site-main"), card("rest", "resting", "hide-main"), card("clean", "cleanup", "hide-main")];
  const { container } = await render(snapshot(agents, cards), agents);
  expect(heads(container)).toEqual(["내 차례2", "읽을 것1", "작업 중2"]);
  // Each group in the core's order, cut by the group each card names.
  expect(rows(container)).toEqual(["ask", "stuck", "done", "works", "waits"]);
  expect(container.querySelector("[data-task-count]")?.getAttribute("aria-label")).toBe("태스크 5개 묶기");
  const line = (pane: string) => container.querySelector(`[data-task-row="${pane}"] [data-task-line]`);
  const project = (pane: string) => container.querySelector(`[data-task-row="${pane}"] [data-session-row-foot] [data-task-project]`)?.textContent;
  // A question says only what it asks, as the sidebar row does: its ! and colour say whose turn it is; the project stands on line three.
  expect(line("ask")?.textContent).toBe("새 언어로 다시 쓸까요?");
  expect(project("ask")).toBe("herdr-ide");
  expect(line("ask")?.querySelector(".text-warning")).not.toBeNull();
  // A block is the operator's turn: its cause in the warning colour, led by 막힘.
  expect(line("stuck")?.querySelector(".text-warning")?.textContent).toBe("막힘 · API 서버에 닿지 못해 멈춤");
  // A waiting task has no second line; its project still stands on its third (mission-132 ②).
  expect(line("waits")).toBeNull();
  expect(project("waits")).toBe("site");
  // The folds open in place and close with 접기.
  const folds = [...container.querySelectorAll<HTMLElement>("[data-task-fold] > button")];
  expect(folds.map((fold) => fold.textContent)).toEqual(["쉬는 중 1", "정리할 것 1"]);
  // Each part's sticky heads stack, each under the ones above it, so a head passed stays in view.
  const stack = (selector: string) => [...container.querySelectorAll<HTMLElement>(`${selector} [data-section-sticky]`)].map((head) => head.style.top);
  const place = (n: number) => `calc(var(--size-sidebar-section-header) * ${n})`;
  // 내 차례 and 읽을 것 are the list's first sections, so the heads of all three groups and the two folds stack in one scroll.
  expect(stack('[data-task-scroll="list"]')).toEqual([place(0), place(1), place(2), place(3), place(4)]);
  await act(async () => folds[0]!.click());
  expect(rows(container)).toContain("rest");
  await act(async () => container.querySelector<HTMLElement>('[data-task-focus="fold-close"]')!.click());
  expect(rows(container)).not.toContain("rest");
});

it.each(["status", "project"] as const)("in %s keeps a read question's core-owned line where it rests, in a resting row's grey (operator decision 2026-11-23)", async (view) => {
  const question = "긴 한국어 요청을 읽은 뒤 질문 표시가 흐려지는지 확인해 주세요";
  const agent = row("question", { status_code: "question", demand: "question", mark: "turn" }, { group: "idle", line: null });
  agent.state = {
    ...agent.state,
    ask: null,
    line: { text: question, mode: "request", tone: { kind: "warning", read: true } },
  };
  agent.revisit = { starred: false, read_ask: true, since_unix_ms: 1 };
  const agents = [agent];
  const { container } = await render(snapshot(agents, [{ ...card("question", "resting", "hide-main"), read: true }], view), agents);
  await act(async () => container.querySelector<HTMLButtonElement>("[data-task-fold] > button")!.click());
  const task = container.querySelector('[data-task-row="question"]')!;
  expect(task.getAttribute("data-task-read")).toBe("true");
  const line = task.querySelector('[data-task-line="resting"]')!;
  expect(line.textContent).toContain(question);
  expect(line.querySelector("[data-line-part]")?.textContent).toContain("질문");
  expect(line.querySelector(".text-muted-foreground")).not.toBeNull();
  expect(line.querySelector(".text-warning")).toBeNull();
});

// Operator decision 2026-11-26, replacing the read asks first of 2026-11-23: 쉬는 중 stands every row newest first by the
// time it shows, a read ask by its ask and the rest by their latest prompt; its head stays `쉬는 중 N` and no 내 차례 counts them.
// Where each stands among them is the core's (`resting_tasks_stand_by_the_time_each_shows` in hide-core), listed here in its order.
it.each(["status", "project"] as const)("in %s rests the read asks among the rest in 쉬는 중, and counts them in no 내 차례", async (view) => {
  const asked = (id: string, since: number): AgentRow => row(id, { mark: "turn", group: "seen", demand: "question", activity: "idle", last_prompt_at_unix_ms: 50, revisit: { starred: false, read_ask: true, since_unix_ms: since } } as Partial<AgentRow>);
  const agents = [row("rest_new", { last_prompt_at_unix_ms: 400 }), asked("read_new", 200), row("rest_old", { last_prompt_at_unix_ms: 150 }), asked("read_old", 100)];
  const cards = agents.map((agent) => ({ ...card(agent.pane_id, "resting", "hide-main"), ...(agent.revisit ? { read: true as const } : {}) }));
  const { container } = await render(snapshot(agents, cards, view), agents);
  expect(container.querySelector('[data-task-group="needs_you"]')).toBeNull();
  expect(container.querySelector("[data-task-fold] > button")?.textContent).toContain("쉬는 중 4");
  await act(async () => container.querySelector<HTMLButtonElement>("[data-task-fold] > button")!.click());
  expect(rows(container)).toEqual(["rest_new", "read_new", "rest_old", "read_old"]);
});

it("keeps a read row's View chip where the row rests (operator decision 2026-11-23)", async () => {
  const look = { group: "seen", count: 1, view_id: "v3", label: "report.html", workspace_id: "hide", checkout_id: "hide-main" };
  const agent = row("report", { mark: "quiet", group: "seen", status_code: "done", activity: "stopped", look } as Partial<AgentRow>, { group: "idle", line: "리포트 정리 끝" });
  const { container } = await render(snapshot([agent], [card("report", "resting", "hide-main")]), [agent]);
  await act(async () => container.querySelector<HTMLButtonElement>("[data-task-fold] > button")!.click());
  const task = container.querySelector('[data-task-row="report"]')!;
  expect(task.querySelector("[data-mark]")?.getAttribute("data-mark")).toBe("quiet");
  expect(task.querySelector('[data-look-chip="v3"]')?.textContent).toContain("report.html");
});

it("ends a mission decision's line with an eye and how many Views it links to look at, and draws none without them", async () => {
  const asking = (id: string, views?: number) => {
    const agent = row(id, { status_code: "question" }, { group: "needs_you" });
    return { ...agent, state: { ...agent.state, ask: { verb: "answer" as const, what: null, more: 0, subject: { cause: "mission_decision" as const, line: "화면을 보고 머지할까요?", views } } } };
  };
  const agents = [asking("looks", 2), asking("bare")];
  const { container } = await render(snapshot(agents, [card("looks", "needs_you", "hide-main"), card("bare", "needs_you", "hide-main")]), agents);
  const line = (pane: string) => container.querySelector(`[data-task-row="${pane}"] [data-task-line]`)!;
  expect(line("looks").querySelector("[data-ask-views]")?.textContent).toBe("2");
  expect(line("looks").textContent).toContain("화면을 보고 머지할까요?");
  expect(line("bare").querySelector("[data-ask-views]")).toBeNull();
});

it("draws a View to look at as its chip, never the line, ahead of a question the row's own mark does not lead with, and names the tool (PRD hide-external-control B29, D-15)", async () => {
  // An external tool's agent opened a View for the operator while its Conductor's decision waits on the tool:
  // the core says `look`, the View rides its chip (operator decision 2026-11-23), and the line is not the tool's question.
  const look = { group: "seen", count: 1, view_id: "v1", label: "tool-report.md", workspace_id: "hide", checkout_id: "hide-main" };
  const agent = row("tool", { mark: "look", group: "needs_you", demand: "question", look, tool: { connection: "c0ffee00c0ffee00", name: "nightly" } } as Partial<AgentRow>, { group: "needs_you", line: "Which order?" });
  const withLine = { ...agent, state: { ...agent.state, asking: true, line: { text: "Which order?", mode: "request" } } } as AgentRow;
  const { container } = await render(snapshot([withLine], [card("tool", "needs_you", "hide-main")]), [withLine]);
  // The row names the tool, as the agent's pane head does (D-15).
  expect(container.querySelector('[data-task-row="tool"] [data-tool-mark="c0ffee00c0ffee00"]')?.textContent).toBe("nightly");
  expect(container.querySelector('[data-task-row="tool"] [data-look-chip="v1"]')?.textContent).toContain("tool-report.md");
  // The View is the chip and the tool's question no line of the operator's, so the row has no second line.
  expect(container.querySelector('[data-task-row="tool"] [data-task-line]')).toBeNull();
  expect(container.querySelector('[data-task-row="tool"]')?.textContent).not.toContain("Which order?");
});

// Operator decision 2026-11-23: every row with a View to look at carries its chip, the row whose only call is the View
// included; its line is the agent's own, and the turn mark stays. The row goes to the agent only; the chip opens the View in
// focus mode, in one event.
it("draws a View-only row's chip under the agent's own line, sends the row to the pane only and the chip into focus mode", async () => {
  const look = { group: "done", count: 2, view_id: "v7", label: "daily.html", workspace_id: "hide", checkout_id: "hide-main" };
  const agent = row("report", { mark: "look", group: "needs_you", status_code: "done", activity: "stopped", unread: true, detail: "오늘 지표와 이슈 4건 정리", look } as Partial<AgentRow>, { group: "done", line: "오늘 지표와 이슈 4건 정리" });
  const { container, sent } = await render(snapshot([agent], [card("report", "needs_you", "hide-main")]), [agent]);
  const task = container.querySelector('[data-task-row="report"]')!;
  expect(task.querySelector("[data-mark]")?.getAttribute("data-mark")).toBe("look");
  expect(task.querySelector("[data-task-line]")?.textContent).toContain("오늘 지표와 이슈 4건 정리");
  expect(task.querySelector("[data-task-line]")?.textContent).not.toContain("daily.html");
  const chip = task.querySelector<HTMLButtonElement>('[data-look-chip="v7"]')!;
  expect(chip.textContent).toContain("daily.html");
  expect(chip.textContent).toContain("외 1개");

  await act(async () => task.querySelector<HTMLButtonElement>('[data-task-focus="row"]')!.click());
  expect(sent.map((event) => event.kind)).toEqual(["focus_pane"]);
  expect(sent[0]!.payload).not.toHaveProperty("reveal_unseen");

  sent.length = 0;
  await act(async () => chip.click());
  expect(sent).toEqual([{ schema_version: 2, kind: "pair_view", payload: { pane_id: "report", display_id: "v7", bring_forward: true } }]);
  expect(useUiStore.getState().viewFocusRequest).toEqual({ workspace: expect.any(String), displayId: "v7", from: null });
  expect(useUiStore.getState().pairEntry?.keys).toBe("desk");
});

it("in 상태별 draws 내 차례 and 읽을 것 as the first sections of the one list, arrows crossing them, and only 상태별 does", async () => {
  const agents = [row("ask", {}, { group: "needs_you" }), row("done"), row("works"), row("rest")];
  const cards = [card("ask", "needs_you", "hide-main"), card("done", "done", "hide-main"), card("works", "working", "hide-main"), card("rest", "resting", "hide-main")];
  const status = await render(snapshot(agents, cards), agents);
  // No part of its own: the sections scroll together, so a head stays only where its rows have passed.
  expect(status.container.querySelectorAll("[data-task-scroll]")).toHaveLength(1);
  expect([...status.container.querySelectorAll('[data-task-scroll="list"] [data-task-group]')].map((group) => group.getAttribute("data-task-group"))).toEqual(["needs_you", "done", "working"]);
  const doneRow = status.container.querySelector<HTMLElement>('[data-task-row="done"] [data-task-focus="row"]')!;
  doneRow.focus();
  await act(async () => doneRow.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true })));
  expect(document.activeElement?.closest('[data-task-group="working"]')).not.toBeNull();
  await cleanup?.();
  const project = await render(snapshot(agents, cards, "project"), agents);
  expect(project.container.querySelectorAll("[data-task-scroll]")).toHaveLength(1);
  expect(project.container.querySelectorAll("[data-section-sticky]")).toHaveLength(0);
});

it("narrows to the project the chip chose, leaves the project's name off its rows, and keeps the other projects' 내 차례 as +N that lifts the choice", async () => {
  const agents = [row("ask", {}, { group: "needs_you" }), row("works"), row("elsewhere", {}, { group: "needs_you" })];
  const cards = [card("ask", "needs_you", "hide-main"), card("works", "working", "hide-main"), card("elsewhere", "needs_you", "site-main")];
  const rest = snapshot(agents, cards);
  const all = await render(rest, agents);
  expect(all.container.querySelector("[data-sidebar-project-trigger]")?.textContent).toBe("모든 프로젝트");
  expect(all.container.querySelector("[data-sidebar-project-elsewhere]")).toBeNull();
  await cleanup?.();
  cleanup = null;
  const hide = rest.navigator!.workspaces![0]!;
  const hideCards = cards.slice(0, 2);
  hide.agent_scope = { ...emptyScope(), tasks: { cards: hideCards, needs_you: 1, recency: "" } };
  rest.ui_state = { ...rest.ui_state!, sidebar_project: { device_id: "local", workspace_id: "hide" } };
  const { container, sent } = await render(rest, agents);
  expect(rows(container)).toEqual(["ask", "works"]);
  expect(container.querySelector("[data-task-project]")).toBeNull();
  expect(container.querySelector("[data-sidebar-project-trigger]")?.textContent).toBe("herdr-ide");
  const badge = container.querySelector<HTMLButtonElement>("[data-sidebar-project-elsewhere]");
  expect(badge?.textContent).toBe("+1");
  await act(async () => badge!.click());
  expect(sent.filter((event) => event.kind === "sidebar_project_set").map((event) => event.payload)).toEqual([{ project: null }]);
});

it("narrowed to another project, leaves the mission out of 내 차례 and counts it in the other projects' +N", async () => {
  const agents = [row("ask", {}, { group: "needs_you" })];
  const rest = withMissionAsk(snapshot(agents, [card("ask", "needs_you", "site-main")]), "local", Date.UTC(2026, 10, 1));
  rest.navigator!.workspaces![1]!.agent_scope = { ...emptyScope(), tasks: { cards: [card("ask", "needs_you", "site-main")], needs_you: 1, recency: "" } };
  rest.ui_state = { ...rest.ui_state!, sidebar_project: { device_id: "local", workspace_id: "site" } };
  const { container } = await render(rest, agents);
  expect(rows(container)).toEqual(["ask"]);
  expect(container.querySelector("[data-mission-ask]")).toBeNull();
  expect(container.querySelector("[data-sidebar-project-elsewhere]")?.textContent).toBe("+1");
});

/** `rest` with a connected Mac mini whose project `api` holds the given tasks, its agents in its session: a paired machine, or with `paired` false a device reached over SSH alone. */
function withMini(rest: SnapshotRest, agents: AgentRow[], cards: TaskCardScope[], paired = true): SnapshotRest {
  const api = { id: "api", device_id: "mini", label: "api", path: "/api", is_git: true, agent_scope: emptyScope(), checkouts: [{ id: "api-main", workspace_id: "api", label: "main", branch: "main", path: "/api", agent_scope: emptyScope(), tabs: [{ id: "api-tab", panes: agents.map((agent) => ({ id: agent.pane_id })) }] }] } as unknown as Workspace;
  const mini = { id: "mini", kind: "remote", label: "Mac mini", peer_key: paired ? "mini-key" : null, agent_scope: { ...emptyScope(), tasks: { cards, needs_you: 1, recency: "" } } };
  return { ...rest, navigator: { ...rest.navigator!, devices: [...rest.navigator!.devices!, mini] as never }, status: { ...rest.status, remote: [{ target_id: "mini", state: "connected", session: { agents, workspaces: [api] } }] } as never };
}

it.each(["status", "project"] as const)("in %s lists the 내 차례 tasks and missions of this computer's work on a connected paired machine after its own, named by its device chip, and nothing else of it (operator decision 2026-12-03)", async (view) => {
  const agents = [row("ask", {}, { group: "needs_you" }), row("works")];
  const far = [row("far", {}, { group: "needs_you" }), row("farwork")];
  let rest = withMini(snapshot(agents, [card("ask", "needs_you", "hide-main"), card("works", "working", "hide-main")], view), far, [card("far", "needs_you", "api-main"), card("farwork", "working", "api-main")]);
  rest = withMissionAsk(rest, "mini", Date.UTC(2026, 10, 1));
  rest.missions!.items![0] = { ...rest.missions!.items![0]!, device_id: "mini", workspace_id: "api" };
  const { container, sent } = await render(rest, agents);
  expect(rows(container)).toEqual(view === "status" ? ["ask", "far", "works"] : ["ask", "works", "far"]);
  expect(container.querySelector("[data-task-count]")?.getAttribute("aria-label")).toBe("태스크 2개 묶기");
  expect(container.querySelector('[data-task-row="far"] [data-device-chip]')?.textContent).toBe("Mac mini");
  expect(container.querySelector('[data-task-row="ask"] [data-device-chip]')).toBeNull();
  expect(container.querySelector('[data-mission-ask] [data-device-chip]')?.textContent).toBe("Mac mini");
  if (view === "status") expect(heads(container)).toEqual(["내 차례3", "작업 중1"]);
  else expect([...container.querySelectorAll("[data-task-group]")].map((group) => group.getAttribute("data-task-group"))).toEqual(["hide", "api"]);
  // Pressing it opens that device's pane, as a notification's click does.
  await act(async () => container.querySelector<HTMLButtonElement>('[data-task-row="far"] [data-task-focus="row"]')!.click());
  expect(JSON.stringify(sent.at(-1))).toContain('"far"');
});

it("lists none of an SSH device's 내 차례 tasks or missions, whose turn is its own tile's number (operator decision 2026-12-03)", async () => {
  const agents = [row("ask", {}, { group: "needs_you" }), row("works")];
  let rest = withMini(snapshot(agents, [card("ask", "needs_you", "hide-main"), card("works", "working", "hide-main")]), [row("far", {}, { group: "needs_you" })], [card("far", "needs_you", "api-main")], false);
  rest = withMissionAsk(rest, "mini", Date.UTC(2026, 10, 1));
  rest.missions!.items![0] = { ...rest.missions!.items![0]!, device_id: "mini", workspace_id: "api" };
  const { container } = await render(rest, agents);
  expect(rows(container)).toEqual(["ask", "works"]);
  expect(container.querySelector("[data-mission-ask]")).toBeNull();
  expect(heads(container)).toEqual(["내 차례1", "작업 중1"]);
});

it("narrowed to a project, lists no other device's tasks", async () => {
  const agents = [row("ask", {}, { group: "needs_you" })];
  const rest = withMini(snapshot(agents, [card("ask", "needs_you", "hide-main")]), [row("far", {}, { group: "needs_you" })], [card("far", "needs_you", "api-main")]);
  rest.navigator!.workspaces![0]!.agent_scope = { ...emptyScope(), tasks: { cards: [card("ask", "needs_you", "hide-main")], needs_you: 1, recency: "" } };
  rest.ui_state = { ...rest.ui_state!, sidebar_project: { device_id: "local", workspace_id: "hide" } };
  const { container } = await render(rest, agents);
  expect(rows(container)).toEqual(["ask"]);
});

it("in 프로젝트별 draws one group per project, the asking project first, with no project name on the rows and a state label over each band (B6; status-marks B32)", async () => {
  const agents = [row("a"), row("b", {}, { group: "needs_you" }), row("c"), row("d")];
  const cards = [card("a", "working", "hide-main"), card("b", "needs_you", "site-main"), card("c", "done", "hide-main"), card("d", "working", "hide-main", ["d"], "waiting")];
  const { container } = await render(snapshot(agents, cards, "project"), agents);
  expect([...container.querySelectorAll("[data-task-group]")].map((group) => group.getAttribute("data-task-group"))).toEqual(["site", "hide"]);
  expect(container.querySelector("[data-task-project]")).toBeNull();
  expect(rows(container)).toEqual(["b", "c", "a", "d"]);
  const bands = (project: string) => [...container.querySelectorAll(`[data-task-group="${project}"] [data-task-band]`)].map((band) => band.textContent);
  expect(bands("site")).toEqual(["내 차례"]);
  expect(bands("hide")).toEqual(["읽을 것", "작업 중"]);
  const label = container.querySelector('[data-task-group="site"] [data-task-band]')!;
  expect(label.getAttribute("aria-hidden")).toBe("true");
  expect(label.className).toContain("text-warning");
  expect([...container.querySelectorAll('[data-task-group="hide"] ul[aria-label]')].map((list) => list.getAttribute("aria-label"))).toEqual(["읽을 것", "작업 중"]);
  expect(container.querySelector('[data-task-group-head="project"]')?.textContent).toBe("site내 차례 1");
  expect([...container.querySelectorAll('[data-task-group-head="project"]')][1]?.textContent).toBe("herdr-ide읽을 것 1작업 중 2");
});

it.each(["status", "project"] as const)("in %s draws a mission that is its own Needs You item in 내 차례 with 확인하기, counted with the tasks as the 프로젝트 list counts it (UI_BEHAVIOR, Needs You)", async (view) => {
  const now = Date.UTC(2026, 10, 1);
  const ask = row("ask", {}, { group: "needs_you" });
  // The ask came a minute ago, after the mission's node began to wait.
  const agents = [row("works"), { ...ask, state: { ...ask.state, request_since: now - 60_000 } }];
  const cards = [card("works", "working", "hide-main"), card("ask", "needs_you", "site-main")];
  const rest = withMissionAsk(snapshot(agents, cards, view), "local", now);
  const { container, sent } = await render(rest, agents);
  const mission = container.querySelector<HTMLElement>("[data-mission-ask]")!;
  expect(mission.getAttribute("data-mission-ask")).toBe("mission-1");
  expect([...mission.querySelectorAll("[data-mission-ask-choices] button")].map((button) => button.textContent)).toEqual(["지휘 다시 열기", "확인하기"]);
  // It reads as a task row does: how long it has waited, and its project where a 상태별 row names it.
  expect(mission.querySelector("[data-mission-ask-elapsed]")).not.toBeNull();
  expect(mission.querySelector("[data-mission-ask-place]")?.textContent ?? null).toBe(view === "status" ? "herdr-ide" : null);
  // The mission's mark stands in the logo's place only while the rows draw their logos.
  expect(mission.querySelector('[data-kind-icon="mission"]')).toBeNull();
  await act(async () => useShellStore.setState({ rest: { ...rest, ui_state: { ...rest.ui_state!, agent_logo_mode: "shown" } } }));
  expect(container.querySelector('[data-mission-ask] [data-kind-icon="mission"]')).not.toBeNull();
  if (view === "status") {
    expect(heads(container)).toEqual(["내 차례2", "작업 중1"]);
    // The ask is newer than the mission's node, so it stands first, and the arrow keys reach the mission as a row.
    const needsYou = container.querySelector('[data-task-group="needs_you"]')!;
    expect(needsYouOrder(container)).toEqual(["ask", "mission:mission-1"]);
    const head = needsYou.querySelector<HTMLElement>('[data-task-focus="group"]')!;
    head.focus();
    await act(async () => head.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true })));
    await act(async () => document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true })));
    expect(document.activeElement?.getAttribute("data-mission-ask-open")).toBe("mission-1");
  } else {
    // The mission's project asks, so it stands with the other asking project, under its own 내 차례 band.
    expect([...container.querySelectorAll("[data-task-group]")].map((group) => group.getAttribute("data-task-group"))).toEqual(["hide", "site"]);
    expect(container.querySelector('[data-task-group="hide"] [data-task-band-list="needs_you"] [data-mission-ask]')).not.toBeNull();
    expect(container.querySelector('[data-task-group="hide"] [data-task-group-head="project"]')?.textContent).toBe("herdr-ide내 차례 1작업 중 1");
  }
  // The node's choices wait in the mission's own 내 차례 card; the row only opens it.
  expect(mission.querySelector("[data-attention-choice]")).toBeNull();
  expect(sent.filter((event) => event.kind === "mission_attention")).toEqual([]);
});

/** 내 차례's rows top to bottom in 상태별, a task by its root pane and a mission as `mission:<id>`. */
const needsYouOrder = (container: HTMLElement) => [...container.querySelectorAll('[data-task-group="needs_you"] [data-task-row], [data-task-group="needs_you"] li[data-mission-ask]')]
  .map((element) => element.getAttribute("data-task-row") ?? `mission:${element.getAttribute("data-mission-ask")}`);

it.each(["status", "project"] as const)("in %s stands a mission among the asks newest first, and leaves a read ask to 쉬는 중 (operator decisions 2026-11-08, 2026-11-14, 2026-11-23)", async (view) => {
  const now = Date.UTC(2026, 10, 1);
  // The fixture's mission node has waited six minutes; the core lists the asks newest first, and the read one rests.
  const since = (row: AgentRow, at: number): AgentRow => ({ ...row, state: { ...row.state, request_since: at } });
  const agents = [since(row("newer", {}, { group: "needs_you" }), now - 60_000), since(row("older", {}, { group: "needs_you" }), now - 10 * 60_000), row("seen", { group: "seen" })];
  const cards = [card("newer", "needs_you", "hide-main"), card("older", "needs_you", "hide-main"), { ...card("seen", "resting", "hide-main"), read: true as const }];
  const { container } = await render(withMissionAsk(snapshot(agents, cards, view), "local", now), agents);
  const order = [...container.querySelectorAll("[data-task-row], li[data-mission-ask]")].map((element) => element.getAttribute("data-task-row") ?? `mission:${element.getAttribute("data-mission-ask")}`);
  expect(order).toEqual(["newer", "mission:mission-1", "older"]);
});

it("times an ask in 내 차례 by how long it waited and a read ask in 쉬는 중 since its ask, the times they stand by, and every other row by its latest prompt (operator decisions 2026-11-14, 2026-11-23)", async () => {
  const now = Date.now();
  // Each asked long after its last prompt, which is the time the row used to show.
  const prompted = now - 26 * 3_600_000;
  const asking = row("asking", { last_prompt_at_unix_ms: prompted }, { group: "needs_you" });
  const seen: AgentRow = { ...row("seen", { last_prompt_at_unix_ms: prompted, group: "seen" }), revisit: { starred: false, read_ask: true, since_unix_ms: now - 3 * 3_600_000 } };
  const agents = [{ ...asking, state: { ...asking.state, request_since: now - 9 * 60_000 } }, seen, row("works", { last_prompt_at_unix_ms: now - 2 * 3_600_000 })];
  const cards = [card("asking", "needs_you", "hide-main"), { ...card("seen", "resting", "hide-main"), read: true as const }, card("works", "working", "hide-main")];
  const { container } = await render(snapshot(agents, cards), agents);
  await act(async () => container.querySelector<HTMLButtonElement>("[data-task-fold] > button")!.click());
  const time = (pane: string) => container.querySelector(`[data-task-row="${pane}"] [data-agent-elapsed]`)?.textContent;
  expect(["asking", "seen", "works"].map(time)).toEqual([formatElapsed("ko", 9 * 60_000), formatElapsed("ko", 3 * 3_600_000), formatElapsed("ko", 2 * 3_600_000)]);
});

it("in 프로젝트별 puts a project whose only turn is a block first, as a block is the operator's turn (status-marks B32)", async () => {
  const agents = [row("a"), row("b", { status_code: "error", demand: "error", mark: "turn" }, { group: "needs_you" })];
  const { container } = await render(snapshot(agents, [card("a", "working", "hide-main"), card("b", "needs_you", "site-main", ["b"], "blocked")], "project"), agents);
  expect([...container.querySelectorAll("[data-task-group]")].map((group) => group.getAttribute("data-task-group"))).toEqual(["site", "hide"]);
});

it("opens a task's pane on a press, its record on Space, and resolves it from the ⋯ menu (B12, B15, B18)", async () => {
  const agents = [row("a", {}, { line: "일하는 중" })];
  const rest = snapshot(agents, [card("a", "working", "hide-main")]);
  (rest as { workspace_view?: unknown }).workspace_view = { device_id: "local", path: "/hide", open: false, tray: { tab_id: "t1", shown: false, count: 0 }, tool: null, document_width: null, explorer: false, panel_width: null, lane_called: 0, lane_calls: 0, lane_called_side: "view" };
  const { container, sent } = await render(rest, agents);
  const button = container.querySelector<HTMLElement>('[data-task-row="a"] [data-task-focus="row"]')!;
  await act(async () => button.click());
  expect(sent.at(-1)?.kind).toBe("focus_pane");
  sent.length = 0;
  await act(async () => button.dispatchEvent(new KeyboardEvent("keydown", { key: " ", bubbles: true })));
  expect(sent.map((event) => event.kind)).toEqual(["detail_open"]);
  expect(sent[0]!.payload).toEqual({ item: { kind: "record", session: { device_id: "local", agent: "claude", session_id: "s-a" } }, at: { pane: "a" } });
});

it("offers the session menu every list draws on a right-click, and its 이름 바꾸기 names the session in the row", async () => {
  const agents = [row("a")];
  const { container, sent } = await render(snapshot(agents, [card("a", "working", "hide-main")]), agents);
  const task = container.querySelector<HTMLElement>('[data-task-row="a"]')!;
  await act(async () => { task.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
  const items = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')];
  // The project tree's agent row draws the same ids (sessionRowMenu.test.ts); a working task cannot be resolved.
  expect(items.map((item) => item.getAttribute("data-menu-item"))).toEqual(["record", "pane", "pin", "revisit", "rename_session", "copy_reference", "copy_session_id", "archive", "close"]);
  await act(async () => items[4]!.click());
  const field = task.querySelector<HTMLInputElement>("[data-session-renaming]")!;
  expect(field.value).toBe("작업 a");
  const setValue = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => { setValue.call(field, "결제 버그 고치기"); field.dispatchEvent(new Event("input", { bubbles: true })); });
  await act(async () => { field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
  const renamed = sent.filter((event) => event.kind === "session_rename").map((event) => ({ ...event.payload, request_id: undefined }));
  expect(renamed).toEqual([{ request_id: undefined, session: { device_id: "local", agent: "claude", session_id: "s-a" }, name: "결제 버그 고치기" }]);
});

it("selects the row of the pane with the keyboard, and its nearest drawn ancestor while it is folded away (B13)", async () => {
  const agents = [row("parent", { lineage_child_pane_ids: ["child"] }), row("child", { lineage_parent_pane_id: "parent", delegated: true }), row("other")];
  const cards = [card("parent", "working", "hide-main", ["parent", "child"]), card("other", "working", "hide-main")];
  const { container } = await render(snapshot(agents, cards), agents, "child");
  expect(container.querySelector('[data-task-child="child"]')).toBeNull();
  expect(container.querySelector('[data-task-row="parent"]')?.getAttribute("data-selected")).toBe("true");
  expect(container.querySelector('[data-task-row="other"]')?.getAttribute("data-selected")).toBeNull();
  // Folded, the parent counts no children; only a raise below it would draw `! N` (status-marks B35).
  expect(container.querySelector('[data-task-row="parent"] [data-task-children]')).toBeNull();
  expect(container.querySelector('[data-task-row="parent"] [data-descendant-mark]')).toBeNull();
});

it.each(["status", "project"] as const)("in %s reveals a resting pane on entry, keeps a manual fold closed until re-entry, and leaves other folds closed", async (view) => {
  const agents = [row("rest"), row("other"), row("clean"), row("works")];
  const cards = [card("rest", "resting", "hide-main"), card("other", "resting", "site-main"), card("clean", "cleanup", "hide-main"), card("works", "working", "hide-main")];
  const rest = snapshot(agents, cards, view);
  const { container } = await render(rest, agents, "rest");
  const selected = () => container.querySelector('[data-task-row="rest"][data-selected="true"]');
  expect(selected()).not.toBeNull();
  expect(container.querySelector('[data-task-row="clean"]')).toBeNull();
  if (view === "project") expect(container.querySelector('[data-task-row="other"]')).toBeNull();
  await act(async () => container.querySelector<HTMLElement>('[data-task-fold="rest"] > button')!.click());
  expect(selected()).toBeNull();
  // An unrelated snapshot must not undo the operator's explicit collapse.
  await act(async () => useShellStore.setState({ rest: snapshot(agents, cards, view) }));
  expect(selected()).toBeNull();
  await act(async () => useShellStore.setState({ focusedPaneId: "works" }));
  await act(async () => useShellStore.setState({ focusedPaneId: "rest" }));
  expect(selected()).not.toBeNull();
});

it.each(["status", "project"] as const)("in %s reveals the resting task for a focused child and when its task moves to rest", async (view) => {
  const agents = [row("parent", { lineage_child_pane_ids: ["child"] }), row("child", { lineage_parent_pane_id: "parent", delegated: true })];
  const { container } = await render(snapshot(agents, [card("parent", "done", "hide-main", ["parent", "child"])], view), agents, "child");
  await act(async () => useShellStore.setState({ rest: snapshot(agents, [card("parent", "resting", "hide-main", ["parent", "child"])], view) }));
  expect(container.querySelector('[data-task-fold="rest"] > button')?.getAttribute("aria-expanded")).toBe("true");
  expect(container.querySelector('[data-task-row="parent"]')?.getAttribute("data-selected")).toBe("true");
});

it("reveals the focused resting task when changing the grouping or returning from Overview", async () => {
  const agents = [row("rest")];
  const cards = [card("rest", "resting", "hide-main")];
  const { container } = await render(snapshot(agents, cards), agents, "rest");
  await act(async () => useShellStore.setState({ rest: snapshot(agents, cards, "project") }));
  expect(container.querySelector('[data-task-row="rest"][data-selected="true"]')).not.toBeNull();
  await act(async () => container.querySelector<HTMLElement>('[data-task-fold="rest"] > button')!.click());
  await act(async () => useUiStore.setState({ overviewOpen: true }));
  expect(container.querySelector('[data-task-row="rest"]')).toBeNull();
  await act(async () => useUiStore.setState({ overviewOpen: false }));
  expect(container.querySelector('[data-task-row="rest"][data-selected="true"]')).not.toBeNull();
});

it("numbers the task rows top to bottom while ⌥ is held, an opened fold's rows after the groups, and a task's children never (electron-digit-shortcuts-hints D-02)", async () => {
  const agents = [row("ask", {}, { group: "needs_you" }), row("parent", { lineage_child_pane_ids: ["child"] }), row("child", { lineage_parent_pane_id: "parent", delegated: true }), row("done"), row("rest")];
  const cards = [card("ask", "needs_you", "hide-main"), card("parent", "working", "hide-main", ["parent", "child"]), card("done", "done", "site-main"), card("rest", "resting", "hide-main")];
  const { container } = await render(snapshot(agents, cards, "status", ["parent"]), agents);
  const caps = () => [...container.querySelectorAll("[data-task-row], [data-task-child]")].map((item) => `${item.getAttribute("data-task-row") ?? item.getAttribute("data-task-child")}:${item.querySelector("[data-keycap]")?.textContent ?? "-"}`);
  // Nothing before the hold reveals.
  expect(container.querySelector('[data-task-child="child"]')).not.toBeNull();
  expect(container.querySelector("[data-keycap]")).toBeNull();
  await act(async () => useUiStore.getState().setHint("agents"));
  expect(caps()).toEqual(["ask:1", "done:2", "parent:3", "child:-"]);
  // The fold opened on this page draws its rows, and they take the next numbers.
  await act(async () => container.querySelector<HTMLElement>("[data-task-fold] > button")!.click());
  expect(caps()).toEqual(["ask:1", "done:2", "parent:3", "child:-", "rest:4"]);
  await act(async () => useUiStore.getState().setHint(null));
  expect(container.querySelector("[data-keycap]")).toBeNull();
});

it("draws the first step when the device has no project, and New agent when it has no task (B20, B42)", async () => {
  const empty = { ...snapshot([], []), navigator: { ...snapshot([], []).navigator, workspaces: [] } } as SnapshotRest;
  const none = await render(empty, []);
  expect(none.container.querySelector("[data-tasks-no-project]")?.textContent).toContain("프로젝트를 추가하면 에이전트를 시작할 수 있어요.");
  await cleanup?.();
  cleanup = null;
  const idle = await render(snapshot([], []), []);
  expect(idle.container.querySelector("[data-tasks-empty]")?.textContent).toContain("진행 중인 태스크 없음");
});

// PRD device-connect-iroh B49: a computer with no project of its own still lists a connected machine's own Needs You, in place of the first step.
// B10 (operator review 2026-11-23): the work another machine started here is that machine's, so neither view of the 태스크 list draws it, and it does not stand for a list of this computer's own.
it("lists a connected machine's own Needs You on a computer that has no project, and never the work another machine started here", async () => {
  const KEY = "ab".repeat(32);
  const hosting = (extra: Record<string, unknown>, view: TaskView = "status") => {
    const bare = snapshot([], [], view);
    return { ...bare, navigator: { ...bare.navigator, workspaces: [], peers: [{ key: KEY, device_id: "macbook", name: "MacBook Air", connected: true }], ...extra } } as unknown as SnapshotRest;
  };
  const guestPanes = { guest_panes: [{ device_id: "macbook", key: KEY, panes: [{ id: "guest:macbook:pane:w1:p1", pane: "w1:p1", since_unix_ms: 1, folder: "/work/web-app", name: "로그인 고치기", mark: "going" }] }] };
  for (const view of ["status", "project"] as const) {
    const guests = await render(hosting(guestPanes, view), []);
    expect(guests.container.querySelector("[data-tasks-no-project]"), view).not.toBeNull();
    expect(guests.container.querySelector("[data-guest-row], [data-guest-group]"), view).toBeNull();
    await cleanup?.();
  }
  const asks = await render(hosting({ peer_work: [{ device_id: "macbook", key: KEY, needs_you: 1, done: 0, rows: [{ id: "w1:p1", group: "needs_you", title: "Fix login", agent_kind: "claude", mark: "turn", status_code: "question" }] }] }), []);
  expect(asks.container.querySelector("[data-tasks-no-project]")).toBeNull();
  expect(asks.container.querySelector("[data-peer-section='needs_you'] [data-peer-row='macbook:w1:p1']")?.textContent).toContain("Fix login");
  await cleanup?.();
  // A machine that tells only its own line, a mission's ask and no agent row, is drawn as its tile counts it (mission-135 peer),
  // on a computer with no project and on one whose projects have no task.
  const lineOnly = {
    peer_work: [{ device_id: "macbook", key: KEY, needs_you: 0, done: 0, lines_needs_you: 1, lines: [{ kind: "mission", id: "mission-1", title: "Ship it" }] }],
    notices: { items: [{ kind: "peer_own_line", place: { kind: "peer_line", device: "macbook", line: "mission", id: "mission-1" }, group: "needs_you", alerts: { dot: false, count: true, push: true } }], tiles: [] },
  };
  const lineNoProject = await render(hosting(lineOnly), []);
  expect(lineNoProject.container.querySelector("[data-tasks-no-project]")).toBeNull();
  expect(lineNoProject.container.querySelector("[data-peer-section='needs_you'] [data-peer-line='macbook:mission:mission-1']")?.textContent).toContain("Ship it");
  await cleanup?.();
  const bare = snapshot([], []);
  const lineNoTask = await render({ ...bare, navigator: { ...bare.navigator, peers: [{ key: KEY, device_id: "macbook", name: "MacBook Air", connected: true }], ...lineOnly } } as unknown as SnapshotRest, []);
  expect(lineNoTask.container.querySelector("[data-tasks-empty]")).toBeNull();
  expect(lineNoTask.container.querySelector("[data-peer-line='macbook:mission:mission-1']")?.textContent).toContain("Ship it");
  await cleanup?.();
  // Nothing but a reply its bot finished: its 읽을 것 is drawn for it alone (mission-181).
  const replyOnly = await render(hosting({
    peer_work: [{ device_id: "macbook", key: KEY, needs_you: 0, done: 0, lines_done: 1, done_lines: [{ kind: "bot", id: "desk:7", title: "#7 Ship it" }] }],
    notices: { items: [{ kind: "peer_done_line", place: { kind: "peer_line", device: "macbook", line: "bot", id: "desk:7" }, group: "done", alerts: { dot: false, count: true, push: false } }], tiles: [] },
  }), []);
  expect(replyOnly.container.querySelector("[data-peer-section='done'] [data-peer-line='macbook:bot:desk:7']")?.textContent).toContain("#7 Ship it");
  expect(replyOnly.container.querySelector("[data-peer-section='needs_you']")).toBeNull();
  await cleanup?.();
  // Nothing of another machine's: the first step, as before.
  const none = await render(hosting({}), []);
  expect(none.container.querySelector("[data-tasks-no-project]")).not.toBeNull();
});

// PRD device-connect-iroh D-50, B49: a connected machine's own Needs You rows sit under this computer's in one group, so its head counts both, and each row says why it waits.
it("counts a connected machine's Needs You rows in the group's head and says why each one waits", async () => {
  const KEY = "ab".repeat(32);
  const agents = [row("ask", { status_code: "question" }, { group: "needs_you" })];
  const base = snapshot(agents, [card("ask", "needs_you", "hide-main")]);
  const told = [
    { id: "w1:p1", group: "needs_you", title: "Fix login", agent_kind: "claude", mark: "turn", status_code: "approval", changed_at_unix_ms: 1 },
    { id: "w1:p2", group: "needs_you", title: "Ship docs", agent_kind: "codex", mark: "turn", status_code: "question", changed_at_unix_ms: 1 },
    { id: "w1:p3", group: "done", title: "Old work", agent_kind: "claude", mark: "unread", status_code: "done", changed_at_unix_ms: 1 },
  ];
  const rest = { ...base, navigator: { ...base.navigator, peers: [{ key: KEY, device_id: "mini", name: "Mac-mini", connected: true }], peer_work: [{ device_id: "mini", key: KEY, needs_you: 9, done: 1, rows: told }] } } as unknown as SnapshotRest;
  const { container } = await render(rest, agents);
  // The number is the one that machine counted, past the rows it told.
  expect(container.querySelector('[data-task-group-head="needs_you"]')?.textContent).toBe("내 차례10");
  expect(container.querySelector("[data-peer-row='mini:w1:p1'] [data-peer-elapsed]")).not.toBeNull();
  expect(container.querySelector("[data-peer-row='mini:w1:p1']")?.textContent).toContain("권한 요청에서 멈춤");
  expect(container.querySelector("[data-peer-row='mini:w1:p2']")?.textContent).toContain("답을 기다림");
  // No machine stands as a head over its rows (operator review 2026-11-23): each row after this computer's ends its second line with the machine's chip, after the reason, and its name says the machine.
  expect(container.querySelector("[data-peer-machine-head]")).toBeNull();
  expect([...container.querySelectorAll("[data-task-group='needs_you'] [data-peer-row]")].map((element) => element.getAttribute("data-peer-row"))).toEqual(["mini:w1:p1", "mini:w1:p2"]);
  const first = container.querySelector("[data-peer-row='mini:w1:p1']");
  const chip = first?.querySelector("[data-device-chip]");
  expect(chip?.textContent).toBe("Mac-mini");
  // The chip ends the line, after why the row waits.
  const reason = first!.querySelector("[data-peer-reason]")!;
  expect(reason.textContent).toBe("권한 요청에서 멈춤");
  expect(reason.compareDocumentPosition(chip!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(chip?.closest("span[aria-hidden]")?.lastElementChild?.contains(chip!)).toBe(true);
  expect(first?.getAttribute("aria-label")).toContain("Mac-mini");
  const own = container.querySelector('[data-task-group="needs_you"] [data-task-row="ask"]');
  expect(own?.querySelector("[data-device-chip]")).toBeNull();
  expect(own!.compareDocumentPosition(first!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
});

// Operator review 2026-11-23: with two computers telling rows, each computer's rows stand together after this computer's, in 내 차례 and 읽을 것 alike, and every row carries its own computer's chip.
it("keeps each connected computer's rows together, each with its computer's chip, in both states", async () => {
  const agents = [row("ask", { status_code: "question" }, { group: "needs_you" })];
  const base = snapshot(agents, [card("ask", "needs_you", "hide-main")]);
  const told = (prefix: string) => [
    { id: `${prefix}1`, group: "needs_you", title: "Fix login", agent_kind: "claude", mark: "turn", status_code: "approval", changed_at_unix_ms: 1 },
    { id: `${prefix}2`, group: "done", title: "Old work", agent_kind: "claude", mark: "unread", status_code: "done", changed_at_unix_ms: 1 },
    { id: `${prefix}3`, group: "needs_you", title: "Ship docs", agent_kind: "codex", mark: "turn", status_code: "question", changed_at_unix_ms: 1 },
  ];
  const peers = [{ key: "ab".repeat(32), device_id: "mini", name: "Mac-mini", connected: true }, { key: "cd".repeat(32), device_id: "pc", name: "Windows PC", connected: true }];
  const rest = { ...base, navigator: { ...base.navigator, peers, peer_work: [{ device_id: "mini", key: peers[0]!.key, needs_you: 2, done: 1, rows: told("m") }, { device_id: "pc", key: peers[1]!.key, needs_you: 2, done: 1, rows: told("p") }] } } as unknown as SnapshotRest;
  const { container } = await render(rest, agents);
  const shown = (state: string) => [...container.querySelectorAll(`[data-task-group='${state}'] [data-peer-machine]`)].map((item) => `${item.getAttribute("data-peer-machine")}:${item.querySelector("[data-device-chip]")?.textContent}`);
  expect(shown("needs_you")).toEqual(["mini:Mac-mini", "mini:Mac-mini", "pc:Windows PC", "pc:Windows PC"]);
  expect(shown("done")).toEqual(["mini:Mac-mini", "pc:Windows PC"]);
});

// Another computer showing this one's screen shows this computer's Needs You only, not the rows of the machines this one opens.
it("shows no connected machine's rows on a screen another computer shows of this one", async () => {
  const KEY = "ab".repeat(32);
  const agents = [row("ask", { status_code: "question" }, { group: "needs_you" })];
  const base = snapshot(agents, [card("ask", "needs_you", "hide-main")]);
  const told = [{ id: "w1:p1", group: "needs_you", title: "Fix login", agent_kind: "claude", mark: "turn", status_code: "approval", changed_at_unix_ms: 1 }];
  const rest = { ...base, navigator: { ...base.navigator, peers: [{ key: KEY, device_id: "macbook", name: "MacBook", connected: true }], peer_work: [{ device_id: "macbook", key: KEY, needs_you: 1, done: 0, rows: told }] } } as unknown as SnapshotRest;
  const { container } = await render(rest, agents);
  expect(container.querySelector("[data-peer-row]")).not.toBeNull();
  // hided sends the pairing frame to this computer's own windows only.
  await act(async () => useShellStore.setState({ pairing: null }));
  expect(container.querySelector('[data-task-group-head="needs_you"]')?.textContent).toBe("내 차례1");
  expect(container.querySelector("[data-peer-row]")).toBeNull();
});

// A task row draws the row's own mark and line, as the sidebar's (status-marks D-12, D-22, D-24, B16, B33, B35).
it("draws each task's row mark and line as the sidebar does, counts no folded children or raises, and dims only an unknown row", async () => {
  const waits = row("waits", { mark: "waiting", status_code: "waiting", wait: "checks", activity: "stopped" });
  waits.state = { ...waits.state, line: { text: "", mode: "waiting", tone: { kind: "subtle", read: false }, pull_request: 58 } };
  const agents = [
    waits,
    row("left", { mark: "unread", group: "done", status_code: "unfinished", activity: "stopped", unread: true, detail: "테스트 환경 연결 남음" }, { group: "done", line: "테스트 환경 연결 남음", unfinished: true }),
    row("read", { mark: "quiet", status_code: "unfinished", activity: "stopped" }, { group: "idle", line: "문서 정리 남음", unfinished: true }),
    row("sleep", { mark: "asleep", status_code: "sleeping", activity: "stopped" }, { line: "파서를 나눴어요" }),
    row("lost", { mark: "unknown", status_code: "unknown", activity: "unknown" }),
    row("parent", { lineage_child_pane_ids: ["k1", "k2"], descendant_mark: { kind: "raised", count: 1 } }),
    row("k1", { lineage_parent_pane_id: "parent", delegated: true, mark: "waiting", status_code: "question", demand: "question" }),
    row("k2", { lineage_parent_pane_id: "parent", delegated: true, mark: "done", status_code: "done", activity: "stopped" }),
  ];
  const cards = [card("waits", "working", "hide-main", ["waits"], "waiting"), card("left", "done", "hide-main"), card("read", "resting", "hide-main"), card("sleep", "working", "hide-main"), card("lost", "working", "hide-main"), card("parent", "working", "hide-main", ["parent", "k1", "k2"])];
  const { container } = await render(snapshot(agents, cards), agents);
  await act(async () => container.querySelector<HTMLElement>('[data-task-fold="rest"] > button')!.click());
  const at = (pane: string) => container.querySelector(`[data-task-row="${pane}"]`)!;
  const mark = (pane: string) => at(pane).querySelector("[data-mark]")?.getAttribute("data-mark");
  const said = (pane: string) => [...at(pane).querySelectorAll("[data-task-line] [data-line-part]")].map((part) => part.textContent).join("");
  expect(mark("waits")).toBe("waiting");
  // A row's second line is only a question or a result (mission-132 ②): what it waits on is its hover's.
  expect(said("waits")).toBe("");
  // The row's name and hover say the mark as the sidebar does (B3, B33).
  const named = (pane: string) => at(pane).querySelector('[data-task-focus="row"]')!;
  expect(named("waits").getAttribute("aria-label")).toContain("진행 중 · CI 기다림");
  expect(named("waits").getAttribute("title")).toContain("CI 기다림 · PR #58");
  expect(named("waits").getAttribute("title")).toContain("진행 중 · CI 기다림");
  expect(named("left").getAttribute("aria-label")).toContain("읽을 것 · 일 남음");
  expect(said("left")).toBe("일 남음 · 테스트 환경 연결 남음");
  expect(mark("left")).toBe("unread");
  // Read, work left draws no mark and a quiet line; no warning ◐ anywhere.
  expect(mark("read")).toBe("quiet");
  expect(said("read")).toBe("");
  expect(named("read").getAttribute("title")).toContain("문서 정리 남음");
  expect(container.textContent).not.toContain("◐");
  expect(mark("sleep")).toBe("asleep");
  expect(said("sleep")).toBe("");
  expect(said("lost")).toBe("상태 모름");
  expect(at("lost").className).toContain("opacity-(--opacity-dimmed)");
  for (const pane of ["waits", "left", "read", "sleep", "parent"]) expect(at(pane).className).not.toContain("opacity-(--opacity-dimmed)");
  // A folded parent counts no children, and a raise below it draws no `!N`:
  // its root stands in 내 차례 with the raised ask on its line (needs-you-cleanup B7).
  expect(at("parent").querySelector("[data-task-children]")).toBeNull();
  expect(at("parent").querySelector("[data-descendant-mark]")).toBeNull();
});

it("rests a read question with a dimmed turn mark and no 읽음 word, and its ☆ puts it off to 다시 볼 것 (needs-you-cleanup B13; operator decision 2026-11-23)", async () => {
  const agents = [
    row("asked", { mark: "quiet", group: "seen", demand: "question", activity: "idle", revisit: { starred: false, read_ask: true, since_unix_ms: 1 } } as Partial<AgentRow>),
    row("kept", { mark: "quiet", group: "seen", activity: "idle", revisit: { starred: true, read_ask: false, since_unix_ms: 1 } } as Partial<AgentRow>),
  ];
  const { container, sent } = await render(snapshot(agents, [{ ...card("asked", "resting", "hide-main"), read: true }, card("kept", "revisit", "hide-main")]), agents);
  await act(async () => container.querySelector<HTMLButtonElement>("[data-task-fold] > button")!.click());
  const at = (pane: string) => container.querySelector(`[data-task-row="${pane}"]`)!;
  expect(at("asked").getAttribute("data-task-read")).toBe("true");
  expect(at("asked").querySelector("[data-mark]")?.getAttribute("data-mark")).toBe("turn");
  expect(at("asked").querySelector("[data-mark]")?.getAttribute("data-mark-read")).toBe("true");
  expect(at("asked").querySelector("[data-task-read-tag]")).toBeNull();
  expect(at("asked").querySelector('[data-task-focus="row"]')?.getAttribute("aria-label")).toContain("쉬는 중 · 확인할 것 · 읽음");
  expect(at("kept").getAttribute("data-task-read")).toBeNull();
  const button = (id: string) => container.querySelector<HTMLButtonElement>(`[data-task-revisit="${id}"]`)!;
  expect(button("asked").getAttribute("aria-pressed")).toBe("false");
  expect(button("asked").getAttribute("aria-label")).toBe("다시 볼 것으로 표시");
  expect(button("kept").getAttribute("aria-pressed")).toBe("true");
  await act(async () => button("asked").click());
  await act(async () => button("kept").click());
  expect(sent.map((event) => [event.kind, event.payload.pane_id])).toEqual([["revisit_star", "asked"], ["revisit_done", "kept"]]);
});

// Operator decision 2026-11-24: the read turn mark in 쉬는 중 is dimmed as the 프로젝트 tab dims a read badge; an unread one stays bright.
it("dims a read question's turn mark in 쉬는 중 and leaves an unread question's bright", async () => {
  const agents = [
    row("asking", { mark: "turn", group: "needs_you", demand: "question", status_code: "question", activity: "idle", unread: true } as Partial<AgentRow>),
    row("asked", { mark: "quiet", group: "seen", demand: "question", activity: "idle", revisit: { starred: false, read_ask: true, since_unix_ms: 1 } } as Partial<AgentRow>),
  ];
  const { container } = await render(snapshot(agents, [card("asking", "needs_you", "hide-main"), { ...card("asked", "resting", "hide-main"), read: true }]), agents);
  await act(async () => container.querySelector<HTMLButtonElement>("[data-task-fold] > button")!.click());
  const mark = (pane: string) => container.querySelector(`[data-task-row="${pane}"] [data-mark="turn"]`)!;
  expect(mark("asked").classList.contains("opacity-(--opacity-read-turn)")).toBe(true);
  expect(mark("asking").getAttribute("data-mark-read")).toBeNull();
  expect(mark("asking").className).not.toContain("opacity-");
});

it("draws a middle child's whole pull request list on its child row, its grandchild's included, as its pane and record do", async () => {
  // A -> B -> C: B made #41 and C made #42. The core lays one list on each
  // session (with-hide/hide-private docs/task-identity.md, One list per session); B's is both.
  const pull = (number: number, state: SessionPull["state"], holder: string, own: boolean): SessionPull => ({
    url: `https://github.com/acme/app/pull/${number}`, number, title: `PR ${number}`, state, own, holders: [holder], stale: false, last_read_at_unix_ms: null, reference: null,
  });
  const agents = [
    row("a", { lineage_child_pane_ids: ["b"], pulls: { pulls: [pull(41, "mergeable", "작업 b", false), pull(42, "merged", "작업 c", false)] } }),
    row("b", { lineage_parent_pane_id: "a", lineage_child_pane_ids: ["c"], delegated: true, pulls: { pulls: [pull(41, "mergeable", "작업 b", true), pull(42, "merged", "작업 c", false)] } }),
    row("c", { lineage_parent_pane_id: "b", delegated: true, pulls: { pulls: [pull(42, "merged", "작업 c", true)] } }),
  ];
  const { container } = await render(snapshot(agents, [card("a", "working", "hide-main", ["a", "b", "c"])], "status", ["a", "b"]), agents);
  const mark = (selector: string) => container.querySelector(`${selector} [data-agent-pr]`);
  const counts = (selector: string) => mark(selector)?.querySelector("[data-pr-counts]")?.getAttribute("data-pr-counts");
  expect(container.querySelector('[data-task-child="b"]')).not.toBeNull();
  expect(counts('[data-task-child="b"]')).toBe("mergeable:1 merged:1");
  expect(counts('[data-task-row="a"]')).toBe("mergeable:1 merged:1");
  expect(mark('[data-task-child="c"]')?.textContent).toBe("#42");
});

// PRD agent-profiles B17: a child whose logo wears a profile badge says its agent and profile in its hover and its name; a default child says its agent alone.
it("names a profile child's agent and profile in its hover and accessible name, and a default child's agent alone", async () => {
  const agents = [row("parent", { lineage_child_pane_ids: ["work", "plain"] }), row("work", { lineage_parent_pane_id: "parent", delegated: true, profile: "work" }), row("plain", { lineage_parent_pane_id: "parent", delegated: true })];
  const { container } = await render(snapshot(agents, [card("parent", "working", "hide-main", ["parent", "work", "plain"])], "status", ["parent"]), agents);
  const named = (id: string) => container.querySelector<HTMLElement>(`[data-task-child="${id}"] [data-task-focus="row"]`)!;
  expect(named("work").getAttribute("aria-label")).toContain("Claude Code · work");
  expect(named("work").title).toContain("Claude Code · work");
  expect(named("plain").getAttribute("aria-label")).toContain("Claude Code");
  expect(named("plain").getAttribute("aria-label")).not.toContain(" · work");
  expect(named("plain").title).not.toContain(" · ");
});

/** A running mission `pane` conducts, whose decision waits. */
function decidedBy(pane: string) {
  return { id: "mission-tool", title: "API", workspace_id: "hide", project: "/hide", checkout_path: "/hide", device_id: "local", status: "running", scope: "pr", cap: 4, exempt: false, strength: null, conductor: { pane_id: pane, name: "conductor", agent_kind: "claude", session: null, present: true, takes_answers: true }, nodes: [], merge_order: [], landing_order: [], stack_waiting: 0, check: null, github: null, decision: "Which order?", question: null, answer: null, answer_failed: null, delay: null, report: null, created_at_unix_ms: 1, started_at_unix_ms: 1, closed_at_unix_ms: null, running: 0, stale: false, github_stale: false, github_read_at_unix_ms: null };
}

// Operator decision 2026-11-14: a Conductor row's chip keeps the operator's colour for a decision that waits.
it("keeps the operator's colour on a Conductor row's mission chip", async () => {
  const agents = [row("ask", { demand: "question" }, { group: "needs_you", line: "Which order?" })];
  const base = snapshot(agents, [card("ask", "needs_you", "hide-main")]);
  const listed = { ...base, navigator: { ...base.navigator!, notices: noticesOf([notice("mission_ask", { kind: "mission", device: "local", id: "mission-tool" }, "needs_you")]) } };
  const { container } = await render({ ...listed, missions: { items: [decidedBy("ask")], failed: null } } as unknown as SnapshotRest, agents);
  // It stands on the row's first line, before the time (operator decision 2026-12-06).
  const chip = container.querySelector<HTMLElement>('[data-task-row="ask"] [data-session-row-head] [data-mission-chip="mission-tool"]');
  expect([chip?.dataset.missionChipTurn, chip?.dataset.missionChipTone]).toEqual(["decision", "hold"]);
  expect(container.querySelector('[data-task-row="ask"] [data-session-row-foot] [data-mission-chip]')).toBeNull();
});

it("starts an automation run's lines under its title, past the mark that stands in its logo's place, and names the automation where the project stands", async () => {
  const run = { hide_ai: { task: { kind: "automation", target: "brief" }, home: "automations" } } as Partial<AgentRow>;
  const agents = [row("run", run, { group: "needs_you" })];
  const { container } = await render(snapshot(agents, [card("run", "needs_you", "hide-main")]), agents);
  const task = container.querySelector('[data-task-row="run"] [data-session-row-body]')!;
  // The marks stand in their own column; every line under the title stands in the title's column beside them.
  const [marks, text] = [...task.children];
  expect(marks!.querySelector('[data-automation-mark]')).not.toBeNull();
  expect(text!.querySelector("[data-session-row-foot] [data-task-origin=\"automation\"]")).not.toBeNull();
  expect(text!.querySelector("[data-task-project]")).toBeNull();
});

// A read ask and a starred task keep the mark in the logo's place beside their turn mark or ★, as every other row does (agent-rows.md, Agent logos).
it("keeps the agent's mark beside a read ask's dimmed turn mark and a starred task's ★", async () => {
  const run = { hide_ai: { task: { kind: "automation", target: "brief" }, home: "automations" }, mark: "quiet", group: "seen", activity: "idle" } as Partial<AgentRow>;
  const agents = [row("asked", { ...run, demand: "question", revisit: { starred: false, read_ask: true, since_unix_ms: 1 } } as Partial<AgentRow>), row("kept", { ...run, revisit: { starred: true, read_ask: false, since_unix_ms: 1 } } as Partial<AgentRow>)];
  const { container } = await render(snapshot(agents, [{ ...card("asked", "resting", "hide-main"), read: true }, card("kept", "revisit", "hide-main")]), agents);
  await act(async () => container.querySelector<HTMLButtonElement>("[data-task-fold] > button")!.click());
  for (const pane of ["asked", "kept"]) expect(container.querySelector(`[data-task-row="${pane}"] [data-automation-mark]`)).not.toBeNull();
});

/** A finished run as the automations section lists it; `has_results` when its agent opened something for the operator. */
function finishedRun(number: number, ended: number, over: { seen?: boolean; has_results?: boolean } = {}): Extract<AutomationRecord, { kind: "run" }> {
  return { kind: "run", number, trigger: "scheduled", started_at_unix_ms: ended - 60_000, ended_at_unix_ms: ended, state: "succeeded", attempt: 1, opened: false, resumable: true, conversation_missing: false, seen: true, ...over };
}

function automation(id: string, records: AutomationRecord[], once = false): Automation {
  const schedule = once ? { kind: "once" as const, date: "2026-11-25", time: "09:00" } : { kind: "daily" as const, time: "09:00" };
  return { id, name: `자동화 ${id}`, task: "할 일", schedule, reads_as: schedule, next_run_at_unix_ms: null, agent: { kind: "claude" }, folder: { path: `/auto/${id}`, default: true, worktree: false }, running: false, done: once, unseen: 0, records };
}

/** `rest` with the runs the core lists resting in 쉬는 중 (`navigator.notices`), as `[automation, run]`. */
function resting(rest: SnapshotRest, runs: [string, number][]): SnapshotRest {
  const items = runs.map(([id, run]) => notice("automation_rest", { kind: "automation", device: "local", id, run }, "seen"));
  return { ...rest, navigator: { ...rest.navigator!, notices: noticesOf(items) } } as SnapshotRest;
}

/**
 * Operator decision 2026-11-26: an automation's run the operator looked at after it came to 내 차례 rests in 쉬는 중
 * among the resting tasks by when it ended, and opens that run. The core picks the run (`agent_state::notices`); an
 * automation in 내 차례 again does not rest.
 */
it("rests each automation's run the core lists in 쉬는 중, and opens that run", async () => {
  const runRow = row("fix-run", { hide_ai: { task: { kind: "automation", target: "fixci" }, home: "automations" } } as Partial<AgentRow>, { group: "needs_you" });
  const agents = [row("rest", { last_prompt_at_unix_ms: 2_000 }), runRow];
  const cards = [card("rest", "resting", "hide-main"), card("fix-run", "needs_you", "hide-main")];
  const section: AutomationsSection = {
    unseen: 1,
    items: [
      // The core lists brief's run 2, the one that opened something, not its newest.
      automation("brief", [finishedRun(3, 5_000), finishedRun(2, 3_000, { has_results: true }), finishedRun(1, 500, { has_results: true })]),
      automation("migrate", [finishedRun(1, 1_000)], true),
      automation("triage", [finishedRun(4, 4_000, { seen: false, has_results: true })]),
      automation("fixci", [finishedRun(2, 6_000, { has_results: true })]),
    ],
  };
  const { container } = await render(resting(snapshot(agents, cards), [["brief", 2], ["migrate", 1], ["fixci", 2]]), agents);
  await act(async () => useShellStore.setState({ automations: section }));
  const fold = () => container.querySelector<HTMLElement>('[data-task-fold="rest"]')!;
  expect(fold().querySelector("button")?.textContent).toBe("쉬는 중 3");
  await act(async () => fold().querySelector<HTMLButtonElement>("button")!.click());
  const drawn = [...fold().querySelectorAll("[data-task-row], [data-automation-rest]")].map((element) => element.getAttribute("data-task-row") ?? `run:${element.getAttribute("data-automation-rest")}#${element.getAttribute("data-automation-look-run")}`);
  expect(drawn).toEqual(["run:brief#2", "rest", "run:migrate#1"]);
  expect(fold().querySelector('[data-automation-rest="brief"] [data-automation-mark]')).not.toBeNull();
  expect(fold().querySelector('[data-automation-rest="brief"] [data-automation-look-line]')?.textContent).toContain("자동화");
  expect(fold().querySelector('[data-automation-rest="brief"] [data-automation-look-line]')?.textContent).not.toContain("한 번");
  await act(async () => fold().querySelector<HTMLButtonElement>('[data-automation-rest="brief"] [data-automation-look-open]')!.click());
  expect([useUiStore.getState().screen?.kind, useUiStore.getState().automations.selected, useUiStore.getState().automations.run]).toEqual(["automations", "brief", 2]);
});

it("rests an automation's run under the group outside projects in 프로젝트별", async () => {
  const agents = [row("rest")];
  const { container } = await render(resting(snapshot(agents, [card("rest", "resting", "hide-main")], "project"), [["brief", 2]]), agents);
  await act(async () => useShellStore.setState({ automations: { unseen: 0, items: [automation("brief", [finishedRun(2, 3_000, { has_results: true })])] } }));
  const outside = container.querySelector<HTMLElement>('[data-task-group=""]');
  expect(outside?.querySelector('[data-task-group-head="project"]')?.textContent).toBe("프로젝트 밖");
  expect(outside?.querySelector('[data-task-fold="rest"] button')?.textContent).toBe("쉬는 중 1");
  expect(container.querySelector('[data-task-group="hide"] [data-task-fold="rest"] button')?.textContent).toBe("쉬는 중 1");
});

/**
 * Operator decision 2026-12-11: a Hide Bot thread at work is one row of 작업 중, for itself and every session it started,
 * which have no row of their own; its items stand ahead of the session rows, newest first, each with its thread's own
 * mark (breathing while its agent thinks, held still while only its sessions work), counted in the group's number, and a
 * press opens the thread in its bot's room, never a session's pane. Which threads work is the core's notice list's
 * (`bot_thread_working`); the list draws each once.
 */
it("stands each Hide Bot thread at work in 작업 중 as its own row and opens it in its bot's room", async () => {
  const agents = [row("works")];
  const thread = (number: number, state: "thinking" | "working", mark: "going" | "waiting") => ({ number, bot: "hide", opener: { kind: "operator" }, at_unix_ms: 1, last_at_unix_ms: number * 1_000, agent: "claude", title: `스레드 ${number}`, text: `스레드 ${number}`, text_cut: false, files: 0, attachments: [], preview: null, summary: null, replies: 1, sessions: 1, running: state === "working" ? 1 : 0, projects: [], waiting_since_unix_ms: null, moved_at_unix_ms: number * 1_000, state, wait: null, unread: false, mark, mark_read: false, blocked: null, rev: 1 }) as DeskThreadRow;
  const threads = { rows: [thread(41, "thinking", "going"), thread(42, "working", "waiting")], more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: { asking: 0, reads: 0, active: 2 }, asking: [], active: [41, 42], unread: false, asks: [], unreadable: false } as unknown as DeskThreadsSection;
  const base = snapshot(agents, [card("works", "working", "hide-main")]);
  const at = (number: number) => notice("bot_thread_working", { kind: "bot", device: "local", bot: "hide", thread: number }, "working");
  const { container, sent } = await render({ ...base, navigator: { ...base.navigator!, notices: noticesOf([at(41), at(42)]) } } as SnapshotRest, agents);
  await act(async () => useShellStore.setState({ deskThreads: threads, desk: { settings: { enabled: true } } as DeskSection }));
  expect(heads(container)).toEqual(["작업 중3"]);
  const working = container.querySelector('[data-task-group="working"]')!;
  expect([...working.querySelectorAll("[data-desk-work], [data-task-row]")].map((element) => element.getAttribute("data-desk-work") ?? element.getAttribute("data-task-row"))).toEqual(["42", "41", "works"]);
  expect([42, 41].map((number) => working.querySelector(`[data-desk-work="${number}"] [data-mark]`)?.getAttribute("data-mark"))).toEqual(["waiting", "going"]);
  expect(working.querySelector('[data-desk-work="42"] [data-desk-read-line]')).toBeNull();
  await act(async () => container.querySelector<HTMLButtonElement>('[data-desk-work-open="42"]')!.click());
  expect([useUiStore.getState().screen?.kind, useUiStore.getState().deskRoom.thread]).toEqual(["desk", 42]);
  expect(sent.filter((event) => event.kind === "focus_pane")).toEqual([]);
});

// The operator's report of 2027-01-02: a bot's line to read and its thread at work stood first in the list and took no number, so ⌥1
// opened the third row. The number on a row is the one that opens it, whatever the row is and whatever narrows the list.
it("numbers a bot's lines among the tasks while ⌥ is held, and ⌥n opens the row that wears n", async () => {
  const agents = [row("hide-task"), row("site-task")];
  const thread = (number: number, over: Partial<DeskThreadRow>) => ({ number, bot: "hide", opener: { kind: "operator" }, at_unix_ms: 1, last_at_unix_ms: number * 1_000, agent: "claude", title: `스레드 ${number}`, text: `스레드 ${number}`, text_cut: false, files: 0, attachments: [], preview: null, summary: null, replies: 1, sessions: 1, running: 0, projects: [], waiting_since_unix_ms: null, moved_at_unix_ms: number * 1_000, state: "done", wait: null, unread: true, mark: "unread", mark_read: false, blocked: null, rev: 1, ...over }) as DeskThreadRow;
  const threads = { rows: [thread(7, {}), thread(208, { state: "thinking", mark: "going", unread: false })], more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: { asking: 0, reads: 1, active: 1 }, asking: [], active: [208], unread: true, asks: [], unreadable: false } as unknown as DeskThreadsSection;
  const base = snapshot(agents, [card("hide-task", "working", "hide-main"), card("site-task", "working", "site-main")]);
  const device = base.navigator!.devices![0]!;
  device.agent_scope = { ...device.agent_scope, desk_reads: [7] };
  // A project that narrows the list reads its tasks from its own scope.
  const site = base.navigator!.workspaces!.find((project) => project.id === "site")!;
  site.agent_scope = { ...site.agent_scope, tasks: { cards: [card("site-task", "working", "site-main")], needs_you: 0, recency: "" } };
  const rest = { ...base, ui_state: { ...base.ui_state, sidebar_lens: "tasks" }, navigator: { ...base.navigator!, notices: noticesOf([notice("bot_thread_working", { kind: "bot", device: "local", bot: "hide", thread: 208 }, "working")]) } } as SnapshotRest;
  const { container, sent } = await render(rest, agents);
  await act(async () => useShellStore.setState({ deskThreads: threads, desk: { settings: { enabled: true } } as DeskSection }));
  await act(async () => useUiStore.getState().setHint("agents"));
  const caps = () => [...container.querySelectorAll("[data-desk-read], [data-desk-work], [data-task-row]")].map((line) => `${line.getAttribute("data-desk-read") ?? line.getAttribute("data-desk-work") ?? line.getAttribute("data-task-row")}:${line.querySelector("[data-keycap]")?.textContent ?? "-"}`);
  expect(caps()).toEqual(["7:1", "208:2", "hide-task:3", "site-task:4"]);

  const press = (digit: 1 | 2 | 3) => act(async () => {
    const state = useShellStore.getState();
    openNumberedLine(createActions((event) => { sent.push(event as Sent); return true; }), numberedTarget("agents", digit, state)!, state);
  });
  const thereIn = () => [useUiStore.getState().screen?.kind, useUiStore.getState().deskRoom.thread];
  await press(1);
  expect(thereIn()).toEqual(["desk", 7]);
  await press(2);
  expect(thereIn()).toEqual(["desk", 208]);
  sent.length = 0;
  await press(3);
  expect(sent.find((event) => event.kind === "focus_pane")?.payload.pane_id).toBe("hide-task");

  // Narrowed to one project, the list and its numbers start at that project's own task.
  await act(async () => useShellStore.setState({ rest: { ...rest, ui_state: { ...rest.ui_state, sidebar_project: { device_id: "local", workspace_id: "site" } } } as SnapshotRest }));
  await act(async () => useUiStore.getState().setHint("agents"));
  expect(caps()).toEqual(["site-task:1"]);
  sent.length = 0;
  await press(1);
  expect(sent.find((event) => event.kind === "focus_pane")?.payload.pane_id).toBe("site-task");
  await act(async () => useUiStore.getState().setHint(null));
});

it("opens the pane itself even when a former handoff row still names a thread", async () => {
  const former = { ...row("conductor"), opens: { bot: "planner", thread: 7 } };
  const { container, sent } = await render(snapshot([former], [card("conductor", "working", "hide-main")]), [former]);
  const task = container.querySelector('[data-task-row="conductor"]')!;
  sent.length = 0;
  await act(async () => task.querySelector<HTMLButtonElement>('[data-task-focus="row"]')!.click());
  expect(sent.map((event) => event.kind)).toEqual(["focus_pane"]);
  expect(sent[0]?.payload.pane_id).toBe("conductor");
});

it("offers only 프로젝트 and 태스크 in the sidebar switch, maps a stored prs lens to 태스크, and toggles between the two", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  await clientI18n.changeLanguage("ko");
  const shell = useShellStore.getState();
  const ui = useUiStore.getState();
  const base = snapshot([], []);
  base.ui_state = { ...base.ui_state!, sidebar_lens: "prs" as unknown as "tasks" };
  useShellStore.setState({ rest: base, agents: [], connection: "live", pairing: NOTHING_UNDER_WAY });
  const sent: Sent[] = [];
  const actions = createActions((event) => { sent.push(event as Sent); return true; });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  try {
    await act(async () => root.render(<TooltipProvider><SidebarLensSwitch actions={actions} /></TooltipProvider>));
    const options = [...container.querySelectorAll("[data-sidebar-lens-option]")].map((el) => el.getAttribute("data-sidebar-lens-option"));
    expect(options).toEqual(["projects", "tasks"]);
    expect(container.querySelector('[data-sidebar-lens]')?.getAttribute("data-sidebar-lens")).toBe("tasks");
    expect(container.querySelector('[data-sidebar-lens-option="tasks"]')?.getAttribute("aria-checked")).toBe("true");
    // ⇧⌘B toggles strictly between the two lenses
    actions.toggleSidebarLens();
    expect(sent.at(-1)).toEqual({ schema_version: 2, kind: "sidebar_lens_set", payload: { lens: "projects" } });
    await act(async () => useShellStore.setState({ rest: { ...base, ui_state: { ...base.ui_state!, sidebar_lens: "projects" } } }));
    actions.toggleSidebarLens();
    expect(sent.at(-1)).toEqual({ schema_version: 2, kind: "sidebar_lens_set", payload: { lens: "tasks" } });
  } finally {
    await act(async () => root.unmount());
    container.remove();
    useShellStore.setState(shell, true);
    useUiStore.setState(ui, true);
    await clientI18n.changeLanguage("en");
    vi.unstubAllGlobals();
  }
});

it("filters 태스크 rows by the PR 있는 것 chip across 내 차례, 작업 중 and 쉬는 중, clears on second press, and restores from ui_state", async () => {
  const pull = (number: number): SessionPull => ({ number, title: `PR ${number}`, url: `https://github.com/acme/hide/pull/${number}`, state: "mergeable", own: true, holders: [], stale: false, last_read_at_unix_ms: null, reference: null });
  const agents = [
    row("turn-pr", { mark: "turn", group: "needs_you", pulls: { pulls: [pull(4179)] } }),
    row("turn-plain", { mark: "turn", group: "needs_you" }),
    row("work-pr", { pulls: { pulls: [pull(4171)] } }),
    row("work-plain"),
    row("rest-pr", { mark: "quiet", group: "seen", pulls: { pulls: [pull(3589)] } }),
    row("rest-plain", { mark: "quiet", group: "seen" }),
  ];
  const cards = [
    card("turn-pr", "needs_you", "hide-main"),
    card("turn-plain", "needs_you", "hide-main"),
    card("work-pr", "working", "hide-main"),
    card("work-plain", "working", "hide-main"),
    card("rest-pr", "resting", "hide-main"),
    card("rest-plain", "resting", "hide-main"),
  ];
  const base = snapshot(agents, cards);
  const { container, sent } = await render(base, agents);

  const chip = () => container.querySelector<HTMLButtonElement>("[data-task-pr-filter]")!;
  // The PR mark and its count on the chip, its name the accessible name.
  expect(chip().textContent).toBe("3");
  expect(chip().getAttribute("aria-label")).toBe("PR 있는 것 3");
  expect(chip().getAttribute("aria-pressed")).toBe("false");
  expect(rows(container)).toEqual(["turn-pr", "turn-plain", "work-pr", "work-plain"]);

  // Pressing dispatches task_pr_only_set: true
  await act(async () => chip().click());
  expect(sent.at(-1)).toEqual({ schema_version: 2, kind: "task_pr_only_set", payload: { only_prs: true } });

  // Snapshot arrives with task_pr_only: true (the same state a reload restores)
  await act(async () => useShellStore.setState({ rest: { ...base, ui_state: { ...base.ui_state!, task_pr_only: true } } }));
  expect(chip().getAttribute("aria-pressed")).toBe("true");
  expect(heads(container)).toEqual(["내 차례1", "작업 중1"]);
  expect(rows(container)).toEqual(["turn-pr", "work-pr"]);
  // 쉬는 중 fold keeps only its PR row too
  expect(container.querySelector('[data-task-fold="rest"]')?.textContent).toContain("쉬는 중 1");
  await act(async () => container.querySelector<HTMLButtonElement>('[data-task-fold="rest"] > button')!.click());
  expect(rows(container)).toEqual(["turn-pr", "work-pr", "rest-pr"]);

  // Pressing again clears the filter
  await act(async () => chip().click());
  expect(sent.at(-1)).toEqual({ schema_version: 2, kind: "task_pr_only_set", payload: { only_prs: false } });
});

// @vitest-environment jsdom
import { act, Profiler } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { TOAST_INFO_MS } from "./components/ui/toast";
import { TooltipProvider } from "./components/ui/tooltip";
import { initializeInterfaceI18n } from "./i18n/instance";
import { RELATION_ANSWER_TIMEOUT_MS } from "./lineage";
import { PaneAskMark } from "./PaneAskRow";
import { PaneHeadChildren, PaneHeaderBand, PaneOpenAsksMark, PanePrChip, PaneRecordButton } from "./PaneHeaderBand";
import type { AgentRow, PaneBand, PaneHeader, PaneFocusRequest, SessionPull, SnapshotRest, Workspace } from "./snapshot";
import { localDeviceId } from "./snapshot";
import { LOCAL } from "../test/legacyAgentRow";
import { legacyAgentRow } from "../test/legacyAgentRow";
import { sessionPull } from "../test/sessionPull";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import type { DispatchFn } from "./ws";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
const savedShell = useShellStore.getState();
const savedUi = useUiStore.getState();
const savedScrollIntoView = Element.prototype.scrollIntoView;
afterEach(() => {
  useShellStore.setState(savedShell, true);
  useUiStore.setState(savedUi, true);
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  Element.prototype.scrollIntoView = savedScrollIntoView;
  document.body.innerHTML = "";
});

const header: PaneHeader = { working: false, notice: null, band: { kind: "raised", reason: null, since_unix_ms: null, action: {pane_id: "child", label: "자식 검증"}, more: 0,
  raised: { verb: "approval", what: "하위 검증 권한이 필요합니다", raised_pane_id: "child", origin_title: "자식 검증", pane_id: "child", title: "자식 검증", agent_kind: "codex", open_pane_id: "child", since_unix_ms: null, path: ["부모", "자식 검증"], checkout: "feature" } }, progress: null };

async function mount(value = header, agents: AgentRow[] = [], options: { rest?: SnapshotRest; paneId?: string } = {}) {
  vi.useFakeTimers();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  Element.prototype.scrollIntoView = () => {};
  initializeInterfaceI18n("en");
  useUiStore.setState({relation: null});
  const given = options.rest ?? {status: {pane_focus_request: null}} as SnapshotRest;
  // The core names the sibling cap on every snapshot's navigator.
  const rest = {...given, navigator: {siblings_shown: 5, ...given.navigator}} as SnapshotRest;
  // The core names every row's machine; a fixture row that names none is this one's.
  for (const agent of agents) if (agent.device_id === LOCAL) agent.device_id = localDeviceId(rest);
  useShellStore.setState({agents, rest});
  const events: Parameters<DispatchFn>[0][] = [];
  const actions = createActions(event => {events.push(event); return true;});
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><header><PaneHeadChildren paneId={options.paneId ?? "parent"} actions={actions}/></header><PaneHeaderBand paneId={options.paneId ?? "parent"} header={value} actions={actions}/></TooltipProvider>));
  const answer = async (outcome: PaneFocusRequest) => {
    await act(async () => useShellStore.setState({rest: {...useShellStore.getState().rest!, status: {pane_focus_request: outcome}} as SnapshotRest}));
  };
  return {container, actions, events, answer, unmount: async () => { await act(async () => root.unmount()); }};
}

it("keeps a move's pending state in the source band and says its refusal in the corner", async () => {
  const {container, actions, events, answer, unmount} = await mount();
  try {
    const button = () => container.querySelector<HTMLButtonElement>("[data-pane-band-open]")!;
    const corner = () => useUiStore.getState().notices.map(({text, retryFocus}) => ({text, retry: retryFocus !== undefined}));
    useUiStore.setState({notices: []});
    await act(async () => button().click());
    expect(events).toHaveLength(1);
    const first = useUiStore.getState().relation!;
    expect(button().disabled).toBe(true);
    expect(container.querySelector('[role="status"]')?.textContent).toContain("자식 검증");
    await act(async () => actions.followRelation("parent", "child", "자식 검증"));
    expect(events).toHaveLength(1);
    await answer({request_id: "older", target_pane_id: "child", phase: "failed", message: "Old refusal", retryable: true});
    expect(button().disabled).toBe(true);
    expect(corner()).toEqual([]);
    await answer({request_id: first.requestId, target_pane_id: "child", phase: "failed", message: "Herdr refused this move", retryable: true});
    // The band goes back to its ask and its Open; the refusal is said once, in the corner.
    expect(container.querySelector('[role="alert"]')).toBeNull();
    expect(container.querySelector("[data-pane-band-navigation]")).toBeNull();
    expect(button().disabled).toBe(false);
    expect(button().textContent).toBe("Open");
    expect(corner()).toEqual([{text: "Herdr refused this move", retry: true}]);
    await act(async () => button().click());
    expect(events).toHaveLength(2);
    expect(corner()).toEqual([]);
    const second = useUiStore.getState().relation!;
    expect(second.requestId).not.toBe(first.requestId);
    await answer({request_id: first.requestId, target_pane_id: "child", phase: "succeeded", message: null, retryable: false});
    expect(button().disabled).toBe(true);
    await answer({request_id: second.requestId, target_pane_id: "child", phase: "failed", message: "Child no longer exists", retryable: false});
    expect(button().disabled).toBe(false);
    expect(corner()).toEqual([{text: "Child no longer exists", retry: false}]);
  } finally { await unmount(); }
});

// Approved B2 fixture: five direct children, one of each state; the question
// belongs to the parent until the core explicitly raises it to the operator.
function childrenFixture(): AgentRow[] {
  const seed = legacyAgentRow({ id: "parent", pane_id: "parent", identity_label: "Parent", agent_kind: "claude", mark: "going", group: "working", status_code: "working", detail: null, changed_at_unix_ms: null, emphasized: false, unread: false, demand: "none", activity: "working" });
  const children = ["working", "result", "idle", "unknown", "question"].map((id, index) => ({
    ...seed, id, pane_id: id, identity_label: `Child ${id}`,
    mark: id === "unknown" ? "unknown" as const : id === "idle" || id === "question" ? "quiet" as const : seed.mark,
    status_code: id === "unknown" ? "unknown" as const : id === "question" ? "question" as const : id === "result" ? "done" as const : id === "idle" ? "idle" as const : seed.status_code,
    activity: id === "unknown" ? "unknown" : id === "result" || id === "idle" ? "stopped" : seed.activity, demand: id === "question" ? "question" : "none",
    lineage_parent_pane_id: "parent", lineage_child_pane_ids: [],
    state: { ...seed.state, tree_rank: id === "question" ? 0 : index + 1, line: id === "question" ? { text: "Should these changes share a PR?", mode: "quiet" as const, tone: { kind: "subtle" as const, read: false } } : null },
  }));
  return [{ ...seed, lineage_child_pane_ids: [...children.map((child) => child.pane_id), "closed"], direct_child_counts: { error: 0, approval: 0, question: 1, working: 1, done: 1 } }, ...children];
}

// PRD B1-B2: the resting row names no child; the tree button shows the first
// child's mark in tree order and how many children there are, and keeps its full counts.
it("puts the tree and the first child's mark first while keeping state counts accessible", async () => {
  const agents = childrenFixture().map((row) => row.pane_id === "result" ? { ...row, mark: "done" as const } : row.pane_id === "idle" ? { ...row, mark: "quiet" as const } : row);
  const { container, unmount } = await mount({ working: true, notice: null, band: null, progress: null }, agents);
  try {
    const row = container.querySelector('[data-pane-header-band="children"]')!;
    const trigger = row.querySelector<HTMLButtonElement>("[data-pane-tree]")!;
    expect(trigger.getAttribute("aria-label")).toBe("Child agents 5 · Child requests: 1 · Working: 1 · Reported results: 1 · Unknown state: 1 · Resting: 1");
    expect([...trigger.querySelectorAll("[data-pane-tree-mark]")].map((mark) => [mark.getAttribute("data-pane-tree-mark"), mark.getAttribute("data-mark")])).toEqual([["question", "quiet"]]);
    expect(trigger.textContent).toBe("5");
    expect(row.firstElementChild?.firstElementChild).toBe(trigger);
    // An ordinary child's question is its parent's to answer: no raised count.
    expect(trigger.querySelector('[data-mark="turn"]')).toBeNull();
    expect(row.querySelectorAll("[data-pane-child-name]")).toHaveLength(0);
  } finally { await unmount(); }
});

it("opens a child from the tree popover", async () => {
  const { container, events, unmount } = await mount({ working: false, notice: null, band: null, progress: null }, childrenFixture());
  try {
    await act(async () => container.querySelector<HTMLButtonElement>("[data-pane-tree]")!.click());
    await act(async () => document.querySelector<HTMLButtonElement>('[data-agent-child="working"]')!.click());
    expect(useUiStore.getState().relation).toMatchObject({ sourcePaneId: "parent", targetPaneId: "working" });
    expect(events).toHaveLength(1);
  } finally { await unmount(); }
});

it("puts the pane's own approval after the tree and keeps raised counts in its name", async () => {
  const agents = childrenFixture();
  agents[0]!.descendant_mark = { kind: "raised", count: 2 };
  const { container, unmount } = await mount({ working: false, notice: null, band: { ...header.band!, kind: "approval", reason: "Run the verification command", raised: undefined, action: null, more: 1 }, progress: null }, agents);
  try {
    const row = container.querySelector('[data-pane-header-band="approval"]')!;
    const tree = row.querySelector("[data-pane-tree=parent]")!;
    expect(tree.compareDocumentPosition(row.querySelector("[data-pane-ask-lead]")!) & Node.DOCUMENT_POSITION_FOLLOWING, "the tree stands before the ask").toBeTruthy();
    expect(row.querySelector("[data-pane-ask-lead]")?.textContent).toBe("Approval");
    expect(row.querySelector("[data-pane-band-who]")).toBeNull();
    expect(row.querySelector("[data-pane-child-names]")).toBeNull();
    const trigger = row.querySelector<HTMLButtonElement>("[data-pane-tree]")!;
    expect(trigger.textContent).toBe("5");
    expect(trigger.getAttribute("aria-label")).toContain("Descendant requests needing you: 2");
    expect(row.textContent).toContain("Run the verification command");
    expect(container.querySelector("[data-pane-band-more]")).toBeNull();
  } finally { await unmount(); }
});

it("shows only the core-owned progress when no request waits, with or without children", async () => {
  const progress = "검증 로그를 확인하고 있어요";
  const withChildren = await mount({ working: true, notice: null, band: null, progress }, childrenFixture());
  try {
    const row = withChildren.container.querySelector('[data-pane-header-band="progress"]')!;
    expect(row.firstElementChild?.firstElementChild?.getAttribute("data-pane-tree")).toBe("parent");
    expect(row.querySelector('[data-pane-own-progress]')?.textContent).toBe(progress);
    expect(row.textContent).not.toContain("Child question");
  } finally { await withChildren.unmount(); }
  const solo = await mount({ working: true, notice: null, band: null, progress }, [], { paneId: "solo" });
  try {
    expect(solo.container.querySelector('[data-pane-tree]')).toBeNull();
    expect(solo.container.querySelector('[data-pane-own-progress]')?.textContent).toBe(progress);
  } finally { await solo.unmount(); }
});

it("never counts a core unknown child as resting or a result when the wire omits the unknown count", async () => {
  const [parent, ...all] = childrenFixture();
  const child = all.find((row) => row.pane_id === "unknown")!;
  const { container, unmount } = await mount({ working: false, notice: null, band: null, progress: null }, [{ ...parent!, lineage_child_pane_ids: [child.pane_id], direct_child_counts: { error: 0, approval: 0, question: 0, working: 0, done: 0 } }, child]);
  try {
    expect(container.querySelector("[data-pane-tree]")?.getAttribute("aria-label")).toBe("Child agents 1 · Unknown state: 1");
    // With no child to draw a mark for, the face keeps the number.
    expect(container.querySelector("[data-pane-tree]")?.textContent).toBe("1");
  } finally { await unmount(); }
});

it("skips a child of unknown state and marks the next known one", async () => {
  const rank: Record<string, number> = { unknown: 0, working: 1, question: 2 };
  const agents = childrenFixture().map((row) => row.pane_id in rank ? { ...row, state: { ...row.state, tree_rank: rank[row.pane_id]! } } : row);
  const { container, unmount } = await mount({ working: false, notice: null, band: null, progress: null }, agents);
  try {
    const trigger = container.querySelector<HTMLButtonElement>("[data-pane-tree]")!;
    expect([...trigger.querySelectorAll("[data-pane-tree-mark]")].map((mark) => mark.getAttribute("data-pane-tree-mark"))).toEqual(["working"]);
    expect(trigger.textContent).toBe("5");
  } finally { await unmount(); }
});

it("says the parent waits on its working children after the request, in the sidebar's words", async () => {
  const { container, unmount } = await mount({ working: false, notice: null, band: null, request: { text: "Find the missing requests", images: 0 }, waiting_on_children: 2, progress: null }, childrenFixture());
  try {
    const row = container.querySelector('[data-pane-header-band="waiting"]')!;
    expect(row.querySelector('[data-pane-turn-part="request"]')?.firstElementChild?.getAttribute("data-pane-tree")).toBe("parent");
    expect(row.querySelector("[data-pane-turn-request-text]")?.textContent).toBe("Find the missing requests");
    expect(row.querySelector("[data-pane-children-wait]")?.textContent).toBe("Waiting on 2 children");
    expect(row.querySelector("[data-pane-own-progress]")).toBeNull();
    // A core that sends no background count (one that predates it) leaves only those words out.
    expect(row.querySelector("[data-pane-background-wait]")).toBeNull();
    expect(row.textContent).toBe("5Find the missing requests→Waiting on 2 children");
  } finally { await unmount(); }
});

it("says the background tasks an ended turn left after its other words, with the core's count", async () => {
  const finished = await mount({ working: false, notice: null, band: null, request: { text: "Set up the practice folder", images: 0 }, finished: true, progress: "Put the plan in plan.md", waiting_on_background: 2 }, [], { paneId: "solo" });
  try {
    const row = finished.container.querySelector('[data-pane-header-band="finished"]')!;
    expect(row.querySelector('[data-pane-turn-part="answer"]')?.textContent).toBe("→DonePut the plan in plan.md·Waiting on 2 background tasks");
    expect(row.querySelector("[data-pane-background-wait]")?.textContent).toBe("Waiting on 2 background tasks");
  } finally { await finished.unmount(); }
  // A turn waiting on its background tasks alone still says its request and them.
  const alone = await mount({ working: false, notice: null, band: null, request: { text: "Run the build", images: 0 }, waiting_on_background: 1, progress: null }, [], { paneId: "solo" });
  try {
    const row = alone.container.querySelector('[data-pane-header-band="waiting"]')!;
    expect(row.textContent).toBe("Run the build→Waiting on 1 background task");
  } finally { await alone.unmount(); }
});

// A narrow pane cuts every part of the row where it overflows (agent-panes.md): the background words shrink and cut by the
// same rule as the waiting words beside them, in one line and in two. jsdom draws no layout;
// the widths themselves were measured in a browser (pull request 3256).
it("cuts the background words by the waiting words' own rule in one line and in two", async () => {
  const rest = (mode: "one_line" | "two_lines") => ({ status: { pane_focus_request: null }, ui_state: { pane_turn_row_mode: mode } }) as SnapshotRest;
  for (const mode of ["one_line", "two_lines"] as const) {
    const { container, unmount } = await mount({ working: false, notice: null, band: null, request: { text: "Set up the practice folder", images: 0 }, waiting_on_children: 1, waiting_on_background: 1, progress: null }, childrenFixture(), { rest: rest(mode) });
    try {
      const waiting = container.querySelector<HTMLElement>("[data-pane-children-wait]")!;
      const background = container.querySelector<HTMLElement>("[data-pane-background-wait]")!;
      expect(background.className, mode).toBe(waiting.className);
      expect(background.classList.contains("truncate") && background.classList.contains("min-w-0") && !background.classList.contains("shrink-0"), mode).toBe(true);
    } finally { await unmount(); }
  }
});

it("draws each child's logo after its status mark in the tree popover", async () => {
  const agents = childrenFixture().map((row) => row.pane_id === "working" ? { ...row, agent_kind: "codex" } : row);
  const { container, unmount } = await mount({ working: false, notice: null, band: null, progress: null }, agents);
  try {
    await act(async () => container.querySelector<HTMLButtonElement>("[data-pane-tree]")!.click());
    const child = document.querySelector('[data-agent-child="working"]')!;
    const mark = child.querySelector("[data-mark]")!;
    const logo = child.querySelector("[data-agent-mark]")!;
    expect(logo.getAttribute("data-agent-mark")).toBe("codex");
    expect(mark.compareDocumentPosition(logo) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  } finally { await unmount(); }
});

it("draws nothing over a working pane once its last live child leaves", async () => {
  const agents = childrenFixture();
  const { container, unmount } = await mount({ working: true, notice: null, band: null, progress: null }, agents);
  try {
    await act(async () => useShellStore.setState({ agents: [{ ...agents[0]!, lineage_child_pane_ids: [] }] }));
    expect(container.querySelector("[data-pane-tree]")).toBeNull();
    // Nothing follows the head: its status mark alone says the agent works.
    expect(container.querySelector("header")!.nextElementSibling).toBeNull();
  } finally { await unmount(); }
});

it("opens a nested parent's raised branch using only root-owned asks within that subtree", async () => {
  const [seed] = childrenFixture();
  const leafAsk = { ...header.band!.raised!, raised_pane_id: "leaf", pane_id: "leaf", open_pane_id: "leaf", what: "Allow this nested verification" };
  const agents = [
    { ...seed!, id: "root", pane_id: "root", lineage_child_pane_ids: ["parent", "outside"], raised: [leafAsk, { ...leafAsk, raised_pane_id: "outside", pane_id: "outside", open_pane_id: "outside", what: "Unrelated branch request" }] },
    { ...seed!, lineage_parent_pane_id: "root", lineage_path_pane_ids: ["root", "parent"], lineage_child_pane_ids: ["grand"], raised: [], descendant_mark: { kind: "raised" as const, count: 1 } },
    { ...seed!, id: "grand", pane_id: "grand", lineage_parent_pane_id: "parent", lineage_path_pane_ids: ["root", "parent", "grand"], lineage_child_pane_ids: ["leaf"] },
    { ...seed!, id: "leaf", pane_id: "leaf", lineage_parent_pane_id: "grand", lineage_path_pane_ids: ["root", "parent", "grand", "leaf"], lineage_child_pane_ids: [] },
    { ...seed!, id: "outside", pane_id: "outside", lineage_parent_pane_id: "root", lineage_path_pane_ids: ["root", "outside"], lineage_child_pane_ids: [] },
  ];
  const { container, unmount } = await mount({ working: false, notice: null, band: null, progress: null }, agents);
  try {
    await act(async () => container.querySelector<HTMLButtonElement>("[data-pane-tree]")!.click());
    const popup = document.querySelector('[data-agent-tree="parent"]')!;
    expect(popup.querySelector('[data-agent-child="grand"]')).not.toBeNull();
    expect(popup.querySelector('[data-agent-child="leaf"]')?.textContent).toContain("Allow this nested verification");
    expect(popup.textContent).not.toContain("Unrelated branch request");
    await act(async () => popup.querySelector<HTMLButtonElement>('[data-tree-ask-open="leaf"]')!.click());
    expect(useUiStore.getState().relation).toMatchObject({ sourcePaneId: "parent", targetPaneId: "leaf" });
  } finally { await unmount(); }
});

it.each(["parent", "child", "descendant"] as const)("preserves topology but replaces stale child states when the %s device disconnects", async (scope) => {
  const agents = childrenFixture();
  agents[0]!.descendant_mark = { kind: "raised", count: 2 };
  if (scope === "descendant") agents.push({ ...agents[1]!, id: "deep", pane_id: "deep", device_id: "mini", lineage_parent_pane_id: "working", lineage_path_pane_ids: ["parent", "working", "deep"], lineage_child_pane_ids: [] });
  else agents[scope === "parent" ? 0 : 1]!.device_id = "mini";
  const rest = { status: { pane_focus_request: null, remote: [{ target_id: "mini", state: "unreachable", message: "ssh: connect to host mini port 22: Connection refused" }] } } as unknown as SnapshotRest;
  const { container, unmount } = await mount({ working: false, notice: null, band: null, progress: null }, agents, { rest });
  try {
    const trigger = container.querySelector<HTMLButtonElement>("[data-pane-tree]")!;
    expect(trigger.getAttribute("aria-label")).toBe("Child agents 5 · Hide cannot reach mini");
    // A disconnected device's children draw no mark (status-marks B16).
    expect(trigger.querySelector("[data-mark]")).toBeNull();
    expect(container.querySelector("[data-pane-child-count]")).toBeNull();
    expect(container.querySelector('[data-pane-child-connection]')?.textContent).toBe("Hide cannot reach mini");
    await act(async () => trigger.click());
    expect(document.querySelector('[data-agent-tree="parent"]')).not.toBeNull();
    if (scope === "child") {
      const child = document.querySelector('[data-agent-child="working"]')!;
      // Its line names the device and says it is disconnected (status-marks B16).
      expect(child.getAttribute("aria-label")).toContain("mini disconnected");
      expect(child.getAttribute("aria-label")).not.toContain("Working");
    }
  } finally { await unmount(); }
});

it("keeps the child connection reason visible beside the parent's own progress", async () => {
  const agents = childrenFixture();
  agents[1]!.device_id = "mini";
  const rest = { status: { pane_focus_request: null, remote: [{ target_id: "mini", state: "unreachable", message: "ssh: connect to host mini port 22: Connection refused" }] } } as unknown as SnapshotRest;
  const { container, unmount } = await mount({ working: true, notice: null, band: null, progress: "Checking my changes" }, agents, { rest });
  try {
    expect(container.querySelector('[data-pane-own-progress]')?.textContent).toBe("Checking my changes");
    expect(container.querySelector('[data-pane-child-connection]')?.textContent).toBe("Hide cannot reach mini");
  } finally { await unmount(); }
});

it("keeps online raised requests accessible when another descendant's device is unavailable", async () => {
  const agents = childrenFixture();
  const ask = { ...header.band!.raised!, raised_pane_id: "online-ask", pane_id: "online-ask", open_pane_id: "online-ask", what: "Allow the online nested check" };
  agents[0]!.descendant_mark = { kind: "raised", count: 1 };
  agents[0]!.raised = [ask];
  agents[1]!.lineage_child_pane_ids = ["online-ask"];
  agents.find((row) => row.pane_id === "question")!.device_id = "mini";
  agents.push({ ...agents[1]!, id: "online-ask", pane_id: "online-ask", lineage_parent_pane_id: "working", lineage_path_pane_ids: ["parent", "working", "online-ask"], lineage_child_pane_ids: [] });
  const rest = { status: { pane_focus_request: null, remote: [{ target_id: "mini", state: "unreachable", message: "ssh: connect to host mini port 22: Connection refused" }] } } as unknown as SnapshotRest;
  const { container, unmount } = await mount({ working: false, notice: null, band: { ...header.band!, kind: "approval", raised: undefined, action: null, more: 1 }, progress: null }, agents, { rest });
  try {
    const trigger = container.querySelector<HTMLButtonElement>("[data-pane-tree]")!;
    expect(trigger.getAttribute("aria-label")).not.toContain("Descendant requests needing you");
    expect(container.querySelector("[data-pane-band-more]")).toBeNull();
    await act(async () => trigger.click());
    const popup = document.querySelector('[data-agent-tree="parent"]')!;
    expect(popup.getAttribute("data-agent-tree-mode")).toBe("raised");
    expect(popup.querySelector('[data-agent-child="online-ask"]')?.textContent).toContain("Allow the online nested check");
    expect(popup.querySelector<HTMLButtonElement>('[data-tree-ask-open="online-ask"]')!.disabled).toBe(false);
  } finally { await unmount(); }
});

// The tree draws a waiting child's 대기 line and dims an unknown child (status-marks B16, B29).
it("draws a waiting child's line in the child tree and its name, and dims an unknown child", async () => {
  const agents = childrenFixture();
  const working = agents.find((row) => row.pane_id === "working")!;
  Object.assign(working, { status_code: "waiting", wait: "checks", activity: "stopped", state: { ...working.state, line: { text: "", mode: "waiting", tone: { kind: "subtle", read: false }, pull_request: 58 } } });
  const { container, unmount } = await mount({ working: false, notice: null, band: null, progress: null }, agents);
  try {
    await act(async () => container.querySelector<HTMLButtonElement>("[data-pane-tree]")!.click());
    const popup = document.querySelector('[data-agent-tree="parent"]')!;
    const waiting = popup.querySelector('[data-agent-child="working"]')!;
    expect(waiting.querySelector('[data-tree-line="waiting"]')?.textContent).toBe("Waiting on CI · PR #58");
    // The line stands in for the status word, so the name says it once.
    expect(waiting.getAttribute("aria-label")).toBe("Child working, Claude Code, Waiting on CI · PR #58");
    const unknown = popup.querySelector('[data-agent-child="unknown"]')!;
    expect(unknown.querySelector('[data-tree-line="kept"]')?.textContent).toBe("Status unknown");
    expect(unknown.className).toContain("opacity-(--opacity-dimmed)");
    expect(waiting.className).not.toContain("opacity-(--opacity-dimmed)");
  } finally { await unmount(); }
});

// A sleeping child remains accessible in the tree after inline names leave the header.
it("names a sleeping child and its state in the tree", async () => {
  const [parent, ...all] = childrenFixture();
  const child = all.find((row) => row.pane_id === "idle")!;
  const sleeping = { ...child, mark: "asleep" as const, status_code: "sleeping" as const, state: { ...child.state, line: { text: "Split the parser", mode: "kept" as const, tone: { kind: "subtle" as const, read: true } } } };
  const { container, unmount } = await mount({ working: false, notice: null, band: null, progress: null }, [{ ...parent!, lineage_child_pane_ids: [sleeping.pane_id], direct_child_counts: { error: 0, approval: 0, question: 0, working: 0, done: 0 } }, sleeping]);
  try {
    expect(container.querySelector('[data-pane-child-name="idle"]')).toBeNull();
    await act(async () => container.querySelector<HTMLButtonElement>("[data-pane-tree]")!.click());
    const name = document.querySelector('[data-agent-child="idle"]')!;
    expect(name.getAttribute("aria-label")).toContain("Sleeping");
  } finally { await unmount(); }
});

it("ends a move with no core answer in time as a retryable failure in the corner", async () => {
  const {container, unmount} = await mount();
  try {
    useUiStore.setState({notices: []});
    await act(async () => container.querySelector<HTMLButtonElement>("[data-pane-band-open]")!.click());
    await act(async () => vi.advanceTimersByTime(RELATION_ANSWER_TIMEOUT_MS));
    expect(useUiStore.getState().notices.map(({text, retryFocus}) => ({text, retry: retryFocus !== undefined}))).toEqual([{text: "자식 검증 did not open: Hide did not answer in time.", retry: true}]);
    expect(container.querySelector("[data-pane-band-navigation]")).toBeNull();
    expect(container.querySelector<HTMLButtonElement>("[data-pane-band-open]")!.disabled).toBe(false);
  } finally { await unmount(); }
});

it("leads a raised ask with its word, then the child and what it asks, naming their relation to assistive technology", async () => {
  const {container, unmount} = await mount();
  try {
    const band = container.querySelector("[data-pane-header-band=raised]")!;
    const who = band.querySelector("[data-pane-band-who]")!;
    expect(who.getAttribute("data-pane-band-who")).toBe("child");
    expect(who.textContent).toBe("자식 검증");
    expect(band.querySelector("[data-pane-ask-lead]")?.textContent).toBe("Approval");
    expect(band.querySelector("[data-pane-ask-text]")?.textContent).toBe("하위 검증 권한이 필요합니다");
    expect(band.querySelector("[data-pane-ask-open]")?.getAttribute("aria-label")).toBe("Approval: 자식 검증 (child): 하위 검증 권한이 필요합니다");
    expect(band.querySelector("[data-pane-ask-away]"), "a raised ask ends with its answer").toBeNull();
    expect(band.querySelector("[data-pane-band-more]")).toBeNull();
  } finally { await unmount(); }
});

it("names the raised descendant while a draft opens its holder", async () => {
  const raised = { ...header.band!.raised!, verb: "draft" as const, what: null, raised_pane_id: "leaf", origin_title: "Leaf", pane_id: "middle", title: "Middle", open_pane_id: "middle", path: ["Root", "Middle"] };
  const {container, unmount} = await mount({ ...header, band: { ...header.band!, action: { pane_id: "middle", label: "Middle" }, raised } }, [], {paneId: "root"});
  try {
    const band = container.querySelector("[data-pane-header-band=raised]")!;
    expect(band.querySelector("[data-pane-band-who=leaf]")?.textContent).toBe("Leaf");
    expect(band.querySelector("[data-pane-ask-open]")?.getAttribute("aria-label")).toContain("Leaf (descendant)");
    expect(band.textContent).toContain("My draft keeps the question from going through");
    await act(async () => container.querySelector<HTMLButtonElement>("[data-pane-band-open]")!.click());
    expect(useUiStore.getState().relation).toMatchObject({ sourcePaneId: "root", targetPaneId: "middle" });
  } finally { await unmount(); }
});

it("marks a nested raised agent as a descendant", async () => {
  const raised = { ...header.band!.raised!, raised_pane_id: "leaf", origin_title: "Leaf", pane_id: "leaf", title: "Leaf", open_pane_id: "leaf", path: ["Root", "Middle", "Leaf"] };
  const {container, unmount} = await mount({ ...header, band: { ...header.band!, action: { pane_id: "leaf", label: "Leaf" }, raised } }, [], {paneId: "root"});
  try {
    expect(container.querySelector("[data-pane-ask-open]")?.getAttribute("aria-label")).toContain("Leaf (descendant)");
  } finally { await unmount(); }
});

// B8: a raised descendant on a device that is not connected cannot be opened, and the band says why.
it("blocks Open on a raised descendant whose device is not connected and says why", async () => {
  const pane = "remote:mini:pane:w1:p2";
  const band = header.band!;
  const {container, unmount} = await mount({ ...header, band: { ...band, action: {pane_id: pane, label: "자식 검증"}, raised: { ...band.raised!, raised_pane_id: pane, pane_id: pane, open_pane_id: pane, open_device_id: "mini" } } });
  try {
    await act(async () => useShellStore.setState({rest: {...useShellStore.getState().rest!, status: {pane_focus_request: null, remote: [{target_id: "mini", state: "unreachable", message: "ssh: connect to host mini port 22: Connection refused"}]}} as unknown as SnapshotRest}));
    expect(container.querySelector<HTMLButtonElement>("[data-pane-band-open]")!.disabled).toBe(true);
    expect(container.querySelector("[data-pane-band-unreachable]")?.textContent).toBe("Hide cannot reach mini");
  } finally { await unmount(); }
});

it("opens the card of the displayed repository even when another project has the same PR number", async () => {
  const {actions, events, unmount} = await mount();
  const url = "https://github.com/acme/other/pull/7";
  try {
    await act(async () => useShellStore.setState({rest: {navigator: {siblings_shown: 5, focused_device_id: "local", devices: [{id: "local", kind: "local"}], workspaces: [
      {id: "here", device_id: "local", pull_requests: [{number: 7, url: "https://github.com/acme/here/pull/7", reference: {repository: {host: "github", authority: "github.com", path: "acme/here"}, number: 7, key: "github:github.com/acme/here#7", label: "#7", url: "https://github.com/acme/here/pull/7", checks_url: "", files_url: ""}}], checkouts: []},
      {id: "other", device_id: "local", pull_requests: [{number: 7, url, reference: {repository: {host: "github", authority: "github.com", path: "acme/other"}, number: 7, key: "github:github.com/acme/other#7", label: "#7", url: "https://github.com/acme/other/pull/7", checks_url: "", files_url: ""}}], checkouts: []},
    ] as unknown as Workspace[]}} as SnapshotRest}));
    await act(async () => actions.openSessionPullRequest({workspace_id: "here", number: 7, url, reference: {repository: {host: "github", authority: "github.com", path: "acme/other"}, number: 7, key: "github:github.com/acme/other#7", label: "#7", url: "https://github.com/acme/other/pull/7", checks_url: "", files_url: ""}}));
    // One event opens the card; the fixture has no Workspace in front, so the core opens the PR's (PRD sidebar-task-lens B17).
    expect(events.filter((event) => event.kind === "pr_open")).toEqual([{schema_version: 2, kind: "pr_open", payload: {workspace_id: "other", pr_number: 7, open_workspace: true, at: "owner"}}]);
    const open = vi.spyOn(window, "open").mockReturnValue(null);
    actions.openSessionPullRequest({workspace_id: "here", number: 7, url: "https://github.com/acme/absent/pull/7", reference: {repository: {host: "github", authority: "github.com", path: "acme/absent"}, number: 7, key: "github:github.com/acme/absent#7", label: "#7", url: "https://github.com/acme/absent/pull/7", checks_url: "", files_url: ""}});
    expect(open).toHaveBeenCalledWith("https://github.com/acme/absent/pull/7", "_blank", "noopener,noreferrer");
  } finally { await unmount(); }
});

// The pane header draws the 태스크 row's PR mark from the same core list: a
// parent's holds its descendants' pull requests, ended ones included.
function pullRow(pane: string, pulls: SessionPull[], children: string[] = []): AgentRow {
  return { ...legacyAgentRow({ pane_id: pane, identity_label: `${pane} 세션`, lineage_child_pane_ids: children }), pulls: pulls.length ? { pulls } : null };
}

async function mountChip(paneId: string, agents: AgentRow[]) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  initializeInterfaceI18n("en");
  for (const agent of agents) if (agent.device_id === LOCAL) agent.device_id = "";
  useShellStore.setState({ agents, rest: { status: { pane_focus_request: null } } as SnapshotRest });
  const actions = createActions(() => true);
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><PanePrChip paneId={paneId} actions={actions} /></TooltipProvider>));
  return { container, unmount: async () => { await act(async () => root.unmount()); } };
}

it("shows a pane's list as its 태스크 row does: a parent's holds its descendants', a childless pane's its own", async () => {
  const made = sessionPull(1073, "pending", { own: false, holders: ["child 세션"] });
  const parent = pullRow("parent", [made], ["child"]);
  const child = pullRow("child", [{ ...made, own: true, holders: [] }]);
  const { container, unmount } = await mountChip("parent", [parent, child]);
  try {
    const mark = container.querySelector<HTMLButtonElement>("[data-agent-pr=parent]")!;
    // One PR in the list is that PR's number; the digits-only form is a count of several.
    expect(mark.textContent).toBe("#" + "1073");
    expect(mark.getAttribute("aria-label")).toBe("#" + "1073 CI running or review pending");
  } finally { await unmount(); }
  const own = await mountChip("child", [parent, child]);
  try {
    expect(own.container.querySelector("[data-agent-pr=child]")?.textContent).toBe("#" + "1073");
  } finally { await own.unmount(); }
  // Several PRs are one mark: how many are still open, in the worst open
  // state's colour; the name still counts each state, the merged one too. The
  // child that made them has ended; the parent's list keeps them.
  const several = await mountChip("parent", [pullRow("parent", [sessionPull(1074, "mergeable", { own: false }), sessionPull(1073, "merged", { own: false })])]);
  try {
    const mark = several.container.querySelector<HTMLButtonElement>("[data-agent-pr=parent]")!;
    expect([mark.querySelector("[data-pr-count]")?.getAttribute("data-pr-count"), mark.textContent]).toEqual(["mergeable", "1"]);
    expect(mark.getAttribute("aria-label")).toBe("PR 2 · Mergeable 1 · Merged 1");
  } finally { await several.unmount(); }
  const none = await mountChip("parent", [pullRow("parent", [])]);
  try {
    expect(none.container.querySelector("[data-agent-pr]")).toBeNull();
  } finally { await none.unmount(); }
});

it("leaves a header alone when a snapshot section it does not draw moves, and redraws it when its own agents or device do", async () => {
  const agents = childrenFixture();
  vi.useFakeTimers();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  initializeInterfaceI18n("en");
  const rest = { navigator: { siblings_shown: 5, devices: [{ id: "local", kind: "local" }], workspaces: [] }, ui_state: { theme: "dark" }, status: { pane_focus_request: null, remote: [] } } as unknown as SnapshotRest;
  useShellStore.setState({ agents, rest });
  const draws: Record<string, number> = { shell: 0, parent: 0 };
  const container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  const actions = createActions(() => true);
  const plain: PaneHeader = { working: false, notice: null, band: null, progress: null };
  await act(async () => root.render(<TooltipProvider>
    {["shell", "parent"].map((id) => <Profiler key={id} id={id} onRender={() => { draws[id] = (draws[id] ?? 0) + 1; }}><PaneHeaderBand paneId={id} header={plain} actions={actions} /></Profiler>)}
  </TooltipProvider>));
  try {
    expect(container.querySelector('[data-pane-tree="parent"]')).not.toBeNull();
    const settled = { ...draws };
    await act(async () => useShellStore.setState({ rest: { ...useShellStore.getState().rest!, ui_state: { theme: "light" } } as SnapshotRest }));
    await act(async () => useShellStore.setState({ rest: { ...useShellStore.getState().rest!, navigator: { ...useShellStore.getState().rest!.navigator, workspaces: [] } } as unknown as SnapshotRest }));
    expect(draws).toEqual(settled);
    // The device a parent's totals depend on moves: the parent redraws, a plain pane does not.
    await act(async () => useShellStore.setState({ rest: { ...useShellStore.getState().rest!, status: { pane_focus_request: null, remote: [{ target_id: "mini", state: "unreachable", message: "ssh: connect to host mini port 22: Connection refused" }] } } as unknown as SnapshotRest }));
    expect(draws.parent).toBeGreaterThan(settled.parent!);
    expect(draws.shell).toBe(settled.shell);
    // An agent row moves: every header that selects the agents is asked again.
    const before = draws.parent!;
    await act(async () => useShellStore.setState({ agents: agents.map((row) => row.pane_id === "parent" ? { ...row, lineage_child_pane_ids: row.lineage_child_pane_ids!.slice(0, 2) } : row) }));
    expect(draws.parent).toBeGreaterThan(before);
  } finally { await act(async () => root.unmount()); }
});

// PRD overview-device-tasks B22: the record button still names the agent the
// way the plain head does; only what a press does is added.
it("names the pane's title and agent product on its record button", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  initializeInterfaceI18n("en");
  const agent = legacyAgentRow({ id: "a", pane_id: "pane-1", identity_label: "Fix the login", agent_kind: "claude", session_id: "s-1", device_id: "local" });
  useShellStore.setState({ agents: [agent], rest: { status: { pane_focus_request: null } } as SnapshotRest });
  const actions = createActions(() => true);
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><PaneRecordButton paneId="pane-1" title="Fix the login" product="Claude Code" actions={actions} plain={<span data-plain="true" />}>Fix the login</PaneRecordButton></TooltipProvider>));
  try {
    const button = container.querySelector<HTMLButtonElement>("[data-pane-record]")!;
    const name = button.getAttribute("aria-label") ?? "";
    expect(name).toContain("Fix the login");
    expect(name).toContain("Claude Code");
    expect(container.querySelector("[data-plain]")).toBeNull();
  } finally { await act(async () => root.unmount()); }
});

// A device's rows reach the page without a device on them; the record button
// must still name the device the pane runs on, since the core keeps that
// session's ledger row under the device id and not under its own node id. A
// dialed device and a node (a machine whose own panes appear as
// `remote:<node id>:pane:...` in a window whose core runs elsewhere) are both
// such devices.
it.each([["hq3mini", "a dialed device"], ["b06a260a-6c14-5287-9caf-672044350d94", "a node"]])("opens the session record of a pane on %s (%s) under that device, not under the core's node", async (target) => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  initializeInterfaceI18n("en");
  const core = "14ad0319-60d7-5a7c-ae5a-f71550dc8a60";
  const pane = `remote:${target}:pane:w1:p4`;
  // The core names the row's device on the row itself.
  const agent = legacyAgentRow({ id: "a", pane_id: pane, device_id: target, device_pane_id: "w1:p4", identity_label: "Fix the login", agent_kind: "claude", session_id: "s-1" });
  useShellStore.getState().applyFrame({ type: "snapshot", payload: { revision: 1, rest: {
    navigator: { siblings_shown: 5, devices: [{ id: core, kind: "local" }, { id: target, kind: "remote" }] },
    status: { pane_focus_request: null, remote: [{ target_id: target, state: "connected", message: null, session: { agents: [agent] } }] },
  } as unknown as SnapshotRest } });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><PaneRecordButton paneId={pane} title="Fix the login" product="Claude Code" actions={createActions(() => true)} plain={<span />}>Fix the login</PaneRecordButton></TooltipProvider>));
  try {
    // No workspace is in front here, so the press shows the record in the Overview of the session's device.
    await act(async () => container.querySelector<HTMLButtonElement>("[data-pane-record]")!.click());
    const { deviceId, panel } = useUiStore.getState().overview;
    expect(deviceId).toBe(target);
    expect(panel).toEqual({ kind: "record", session: { device_id: target, agent: "claude", session_id: "s-1" } });
  } finally { await act(async () => root.unmount()); }
});

it("says a waiting pane's mark words on its record button, the words its tab and row say", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  initializeInterfaceI18n("en");
  const agent = legacyAgentRow({ id: "a", pane_id: "pane-1", identity_label: "PR 올리고 CI 확인", agent_kind: "claude", session_id: "s-1", device_id: "local", mark: "waiting", wait: "checks" });
  useShellStore.setState({ agents: [agent], rest: { status: { pane_focus_request: null } } as SnapshotRest });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><PaneRecordButton paneId="pane-1" title="PR 올리고 CI 확인" product="Claude Code" actions={createActions(() => true)} plain={<span />}>PR 올리고 CI 확인</PaneRecordButton></TooltipProvider>));
  try {
    expect(container.querySelector("[data-pane-record]")?.getAttribute("aria-label")).toBe("PR 올리고 CI 확인, Claude Code, In progress · Waiting on CI, View session record");
  } finally { await act(async () => root.unmount()); }
});

// Every ask leads with its word in the question colour and says what is asked in the text colour; work left is no ask,
// so it stays a quiet turn with no question colour on it.
it("leads each ask with its own word, and draws work left as a turn", async () => {
  const own = (kind: PaneBand["kind"], reason: string | null): PaneHeader => ({ working: false, notice: null, band: { kind, reason, since_unix_ms: null, action: null, more: 0 }, progress: null });
  const cases: [PaneHeader, string, string][] = [
    [own("approval", null), "Approval", "Stopped at a permission request"],
    [own("answer", "Deploy to staging first?"), "To check", "Deploy to staging first?"],
    [own("blocked", "gh login expired"), "Blocked", "gh login expired"],
  ];
  for (const [value, word, text] of cases) {
    const { container, unmount } = await mount(value, [], { paneId: "solo" });
    try {
      const row = container.querySelector(`[data-pane-header-band="${value.band!.kind}"]`)!;
      expect([row.querySelector("[data-pane-ask-lead]")?.textContent, row.querySelector("[data-pane-ask-text]")?.textContent]).toEqual([word, text]);
      expect(row.querySelector("[data-pane-ask-lead]")!.className).toContain("text-open-ask");
      expect(row.querySelector("[data-pane-band-open], [data-pane-ask-away]"), "none of these is a question Hide kept").toBeNull();
    } finally { await unmount(); }
  }
  const { container, unmount } = await mount(own("stopped", "Three tests left"), [], { paneId: "solo" });
  try {
    const row = container.querySelector('[data-pane-header-band="stopped"]')!;
    expect(row.textContent).toBe("UnfinishedThree tests left");
    expect(row.querySelector("[data-pane-ask-lead], .text-open-ask")).toBeNull();
  } finally { await unmount(); }
});

it("draws no second row for a pane with nothing waiting and no children", async () => {
  const { container, unmount } = await mount({ working: false, notice: null, band: null, progress: null }, [], { paneId: "solo" });
  try {
    expect(container.querySelector("[data-pane-header-band]")).toBeNull();
  } finally { await unmount(); }
});

// PRD pane-last-request B1, B10, B11: the second row leads with the turn's
// request, `<request> → <answer>` with no word before it, while the core says it shows the
// turn; a request with no words counts its images.
it("leads the row with the turn's request before its progress, work left or result", async () => {
  const request = { text: "Proceed as proposed + check unclear states", images: 0 };
  const left: PaneBand = { kind: "stopped", reason: "Three tests left", since_unix_ms: null, action: null, more: 0 };
  const cases: [PaneHeader, string, string][] = [
    [{ working: false, notice: null, band: left, request, progress: null }, "stopped", "Proceed as proposed + check unclear states→UnfinishedThree tests left"],
    [{ working: true, notice: null, band: null, progress: "Reading the status model", request }, "progress", "Proceed as proposed + check unclear states→Reading the status model"],
    [{ working: true, notice: null, band: null, request, progress: null }, "request", "Proceed as proposed + check unclear states"],
    [{ working: false, notice: null, band: null, progress: "Remote reads every 3 s, PR merged", finished: true, request }, "finished", "Proceed as proposed + check unclear states→DoneRemote reads every 3 s, PR merged"],
    [{ working: false, notice: null, band: null, finished: true, request: { text: null, images: 2 }, progress: null }, "finished", "2 images→Done"],
  ];
  for (const [value, kind, text] of cases) {
    const { container, unmount } = await mount(value, [], { paneId: "solo" });
    try {
      const row = container.querySelector(`[data-pane-header-band="${kind}"]`)!;
      expect(row.textContent).toBe(text);
      // A working turn with nothing beyond its request draws the request
      // alone; every other turn has the request and the answer as its parts.
      expect([...row.querySelectorAll("[data-pane-turn-part]")].map((part) => part.getAttribute("data-pane-turn-part"))).toEqual(kind === "request" ? ["request"] : ["request", "answer"]);
      expect(row.querySelector("[data-pane-turn-request]")?.getAttribute("aria-label")).toBe(`Request: ${text.split("→")[0]}`);
      // One line, the default, cuts each part: nothing wraps over the terminal.
      expect(row.classList.contains("flex-wrap")).toBe(false);
      expect(row.querySelector('[data-pane-turn-part="request"]')!.classList.contains("max-w-2/5")).toBe(kind !== "request");
    } finally { await unmount(); }
  }
});

function turnAgent(): AgentRow {
  return legacyAgentRow({
    id: "a", pane_id: "solo", identity_label: "Unread-state marks", agent_kind: "claude", session_id: "s-1", device_id: "local",
    request: {
      verb: "answer", verb_since_unix_ms: 0, line: "Bundle questions 1-3 into one PR?", end: "question",
      request: { text: "ok do that. it should stay unread i think?\nalso check for other unclear states\nand a third line", cut: false, images: 0, at_unix_ms: 1, sender: { kind: "operator" } },
      request_summary: "Proceed as proposed + check unclear states",
      recent_turns: [
        { request: "Proposal for the white ring after finishing", end: "done", line: "Two options drafted", at_unix_ms: 2 },
        { request: "Why unread states stick", end: null, line: null, at_unix_ms: 1 },
      ],
      later_by: { kind: "named", name: "lead" },
      pull_requests: [],
    },
  } as Partial<AgentRow>);
}

// PRD pane-last-request B6-B9: a press or focus on the request opens the turn
// card under it, the pointer passing over opens nothing, and Esc closes the
// card and stops there.
it("opens the turn card from the request on a press, not on hover, until Esc", async () => {
  const value: PaneHeader = { working: false, notice: null, band: { kind: "stopped", reason: "Three tests left", since_unix_ms: null, action: null, more: 0 }, request: { text: "Proceed as proposed + check unclear states", images: 0 }, progress: null };
  const { container, unmount } = await mount(value, [turnAgent()], { paneId: "solo", rest: { status: { pane_focus_request: null }, terminal: { headers: { solo: value } } } as SnapshotRest });
  const card = () => document.querySelector<HTMLElement>("[data-pane-turn-card=solo]");
  const button = () => container.querySelector<HTMLButtonElement>("[data-pane-turn-request=solo]")!;
  try {
    expect(card()).toBeNull();
    await act(async () => { button().dispatchEvent(new MouseEvent("pointerover", { bubbles: true })); vi.advanceTimersByTime(1_000); });
    expect(card(), "the pointer passing over opens nothing").toBeNull();
    await act(async () => button().click());
    expect(button().hasAttribute("aria-pressed")).toBe(false);
    expect(button().getAttribute("aria-expanded")).toBe("true");
    expect(card()?.querySelector("[data-turn-card-summary]")?.textContent).toBe("Proceed as proposed + check unclear states");
    expect(card()?.querySelector("[data-turn-card-original]")?.textContent).toContain("ok do that.");
    expect(card()?.querySelector("[data-turn-card-later]")?.textContent).toBe("Next request from lead");
    expect(card()?.querySelector("[data-turn-card-response]")?.textContent).toBe("UnfinishedThree tests left");
    expect(card()?.querySelector("[data-turn-card-sender]")?.textContent).toBe("Me");
    // The rail reads in time order, so the older of the two turns before comes first.
    expect([...card()!.querySelectorAll("[data-turn-card-earlier-item]")].map((item) => [...item.querySelectorAll("p")].map((line) => line.textContent))).toEqual([
      ["Why unread states stick"],
      ["Proposal for the white ring after finishing", "Done · Two options drafted"],
    ]);
    expect(card()?.querySelector("[data-turn-card-record]")?.textContent).toBe("Open record");
    await act(async () => { button().dispatchEvent(new MouseEvent("pointerout", { bubbles: true, relatedTarget: document.body })); vi.advanceTimersByTime(200); });
    expect(card(), "an opened card stays when the pointer leaves").not.toBeNull();
    await act(async () => button().click());
    expect(card(), "a second press closes it").toBeNull();
    await act(async () => button().click());
    await act(async () => document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })));
    expect(card()).toBeNull();
    await act(async () => button().focus());
    expect(card()).not.toBeNull();
    await act(async () => button().blur());
    expect(card()).toBeNull();
  } finally { await unmount(); }
});

// The whole row is one trigger behind its words, the keyboard's one stop,
// while a control in it keeps its own press and opens nothing.
it("makes the whole row one trigger behind its words, its own controls keeping their press", async () => {
  const value: PaneHeader = { ...header, request: { text: "Review the child's work", images: 0 } };
  const { container, events, unmount } = await mount(value, [{ ...turnAgent(), pane_id: "parent" }], { rest: { status: { pane_focus_request: null }, terminal: { headers: { parent: value } } } as SnapshotRest });
  try {
    const row = container.querySelector<HTMLElement>("[data-pane-header-band=raised]")!;
    const trigger = row.querySelector<HTMLButtonElement>("[data-pane-ask-open=parent]")!;
    expect(trigger.textContent, "the words lie over it, not in it").toBe("");
    await act(async () => row.querySelector<HTMLButtonElement>("[data-pane-band-open=parent]")!.click());
    expect(events, "Open sends its move").toHaveLength(1);
    expect(document.querySelector("[data-pane-ask-sheet=parent]"), "Open moves to the child and opens no sheet").toBeNull();
    await act(async () => trigger.click());
    const sheet = document.querySelector("[data-pane-ask-sheet=parent]")!;
    expect(sheet.querySelector('[data-pane-ask-line="band"]')?.textContent).toContain("자식 검증 (child)하위 검증 권한이 필요합니다");
    expect(sheet.querySelector("[data-pane-ask-request]")?.textContent).toBe("Review the child's work");
  } finally { await unmount(); }
});

/** An agent whose turn ended on two questions Hide keeps, asked at one moment, as the core sends its row and its pane's header. */
function askingAgent(): { agent: AgentRow; value: PaneHeader } {
  const agent = turnAgent();
  agent.device_id = "";
  agent.open_asks = { session: { device_id: "local", agent: "claude", session_id: "s1" }, items: [{ id: "m1", text: "Which cards should go?", at_unix_ms: 2_500 }, { id: "m2", text: "Custom viewer now or later?", at_unix_ms: 2_500 }] };
  return { agent, value: { working: false, notice: null, band: { kind: "answer", reason: "Which cards should go?", since_unix_ms: 2_500, action: null, more: 0 }, request: { text: "Rework the overview", images: 0 }, progress: null } };
}

// docs/ui-behavior/agent-panes.md, A pane that asks: `×` puts a question away through the core, the next takes its
// place, and the last one stays on the row struck through with Undo until the time of a notice is up.
it("puts a question away from the row, shows the next, and offers the last one back for a while", async () => {
  vi.useFakeTimers();
  const { agent, value } = askingAgent();
  const rest = (header: PaneHeader) => ({ status: { pane_focus_request: null }, terminal: { headers: { solo: header } } }) as SnapshotRest;
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  initializeInterfaceI18n("en");
  const events: Parameters<DispatchFn>[0][] = [];
  const actions = createActions((event) => { events.push(event); return true; });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  // What the core sends once `kept` questions are left: the oldest leads the row, none leaves no ask.
  const draw = async (kept: string[]) => {
    const items = agent.open_asks!.items.filter((ask) => kept.includes(ask.id));
    const header: PaneHeader = { ...value, band: items[0] ? { ...value.band!, reason: items[0].text } : null, ...(items[0] ? {} : { request: undefined }) };
    await act(async () => {
      useShellStore.setState({ agents: [{ ...agent, open_asks: items.length ? { ...agent.open_asks!, items } : undefined }], rest: rest(header) });
      root.render(<TooltipProvider><PaneHeaderBand paneId="solo" header={header} actions={actions} /></TooltipProvider>);
    });
  };
  const row = () => container.querySelector("[data-pane-header-band]");
  const said = () => [row()?.querySelector("[data-pane-ask-lead]")?.textContent, row()?.querySelector("[data-pane-ask-text]")?.textContent];
  const press = (selector: string) => act(async () => row()!.querySelector<HTMLButtonElement>(selector)!.click());
  const sent = () => events.map((event) => { const { id, status } = event.payload as { id: string; status: string }; return [event.kind, id, status]; });
  try {
    await draw(["m1", "m2"]);
    expect(said()).toEqual(["To check 2", "Which cards should go?"]);
    await press("[data-pane-ask-away]");
    expect(said(), "the next one stands before the core has answered").toEqual(["To check", "Custom viewer now or later?"]);
    await draw(["m2"]);
    await press("[data-pane-ask-open]");
    const listed = [...document.querySelectorAll<HTMLElement>("[data-pane-ask-sheet=solo] [data-pane-ask-line]")];
    expect(listed.map((line) => [line.dataset.paneAskLine, line.dataset.away]), "put away, it keeps its place among questions asked at one moment").toEqual([["m1", "true"], ["m2", undefined]]);
    await act(async () => document.querySelector<HTMLButtonElement>("[data-pane-ask-fold]")!.click());
    await press("[data-pane-ask-away]");
    await draw([]);
    expect(said(), "nothing asks, and the last one can still come back").toEqual(["To check", "Custom viewer now or later?"]);
    await press("[data-pane-ask-undo]");
    expect(sent()).toEqual([["session_missed_status", "m1", "dismissed"], ["session_missed_status", "m2", "dismissed"], ["session_missed_status", "m2", "open"]]);
    await draw(["m2"]);
    expect(row()?.querySelector("[data-pane-ask-undo]")).toBeNull();
    await press("[data-pane-ask-away]");
    await draw([]);
    await act(async () => { vi.advanceTimersByTime(TOAST_INFO_MS); });
    expect(row(), "its time up, the row goes").toBeNull();
  } finally {
    await act(async () => root.unmount());
  }
});

it("opens every question whole over the row, puts one away and brings it back there, and folds", async () => {
  const { agent, value } = askingAgent();
  const { container, events, unmount } = await mount(value, [agent], { paneId: "solo", rest: { status: { pane_focus_request: null }, terminal: { headers: { solo: value } } } as SnapshotRest });
  const sheet = () => document.querySelector<HTMLElement>("[data-pane-ask-sheet=solo]");
  const line = (id: string) => sheet()!.querySelector<HTMLElement>(`[data-pane-ask-line=${id}]`)!;
  try {
    await act(async () => container.querySelector<HTMLButtonElement>("[data-pane-ask-open=solo]")!.click());
    // The band's question is one of the kept ones, so it is listed once.
    expect([...sheet()!.querySelectorAll("[data-pane-ask-line] p")].map((words) => words.textContent)).toEqual(["Which cards should go?", "Custom viewer now or later?"]);
    expect(sheet()!.querySelector("[data-pane-ask-request]")?.textContent).toBe("Rework the overview");
    await act(async () => line("m1").querySelector<HTMLButtonElement>("[data-pane-ask-away]")!.click());
    expect(line("m1").dataset.away).toBe("true");
    await act(async () => line("m1").querySelector<HTMLButtonElement>("[data-pane-ask-undo]")!.click());
    expect(line("m1").dataset.away).toBeUndefined();
    expect(events.map((event) => (event.payload as { status: string }).status)).toEqual(["dismissed", "open"]);
    await act(async () => sheet()!.querySelector<HTMLButtonElement>("[data-pane-ask-fold]")!.click());
    expect(sheet()).toBeNull();
  } finally { await unmount(); }
});

// The card's answer that stands for now says what a waiting agent waits for,
// in the sidebar's words, and `Waiting` alone with no proven cause; a turn
// before keeps its own end, whose cause was never kept.
it("says what a waiting turn waits for on the card, in the sidebar's words", async () => {
  const value: PaneHeader = { working: false, notice: null, band: null, request: { text: "Find the missing requests", images: 0 }, progress: null };
  const waiting = (wait: AgentRow["wait"]): AgentRow => {
    const agent = turnAgent();
    agent.wait = wait;
    agent.request = { ...agent.request!, end: "waiting", line: "Two reviewers still checking", later_by: null, recent_turns: [{ request: "Older ask", end: "waiting", line: null, at_unix_ms: 1 }], answer: { offset: 3, end: "waiting", line: "Handed review to two children", whole: false, at_unix_ms: 2 } };
    return agent;
  };
  for (const [wait, word] of [["children", "Waiting on children"], ["checks", "Waiting on CI"], [undefined, "Waiting"]] as const) {
    const { container, unmount } = await mount(value, [waiting(wait)], { paneId: "solo", rest: { status: { pane_focus_request: null }, terminal: { headers: { solo: value } } } as SnapshotRest });
    try {
      await act(async () => container.querySelector<HTMLButtonElement>("[data-pane-turn-request=solo]")!.click());
      const card = document.querySelector<HTMLElement>("[data-pane-turn-card=solo]")!;
      expect(card.querySelector("[data-turn-card-answer] p")?.textContent?.startsWith(word)).toBe(true);
      expect(card.querySelector("[data-turn-card-answer] p")?.textContent?.startsWith(`${word} `)).toBe(false);
      expect(card.querySelector("[data-turn-card-response]"), "the answer stands for now, so no second line repeats it").toBeNull();
      expect(card.querySelector("[data-turn-card-earlier-item]")?.textContent).toBe("Older askWaiting");
    } finally { await unmount(); }
  }
});

// docs/UI_BEHAVIOR.md, Pane turn row mode: the questions still waiting end
// the pane's second row's turn as words, `· 확인할 것 N` (`To check N`), whose press
// opens the turn card that lists them; with nothing else on the row the oldest
// question's words follow them; the head draws them only while the row is off,
// and a pane with none draws nothing in either place.
it("counts a pane's waiting questions as the tail of its second row, on the head only when the row is off, and draws nothing without them", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  Element.prototype.scrollIntoView = () => {};
  initializeInterfaceI18n("en");
  const agent = turnAgent();
  agent.device_id = "";
  agent.open_asks = { session: { device_id: "local", agent: "claude", session_id: "s1" }, items: [{ id: "m1", text: "Decide the closed tab defect", at_unix_ms: 2_500 }, { id: "m2", text: "Merge now or wait for CI", at_unix_ms: 2_600 }] };
  const quiet = legacyAgentRow({ id: "q", pane_id: "quiet", identity_label: "Quiet", agent_kind: "claude", device_id: "" });
  useShellStore.setState({ agents: [agent, quiet], rest: { status: { pane_focus_request: null }, terminal: { headers: { solo: { working: true, notice: null, band: null } } } } as unknown as SnapshotRest });
  const actions = createActions(() => true);
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const header = { working: true, notice: null, band: null } as PaneHeader;
  const draw = () => act(async () => root.render(<TooltipProvider><span data-head="true"><PaneOpenAsksMark paneId="solo" header={header} actions={actions} /></span><PaneHeaderBand paneId="solo" header={header} actions={actions} /><span data-quiet-head="true"><PaneOpenAsksMark paneId="quiet" header={undefined} actions={actions} /></span><span data-quiet-row="true"><PaneHeaderBand paneId="quiet" header={undefined} actions={actions} /></span></TooltipProvider>));
  await draw();
  try {
    // With the row off the head holds them and no row is drawn.
    useShellStore.setState({ rest: { ...useShellStore.getState().rest, ui_state: { pane_turn_row_mode: "off" } } as unknown as SnapshotRest });
    await draw();
    expect(container.querySelector("[data-head] [data-pane-open-asks=solo]")?.textContent).toBe("To check 2");
    expect(container.querySelector("[data-pane-header-band]")).toBeNull();
    useShellStore.setState({ rest: { ...useShellStore.getState().rest, ui_state: { pane_turn_row_mode: "one_line" } } as unknown as SnapshotRest });
    await draw();
    expect(container.querySelector("[data-head]")?.childElementCount).toBe(0);
    const mark = container.querySelector<HTMLButtonElement>('[data-pane-header-band="open_asks"] [data-pane-open-asks=solo]')!;
    expect(mark.textContent).toBe("To check 2");
    expect(container.querySelector('[data-pane-header-band="open_asks"]')?.textContent).toBe("To check 2Decide the closed tab defect");
    // Beside a request and its progress they follow the progress, and the question's own words stay in the card.
    await act(async () => root.render(<TooltipProvider><PaneHeaderBand paneId="solo" header={{ ...header, request: { text: "Proceed as proposed", images: 0 }, progress: "Reading the tab code" } as PaneHeader} actions={actions} /></TooltipProvider>));
    expect(container.querySelector('[data-pane-header-band="progress"]')?.textContent).toBe("Proceed as proposed→Reading the tab code· To check 2");
    // An ask that is none of them says they wait behind it; with the row off the question's own mark counts them all, and the count beside it is gone.
    const asking = (band: PaneBand) => ({ ...header, working: false, band }) as PaneHeader;
    await act(async () => root.render(<TooltipProvider><PaneHeaderBand paneId="solo" header={asking({ kind: "approval", reason: null, since_unix_ms: null, action: null, more: 0 })} actions={actions} /></TooltipProvider>));
    expect(container.querySelector("[data-pane-ask-behind]")?.textContent).toBe("· To check 2");
    const question = asking({ kind: "answer", reason: "Merge now or wait for CI", since_unix_ms: null, action: null, more: 0 });
    useShellStore.setState({ rest: { ...useShellStore.getState().rest, ui_state: { pane_turn_row_mode: "off" } } as unknown as SnapshotRest });
    await act(async () => root.render(<TooltipProvider><PaneAskMark paneId="solo" header={question} actions={actions} /><PaneOpenAsksMark paneId="solo" header={question} actions={actions} /></TooltipProvider>));
    expect([container.querySelector("[data-pane-ask-mark]")?.textContent, container.querySelector("[data-pane-open-asks]")]).toEqual(["To check 2", null]);
    useShellStore.setState({ rest: { ...useShellStore.getState().rest, ui_state: { pane_turn_row_mode: "one_line" } } as unknown as SnapshotRest });
    await draw();
    expect(container.querySelector("[data-quiet-head]")?.childElementCount).toBe(0);
    expect(container.querySelector("[data-quiet-row] [data-pane-header-band]")).toBeNull();
    // The row was drawn again above, so the mark is read again before the press.
    const pressed = container.querySelector<HTMLButtonElement>("[data-pane-open-asks=solo]")!;
    await act(async () => pressed.click());
    expect(pressed.getAttribute("aria-expanded")).toBe("true");
    expect(document.querySelector("[data-pane-turn-card=solo] [data-turn-card-asks]")?.querySelectorAll("[data-record-ask]")).toHaveLength(2);
  } finally {
    await act(async () => root.unmount());
    container.remove();
  }
});

// The card's later half (docs/UI_BEHAVIOR.md, the turn card): the answer to
// the request in bold over its first lines, the questions to the operator that
// still wait right under it (the session record's 나를 기다리는 것), a line per
// agent it worked with that opens into the letters in time order with the
// folded reports, and the whole answer read only when opened.
it("draws the answer, the questions still waiting and the letters since the request", async () => {
  const value: PaneHeader = { working: true, notice: null, band: null, progress: "Waiting on Windows CI", request: { text: "Can a profile exist without the default folder?", images: 0 } };
  const agent = turnAgent();
  agent.request = {
    ...agent.request!,
    later_by: { kind: "named", name: "review" },
    recent_turns: [],
    answer: { offset: 7, end: "done", line: "Yes, rarely: a profile-only machine", head: "Yes, it can happen.\nNot common though.", whole: true, at_unix_ms: 1_000 },
    letters: {
      total: 3, progress: 10,
      recent: [
        { direction: "sent", peer: { kind: "named", name: "windows-x" }, mark: "waiting_answer", line: "Reviewer FAIL forwarded", at_unix_ms: 2_000 },
        { direction: "received", peer: { kind: "named", name: "impl" }, mark: "block", line: "Plugin contract needed", at_unix_ms: 3_000 },
      ],
      letters: 13,
      peers: [
        { peer: { kind: "named", name: "impl" }, mark: "report", line: "Fixed and pushed", at_unix_ms: 3_500, blocks: 1 },
        { peer: { kind: "named", name: "windows-x" }, mark: "waiting_answer", line: "Reviewer FAIL forwarded", at_unix_ms: 2_000, started: true },
      ],
      more_peers: 2,
    },
  };
  const session = { device_id: "local", agent: "claude", session_id: "s1" };
  agent.open_asks = { session, items: [{ id: "m1", text: "Decide the closed tab defect", at_unix_ms: 2_500 }, { id: "m2", text: "Merge now or wait for CI", at_unix_ms: 2_600 }] };
  const rest = { status: { pane_focus_request: null }, terminal: { headers: { solo: value } }, turn_answer: { pane_id: "solo", offset: 7, phase: "failed", text: null } } as unknown as SnapshotRest;
  const { container, events, unmount } = await mount(value, [agent], { paneId: "solo", rest });
  const card = () => document.querySelector<HTMLElement>("[data-pane-turn-card=solo]")!;
  try {
    await act(async () => container.querySelector<HTMLButtonElement>("[data-pane-turn-request=solo]")!.click());
    expect(card().querySelector("[data-turn-card-answer-line]")?.textContent).toBe("Yes, rarely: a profile-only machine");
    expect(card().querySelector("[data-turn-card-answer-head]")?.textContent).toBe("Yes, it can happen.\nNot common though.");
    expect(card().querySelector("[data-turn-card-letters-head]")?.textContent).toBe("4 agents · 13 letters");
    // The questions still waiting sit between the answer and the letters, oldest first, under a grey head that counts them.
    const order = [...card().querySelectorAll("[data-turn-card-answer], [data-turn-card-asks], [data-turn-card-letters]")].map((part) => (part.hasAttribute("data-turn-card-asks") ? "asks" : part.hasAttribute("data-turn-card-answer") ? "answer" : "letters"));
    expect(order).toEqual(["answer", "asks", "letters"]);
    const asks = () => [...card().querySelectorAll<HTMLElement>("[data-turn-card-asks] [data-record-ask]")];
    expect(asks().map((ask) => ask.textContent?.includes("Decide the closed tab defect") || ask.textContent?.includes("Merge now or wait for CI"))).toEqual([true, true]);
    expect(card().querySelector("[data-turn-card-asks] h3")?.textContent).toBe("Waiting on you · To check 2");
    // 무시하기 puts the question away in the session's record, and the line stays to undo while the card is open.
    await act(async () => card().querySelector<HTMLButtonElement>("[data-record-ask-dismiss=m1]")!.click());
    expect(events.filter((event) => event.kind === "session_missed_status").map((event) => event.payload)).toEqual([{ session, id: "m1", status: "dismissed" }]);
    expect(card().querySelector("[data-record-ask=m1]")?.getAttribute("data-dismissed")).toBe("true");
    // A line per agent, the latest first; each named for assistive technology.
    const lines = () => [...card().querySelectorAll("[data-turn-card-peer], [data-turn-card-letter]")].map((line) => line.getAttribute("aria-label"));
    expect(lines()).toEqual([
      "impl · Report · Fixed and pushed · Blocked 1×",
      "windows-x · Awaiting reply · Reviewer FAIL forwarded",
    ]);
    expect(card().querySelector("[data-turn-card-more-peers]")?.textContent).toBe("2 more");
    // Show all opens the letters in time order in the same place, and Collapse closes them.
    const letters = () => card().querySelector<HTMLButtonElement>("[data-turn-card-letters-whole]")!;
    await act(async () => letters().click());
    expect(card().querySelector("[data-turn-card-letters-before]")?.textContent).toBe("Older items not shown: 1");
    expect(card().querySelector("[data-turn-card-progress]")?.textContent).toBe("10 progress reports folded");
    expect(lines()).toEqual([
      "Sent to windows-x · Awaiting reply · Reviewer FAIL forwarded",
      "From impl · Blocked · Plugin contract needed",
    ]);
    await act(async () => letters().click());
    expect(letters().getAttribute("data-turn-card-letters-whole")).toBe("closed");
    expect(card().querySelectorAll("[data-turn-card-peer]")).toHaveLength(2);
    // The agent still works on a later turn, so how it stands now stays its own line.
    expect(card().querySelector("[data-turn-card-response]")?.textContent).toBe("WorkingWaiting on Windows CI");
    const whole = () => card().querySelector<HTMLButtonElement>("[data-turn-card-whole]")!;
    await act(async () => whole().click());
    expect(events.filter((event) => event.kind === "turn_answer_read").map((event) => event.payload)).toEqual([{ pane_id: "solo", offset: 7 }]);
    expect(card().querySelector("[data-turn-card-answer-failed]")?.textContent).toBe("Couldn't read the whole answer");
    await act(async () => whole().click());
    expect(whole().getAttribute("data-turn-card-whole")).toBe("closed");
    expect(events.filter((event) => event.kind === "turn_answer_read")).toHaveLength(1);
  } finally { await unmount(); }
});

// PRD pane-last-request B6, B9: the keyboard reaches the card's 기록 열기
// with Tab from the focused request, the card stays open while focus is in
// it, Shift+Tab goes back, Tab past its end closes it on the request, and
// the shell's Esc (its innermost layer) closes it and returns focus without
// reopening it.
it("moves the keyboard into the turn card with Tab and back", async () => {
  const value: PaneHeader = { working: false, notice: null, band: { kind: "stopped", reason: "Three tests left", since_unix_ms: null, action: null, more: 0 }, request: { text: "Proceed as proposed + check unclear states", images: 0 }, progress: null };
  const { container, unmount } = await mount(value, [turnAgent()], { paneId: "solo", rest: { status: { pane_focus_request: null }, terminal: { headers: { solo: value } } } as SnapshotRest });
  const card = () => document.querySelector<HTMLElement>("[data-pane-turn-card=solo]");
  const button = () => container.querySelector<HTMLButtonElement>("[data-pane-turn-request=solo]")!;
  const record = () => card()?.querySelector<HTMLButtonElement>("[data-turn-card-record]") ?? null;
  const key = (target: Element, init: KeyboardEventInit) => act(async () => { target.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init })); });
  const layers = () => useUiStore.getState().escapeLayers;
  try {
    expect(layers(), "a closed card leaves Esc to the terminal").toHaveLength(0);
    await act(async () => button().focus());
    expect(card()).not.toBeNull();
    expect(layers()).toHaveLength(1);
    await key(button(), { key: "Tab" });
    expect(document.activeElement).toBe(record());
    expect(card(), "focus inside the card keeps it open").not.toBeNull();
    await key(record()!, { key: "Tab", shiftKey: true });
    expect(document.activeElement).toBe(button());
    expect(card()).not.toBeNull();
    await key(button(), { key: "Tab" });
    await key(record()!, { key: "Tab" });
    expect(card(), "Tab past the end closes the card").toBeNull();
    expect(document.activeElement).toBe(button());
    await act(async () => { button().blur(); button().focus(); });
    await key(button(), { key: "Tab" });
    expect(document.activeElement).toBe(record());
    await act(async () => layers().at(-1)!());
    expect(card()).toBeNull();
    expect(document.activeElement).toBe(button());
    expect(layers()).toHaveLength(0);
  } finally { await unmount(); }
});

// The pane title opens nothing on the pointer: the turn card opens from the
// request on the second row only, and a press still opens the session record.
it("opens no card on the record button's hover", async () => {
  vi.useFakeTimers();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  initializeInterfaceI18n("en");
  useShellStore.setState({ agents: [turnAgent()], rest: { status: { pane_focus_request: null } } as SnapshotRest });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><PaneRecordButton paneId="solo" title="Unread-state marks" product="Claude Code" actions={createActions(() => true)} plain={<span />}>Unread-state marks</PaneRecordButton></TooltipProvider>));
  try {
    const button = container.querySelector<HTMLButtonElement>("[data-pane-record]")!;
    await act(async () => { button.dispatchEvent(new MouseEvent("pointerover", { bubbles: true })); button.focus(); vi.advanceTimersByTime(1_000); });
    expect(document.querySelector("[data-pane-turn-card]")).toBeNull();
    expect(document.querySelector("[role=tooltip]")).toBeNull();
  } finally { await act(async () => root.unmount()); }
});

// The View menu's turn row mode (docs/UI_BEHAVIOR.md, Agent logo view mode):
// one line keeps the request and the answer on one row, two lines stack them,
// and off draws no row: a parent's children button and the pane's own ask
// ride its head.
it("draws one row in one line, stacks two lines and draws no row when off, keeping the children button on the head", async () => {
  const request = { text: "Proceed as proposed", images: 0 };
  const ask: PaneBand = { kind: "answer", reason: "Bundle into one PR?", since_unix_ms: null, action: null, more: 0 };
  const rest = (mode: "one_line" | "two_lines" | "off") => ({ status: { pane_focus_request: null }, ui_state: { pane_turn_row_mode: mode } }) as SnapshotRest;

  const one = await mount({ working: false, notice: null, band: ask, request, progress: null }, [], { paneId: "solo", rest: rest("one_line") });
  try {
    const row = one.container.querySelector('[data-pane-header-band="answer"]')!;
    expect(row.textContent, "the request stands in the sheet").toBe("To checkBundle into one PR?");
    expect(one.container.querySelector("header [data-pane-tree]")).toBeNull();
  } finally { await one.unmount(); }

  const two = await mount({ working: false, notice: null, band: ask, request, progress: null }, [], { paneId: "solo", rest: rest("two_lines") });
  try {
    const row = two.container.querySelector('[data-pane-header-band="answer"]')!;
    expect([...row.querySelectorAll("[data-pane-turn-part]")].map((part) => part.textContent)).toEqual(["Proceed as proposed", "To checkBundle into one PR?"]);
  } finally { await two.unmount(); }

  // A parent with no turn to show keeps one line: the children button, no empty answer under it.
  const resting = await mount({ working: false, notice: null, band: null, progress: null }, childrenFixture(), { rest: rest("two_lines") });
  try {
    const row = resting.container.querySelector('[data-pane-header-band="children"]')!;
    expect([...row.querySelectorAll("[data-pane-turn-part]")].map((part) => part.getAttribute("data-pane-turn-part"))).toEqual(["request"]);
    expect(row.querySelector("[data-pane-tree]")).not.toBeNull();
  } finally { await resting.unmount(); }

  const off = await mount({ working: true, notice: null, band: null, progress: "Reading the status model", request }, [], { paneId: "solo", rest: rest("off") });
  try {
    expect(off.container.querySelector("[data-pane-header-band]")).toBeNull();
  } finally { await off.unmount(); }

  const parent = await mount(header, childrenFixture(), { rest: rest("off") });
  try {
    expect(parent.container.querySelector("[data-pane-header-band]")).toBeNull();
    expect(parent.container.querySelector("header [data-pane-tree]")).not.toBeNull();
    expect(parent.container.querySelector("[data-pane-band-open], [data-pane-turn-request]")).toBeNull();
  } finally { await parent.unmount(); }
});

it("puts the pane's own ask on its head only while the turn row is off", async () => {
  const own: PaneHeader = { working: false, notice: null, band: { kind: "approval", reason: null, since_unix_ms: null, action: null, more: 0 }, request: { text: "Clean the build", images: 0 }, progress: null };
  const draw = async (value: PaneHeader, mode: "one_line" | "off") => {
    initializeInterfaceI18n("en");
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    useShellStore.setState({ agents: [], rest: { status: { pane_focus_request: null }, ui_state: { pane_turn_row_mode: mode } } as SnapshotRest });
    const container = document.createElement("div");
    document.body.append(container);
    const root = createRoot(container);
    await act(async () => root.render(<TooltipProvider><PaneAskMark paneId="solo" header={value} actions={createActions(() => true)} /></TooltipProvider>));
    const mark = container.querySelector("[data-pane-ask-mark]");
    await act(async () => root.unmount());
    return mark;
  };
  expect((await draw(own, "off"))?.getAttribute("aria-label")).toBe("Approval: Stopped at a permission request");
  expect(await draw(own, "one_line")).toBeNull();
  const left = await draw({ ...own, band: { ...own.band!, kind: "stopped", reason: "Three tests left" } }, "off");
  // Words alone, no box and no wait: work left in the text colour, an ask in the warning one.
  expect([left?.getAttribute("aria-label"), left?.className.includes("text-warning"), left?.className.includes("border")]).toEqual(["Unfinished: Three tests left", false, false]);
  // A raised descendant's ask stays on the children button, not the parent's head.
  expect(await draw(header, "off")).toBeNull();
});

it("says a Conductor's waiting decision on its second line, else the nodes at work, and nothing when no node runs (PRD mission-plan-visibility B9)", async () => {
  const conductor = legacyAgentRow({ pane_id: "parent", agent_kind: "claude", session_id: "s-c", device_id: "mac", identity_label: "root", group: "working", activity: "working", status_code: "working" } as Partial<AgentRow>);
  const node = (key: string, status: string) => ({ key, title: `${key} title`, kind: "change", depends_on: [], status, blocked: null, delivery: "pr", worker: null, agent_id: null, pane_id: null, machine: null, pr: null, base_pr: null, branch: null, pr_state: null, pr_url: null, stage: null, attempts: 0, line: null, change: null, review: null, criteria: [], criteria_met: 0, criteria_skipped: 0, external: null, unread: false, reopened: 0, started_at_unix_ms: null, finished_at_unix_ms: null });
  const mission = (decision: string | null, nodes = [node("api", "working"), node("ui", "working"), node("docs", "planned")]) => ({ id: "m", title: "Ship", workspace_id: "w", project: "/repo", checkout_path: "/repo", device_id: "mac", status: "running", scope: "pr", cap: 4, exempt: false, strength: null, conductor: { pane_id: "parent", name: "c", agent_kind: "claude", session: null, present: true }, nodes, merge_order: [], check: null, github: null, decision, delay: null, report: null, created_at_unix_ms: 1, started_at_unix_ms: 1, closed_at_unix_ms: null, running: 2, stale: false, github_stale: false, github_read_at_unix_ms: null });
  const rest = (decision: string | null, nodes?: ReturnType<typeof node>[]) => ({ status: { pane_focus_request: null }, missions: { items: [mission(decision, nodes)] } }) as unknown as SnapshotRest;
  const running = await mount({ working: true, notice: null, band: null, progress: "Reading the inbox" }, [conductor], { rest: rest(null) });
  try {
    const line = running.container.querySelector<HTMLElement>("[data-pane-own-progress]")!;
    expect([line.dataset.paneMissionLine, line.textContent]).toEqual(["running", "api title and 1 more"]);
  } finally { await running.unmount(); }
  // A Conductor waiting on its workers says the nodes at work once, not also its children's count.
  const waiting = await mount({ working: false, notice: null, band: null, waiting_on_children: 2, progress: null }, [conductor], { rest: rest(null) });
  try {
    expect(waiting.container.querySelector("[data-pane-children-wait]")).toBeNull();
    expect(waiting.container.querySelector("[data-pane-own-progress]")?.textContent).toBe("api title and 1 more");
  } finally { await waiting.unmount(); }
  const deciding = await mount({ working: true, notice: null, band: null, progress: "Reading the inbox" }, [conductor], { rest: rest("Which base?") });
  try {
    const line = deciding.container.querySelector<HTMLElement>("[data-pane-own-progress]")!;
    expect([line.dataset.paneMissionLine, line.textContent]).toEqual(["decision", "! Which base?"]);
    expect(line.className).toContain("text-mission-hold");
  } finally { await deciding.unmount(); }
  // The Conductor's own work left gives the place to the decision; its own question does not.
  const ownBand = (kind: PaneBand["kind"]): PaneHeader => ({ working: false, notice: null, band: { kind, reason: "Waiting for the workers", since_unix_ms: null, action: null, more: 0 }, progress: null });
  const stopped = await mount(ownBand("stopped"), [conductor], { rest: rest("Which base?") });
  try {
    expect(stopped.container.querySelector("[data-pane-header-band]")?.getAttribute("data-pane-header-band")).toBe("progress");
    expect(stopped.container.querySelector<HTMLElement>("[data-pane-own-progress]")?.textContent).toBe("! Which base?");
  } finally { await stopped.unmount(); }
  const asking = await mount(ownBand("answer"), [conductor], { rest: rest("Which base?") });
  try {
    expect(asking.container.querySelector("[data-pane-header-band]")?.getAttribute("data-pane-header-band")).toBe("answer");
    expect(asking.container.querySelector("[data-pane-own-progress]")).toBeNull();
  } finally { await asking.unmount(); }
  // No node at work: the mission line owns the place, so the agent's own progress does not stand in.
  const resting = await mount({ working: true, notice: null, band: null, progress: "Reading the inbox" }, [conductor], { rest: rest(null, [node("api", "done"), node("docs", "planned")]) });
  try {
    expect(resting.container.querySelector("[data-pane-own-progress]")).toBeNull();
    expect(resting.container.textContent).not.toContain("Reading the inbox");
  } finally { await resting.unmount(); }
});

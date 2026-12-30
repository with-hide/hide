// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { initializeInterfaceI18n } from "./i18n/instance";
import { SessionRecord, SlotSessionRecord } from "./SessionRecord";
import type { MissedWork, PrState, RecordStatus, RecordView, SessionPull, SessionRecord as RecordValue, SnapshotRest, WorkFlow, WorkOutput, WorkRequest, WorkSession } from "./snapshot";
import { sessionPull } from "../test/sessionPull";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { REFERENCE_FOLDS, sidebarScene } from "./gallery/sceneData";
import { turnOf } from "./blankRows";

const savedShell = useShellStore.getState();
const savedUi = useUiStore.getState();
afterEach(() => {
  useShellStore.setState(savedShell, true);
  useUiStore.setState(savedUi, true);
  vi.unstubAllGlobals();
  vi.useRealTimers();
  document.body.innerHTML = "";
});

const AT = 1_790_000_000_000;
const MIN = 60_000;
const SESSION: WorkSession = { device_id: "local", agent: "claude", session_id: "root" };
const CHILD: WorkSession = { device_id: "local", agent: "codex", session_id: "child" };
const request = (offset: number, text: string, patch: Partial<WorkRequest> = {}): WorkRequest => ({ offset, at_unix_ms: AT + offset * MIN, text, author: "operator", images: 0, summary: null, answers: null, letter_from: null, count: 1, goal_command: false, ...patch });
const ask = (id: string, text: string): MissedWork => ({ id, kind: "ask", text, status: "open", at_unix_ms: AT, turn_offset: 1, issue_repository: null, issue_number: null, creating: false, backlog_key: null });
const output = (number: number, state: string, source: WorkSession): WorkOutput => ({ kind: "pr", repository: "acme/app", number, title: `PR title ${number}`, url: `https://example.invalid/pull/${number}`, state, stale: false, last_read_at_unix_ms: AT, created_at_unix_ms: AT + number, source, source_name: source.session_id });
const issue = (number: number, state: "open" | "closed", source: WorkSession = SESSION): WorkOutput => ({ ...output(number, state, source), kind: "issue", title: `Issue title ${number}`, url: `https://example.invalid/issues/${number}` });
const pull = (number: number, state: PrState, extra: Partial<SessionPull> = {}) => sessionPull(number, state, { title: `PR title ${number}`, ...extra });
const flow = (id: string, name: string, at: number, requests: WorkRequest[], result: WorkFlow["result"] = null): WorkFlow => ({ id, name, at_unix_ms: at, requests, request_count: requests.filter((one) => !one.letter_from).length, result });
const status = (end: RecordStatus["end"], line: string, limited: string | null = null): RecordStatus => ({ end, line, at_unix_ms: AT + 20 * MIN, limited, settled: null });
const EMPTY = { status: null, asks: [], folded_asks: [], flows: [], omitted_requests: 0, outputs: [], pr_groups: [], children: [] };
const child: RecordValue = { project: null, repository: null, ...EMPTY, session: CHILD, title: "Child work", fallback_title: "Codex", native_title: null, manual_title: null, state: "idle", cwd: null, path: null, started_at_unix_ms: AT + 2, ended_at_unix_ms: null, status: status("done", "Report sent") };
const BASE: RecordValue = {
  project: null, repository: null, ...EMPTY,
  session: SESSION, title: "Session goal", fallback_title: "Claude", native_title: null, manual_title: null, state: "idle", cwd: null, path: null, started_at_unix_ms: AT, ended_at_unix_ms: null,
  status: status("done", "Record written"),
  flows: [
    flow("flow-1", "Board drawing", AT, [request(1, "Draw the record board", { summary: "Draw the record board" })], { kind: "turn", end: "done", line: "Board drawn", at_unix_ms: AT + 5 * MIN }),
    flow("flow-2", "Record PRD", AT + 10 * MIN, [request(10, "Write the PRD now", { summary: "Write the PRD" }), request(11, "How is it going?", { summary: "Question: how far along" })]),
  ],
  outputs: [output(1100, "review", SESSION), output(1093, "merged", CHILD)],
  pr_groups: [{ child: null, name: "Session goal", pulls: [pull(1100, "pending")] }, { child: CHILD, name: "Child work", pulls: [pull(1093, "merged", { own: false, holders: ["Child work"] })] }],
  children: [child],
};

/** The front Workspace with `session`'s record as the one card of its tab's desk, drawn while `shown`. */
const desk = (shown: boolean, session: WorkSession = SESSION) => ({
  device_id: "local", path: "/p", open: true, tool: null, tray: { tab_id: "t1", shown, count: 1 },
  layout: { root: { area: { id: "area-1", active: "card-1", displays: [{ id: "card-1", kind: "card", card: { kind: "record", session } }] } }, active_area: "area-1", display_count: 1 },
});

async function mount(record: RecordValue | null, options: { summaries?: boolean; rest?: SnapshotRest; overview?: boolean; locator?: { request_offset: number; query?: string }; folded?: boolean; frontOf?: WorkSession; target?: WorkSession } = {}) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  initializeInterfaceI18n("en");
  const rest = { navigator: { devices: [{ id: "local", kind: "local" }] }, status: { background_ai: { provider: "claude", providers: [], unavailable_reason: null, enabled: options.summaries !== false, chosen: true, agent_summary: options.summaries !== false } } } as unknown as SnapshotRest;
  const shown = options.rest ?? rest;
  useShellStore.setState({ rest: { ...shown, workspace_view: shown.workspace_view ?? desk(options.folded !== true, options.frontOf) } as SnapshotRest, sessionRecord: record ? { session: SESSION, loading: false, failure: null, record, views_omitted: 0 } : null });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const sent: { kind: string; payload: unknown }[] = [];
  const actions = createActions((event) => { sent.push(event as { kind: string; payload: unknown }); return true; });
  const showTrail = async (trail: readonly WorkSession[] = []) => {
    await act(async () => root.render(<TooltipProvider>{options.overview
      ? <SessionRecord actions={actions} target={SESSION} frame={{ kind: "overview", trail, locator: options.locator, onTrail: () => undefined, onRead: () => undefined, onLeave: () => undefined }} />
      : <SlotSessionRecord actions={actions} target={options.target ?? SESSION} />}</TooltipProvider>));
  };
  await showTrail();
  return { container, sent, showTrail, unmount: async () => { await act(async () => root.unmount()); } };
}

const text = (element: Element | null | undefined) => element?.textContent ?? "";

const flowOf = (container: Element, id: string) => container.querySelector(`[data-record-flow="${id}"]`)!;
const toggleFlow = async (container: Element, id: string) => act(async () => container.querySelector<HTMLButtonElement>(`[data-record-flow-toggle="${id}"]`)!.click());

async function expand(container: Element, id = "child") {
  await act(async () => container.querySelector<HTMLButtonElement>(`[data-record-child="${id}"] > button`)!.click());
}

it("draws no task checklist, no findings tab and no tabs at all (B2)", async () => {
  const { container, unmount } = await mount(BASE);
  try {
    expect(container.querySelector('[role="tab"], [data-record-task], [data-record-work]')).toBeNull();
    expect(text(container)).not.toMatch(/Requested work|Findings/);
    const order = ["[data-record-now]", "[data-record-flows]", "[data-record-prs]", "[data-record-delegated]"].map((selector) => container.querySelector(selector)!);
    for (let index = 1; index < order.length; index += 1) expect(order[index - 1]!.compareDocumentPosition(order[index]!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  } finally { await unmount(); }
});

it("opens the current flow and folds a past one to its result, which a click opens (B3, B13)", async () => {
  const { container, unmount } = await mount(BASE);
  try {
    const past = flowOf(container, "flow-1");
    expect(text(past.querySelector("[data-record-flow-name]"))).toBe("Board drawing");
    expect(text(past.querySelector("[data-record-flow-result]"))).toContain("Board drawn");
    expect(past.querySelector("[data-record-request]")).toBeNull();
    expect(past.querySelector("[data-record-flow-toggle]")!.getAttribute("aria-expanded")).toBe("false");
    const current = flowOf(container, "flow-2");
    expect(current.getAttribute("data-current")).toBe("true");
    expect(current.querySelectorAll("[data-record-request]")).toHaveLength(2);
    expect(current.querySelector("[data-record-flow-result]")).toBeNull();
    await toggleFlow(container, "flow-1");
    expect(past.querySelectorAll("[data-record-request]")).toHaveLength(1);
  } finally { await unmount(); }
});

it("draws a past flow's settled pull requests, a moved-on wait and a closing line, and the current flow's merge on top (fact-status B1-B5)", async () => {
  const record: RecordValue = {
    ...BASE,
    status: { ...status("waiting", "Waiting for CI"), settled: { state: "merged", numbers: [1100], at_unix_ms: AT + 30 * MIN } },
    flows: [
      flow("flow-1", "Board drawing", AT, [request(1, "Draw it")], { kind: "settled", state: "merged", numbers: [1093, 1094], at_unix_ms: AT + 9 * MIN }),
      flow("flow-2", "Interview", AT + 10 * MIN, [request(10, "Interview me")], { kind: "moved_on", line: "Pick the scope", at_unix_ms: AT + 11 * MIN }),
      flow("flow-3", "Record PRD", AT + 12 * MIN, [request(12, "Write the PRD")], { kind: "closing", line: "PRD written, 12 decisions", at_unix_ms: AT + 13 * MIN }),
      flow("flow-4", "Spike", AT + 14 * MIN, [request(14, "Try it")], { kind: "settled", state: "closed", numbers: [1095], at_unix_ms: AT + 15 * MIN }),
      flow("flow-5", "Record build", AT + 16 * MIN, [request(16, "Build it")]),
    ],
  };
  const { container, unmount } = await mount(record);
  try {
    const result = (id: string) => flowOf(container, id).querySelector("[data-record-flow-result]")!;
    expect(result("flow-1").getAttribute("data-record-flow-result")).toBe("settled");
    expect(text(result("flow-1"))).toContain("Merged");
    expect(text(result("flow-1"))).toContain("2 PRs");
    expect(result("flow-1").querySelector("time")).not.toBeNull();
    expect(text(result("flow-2"))).toBe("Moved onPick the scope");
    expect(text(result("flow-2"))).not.toContain("To check");
    expect(text(result("flow-3"))).toBe("PRD written, 12 decisions");
    expect(text(result("flow-4"))).toContain("Closed");
    expect(text(result("flow-4"))).toContain(`#${1095}`);
    const now = container.querySelector("[data-record-now]")!;
    expect(text(now)).toContain("Merged");
    expect(text(now.querySelector("[data-record-now-words]"))).toBe(`#${1100}`);
    expect(text(now)).not.toContain("Waiting for CI");
  } finally { await unmount(); }
});

it("folds the flow a new goal follows while the record stays open (B3)", async () => {
  const { container, showTrail, unmount } = await mount({ ...BASE, flows: [BASE.flows[0]!] });
  try {
    expect(flowOf(container, "flow-1").querySelectorAll("[data-record-request]")).toHaveLength(1);
    await act(async () => useShellStore.setState({ sessionRecord: { session: SESSION, loading: false, failure: null, record: BASE, views_omitted: 0 } }));
    await showTrail();
    expect(flowOf(container, "flow-1").querySelector("[data-record-request]")).toBeNull();
    expect(flowOf(container, "flow-2").querySelectorAll("[data-record-request]")).toHaveLength(2);
  } finally { await unmount(); }
});

it("draws a request as its summary and opens the words as sent in place, or cuts unsummarized words at 120 characters (B5)", async () => {
  const long = `${"긴 요청 ".repeat(40)}\n끝`;
  const record = { ...BASE, flows: [flow("flow-1", "Only", AT, [request(1, "Please write the record with every section", { summary: "Write the record" }), request(2, long)])] };
  const { container, unmount } = await mount(record);
  try {
    const summarized = container.querySelector('[data-record-request="1"]')!;
    expect(text(summarized)).toContain("Write the record");
    expect(summarized.querySelector("[data-record-request-raw]")).toBeNull();
    await act(async () => summarized.querySelector<HTMLButtonElement>("button")!.click());
    expect(text(summarized.querySelector("[data-record-request-raw]"))).toBe("Please write the record with every section");
    const raw = container.querySelector('[data-record-request="2"] button span[title]')!;
    expect(raw.getAttribute("title")!.endsWith("…")).toBe(true);
    expect([...raw.getAttribute("title")!].length).toBe(121);
    expect(raw.getAttribute("title")).not.toContain("\n");
  } finally { await unmount(); }
});

it("folds letters in a row into one line that opens to each, and leaves a lone letter as its own line (B24)", async () => {
  const record = { ...BASE, flows: [flow("flow-1", "Only", AT, [
    request(1, "Draw it", { summary: "Draw it" }),
    request(2, "🦉 report", { letter_from: "impl-a" }),
    request(3, "🦉 report", { letter_from: "impl-b" }),
    request(4, "🦉 report", { letter_from: "impl-a" }),
    request(5, "Ship it", { summary: "Ship it" }),
    request(6, "🦉 report", { letter_from: "impl-a" }),
  ])] };
  const { container, unmount } = await mount(record);
  try {
    const run = container.querySelector('[data-record-letter-run="3"]')!;
    expect(text(run)).toContain("3 letters");
    expect(text(run)).toContain("impl-a, impl-b");
    expect(run.querySelector("[data-record-request]")).toBeNull();
    await act(async () => run.querySelector<HTMLButtonElement>("button")!.click());
    expect(run.querySelectorAll("[data-record-letter]").length).toBe(3);
    expect(container.querySelector('[data-record-request="6"]')!.getAttribute("data-record-letter")).toBe("impl-a");
  } finally { await unmount(); }
});

it("marks a reply with the question it answers, a letter dim under its sender, a repeat, an image count and a /goal (B7, B15, B23-B25)", async () => {
  const record = { ...BASE, flows: [flow("flow-1", "Only", AT, [
    request(1, "1", { summary: "Plan A", answers: "Which plan" }),
    request(2, "🦉 letter from impl-a", { letter_from: "impl-a" }),
    request(3, "Rerun it", { summary: "Rerun", count: 2 }),
    request(4, "Look at this", { summary: "Check this screen", images: 2 }),
    request(5, "Ship before release", { summary: "Ship before release", goal_command: true }),
  ])] };
  const { container, unmount } = await mount(record);
  try {
    expect(text(container.querySelector('[data-record-request="1"] [data-record-answers]'))).toBe("↩ Which plan:");
    const letter = container.querySelector('[data-record-request="2"]')!;
    expect(letter.getAttribute("data-record-letter")).toBe("impl-a");
    expect(text(letter)).toContain("impl-a");
    expect(text(flowOf(container, "flow-1").querySelector("[data-record-flow-name] + span"))).not.toContain("5");
    expect(text(container.querySelector('[data-record-request="3"] [data-record-repeat]'))).toBe("×2");
    expect(text(container.querySelector('[data-record-request="4"] [data-record-images]'))).toBe("2 images");
    expect(container.querySelector('[data-record-request="5"] [data-record-goal]')).not.toBeNull();
  } finally { await unmount(); }
});

it("lists what waits on the operator, puts one away with Skip and brings it back with Undo, and draws nothing when none waits (B11, B12)", async () => {
  const { container, sent, unmount } = await mount({ ...BASE, asks: [ask("ask-1", "Approve the PRD?")] });
  try {
    expect(text(container.querySelector("[data-record-asks]"))).toContain("Approve the PRD?");
    sent.length = 0;
    await act(async () => container.querySelector<HTMLButtonElement>('[data-record-ask-dismiss="ask-1"]')!.click());
    expect(sent.map((event) => event.payload)).toEqual([{ session: SESSION, id: "ask-1", status: "dismissed" }]);
    expect(container.querySelector('[data-record-ask="ask-1"]')!.getAttribute("data-dismissed")).toBe("true");
    await act(async () => container.querySelector<HTMLButtonElement>('[data-record-ask-undo="ask-1"]')!.click());
    expect((sent.at(-1)!.payload as { status: string }).status).toBe("open");
  } finally { await unmount(); }
  // Put away here, then opened again elsewhere: once the core stops listing it and lists it again, it is open again.
  const reopened = await mount({ ...BASE, asks: [ask("ask-1", "Approve the PRD?")] });
  const listed = (asks: MissedWork[]) => act(async () => useShellStore.setState({ sessionRecord: { session: SESSION, loading: false, failure: null, record: { ...BASE, asks }, views_omitted: 0 } }));
  try {
    await act(async () => reopened.container.querySelector<HTMLButtonElement>('[data-record-ask-dismiss="ask-1"]')!.click());
    await listed([]);
    expect(reopened.container.querySelector('[data-record-ask="ask-1"]')!.getAttribute("data-dismissed")).toBe("true");
    await listed([ask("ask-1", "Approve the PRD?")]);
    expect(reopened.container.querySelector('[data-record-ask="ask-1"]')!.getAttribute("data-dismissed")).toBeNull();
  } finally { await reopened.unmount(); }
  const none = await mount(BASE);
  try { expect(none.container.querySelector("[data-record-asks]")).toBeNull(); } finally { await none.unmount(); }
});

it("keeps what Hide AI settled folded under one closed line with each reason, and one press opens it again as the operator's (status-model.md, A question still waiting)", async () => {
  const folded: MissedWork = { ...ask("ask-2", "Split the settings change into its own PR?"), status: "folded", reason: "The lead chose a separate PR" };
  const { container, sent, unmount } = await mount({ ...BASE, asks: [ask("ask-1", "Approve the PRD?")], folded_asks: [folded] });
  try {
    // Folded, not waiting: the open list neither counts nor shows it.
    expect(container.querySelector("[data-record-asks]")!.getAttribute("data-record-asks")).toBe("1");
    expect(text(container.querySelector("[data-record-asks]"))).not.toContain("Split the settings");
    const toggle = container.querySelector<HTMLButtonElement>("[data-record-folded-toggle]")!;
    expect(text(toggle)).toBe("Settled 1");
    expect(container.querySelector('[data-record-folded-ask="ask-2"]')).toBeNull();
    await act(async () => toggle.click());
    const line = container.querySelector('[data-record-folded-ask="ask-2"]')!;
    expect(text(line)).toContain("Split the settings change into its own PR?");
    expect(text(line.querySelector("[data-record-folded-reason]"))).toBe("The lead chose a separate PR");
    sent.length = 0;
    await act(async () => container.querySelector<HTMLButtonElement>('[data-record-folded-reopen="ask-2"]')!.click());
    expect(sent.map((event) => event.payload)).toEqual([{ session: SESSION, id: "ask-2", status: "open" }]);
  } finally { await unmount(); }
  const none = await mount({ ...BASE, asks: [ask("ask-1", "Approve the PRD?")] });
  try { expect(none.container.querySelector("[data-record-folded-asks]")).toBeNull(); } finally { await none.unmount(); }
});

it("shows the last real turn on top with a usage limit as a badge, and blocked when every turn hit it (B10)", async () => {
  const limited = await mount({ ...BASE, status: status("question", "Only the rehearsal is left", "Limit reached · resets 13:00") });
  try {
    const now = limited.container.querySelector("[data-record-now]")!;
    expect(now.getAttribute("data-record-now")).toBe("question");
    expect(text(now)).toContain("Only the rehearsal is left");
    expect(text(now.querySelector("[data-record-limited]"))).toBe("Limit reached · resets 13:00");
  } finally { await limited.unmount(); }
  // A limit the agent did not word still shows the badge.
  const unworded = await mount({ ...BASE, status: status("done", "Rehearsal ready", "") });
  try { expect(text(unworded.container.querySelector("[data-record-limited]"))).not.toBe(""); } finally { await unworded.unmount(); }
  const all = await mount({ ...BASE, status: status("blocked", "Usage limit", "Usage limit") });
  try { expect(all.container.querySelector("[data-record-now]")!.getAttribute("data-record-now")).toBe("blocked"); } finally { await all.unmount(); }
});

it("groups descendants' PRs under the direct child and folds merged and closed ones into one line (B18, B19)", async () => {
  const { container, unmount } = await mount(BASE);
  try {
    expect(container.querySelector('[data-record-pr-group="own"] [data-record-pr-row="1100"]')).not.toBeNull();
    // A group whose PRs are all folded draws no name line.
    expect(container.querySelector('[data-record-pr-group="child"]')).toBeNull();
    const fold = container.querySelector<HTMLButtonElement>("[data-record-settled]")!;
    expect(text(fold)).toContain("1 merged or closed");
    await act(async () => fold.click());
    const childGroup = container.querySelector('[data-record-pr-group="child"]')!;
    expect(text(childGroup)).toContain("Child work");
    expect(childGroup.querySelector('[data-record-pr-row="1093"]')).not.toBeNull();
  } finally { await unmount(); }
});

it("keeps a closed PR in the fold, dimmed, beside the merged ones (status-model, One list per session)", async () => {
  const groups = [{ child: null, name: "Session goal", pulls: [pull(1100, "pending"), pull(1099, "merged"), pull(1098, "closed")] }];
  const { container, unmount } = await mount({ ...BASE, pr_groups: groups });
  try {
    expect(container.querySelector("[data-record-prs]")!.getAttribute("data-record-prs")).toBe("3");
    const fold = container.querySelector<HTMLButtonElement>("[data-record-settled]")!;
    expect(text(fold)).toContain("2 merged or closed");
    await act(async () => fold.click());
    const rows = [...container.querySelectorAll<HTMLElement>("[data-record-pr-row]")];
    expect(rows.map((row) => [row.dataset.recordPrRow, row.dataset.prClosed ?? null])).toEqual([["1100", null], ["1099", null], ["1098", "true"]]);
    expect(rows[2]!.querySelector("[data-pr-mark]")!.className).toContain("opacity-(--opacity-dimmed)");
  } finally { await unmount(); }
});

it("lists the issues the tree made as rows that open their page, a closed one dimmed, and no line without Views or issues (B22)", async () => {
  const opened = vi.spyOn(window, "open").mockImplementation(() => null);
  const shown = await mount({ ...BASE, outputs: [...BASE.outputs, issue(41, "open"), issue(40, "closed", CHILD)] });
  try {
    const rows = [...shown.container.querySelectorAll<HTMLButtonElement>("[data-record-issue]")];
    expect(rows.map((row) => [text(row), row.dataset.issueClosed ?? null])).toEqual([["Issue title 41#41", null], ["Issue title 40#40", "true"]]);
    await act(async () => rows[0]!.click());
    expect(opened).toHaveBeenCalledWith("https://example.invalid/issues/41", "_blank", "noopener,noreferrer");
  } finally { opened.mockRestore(); await shown.unmount(); }
  // Pull requests stay in their own section.
  const none = await mount(BASE);
  try { expect(none.container.querySelector("[data-record-artifacts]")).toBeNull(); } finally { await none.unmount(); }
});

it("draws the raw request list and the PRs only with summaries off, saying so once (B28)", async () => {
  const { container, unmount } = await mount({ ...BASE, asks: [ask("ask-1", "Approve?")], outputs: [...BASE.outputs, issue(41, "open")] }, { summaries: false });
  try {
    expect(container.querySelector("[data-record-flows], [data-record-asks], [data-record-limited]")).toBeNull();
    // An issue is GitHub's fact, not Hide AI's, so it stays.
    expect(container.querySelector('[data-record-issue="41"]')).not.toBeNull();
    expect(container.querySelectorAll("[data-record-raw-requests] [data-record-request]")).toHaveLength(3);
    expect(text(container.querySelector('[data-record-request="10"]'))).toContain("Write the PRD now");
    expect(text(container).split("AI summaries off")).toHaveLength(2);
    expect(container.querySelector('[data-record-pr-row="1100"]')).not.toBeNull();
  } finally { await unmount(); }
});

it("says each child's state from its last real turn, and nothing judged with summaries off (B26)", async () => {
  const record = { ...BASE, children: [{ ...child, status: status("waiting", "Waiting for CI") }] };
  const normal = await mount(record);
  try { expect(text(normal.container.querySelector("[data-record-child-state]"))).toBe("Waiting"); } finally { await normal.unmount(); }
  const off = await mount(record, { summaries: false });
  try { expect(text(off.container.querySelector("[data-record-child-state]"))).toBe("Unavailable"); } finally { await off.unmount(); }
});

it("says a stopped child's pull requests merged once they settled after its last turn (fact-status B2)", async () => {
  const settled = { state: "merged" as const, numbers: [1541], at_unix_ms: 9_000 };
  const record = { ...BASE, children: [{ ...child, status: { ...status("waiting", "Waiting for CI"), settled } }] };
  const { container, unmount } = await mount(record);
  try { expect(text(container.querySelector("[data-record-child-state]"))).toBe("Merged"); } finally { await unmount(); }
});

it("says how many old requests the record no longer shows (B30)", async () => {
  const { container, unmount } = await mount({ ...BASE, omitted_requests: 37 });
  try { expect(text(container.querySelector("[data-record-omitted]"))).toBe("37 older requests are not shown"); } finally { await unmount(); }
});

it("opens the past flow holding a History hit and shows its words with the query marked (B32)", async () => {
  // jsdom lays nothing out, so it has no scrollIntoView.
  Element.prototype.scrollIntoView = vi.fn();
  const { container, unmount } = await mount(BASE, { overview: true, locator: { request_offset: 1, query: "board" } });
  try {
    expect(flowOf(container, "flow-1").querySelector("[data-record-flow-toggle]")!.getAttribute("aria-expanded")).toBe("true");
    const hit = container.querySelector('[data-record-request-match="true"]')!;
    expect(hit.getAttribute("data-record-request")).toBe("1");
    expect(text(hit.querySelector("[data-record-request-raw]"))).toBe("Draw the record board");
    expect(hit.querySelector("[data-record-request-raw] mark")).not.toBeNull();
  } finally {
    await unmount();
    delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
  }
});

it("asks for the record once when the desk's front card tab draws one nothing has read, as after a relaunch, and not when it is read", async () => {
  const restored = await mount(null);
  try {
    expect(restored.sent).toEqual([{ schema_version: 2, kind: "detail_open", payload: { item: { kind: "record", session: SESSION } } }]);
    expect(restored.container.querySelector("[data-record-loading]")).not.toBeNull();
  } finally { await restored.unmount(); }
  const read = await mount(BASE);
  try { expect(read.sent).toEqual([]); } finally { await read.unmount(); }
});

it("asks again when the window lands on a new core session while the desk's front card tab still draws the record", async () => {
  const restored = await mount(null);
  try {
    expect(restored.sent).toHaveLength(1);
    // The same slot, a self-contained snapshot of a core that has read nothing.
    await act(async () => useShellStore.setState({ viewGeneration: useShellStore.getState().viewGeneration + 1, sessionRecord: null }));
    expect(restored.sent).toHaveLength(2);
    await act(async () => useShellStore.setState({ sessionRecord: { session: SESSION, loading: true, failure: null, record: null, views_omitted: 0 } }));
    expect(restored.sent).toHaveLength(2);
  } finally { await restored.unmount(); }
});

it("asks for no read while its desk is folded, which would bring the desk up again (lane-desk-pair-view B14)", async () => {
  const folded = await mount(null, { folded: true });
  try { expect(folded.sent).toEqual([]); } finally { await folded.unmount(); }
  const drawn = await mount(BASE);
  try {
    // The desk button folds the desk, and the core stops the card's read with it.
    await act(async () => useShellStore.setState({ rest: { ...useShellStore.getState().rest!, workspace_view: desk(false) } as SnapshotRest, sessionRecord: { session: null, loading: false, failure: null, record: null, views_omitted: 0 } }));
    expect(drawn.sent).toEqual([]);
  } finally { await drawn.unmount(); }
});

it("expands a child in place and opens its full record only with the explicit action", async () => {
  const { container, sent, unmount } = await mount(BASE);
  try {
    sent.length = 0;
    await expand(container);
    expect(sent).toEqual([]);
    const open = Array.from(container.querySelectorAll<HTMLButtonElement>('[data-record-child-detail="child"] button')).find((node) => text(node) === "Open record")!;
    await act(async () => open.click());
    expect(sent.map((event) => event.kind)).toEqual(["detail_open"]);
    expect(sent[0]!.payload).toEqual({ item: { kind: "record", session: CHILD } });
    expect(container.querySelector("[data-record-up], [data-record-back]")).toBeNull();
  } finally { await unmount(); }
});

it("gives a PR button the last read time while GitHub cannot be read", async () => {
  const stale = pull(1100, "pending", { stale: true, last_read_at_unix_ms: AT });
  const { container, unmount } = await mount({ ...BASE, pr_groups: [{ child: null, name: "Session goal", pulls: [stale] }] });
  try {
    expect(container.querySelector("[data-record-output]")!.getAttribute("aria-label")).toContain(new Date(AT).toLocaleString());
  } finally { await unmount(); }
});

it("shows an ended session with elapsed time and no terminal button or duplicate action box", async () => {
  const { container, unmount } = await mount({ ...BASE, ended_at_unix_ms: AT });
  try {
    const now = container.querySelector("[data-record-now]")!;
    expect(now.getAttribute("data-record-now")).toBe("ended");
    expect(now.getAttribute("data-state-box")).toBeNull();
    expect(text(now)).toContain("Done");
    expect(now.querySelector("[data-record-now-button]")).toBeNull();
  } finally { await unmount(); }
});

it("holds one restore in flight and keeps a late launch failure on the record for retry", async () => {
  const { rest } = sidebarScene("reference", REFERENCE_FOLDS, AT);
  const checkout = rest.navigator!.workspaces!.find(row => row.id === "hide")!.checkouts[0]!;
  useShellStore.setState({ connection: "live", agents: [] });
  useUiStore.setState({ overviewOpen: true, focusWhenListed: null });
  const view = await mount({ ...BASE, cwd: checkout.path, path: "/fixture/conversation.jsonl" }, { rest, overview: true });
  try {
    const restore = () => view.container.querySelector<HTMLButtonElement>('[data-record-restore-button]')!;
    await act(async () => { restore().click(); restore().click(); });
    const starts = () => view.sent.filter(event => event.kind === "agent_start_in_checkout");
    expect(starts()).toHaveLength(1);
    expect(useUiStore.getState().overviewOpen).toBe(true);
    expect(restore().disabled).toBe(true);
    expect(text(restore())).toBe("Restoring…");
    const requestId = (starts()[0]!.payload as { request_id: string }).request_id;
    const operation = { id: 42, device_id: null, kind: "agent_start" as const, phase: "ready" as const, repository_root: checkout.path, branch: null, base_branch: null, path: checkout.path, pane_id: "resumed", agent_kind: "claude", failure: null, agent_phase: "starting", agent_reason: null, agent_line: null, request_id: requestId };
    await act(async () => useShellStore.setState({ rest: { ...rest, task_operation: operation } }));
    expect(restore().disabled).toBe(true);
    const failed = { ...operation, agent_phase: "failed", agent_reason: "agent_not_found", agent_line: null };
    await act(async () => useShellStore.setState({ rest: { ...rest, task_operation: failed } }));
    expect(restore().disabled).toBe(false);
    expect(text(view.container.querySelector('[role="alert"]'))).toContain("Retry");
    expect(useUiStore.getState().focusWhenListed).not.toBe("resumed");
    const retry = Array.from(view.container.querySelectorAll<HTMLButtonElement>('button')).find(button => text(button) === "Retry")!;
    await act(async () => retry.click());
    expect(starts()).toHaveLength(2);
    expect((starts()[1]!.payload as { request_id: string }).request_id).toBe(requestId);
    expect(view.container.querySelector('[role="alert"]')).toBeNull();
    expect(restore().disabled).toBe(true);
    await act(async () => useShellStore.setState({ rest: { ...rest, task_operation: failed, status: { ...rest.status, last_error: { kind: "fixture_refusal", retryable: true, occurred_at: AT, request_id: "another-request", message: "Unrelated refusal" } } } }));
    expect(restore().disabled).toBe(true);
    expect(view.container.querySelector('[role="alert"]')).toBeNull();
    await act(async () => useShellStore.setState({ rest: { ...rest, task_operation: { ...operation, agent_phase: "unknown" } } }));
    expect(restore().disabled).toBe(false);
    expect(text(restore())).toBe("Check start status");
    expect(useUiStore.getState().focusWhenListed).toBeNull();
    expect(useUiStore.getState().overviewOpen).toBe(true);
    await act(async () => restore().click());
    expect(starts()[2]!.payload).toEqual({ ...(starts()[0]!.payload as object), confirm_only: true });
    expect(restore().disabled).toBe(true);
    await act(async () => useShellStore.setState({ rest: { ...rest, task_operation: { ...operation, agent_phase: "started" } } }));
    expect(useUiStore.getState().focusWhenListed).toBe("resumed");
  } finally { await view.unmount(); }
});

it("checks the same restore after a timeout instead of launching another intent", async () => {
  const { rest } = sidebarScene("reference", REFERENCE_FOLDS, AT);
  const checkout = rest.navigator!.workspaces!.find(row => row.id === "hide")!.checkouts[0]!;
  useShellStore.setState({ connection: "live", agents: [] });
  const view = await mount({ ...BASE, cwd: checkout.path, path: "/fixture/conversation.jsonl" }, { rest });
  try {
    vi.useFakeTimers();
    const restore = () => view.container.querySelector<HTMLButtonElement>('[data-record-restore-button]')!;
    await act(async () => restore().click());
    await act(async () => vi.advanceTimersByTime(90_000));
    expect(restore().disabled).toBe(false);
    expect(text(restore())).toBe("Check start status");
    await act(async () => restore().click());
    const starts = () => view.sent.filter(event => event.kind === "agent_start_in_checkout");
    expect(starts()).toHaveLength(2);
    expect(starts()[1]!.payload).toEqual({ ...(starts()[0]!.payload as object), confirm_only: true });
    const requestId = (starts()[0]!.payload as { request_id: string }).request_id;
    await act(async () => useShellStore.setState({ rest: { ...rest, status: { ...rest.status, last_error: { kind: "agent_start.confirmation_unavailable", retryable: true, occurred_at: AT, request_id: requestId, message: "The saved receipt is unavailable" } } } }));
    expect(text(restore())).toBe("Check start status");
    expect(restore().disabled).toBe(false);
    expect(text(view.container.querySelector('[role="alert"]'))).toBe("The saved start record could not be read. Check the start status again.");
    await act(async () => restore().click());
    expect(starts()).toHaveLength(3);
    expect(starts()[2]!.payload).toEqual(starts()[1]!.payload);
  } finally { await view.unmount(); }
});

it("keeps a parent's failed restore out of a child opened in the Overview record", async () => {
  const { rest } = sidebarScene("reference", REFERENCE_FOLDS, AT);
  const checkout = rest.navigator!.workspaces!.find(row => row.id === "hide")!.checkouts[0]!;
  useShellStore.setState({ connection: "live", agents: [] });
  const view = await mount({ ...BASE, cwd: checkout.path, path: "/fixture/root.jsonl", children: [{ ...child, cwd: checkout.path, path: "/fixture/child.jsonl" }] }, { rest, overview: true });
  try {
    const restore = () => view.container.querySelector<HTMLButtonElement>('[data-record-restore-button]')!;
    await act(async () => restore().click());
    const starts = () => view.sent.filter(event => event.kind === "agent_start_in_checkout");
    const requestId = (starts()[0]!.payload as { request_id: string }).request_id;
    await act(async () => useShellStore.setState({ rest: { ...rest, status: { ...rest.status, last_error: { kind: "fixture_refusal", retryable: true, occurred_at: AT, request_id: requestId, message: "Root restore refused" } } } }));
    // A kind this build does not word is the plain "did not start"; the core's sentence is the log's.
    expect(text(view.container.querySelector('[role="alert"]'))).toContain("The agent did not start.");
    await view.showTrail([CHILD]);
    expect(view.container.querySelector('[role="alert"]')).toBeNull();
    expect(restore().disabled).toBe(false);
    await act(async () => restore().click());
    expect(starts()[1]!.payload).toMatchObject({ provider: "codex", resume_session_id: "child", resume_session_path: "/fixture/child.jsonl" });
    expect((starts()[1]!.payload as { request_id: string }).request_id).not.toBe(requestId);
  } finally { await view.unmount(); }
});

it("does not restore a removed nested checkout in its still registered parent folder", async () => {
  const { rest } = sidebarScene("reference", REFERENCE_FOLDS, AT);
  const project = rest.navigator!.workspaces!.find(row => row.id === "hide")!;
  const parent = project.checkouts[0]!;
  const removed = { ...parent, id: "removed", path: `${parent.path}/removed`, label: "Removed", exists: false };
  project.checkouts.push(removed);
  useShellStore.setState({ connection: "live", agents: [] });
  const view = await mount({ ...BASE, cwd: `${removed.path}/web`, path: "/fixture/conversation.jsonl" }, { rest });
  try {
    expect(view.container.querySelector<HTMLButtonElement>('[data-record-restore-button]')!.disabled).toBe(true);
    expect(text(view.container.querySelector('[data-record-restore-unavailable]'))).toContain("worktree was cleaned up");
    expect(text(view.container.querySelector('[data-record-checkout="removed"]'))).toContain("Removed");
  } finally { await view.unmount(); }
});

const planStep = (key: string, status: "done" | "working" | "planned", line: string | null = null) => ({ key, title: `${key} title`, depends_on: [], status, line, output: null, changed: false, change: null, waiting: false, delegate: false, evidence: null, delegation: null });
const PLAN = { pane_id: "", session: SESSION, steps: [planStep("spec", "done"), planStep("core", "working", "events land"), planStep("ship", "planned")], review: "approved" as const, ask: null, progress: { current: "core", next: "ship", done: 1, total: 3, finished: false }, created_at_unix_ms: AT, updated_at_unix_ms: AT };

/** The reference scene with pane `a1` holding the record's session, working or asking, its second row as given. */
function liveScene(state: "working" | "question" | "done", options: { plan?: boolean; header?: boolean } = {}): SnapshotRest {
  const scene = sidebarScene("reference", REFERENCE_FOLDS, AT);
  const pane = scene.agents.find((row) => row.pane_id === "a1")!;
  Object.assign(pane, {
    session_id: SESSION.session_id,
    status_code: state,
    turn: turnOf(state),
    request: { verb: "working", verb_since_unix_ms: AT, request: { text: "Write the menu PRD with before and after shots\nand the decision table", cut: false, images: 0, at_unix_ms: AT, sender: { kind: "operator" } }, request_summary: "Write the menu PRD", later_by: null, pull_requests: [] },
  });
  useShellStore.setState({ connection: "live", agents: scene.agents });
  const band = state === "question" ? { kind: "answer" as const, reason: "Hide the rare items at the end?", since_unix_ms: AT, read: false, action: null, more: 0 } : null;
  return {
    ...scene.rest,
    terminal: options.header === false ? {} : { headers: { a1: { working: state === "working", notice: null, band, progress: "Writing the decision table", request: { text: "Write the menu PRD", images: 0 } } } },
    ...(options.plan ? { plans: { items: [PLAN] } } : {}),
  } as SnapshotRest;
}

it("draws the 지금 block under the status while the pane works: the request, what it does now and its plan (D-41)", async () => {
  const { container, unmount } = await mount({ ...BASE, plan: PLAN }, { rest: liveScene("working", { plan: true }) });
  try {
    const now = container.querySelector("[data-record-now-work]")!;
    expect(now.getAttribute("data-record-now-work")).toBe("working");
    expect(container.querySelector("[data-record-now]")!.contains(now)).toBe(true);
    expect(text(now.querySelector("[data-record-now-request]"))).toContain("Write the menu PRD");
    // A running plan's step stands where the second row puts it.
    expect(text(now.querySelector("[data-record-now-doing]"))).toBe("core title · events land");
    // Delegated work is 함께 진행한 세션's to count, not the block's.
    expect(now.textContent).not.toMatch(/Delegated/);
    expect(now.querySelector("[data-record-now-plan]")!.getAttribute("data-record-now-plan")).toBe("1/3");
    // The plan is drawn once, in the block.
    expect(container.querySelector("[data-record-plan]")).toBeNull();
  } finally { await unmount(); }
});

it("says the agent's own sentence with no plan, and the question it asks while asking, once (D-41)", async () => {
  const working = await mount(BASE, { rest: liveScene("working") });
  try {
    expect(text(working.container.querySelector("[data-record-now-doing]"))).toBe("Writing the decision table");
    expect(working.container.querySelector("[data-record-now-plan]")).toBeNull();
  } finally { await working.unmount(); }
  const asking = await mount(BASE, { rest: liveScene("question") });
  try {
    const now = asking.container.querySelector("[data-record-now-work]")!;
    expect(now.getAttribute("data-record-now-work")).toBe("question");
    expect(text(now.querySelector("[data-record-now-doing]"))).toContain("Hide the rare items at the end?");
    expect(asking.container.querySelector("[data-record-now-words]")).toBeNull();
  } finally { await asking.unmount(); }
});

it("leads with the request's own first line when no row shows the turn, and draws no block once the pane neither works nor asks (D-41)", async () => {
  const quiet = await mount(BASE, { rest: liveScene("working", { header: false }) });
  try {
    expect(text(quiet.container.querySelector("[data-record-now-request]"))).toContain("Write the menu PRD");
    expect(quiet.container.querySelector("[data-record-now-doing]")).toBeNull();
  } finally { await quiet.unmount(); }
  const done = await mount({ ...BASE, plan: PLAN }, { rest: liveScene("done", { plan: true }) });
  try {
    expect(done.container.querySelector("[data-record-now-work]")).toBeNull();
    expect(done.container.querySelector("[data-record-plan]")).not.toBeNull();
  } finally { await done.unmount(); }
});

const view = (id: string, patch: Partial<RecordView> = {}): RecordView => ({ device_id: "local", checkout_path: "/fixture/checkout", display_id: id, kind: "file", label: `${id}.md`, path: `/fixture/checkout/${id}.md`, document_kind: "markdown", lines: [`# ${id}`, "first lines"], session: SESSION, ...patch });

it("draws an image as a thumbnail and every View with no picture as a compact row, then the issues, with +N for the rest (D-40)", async () => {
  const scene = sidebarScene("reference", REFERENCE_FOLDS, AT).rest;
  const rest = { ...scene, status: { ...scene.status, background_ai: { provider: "claude", providers: [], unavailable_reason: null, enabled: true, chosen: true, agent_summary: true, profile: null, profile_missing: false, device: null, model: "", fallback: [], refusal: null, usage_limit: null, memory: true, memory_notice: false, model_picked: true } } } as SnapshotRest;
  const checkout = rest.navigator!.workspaces!.find((row) => row.id === "hide")!.checkouts[0]!;
  const views = [
    view("doc", { checkout_path: checkout.path, path: `${checkout.path}/docs/doc.md`, lines: ["", "# Menu PRD", "body"] }),
    view("page", { kind: "browser", path: "", label: "Menu preview", url: "http://localhost:5173/menu", document_kind: undefined, lines: undefined }),
    view("shot", { label: "after.png", path: "/fixture/checkout/after.png", document_kind: "image", lines: undefined }),
    view("child-board", { label: "menu.excalidraw", path: "/fixture/checkout/design/menu.excalidraw", document_kind: undefined, lines: undefined, session: CHILD }),
    view("e"), view("f"),
  ];
  const record = { ...BASE, outputs: [...BASE.outputs, issue(41, "open")] };
  const { container, sent, unmount } = await mount(record, { rest });
  try {
    await act(async () => useShellStore.setState({ sessionRecord: { session: SESSION, loading: false, failure: null, record, views, views_omitted: 0 } }));
    const gallery = container.querySelector("[data-record-gallery]")!;
    expect(gallery.getAttribute("data-record-gallery")).toBe("7");
    const kinds = () => [...gallery.querySelectorAll("[data-record-view]")].map((tile) => `${tile.getAttribute("data-record-view")}:${tile.getAttribute("data-record-view-thumb")}`);
    // A page this window took no capture of is a row with its address.
    expect(kinds()).toEqual(["shot:image", "doc:row", "page:row", "child-board:row", "e:row"]);
    expect(text(gallery.querySelector('[data-record-view="doc"] [data-record-view-detail]'))).toBe("Menu PRD");
    expect(text(gallery.querySelector('[data-record-view="page"] [data-record-view-detail]'))).toBe("localhost:5173/menu");
    expect(text(gallery.querySelector('[data-record-view="child-board"] [data-record-view-detail]'))).toBe("design");
    const more = gallery.querySelector<HTMLButtonElement>("[data-record-gallery-more]")!;
    expect(more.getAttribute("data-record-gallery-more")).toBe("2");
    await act(async () => more.click());
    expect(kinds()).toHaveLength(6);
    expect(text(gallery.querySelector('[data-record-issue="41"] [data-record-view-detail]'))).toBe("#41");
    await act(async () => gallery.querySelector<HTMLButtonElement>('[data-record-view="doc"]')!.click());
    expect(sent.find((event) => event.kind === "focus_checkout")?.payload).toMatchObject({ checkout_id: checkout.id, display_id: "doc" });
  } finally { await unmount(); }
});

it("waits quietly, asking for no read, when a record card tab out of its desk's front has drawn nothing yet (PRD lane-desk-pair-view D-13)", async () => {
  const other: WorkSession = { device_id: "local", agent: "codex", session_id: "other" };
  // A record no card drew in this page yet: the kept drawings outlive a test.
  const fresh: WorkSession = { device_id: "local", agent: "claude", session_id: "never-drawn" };
  const { container, sent, unmount } = await mount(null, { frontOf: other, target: fresh });
  try {
    expect(container.querySelector("[data-record-waiting]")).not.toBeNull();
    expect(container.querySelector("[aria-busy]")).toBeNull();
    expect(sent).toEqual([]);
  } finally { await unmount(); }
});

it("keeps what a record card tab out of its desk's front drew while the core reads another, and only the front one asks to read (PRD lane-desk-pair-view D-13)", async () => {
  const { container, sent, unmount } = await mount(BASE);
  try {
    expect(container.querySelector("[data-record-content]")).not.toBeNull();
    // The desk's front card is another record, which the core reads now.
    const other: WorkSession = { device_id: "local", agent: "codex", session_id: "other" };
    await act(async () => useShellStore.setState((state) => ({
      rest: { ...state.rest!, workspace_view: desk(true, other) } as SnapshotRest,
      sessionRecord: { session: other, loading: true, failure: null, record: null, views_omitted: 0 },
    })));
    expect(container.querySelector("[data-record-loading]")).toBeNull();
    expect(text(container.querySelector("[data-record-content] h2"))).toContain("Session goal");
    expect(sent.filter((event) => event.kind === "detail_open")).toEqual([]);
  } finally { await unmount(); }
});

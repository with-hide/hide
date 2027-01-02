// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterAll, afterEach, expect, it, vi } from "vitest";
import { emptyScope } from "../test/legacyAgentScope";
import { createActions } from "./actions";
import { blankAgentRow } from "./blankRows";
import type { TaskCardScope, TaskGroup, TaskState } from "./agentScope";
import { layOutConversation, watchResizes } from "./components/desk/thread-test-layout";
import { TooltipProvider } from "./components/ui/tooltip";
import { clientI18n } from "./i18n/translator";
import { installKeyboard } from "./keyboard";
import type { AgentRow, SnapshotRest, TodoColumn, TodoSnapshot, Workspace } from "./snapshot";
import { useShellStore } from "./store";
import { TaskBoard } from "./TaskBoard";
import { SidebarLensSwitch, TaskLens } from "./TaskLens";
import { configureTodoEdits, flushTodoEdits } from "./todoEdits";
import { BOARD_ENTRY, useUiStore, type BoardPlace } from "./ui";

// The task board over a snapshot the core already decided (docs/ui-behavior/task-board.md): what stands where, the line
// that writes a to-do, and the place at the right.

const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());

type Sent = { kind: string; payload: Record<string, unknown> };
const HOUR = 3_600_000;
const now = Date.now();

const agent = (id: string, group: TaskGroup, over: Partial<AgentRow> = {}): AgentRow => ({
  ...blankAgentRow(), id, pane_id: id, device_id: "local", identity_label: `작업 ${id}`, agent_kind: "claude", group: group === "resting" || group === "revisit" ? "seen" : group, last_prompt_at_unix_ms: now - HOUR, changed_at_unix_ms: 1,
  thread_capability: "ready", thread_identity: `talk-${id}`, ...over,
});
const card = (root: string, group: TaskGroup, state: TaskState = group): TaskCardScope => ({ root, group, state, members: [root], checkouts: ["shop-main"], recency: "" });
/** A to-do as the core stands it, of the project its key names (`local:/shop#1`) or of none (`local:#1`). */
const todo = (key: string, title: string, column: TodoColumn, at: number): TodoSnapshot => ({ device_id: "local", project_path: key.slice("local:".length, key.lastIndexOf("#")), key, title, column, since_unix_ms: at, updated_at_unix_ms: at });

/** `todos` in the order the core stands them. */
function snapshot(agents: AgentRow[], cards: TaskCardScope[], todos: TodoSnapshot[] = [], board = true): SnapshotRest {
  const project = (id: string, label: string, panes: string[]) => ({
    id, device_id: "local", label, path: `/${id}`, is_git: true, agent_scope: emptyScope(), tasks: { source: null, sources: [{ kind: "local", failure: null }], tasks: [], overflow: false },
    checkouts: [{ id: `${id}-main`, workspace_id: id, label: "main", path: `/${id}`, agent_scope: emptyScope(), tabs: [{ id: `${id}-tab`, panes: panes.map((pane) => ({ id: pane })) }] }],
  }) as unknown as Workspace;
  return {
    navigator: {
      siblings_shown: 5, focused_device_id: "local", agents, task_board: board ? { todos, unread: false } : null, workspaces: [project("shop", "쇼핑몰", agents.map((row) => row.pane_id)), project("course", "강의", [])],
      devices: [{ id: "local", kind: "local", label: null, agent_scope: { ...emptyScope(), tasks: { cards, needs_you: 0, recency: "" } } }],
    },
    ui_state: { task_view: "status", sidebar_lens: "tasks", task_board: board, left_sidebar_visible: true },
  } as unknown as SnapshotRest;
}

let cleanup: (() => Promise<void>) | null = null;
afterEach(async () => { await cleanup?.(); cleanup = null; });

async function render(rest: SnapshotRest, agents: AgentRow[] = [], place: Partial<BoardPlace> = {}, what: "board" | "sidebar" = "board") {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  watchResizes();
  layOutConversation();
  await clientI18n.changeLanguage("ko");
  const [shell, ui] = [useShellStore.getState(), useUiStore.getState()];
  useShellStore.setState({ rest, agents, connection: "live" });
  useUiStore.setState({ screen: what === "board" ? { kind: "board", back: { kind: "missions" } } : { kind: "missions" }, overviewOpen: false, board: { ...BOARD_ENTRY, ...place }, todoEdits: {} });
  const sent: Sent[] = [];
  const actions = createActions((event) => { sent.push(event as Sent); return true; });
  configureTodoEdits(actions.updateLocalIssue);
  const keys = installKeyboard(actions);
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider>{what === "board" ? <TaskBoard actions={actions} /> : <><SidebarLensSwitch actions={actions} /><TaskLens actions={actions} /></>}</TooltipProvider>));
  cleanup = async () => {
    await act(async () => root.unmount());
    keys();
    container.remove();
    useShellStore.setState(shell, true);
    useUiStore.setState(ui, true);
    await clientI18n.changeLanguage("en");
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  };
  const find = <T extends HTMLElement = HTMLElement>(selector: string) => container.querySelector<T>(selector)!;
  return {
    container, sent, find,
    of: (kind: string) => sent.filter((event) => event.kind === kind).map(({ payload }) => payload),
    column: (id: string) => [...container.querySelectorAll(`[data-board-cards="${id}"] [data-board-card-open]`)].map((open) => open.getAttribute("aria-label")),
    press: (selector: string) => act(async () => find(selector).click()),
    type: (selector: string, value: string) => act(async () => {
      const field = find<HTMLInputElement | HTMLTextAreaElement>(selector);
      field.focus();
      Object.getOwnPropertyDescriptor(Object.getPrototypeOf(field), "value")!.set!.call(field, value);
      field.dispatchEvent(new Event("input", { bubbles: true }));
    }),
    key: (key: string) => act(async () => { document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key, code: key, bubbles: true, cancelable: true })); }),
  };
}

it("stands the list's rows and the to-dos in four columns, each once, with a finish and a stop told apart", async () => {
  const agents = [agent("ask", "needs_you"), agent("stuck", "needs_you"), agent("read", "done"), agent("works", "working"), agent("waits", "working"), agent("rest", "resting"), agent("star", "revisit")];
  const cards = [card("ask", "needs_you"), card("stuck", "needs_you", "blocked"), card("read", "done"), card("works", "working"), card("waits", "working", "waiting"), card("star", "revisit"), card("rest", "resting")];
  const at = await render(snapshot(agents, cards, [
    todo("local:#2", "치과 예약", "todo", now - HOUR), todo("local:/shop#2", "사진 바꾸기", "todo", now - 2 * HOUR),
    todo("local:#1", "계산서 보내기", "ended_today", now), todo("local:/shop#1", "배송 문구", "past", now - 60 * HOUR),
    { ...todo("local:/shop#1", "다른 컴퓨터의 것", "todo", now), device_id: "macbook" }, todo("local:/gone#1", "목록에서 뺀 프로젝트", "todo", now),
  ]), agents);
  const panes = (id: string) => [...at.container.querySelectorAll<HTMLElement>(`[data-board-cards="${id}"] [data-board-task]`)].map((one) => one.dataset.boardTask);
  expect(panes("turn")).toEqual(["ask", "stuck", "read"]);
  expect(panes("working")).toEqual(["works", "waits"]);
  expect(at.column("todo"), "the core's order, and nothing of another device or an unlisted project").toEqual(["치과 예약, 내 일", "사진 바꾸기, 쇼핑몰"]);
  expect(at.column("ended")).toEqual(["계산서 보내기, 내 일"]);
  expect([...at.container.querySelectorAll("[data-board-task]")]).toHaveLength(5);
  expect(at.container.querySelector('[data-board-task="stuck"] [data-board-stopped]')).not.toBeNull();
  expect(at.container.querySelector('[data-board-task="read"] [data-board-finished]')).not.toBeNull();
  expect(at.container.querySelector('[data-board-task="ask"] :is([data-board-stopped], [data-board-finished])')).toBeNull();
  await at.press("[data-board-past]");
  expect(at.column("ended")).toEqual(["계산서 보내기, 내 일", "배송 문구, 쇼핑몰"]);
});

it("writes a to-do with a title and Enter where the last one went, and is ready for the next", async () => {
  const rest = snapshot([], [], [todo("local:/shop#1", "사진 바꾸기", "todo", now - HOUR), todo("local:#1", "치과 예약", "todo", now - 5 * HOUR)]);
  const at = await render(rest);
  const line = "[data-board-add-input]";
  await at.type(line, "새 배너");
  expect(at.find("[data-board-add-to]").textContent).toBe("쇼핑몰");
  await at.key("Enter");
  expect(at.of("backlog_add")).toEqual([expect.objectContaining({ workspace_id: "shop", title: "새 배너", destination: "local" })]);
  expect(at.find<HTMLInputElement>(line).value).toBe("");
  expect(document.activeElement).toBe(at.find(line));
  // The core refused it: the words are back with why, and Enter tries them again.
  const intent = at.of("backlog_add")[0]!.intent;
  await act(async () => useShellStore.setState({ rest: { ...rest, issue_work: { backlog: [{ intent, phase: "failed", failure: "refused", reason: { code: "local_issue.issues_full", limit: 2000 }, title: "새 배너", retry: true }] } } as never }));
  expect(at.find<HTMLInputElement>(line).value).toBe("새 배너");
  expect(at.find("[data-board-add-failure]").textContent).toContain("2,000");
  await at.key("Enter");
  expect(at.of("backlog_dismiss")).toEqual([{ intent }]);
  expect(at.of("backlog_add")).toHaveLength(2);
  // A chip at the top decides where it goes.
  await at.press('[data-board-chip="own"]');
  await at.type(line, "우유 사기");
  await at.key("Enter");
  expect(at.of("backlog_add").at(-1)).toMatchObject({ workspace_id: "", title: "우유 사기" });
  // With no connection the words stay in the line.
  await act(async () => useShellStore.setState({ connection: "connecting" }));
  await at.type(line, "못 보낸 말");
  await at.key("Enter");
  expect(at.of("backlog_add")).toHaveLength(3);
  expect(at.find<HTMLInputElement>(line).value).toBe("못 보낸 말");
});

it("edits a to-do of no project in its place, part by part, and keeps what was typed when the place closes", async () => {
  const key = "local:#1";
  const rest = snapshot([], [], [todo(key, "치과 예약", "todo", now)]);
  const at = await render(rest);
  await at.press("[data-board-card-open]");
  expect(at.of("issue_detail_request")).toEqual([{ workspace_id: "", task_key: key }]);
  const detail = { workspace_id: "", device_id: "local", task_key: key, phase: "ready", body: "오후가 좋음", work: "", failure: null };
  await act(async () => useShellStore.setState({ rest: { ...rest, issue_work: { detail } } as never }));
  expect(at.find<HTMLTextAreaElement>('[data-board-part="memo"]').value).toBe("오후가 좋음");
  await at.type('[data-board-part="work"]', "전화하기 ");
  expect(at.find<HTMLTextAreaElement>('[data-board-part="work"]').value, "a space being typed is not taken away").toBe("전화하기 ");
  await at.press('[data-board-criterion="confirm"]');
  expect(at.find<HTMLInputElement>('[data-board-part="criterion"]').value).toBe("내가 확인하면");
  await at.type('[data-board-part="criterion"]', "예약 문자가 오면");
  expect(at.find('[data-board-criterion="confirm"]').getAttribute("aria-pressed")).toBe("false");
  await at.key("Escape");
  expect(at.find("aside[data-board-place]")).toBeNull();
  const parts: Record<string, unknown> = {};
  // Each answer lets the next waiting edit go.
  for (let index = 0; index < 4; index += 1) {
    const edit = at.of("local_issue_update")[index];
    if (!edit) break;
    const { request_id, workspace_id, task_key, ...changed } = edit;
    expect([workspace_id, task_key]).toEqual(["", key]);
    Object.assign(parts, changed);
    await act(async () => useShellStore.setState({ rest: { ...rest, issue_work: { detail, answers: [{ request_id, task_key, phase: "ready", failure: null }] } } as never }));
  }
  expect(parts).toEqual({ work: "전화하기 ", criterion: { kind: "said", text: "예약 문자가 오면" } });
  expect(useUiStore.getState().todoEdits).toEqual({});
});

it("ends a to-do and brings an ended one back, saying who ended it", async () => {
  const rest = (column: TodoColumn) => snapshot([], [], [todo("local:#1", "계산서 보내기", column, now)]);
  const at = await render(rest("todo"), [], { open: { kind: "todo", workspaceId: "", key: "local:#1" } });
  await at.press("[data-board-end]");
  await act(async () => useShellStore.setState({ rest: rest("ended_today") }));
  expect(at.find("[data-board-ended]").textContent).toContain("내가 끝냄");
  expect(at.find('[data-board-part="title"]'), "what ended is read until 고치기").toBeNull();
  await at.press("[data-board-reopen]");
  expect(at.of("issue_set_open").map(({ open }) => open)).toEqual([false, true]);
});

it("opens an agent's conversation beside its card, reads a finished turn and never an ask, and its pane where Hide has no conversation", async () => {
  const agents = [agent("ask", "needs_you"), agent("read", "done"), agent("plain", "working", { thread_capability: "none" })];
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  const at = await render(snapshot(agents, [card("ask", "needs_you"), card("read", "done"), card("plain", "working")]), agents);
  await at.press('[data-board-task="ask"] [data-board-card-open]');
  expect(at.find("[data-board-place-agent]").dataset.boardPlaceAgent).toBe("ask");
  expect(at.of("session_thread_open").at(-1)).toMatchObject({ pane_id: "ask" });
  expect(at.find("[data-board-ended-fold]").dataset.boardEndedFold, "오늘 끝남 gives its room").toBe("0");
  expect(at.of("session_read")).toEqual([]);
  await at.press('[data-board-task="read"] [data-board-card-open]');
  expect(at.of("session_read")).toEqual([{ pane_id: "read" }]);
  await at.press("[data-board-place-close]");
  expect(at.find("[data-board-place-agent]")).toBeNull();
  await at.press('[data-board-task="plain"] [data-board-card-open]');
  expect(at.find("[data-board-place-agent]")).toBeNull();
  expect(at.sent.at(-1)).toMatchObject({ payload: { pane_id: "plain" } });
});

it("widens from one button beside the switch and narrows back to the screen it was over, and shows none of it while off", async () => {
  const todos = [todo("local:#1", "치과 예약", "todo", now)];
  const at = await render(snapshot([], [], todos), [], {}, "sidebar");
  expect(at.find("[data-task-todos]").dataset.taskTodos).toBe("1");
  expect(at.find("[data-task-todo]"), "folded at first").toBeNull();
  await at.press("[data-task-board-toggle]");
  expect(useUiStore.getState().screen).toEqual({ kind: "board", back: { kind: "missions" } });
  await at.press("[data-task-board-toggle]");
  expect(useUiStore.getState().screen).toEqual({ kind: "missions" });
  await at.press("[data-task-todo-fold]");
  await at.press("[data-task-todo]");
  expect(useUiStore.getState().board.open).toEqual({ kind: "todo", workspaceId: "", key: "local:#1" });
  // Off, the core names no column and keeps the to-dos to itself.
  await act(async () => useShellStore.setState({ rest: snapshot([], [], todos, false) }));
  expect(at.container.querySelectorAll("[data-task-board-toggle], [data-task-todos]")).toHaveLength(0);
});

// What a to-do's fields show is what its detail says, and the core answers every window's details in one slot.
const KEPT = { phase: "ready", body: "오후가 좋음", work: "", failure: null };
const detailOf = (workspace_id: string, task_key: string, over: Record<string, unknown> = {}) => ({ ...KEPT, workspace_id, device_id: "local", task_key, ...over });
const field = (at: Awaited<ReturnType<typeof render>>, part: string) => at.find<HTMLTextAreaElement>(`[data-board-part="${part}"]`);

/** A card under the pointer, as the page hears it: what lights is read before it is let go over `column`. */
const transfer = { effectAllowed: "", dropEffect: "", setData: () => {} };
const over = (element: Element, type: string) => act(async () => { element.dispatchEvent(Object.assign(new Event(type, { bubbles: true, cancelable: true }), { dataTransfer: transfer })); });
const lit = (at: Awaited<ReturnType<typeof render>>) => [...at.container.querySelectorAll('[data-board-drop="takes"]')].map((box) => (box as HTMLElement).dataset.boardColumnBox ?? "ended");
async function dragTo(at: Awaited<ReturnType<typeof render>>, key: string, column: string) {
  const card = at.find(`[data-board-todo="${key}"]`);
  await over(card, "dragstart");
  const takes = lit(at);
  await over(at.find(`[data-board-column-box="${column}"]`), "drop");
  await over(card, "dragend");
  return takes;
}

async function openTodo(key = "local:#1") {
  let board = [todo(key, "치과 예약", "todo", now)];
  let work: Record<string, unknown> = {};
  const draw = (next: Record<string, unknown>, updated?: number) => act(async () => {
    work = { ...work, ...next };
    if (updated !== undefined) board = [{ ...board[0]!, updated_at_unix_ms: updated }];
    useShellStore.setState({ rest: { ...snapshot([], [], board), issue_work: work } as never });
  });
  const at = await render(snapshot([], [], board));
  await at.press("[data-board-card-open]");
  return { ...at, draw };
}

it("takes no typing before a to-do's words are read, and then goes on from them", async () => {
  const at = await openTodo();
  expect(field(at, "memo").readOnly).toBe(true);
  expect(at.find<HTMLButtonElement>('[data-board-criterion="confirm"]').disabled).toBe(true);
  field(at, "memo").focus();
  await at.draw({ detail: detailOf("", "local:#1") });
  expect([field(at, "memo").readOnly, field(at, "memo").value]).toEqual([false, "오후가 좋음"]);
});

it("keeps a to-do's words when another item takes the slot, and never types over words it has not read", async () => {
  const at = await openTodo();
  await at.draw({ detail: detailOf("", "local:#1") });
  await at.draw({ detail: detailOf("shop", "local:/shop#9", { body: "남의 메모" }) });
  expect([field(at, "memo").readOnly, field(at, "memo").value]).toEqual([false, "오후가 좋음"]);
  expect(at.of("issue_detail_request"), "its words are here: the slot stays with who took it").toHaveLength(1);
  // Another window rewrites this memo while the slot is the other item's.
  await at.draw({}, now + 1);
  expect(field(at, "memo").readOnly).toBe(true);
  expect(at.of("issue_detail_request")).toHaveLength(2);
  await at.draw({ detail: detailOf("", "local:#1", { body: "오전이 좋음" }) });
  expect([field(at, "memo").readOnly, field(at, "memo").value]).toEqual([false, "오전이 좋음"]);
  // A field being typed in keeps its keys, whatever is read meanwhile.
  await at.type('[data-board-part="memo"]', "오전이 좋음.");
  await at.draw({ detail: detailOf("shop", "local:/shop#9") }, now + 2);
  expect([field(at, "memo").readOnly, field(at, "memo").value]).toEqual([false, "오전이 좋음."]);
});

it("shows what a command wrote in a field once its own words are kept, with the keyboard still there", async () => {
  const at = await openTodo();
  const memo = '[data-board-part="memo"]';
  await at.draw({ detail: detailOf("", "local:#1") });
  await at.type(memo, "오전이 좋음 ");
  await act(async () => flushTodoEdits());
  const keep = (body: string, updated: number, over: Record<string, unknown> = {}) => at.draw({ detail: detailOf("", "local:#1", { body, ...over }), answers: [{ request_id: at.of("local_issue_update").at(-1)!.request_id, task_key: "local:#1", phase: "ready", failure: null }] }, updated);
  await keep("오전이 좋음", now + 1);
  expect(field(at, "memo").value, "the blank typed last is not taken from under the next letter").toBe("오전이 좋음 ");
  // A command rewrites the memo, and its agent writes the criterion left blank.
  await keep("10시 이후", now + 2, { criterion: { kind: "said", text: "예약 문자가 옴" }, criterion_by_agent: true });
  expect(document.activeElement).toBe(field(at, "memo"));
  expect(field(at, "memo").value).toBe("10시 이후");
  expect([field(at, "criterion").value, at.find("[data-board-spec]").textContent]).toEqual(["예약 문자가 옴", expect.stringContaining("에이전트가 적음")]);
  await at.type(memo, `${field(at, "memo").value}, 2층`);
  await act(async () => flushTodoEdits());
  expect(at.of("local_issue_update").at(-1)).toMatchObject({ body: "10시 이후, 2층" });
  // An emptied title keeps nothing, so nothing of it is anyone else's change.
  await at.type('[data-board-part="title"]', "");
  await at.draw({}, now + 3);
  expect(field(at, "title").value).toBe("");
});

it("asks for a to-do's words again once the connection is back", async () => {
  const at = await openTodo();
  await act(async () => useShellStore.setState({ connection: "connecting" }));
  expect(at.of("issue_detail_request")).toHaveLength(1);
  await act(async () => useShellStore.setState({ connection: "live" }));
  expect(at.of("issue_detail_request")).toHaveLength(2);
});

it("gives an emptied title back when its place closes by Esc, and ends the to-do under its name", async () => {
  const at = await openTodo();
  await at.type('[data-board-part="title"]', "");
  await at.key("Escape");
  expect(useUiStore.getState().todoEdits).toEqual({});
  await at.press("[data-board-card-open]");
  expect(field(at, "title").value).toBe("치과 예약");
  await at.type('[data-board-part="title"]', "");
  await at.press("[data-board-end]");
  await act(async () => useShellStore.setState({ rest: snapshot([], [], [todo("local:#1", "치과 예약", "ended_today", now)]) }));
  expect(at.find("[data-board-place] h2").textContent).toBe("치과 예약");
  expect(at.of("local_issue_update")).toEqual([]);
});

it("takes the keyboard from the card that opened the place and gives it back", async () => {
  const at = await openTodo();
  await at.key("Escape");
  at.find("[data-board-card-open]").focus();
  await at.press("[data-board-card-open]");
  expect(at.find("[data-board-place]").contains(document.activeElement)).toBe(true);
  await at.key("Escape");
  expect(document.activeElement).toBe(at.find("[data-board-card-open]"));
});

it.each([["a to-do's place", { kind: "todo", workspaceId: "", key: "local:#1" }], ["an agent's place", { kind: "agent", paneId: "ask" }]] as const)("leaves for the Overview and the usage history from %s, as every other way out of the board does", async (_, open) => {
  const agents = [agent("ask", "needs_you")];
  const at = await render(snapshot(agents, [card("ask", "needs_you")], [todo("local:#1", "치과 예약", "todo", now)]), agents, { open });
  const actions = createActions(() => true);
  for (const leave of [() => actions.toggleOverview(), () => actions.openUsageHistory()]) {
    expect(at.find("[data-board-place]")).not.toBeNull();
    await act(async () => leave());
    expect(useUiStore.getState().screen).toMatchObject({ kind: "main" });
    await act(async () => useUiStore.setState({ screen: { kind: "board", back: null } }));
  }
});

it("opens a web address of a conversation beside its pane, as the same press over the pane does", async () => {
  const agents = [agent("ask", "needs_you")];
  const opened = vi.spyOn(window, "open").mockReturnValue(null);
  const at = await render(snapshot(agents, [card("ask", "needs_you")]), agents);
  const actions = createActions((event) => { at.sent.push(event as Sent); return true; });
  actions.openClickedLink("https://example.com/a", false, "ask");
  expect(at.sent.slice(-2)).toMatchObject([
    { kind: "focus_pane", payload: { pane_id: "ask" } },
    { kind: "browser_open", payload: { url: "https://example.com/a", workspace: { device_id: "local", path: "/shop" }, opener_pane: "ask" } },
  ]);
  expect(opened).not.toHaveBeenCalled();
  const before = at.sent.length;
  actions.openClickedLink("https://example.com/a", true, "ask");
  expect(opened).toHaveBeenCalledTimes(1);
  expect(at.sent).toHaveLength(before);
});

it("hands a to-do dropped on 작업 중 to the agent picked, once however often 시작 is pressed, and leaves nothing of one taken back", async () => {
  const key = "local:/shop#1";
  const rest = snapshot([], [], [todo(key, "사진 바꾸기", "todo", now)]);
  const at = await render(rest);
  expect(await dragTo(at, key, "working"), "only what takes it lights").toEqual(["working", "ended"]);
  expect(at.find("[data-board-place]").dataset.boardPlace).toBe("hand-over");
  expect(useUiStore.getState().noticeFloor, "a corner notice stands above 시작 and never over it").toBeGreaterThan(0);
  expect([at.column("todo"), at.column("working")], "it stands there while it is being handed over").toEqual([[], ["사진 바꾸기, 누가 할지 고르는 중, 쇼핑몰"]]);
  await at.key("Escape");
  expect([at.column("todo"), at.column("working")]).toEqual([["사진 바꾸기, 쇼핑몰"], []]);
  expect(at.of("todo_start")).toEqual([]);

  await at.press("[data-board-card-open]");
  await at.press("[data-board-hand]");
  await at.type("[data-board-words]", "밝은 것부터");
  await at.key("Enter");
  await at.key("Enter");
  const [start, ...more] = at.of("todo_start");
  expect(more, "a press that waits for its answer is one start").toEqual([]);
  expect(start).toMatchObject({ workspace_id: "shop", task_key: key, agent_kind: "claude", words: "밝은 것부터", worktree: true });
  const answer = (phase: string, stands: Partial<TodoSnapshot>, failure: unknown = null, agents: AgentRow[] = []) => act(async () => useShellStore.setState({ agents, rest: { ...snapshot(agents, agents.map((row) => card(row.pane_id, "working")), [{ ...todo(key, "사진 바꾸기", "todo", now), ...stands }]), issue_work: { answers: [{ request_id: "another-window", task_key: key, phase: "working", failure: null }, { request_id: at.of("todo_start").at(-1)!.request_id, task_key: key, phase, failure }] } } as never }));
  // The folder is being made, and then it fails: the place stands with its choices the whole time.
  await answer("working", { column: "working", why: { kind: "starting" } });
  expect(at.find("[data-board-start]").dataset.boardStart).toBe("starting");
  // In line behind another start, or under way, it is taken back with its choices kept.
  await at.press("[data-board-take-back]");
  expect(at.of("todo_take_back")).toEqual([{ workspace_id: "shop", task_key: key }]);
  await answer("ready", {});
  expect([at.find("[data-board-start]").dataset.boardStart, at.find<HTMLTextAreaElement>("[data-board-words]").value]).toEqual(["ready", "밝은 것부터"]);
  await answer("failed", { why: { kind: "start_failed", code: "todo_unavailable" } }, { code: "todo_unavailable" });
  expect(at.find("[data-board-start-failed]").textContent).not.toBe("");
  expect(at.find<HTMLTextAreaElement>("[data-board-words]").value, "the choices stand as they were").toBe("밝은 것부터");
  await act(async () => useShellStore.setState({ rest: { ...rest, issue_work: { answers: [] } } as never }));
  expect(at.find("[data-board-start]").dataset.boardStart, "newer answers took its place, and it is over all the same").toBe("ready");
  await at.press("[data-board-start]");
  expect(at.of("todo_start")).toHaveLength(2);
  expect(at.of("todo_start")[1]!.request_id).not.toBe(start!.request_id);
  const works = [agent("works", "working")];
  await answer("ready", { column: "working", pane_id: "works" }, null, works);
  expect(at.find("[data-board-place]").dataset.boardPlace).toBe("agent");
  await answer("ready", {}, null, works);
  expect(at.find("[data-board-place]").dataset.boardPlace, "taken back, it is a to-do to read again").toBe("todo");
});

it("asks for a project only where 시작 waits for it, and the to-do takes its waiting words and the choices along", async () => {
  const at = await openTodo();
  await at.draw({ detail: detailOf("", "local:#1") });
  await at.type('[data-board-part="work"]', "오전으로");
  await act(async () => useUiStore.getState().setBoard({ open: { kind: "todo", workspaceId: "", key: "local:#1", hand: "place" } }));
  expect(at.find<HTMLButtonElement>("[data-board-start]").disabled).toBe(true);
  expect(at.find("[data-board-place-over] [data-board-project]").textContent).toBe("내 일");
  await at.type("[data-board-words]", "밝은 것부터");
  const ask = at.find("[data-board-hand-over] [data-board-project]");
  expect(ask.textContent).toBe("프로젝트 고르기");
  await act(async () => { ask.focus(); ask.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true })); });
  await act(async () => [...document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')].find((item) => item.textContent === "쇼핑몰")!.click());
  expect(at.of("local_issue_update").at(-1)).toMatchObject({ workspace_id: "", task_key: "local:#1", move_to: "shop", work: "오전으로" });
  expect(useUiStore.getState().todoEdits, "nothing is left to send under the key it had").toEqual({});
  // Moved, it has another key from the frame that says so, and the place is the same one.
  const box = at.find("[data-board-words]");
  const { request_id } = at.of("local_issue_update").at(-1)!;
  const moved = { ...snapshot([], [], [todo("local:/shop#1", "치과 예약", "todo", now)]), issue_work: { answers: [{ request_id, task_key: "local:#1", phase: "ready", failure: null, moved_to: "local:/shop#1" }] } };
  await act(async () => useShellStore.setState({ rest: moved as never }));
  expect(at.find("[data-board-place]").dataset).toMatchObject({ boardPlace: "hand-over", boardPlaceTodo: "local:/shop#1" });
  expect(at.find("[data-board-words]")).toBe(box);
  expect([at.find<HTMLTextAreaElement>("[data-board-words]").value, document.activeElement]).toEqual(["밝은 것부터", box]);
  await at.key("Enter");
  expect(at.of("todo_start")).toEqual([expect.objectContaining({ workspace_id: "shop", task_key: "local:/shop#1", words: "밝은 것부터" })]);
});

it("stands a to-do and its agent as one card, with what it asks to look at and the change it has not read", async () => {
  const key = "local:/shop#1";
  const agents = [agent("works", "needs_you")];
  const held = (over: Partial<TodoSnapshot>) => snapshot(agents, [card("works", "needs_you")], [{ ...todo(key, "사진 바꾸기", "turn", now), pane_id: "works", ...over }]);
  const at = await render(held({ why: { kind: "said", text: "세 장을 골랐어요" } }), agents);
  expect(at.column("turn")).toHaveLength(1);
  expect(at.find('[data-board-task="works"]').textContent).toContain("세 장을 골랐어요");
  await at.press("[data-board-card-open]");
  expect(at.find("[data-board-said]").textContent).toContain("세 장을 골랐어요");
  expect(at.find("[data-board-place]").dataset).toMatchObject({ boardPlaceAgent: "works", boardPlaceTodo: key });

  await act(async () => useShellStore.setState({ rest: held({ column: "working", spec_changed: true, why: { kind: "spec_changed" } }) }));
  await at.press("[data-board-tell]");
  expect(at.of("todo_tell")).toEqual([{ workspace_id: "shop", task_key: key }]);
  await act(async () => useShellStore.setState({ rest: held({ column: "working", spec_changed: true, told: true, why: { kind: "spec_changed" } }) }));
  expect(at.find("[data-board-tell]"), "told once, it waits for the agent to read").toBeNull();
  await at.press("[data-board-take-back]");
  expect(at.of("todo_take_back")).toEqual([{ workspace_id: "shop", task_key: key }]);
  await at.press("[data-board-end]");
  expect(at.of("issue_set_open")).toEqual([{ workspace_id: "shop", task_key: key, open: false }]);
});

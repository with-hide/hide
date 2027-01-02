// The task board (docs/ui-behavior/task-board.md) in the production shell over
// invented data: the sidebar's 태스크 list with its widen button and the board.
// The scene answers the to-do events the way the core does (written, edited,
// ended, brought back), so the line and the place at the right are pressed on
// the page itself. `state` opens it on a to-do, an agent at work or asking, an
// ended to-do, the past, a stopped agent, another language's long words,
// nothing yet (`empty`), the first read (`loading`), or a device that does not
// answer (`offline`); `list` keeps the board closed with the `할 일` line open;
// `todos` adds that many more to the shop's project; `window` sets the width.
import { useEffect, useLayoutEffect, useMemo } from "react";
import { createActions } from "../actions";
import { blankAgentRow, blankDevice, blankWorkspace, emptyScope, turnOf } from "../blankRows";
import { TooltipProvider } from "../components/ui/tooltip";
import { NoticeToasts } from "../Overlays";
import { ToastStack } from "../components/ui/toast";
import { InterfaceLanguageBoundary } from "../i18n/client";
import type { TaskCardScope } from "../agentScope";
import type { DispatchFn } from "../ws";
import { Sidebar } from "../sidebar";
import type { AgentRow, IssueDetail, SessionThreadSection, SnapshotRest, TodoColumn, TodoCriterion, TodoSnapshot, Workspace } from "../snapshot";
import { useShellStore } from "../store";
import { installKeyboard } from "../keyboard";
import { TaskBoard } from "../TaskBoard";
import { TitleRow } from "../TitleRow";
import { configureTodoEdits } from "../todoEdits";
import { BOARD_ENTRY, useUiStore, type BoardPlace } from "../ui";
import { checkout } from "./sceneData";

const STATES = ["board", "todo", "working", "turn", "ended", "past", "stopped", "list", "empty", "loading", "offline"] as const;
type BoardState = (typeof STATES)[number];
const LANGUAGES = ["ko", "en", "ja", "zh-CN"] as const;

export type TaskBoardParams = { theme: "light" | "dark"; scale: number; state: BoardState; lang: (typeof LANGUAGES)[number]; window: number | null; todos: number; long: boolean };

export function taskBoardSceneParams(params: URLSearchParams): TaskBoardParams {
  const state = params.get("state") ?? "board";
  if (!(STATES as readonly string[]).includes(state)) throw new Error(`Unknown task board state ${state}`);
  const lang = params.get("lang") ?? "ko";
  if (!(LANGUAGES as readonly string[]).includes(lang)) throw new Error(`Unknown task board language ${lang}`);
  const window = params.get("window");
  if (window !== null && !(Number(window) > 0)) throw new Error(`Scene window must be a positive number, got ${window}`);
  return { theme: params.get("theme") === "light" ? "light" : "dark", scale: Number(params.get("scale") ?? "1"), state: state as BoardState, lang: lang as TaskBoardParams["lang"], window: window === null ? null : Number(window), todos: Number(params.get("todos") ?? "0"), long: params.get("long") === "1" };
}

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

/** What the scene's core keeps of a to-do beside its place on the board. */
type Kept = { task: TodoSnapshot; work: string; body: string; criterion: TodoCriterion | null };

function todo(project: string, number: number, title: string, column: TodoColumn, at: number, parts: Partial<Omit<Kept, "task">> = {}): Kept {
  return {
    task: { device_id: "local", project_path: project, key: `local:${project}#${number}`, title, column, since_unix_ms: at, updated_at_unix_ms: at },
    work: "", body: "", criterion: null, ...parts,
  };
}

/** Today at `hour:minute`, as the drawn cards say it. */
function today(now: number, hour: number, minute: number): number {
  const day = new Date(now);
  day.setHours(hour, minute, 0, 0);
  return day.getTime();
}

const SHOP = "/work/shop";
const COURSE = "/work/course";

function seed(now: number, more: number, long: boolean): Record<string, Kept[]> {
  return {
    [SHOP]: [
      todo(SHOP, 9, long ? "첫 화면에 걸린 겨울 사진을 세 장으로 줄이고 휴대폰에서 얼굴이 잘리지 않는지 하나씩 확인하기" : "첫 화면 사진 바꾸기", "todo", now - MINUTE, { work: "겨울 사진 세 장 고르기\n휴대폰에서 안 잘리는지 보기", body: "너무 어두운 사진은 빼기. 지난번 것은 사람 얼굴이 잘렸음.", criterion: { kind: "confirm" } }),
      todo(SHOP, 4, "지난주 주문 정리", "todo", now - 30 * HOUR),
      todo(SHOP, 3, "영수증 날짜 넣기", "ended_today", today(now, 13, 5), { work: "주문 화면, 메일, 파일", criterion: { kind: "said", text: "세 화면에 모두 날짜가 나오면" } }),
      todo(SHOP, 2, "배송비 안내 문구", "past", now - 50 * HOUR),
      ...Array.from({ length: more }, (_, index) => todo(SHOP, 100 + index, `주문 ${index + 1}번 확인하기`, "todo", now - 31 * HOUR - index * MINUTE)),
    ],
    [COURSE]: [todo(COURSE, 5, "강의 3장 오타 고치기", "todo", now - 20 * HOUR)],
    "": [
      todo("", 2, "치과 예약하기", "todo", now - 2 * HOUR),
      todo("", 1, "세금계산서 보내기", "ended_today", today(now, 11, 20)),
    ],
  };
}

function agentRow(paneId: string, title: string, group: AgentRow["group"], status: AgentRow["status_code"], since: number, over: Partial<AgentRow> = {}): AgentRow {
  const blank = blankAgentRow();
  return { ...blank, id: paneId, pane_id: paneId, device_id: "local", device_pane_id: paneId, identity_label: title, agent_kind: "claude", group, status_code: status, turn: turnOf(status), last_prompt_at_unix_ms: since, changed_at_unix_ms: since, thread_capability: "ready", thread_identity: `talk-${paneId}`, session_id: `talk-${paneId}`, mark: status === "question" || status === "error" ? "turn" : status === "working" ? "going" : "done", ...over, state: { ...blank.state, request_since: since, ...over.state } } as AgentRow;
}

const QUESTION = "첫 주문만 할인할까요?";

function agentsOf(now: number): AgentRow[] {
  return [
    agentRow("shop:coupon", "할인 쿠폰 규칙", "needs_you", "question", now - 30 * MINUTE, { demand: "question", state: { asking: true, needs_you: true, ask: { verb: "answer", what: QUESTION, more: 0 } } as unknown as AgentRow["state"] }),
    agentRow("shop:address", "주소 검색 고치기", "working", "working", now - 40 * MINUTE, { detail: "옛 주소도 찾는 중", activity: "working", state: { working: true } as AgentRow["state"] }),
  ];
}

const card = (root: string, group: TaskCardScope["group"], state: TaskCardScope["state"], checkout: string, since: number): TaskCardScope => ({ root, group, state, members: [root], checkouts: [checkout], recency: String(since), since_unix_ms: since });

const said = (text: string) => ({ sessionUpdate: "agent_message_chunk", content: { type: "text", text } });
const asked = (text: string) => ({ sessionUpdate: "user_message_chunk", content: { type: "text", text } });

function talk(paneId: string): SessionThreadSection {
  const updates = paneId === "shop:coupon"
    ? [asked("할인 쿠폰 규칙을 고쳐 줘."), said("쿠폰을 여러 번 쓰는 사람이 지난달에 12명 있었어요. 첫 주문만으로 하면 그 사람들은 못 쓰게 돼요.")]
    : [asked("주소 검색에서 옛 주소도 찾게 해 줘."), ...[1, 2, 3].map((n) => ({ sessionUpdate: "tool_call", toolCallId: `c${n}`, kind: "execute", title: "pnpm test address", status: "completed", rawInput: { command: "pnpm test address" } })), said("도로명으로 찾기는 됐어요. 이제 옛 주소도 같은 곳에서 찾게 하고 있어요.")];
  return { generation: 1, state: "ready", pane_id: paneId, machine: "local", failure: null, pane: "same", connected: true, has_older: false, older: "idle", tail: { record: "r1", start: 0, updates, parts: {}, sessions: {} } as unknown as SessionThreadSection["tail"], input: null, queue: null, choice: { model: { value: "Opus 5.6", from: "replied" }, effort: { value: "high", from: "replied" } } as SessionThreadSection["choice"], newer: "loading", leftover: null };
}

const COLUMNS: readonly TodoColumn[] = ["todo", "ended_today", "past"];
const source = { kind: "local", label: "Local", name: null, reading: false, failure: null, last_read_at_unix_ms: null, chosen: false };

/** The scene's snapshot from what its core keeps. */
function snapshot(kept: Record<string, Kept[]>, rows: AgentRow[], { state, lang, board, lens, now }: { state: BoardState; lang: string; board: boolean; lens: "projects" | "tasks"; now: number }): SnapshotRest {
  // The core's order (`tasks::task_board`).
  const todos = Object.values(kept).flat().map(({ task }) => task).sort((a, b) => COLUMNS.indexOf(a.column) - COLUMNS.indexOf(b.column) || (b.since_unix_ms ?? 0) - (a.since_unix_ms ?? 0));
  const project = (id: string, label: string, panes: string[]): Workspace => {
    const main = checkout({ id: `${id}:main`, workspace: id, branch: "main", primary: true, age: 300, panes }, now / 1000);
    return { ...blankWorkspace(), id, label, path: `/work/${id}`, device_id: "local", is_git: true, registered: true, checkouts: [main], tasks: { source: null, sources: [source], tasks: [], overflow: false } } as Workspace;
  };
  const cards = rows.map((row) => card(row.pane_id, row.group === "working" ? "working" : row.group === "done" ? "done" : "needs_you", row.status_code === "error" ? "blocked" : row.group === "working" ? "working" : row.group === "done" ? "done" : "needs_you", "shop:main", row.state.request_since ?? now));
  const scope = { ...emptyScope(), ...(state === "loading" ? {} : { tasks: { cards, needs_you: cards.filter((one) => one.group === "needs_you").length, recency: "" } }) };
  return {
    navigator: {
      agent_scope: scope, task_board: board ? { todos, unread: false } : null, workspaces: state === "empty" ? [project("shop", "쇼핑몰", [])] : [project("shop", "쇼핑몰", rows.map((row) => row.pane_id)), project("course", "강의", [])], agents: rows, focused_device_id: "local",
      devices: [{ ...blankDevice(), id: "local", kind: "local", agent_scope: scope }], siblings_shown: 5, notices: { items: [], tiles: {}, app_icon: 0 },
    } as unknown as SnapshotRest["navigator"],
    status: { remote: [] }, missions: { items: [] },
    ui_state: { interface_language: lang, sidebar_lens: lens, task_view: "status", task_board: board, device_rail_visible: true, left_sidebar_visible: true, agent_logo_mode: "shown", sidebar_width: 232 },
    issue_work: { detail: null, name: null, update: null },
  } as unknown as SnapshotRest;
}

export function TaskBoardScene({ theme, scale, state, lang, window, todos, long }: TaskBoardParams) {
  const scene = useMemo(() => {
    const now = Date.now();
    const kept = state === "empty" || state === "loading" ? {} : seed(now, todos, long);
    const stopped = agentRow("shop:app", "앱 시험", "needs_you", "error", now - 5 * MINUTE, { demand: "error", detail: "로그인이 풀려서 멈췄어요", state: { needs_you: true, ask: { verb: "fix", what: "로그인이 풀려서 멈췄어요", more: 0 } } as unknown as AgentRow["state"] });
    const finished = agentRow("shop:mail", "주문 메일 다시 쓰기", "done", "done", now - 12 * MINUTE, { unread: true, detail: "세 가지 메일을 새로 썼어요" });
    const rows = state === "empty" || state === "loading" ? [] : [...agentsOf(now), ...(state === "stopped" ? [stopped, finished] : [])];
    return { now, kept, rows };
  }, [state, todos, long]);
  const actions = useMemo(() => {
    let board = true;
    let lens: "projects" | "tasks" = "tasks";
    const { kept } = scene;
    const draw = (patch: Partial<SnapshotRest> = {}) => {
      const rest = useShellStore.getState().rest;
      useShellStore.setState({ rest: { ...snapshot(kept, scene.rows, { state, lang, board, lens, now: scene.now }), issue_work: rest?.issue_work, ...patch } });
    };
    const pathOf = (workspace: unknown) => (workspace === "" ? "" : `/work/${String(workspace)}`);
    const detailOf = (payload: Record<string, unknown>): IssueDetail => {
      const one = kept[pathOf(payload.workspace_id)]?.find(({ task }) => task.key === payload.task_key);
      return { workspace_id: payload.workspace_id, device_id: "local", task_key: payload.task_key, phase: "ready", body: one?.body ?? "", work: one?.work ?? "", ...(one?.criterion ? { criterion: one.criterion } : {}), failure: null, labels: [], author: null, created_at_unix_ms: null, assignees: [], comment_count: null, comments: [], comments_cursor: null, comments_has_more: false, comments_limited: false, comments_loading: false } as IssueDetail;
    };
    const answer = (event: Parameters<DispatchFn>[0]): void => {
      const payload = event.payload as Record<string, unknown>;
      const work = useShellStore.getState().rest?.issue_work;
      const one = kept[pathOf(payload.workspace_id)]?.find(({ task }) => task.key === payload.task_key);
      if (event.kind === "task_board_set") { board = payload.on === true; return draw(); }
      if (event.kind === "sidebar_lens_set") { lens = payload.lens === "tasks" ? "tasks" : "projects"; return draw(); }
      if (event.kind === "session_thread_open") return useShellStore.setState({ sessionThread: talk(String(payload.pane_id)), sessionThreadHistory: { generation: 1, pages: [] } });
      if (event.kind === "issue_detail_request") return draw({ issue_work: { ...work!, detail: detailOf(payload) } });
      if (event.kind === "backlog_add") {
        const path = pathOf(payload.workspace_id);
        const number = Math.max(0, ...(kept[path] ?? []).map(({ task }) => Number(task.key.split("#").at(-1)))) + 1;
        kept[path] = [...(kept[path] ?? []), todo(path, number, String(payload.title), "todo", Date.now())];
        return draw();
      }
      if (!one) return;
      if (event.kind === "issue_set_open") {
        const open = payload.open === true;
        one.task = { ...one.task, column: open ? "todo" : "ended_today", since_unix_ms: Date.now(), updated_at_unix_ms: Date.now() };
        return draw();
      }
      if (event.kind === "local_issue_update") {
        if (typeof payload.title === "string") one.task = { ...one.task, title: payload.title.trim() };
        if (typeof payload.work === "string") one.work = payload.work.trimEnd();
        if (typeof payload.body === "string") one.body = payload.body.trimEnd();
        const criterion = payload.criterion as TodoCriterion | undefined;
        if (criterion) one.criterion = criterion.kind === "said" && !criterion.text.trim() ? null : criterion;
        draw({ issue_work: { ...work!, detail: detailOf(payload), update: { request_id: String(payload.request_id), task_key: one.task.key, phase: "ready", failure: null } } });
      }
    };
    const made = createActions((event) => { queueMicrotask(() => answer(event)); return true; });
    configureTodoEdits(made.updateLocalIssue);
    return made;
  }, [scene, state, lang]);
  useLayoutEffect(() => {
    const open: Partial<Record<BoardState, BoardPlace["open"]>> = {
      todo: { kind: "todo", workspaceId: "shop", key: `local:${SHOP}#9` },
      ended: { kind: "todo", workspaceId: "shop", key: `local:${SHOP}#3` },
      working: { kind: "agent", paneId: "shop:address" },
      turn: { kind: "agent", paneId: "shop:coupon" },
    };
    useShellStore.setState({
      rest: snapshot(scene.kept, scene.rows, { state, lang, board: true, lens: "tasks", now: scene.now }), agents: scene.rows, connection: state === "offline" ? "connecting" : "live",
      paneAsk: { device_id: "local", pane_id: "shop:coupon", ask: { kind: "question", turn: "1", since_ms: null, text: "첫 주문만 할인할까요, 매번 할까요?", choices: [{ id: "1", label: "첫 주문만" }, { id: "2", label: "매번" }], answerable: true }, reason: null } as never,
    });
    useUiStore.setState({ screen: state === "list" ? { kind: "main" } : { kind: "board", back: { kind: "main" } }, board: { ...BOARD_ENTRY, open: open[state] ?? null, past: state === "past" }, todoEdits: {}, taskFoldsOpen: state === "list" ? ["todo:"] : [] });
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
    document.documentElement.style.setProperty("--interface-scale", String(scale));
  }, [scene, state, lang, theme, scale]);
  // The shell's own keys, so Escape closes the place at the right as it does in the app.
  useEffect(() => installKeyboard(actions), [actions]);
  const shown = useUiStore((s) => s.screen?.kind === "board");
  return (
    <TooltipProvider>
      <InterfaceLanguageBoundary />
      <div style={window ? { width: window } : undefined} className="relative flex h-full min-w-0 flex-col bg-background text-foreground" data-gallery-scene="task-board" data-task-board-scene={state}>
        <TitleRow actions={actions} />
        <div className="flex min-h-0 flex-1">
          <Sidebar actions={actions} />
          <main className="flex min-h-0 min-w-0 flex-1 flex-col">{shown ? <TaskBoard actions={actions} /> : null}</main>
        </div>
        <ToastStack floor={0} shift={0}><NoticeToasts actions={actions} /></ToastStack>
      </div>
    </TooltipProvider>
  );
}

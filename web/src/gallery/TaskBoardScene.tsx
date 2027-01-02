// The task board (docs/ui-behavior/task-board.md) in the production shell over
// invented data: the sidebar's 태스크 list with its widen button and the board.
// The scene answers the to-do events the way the core does (written, edited,
// ended, brought back), so the line and the place at the right are pressed on
// the page itself; a start takes a moment and then an agent works. `state`
// opens it on a to-do, its hand over (`hand`, and `hand-own` for one of no
// project), an agent at work, asking or with something to look at (`said`), an
// ended to-do, one its agent or a merge ended, the past, every reason a card
// gives (`why`), another language's long words, nothing yet (`empty`), the first read (`loading`), or a device that does not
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
import type { AgentRow, IssueDetail, SessionThreadSection, SnapshotRest, TodoColumn, TodoCriterion, TodoSnapshot, TodoWhy, Workspace } from "../snapshot";
import { useShellStore } from "../store";
import { installKeyboard } from "../keyboard";
import { TaskBoard } from "../TaskBoard";
import { TitleRow } from "../TitleRow";
import { configureTodoEdits } from "../todoEdits";
import { BOARD_ENTRY, useUiStore, type BoardPlace } from "../ui";
import { checkout } from "./sceneData";

const STATES = ["board", "todo", "hand", "hand-own", "hand-failed", "working", "turn", "said", "ended", "ended-merge", "past", "why", "stopped", "list", "empty", "loading", "offline"] as const;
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

function todo(project: string, number: number, title: string, column: TodoColumn, at: number, { task, ...parts }: Partial<Omit<Kept, "task">> & { task?: Partial<TodoSnapshot> } = {}): Kept {
  return {
    task: { device_id: "local", project_path: project, key: `local:${project}#${number}`, title, column, since_unix_ms: at, updated_at_unix_ms: at, ...task },
    work: "", body: "", criterion: null, ...parts,
  };
}

const ended = (by: Extract<TodoWhy, { kind: "ended" }>["by"], text?: string): Partial<TodoSnapshot> => ({ why: { kind: "ended", by, ...(text ? { text } : {}) } });

/** Today at `hour:minute`, as the drawn cards say it. */
function today(now: number, hour: number, minute: number): number {
  const day = new Date(now);
  day.setHours(hour, minute, 0, 0);
  return day.getTime();
}

/** A merged pull request as the core says it, its number apart so that no check reads a colour. */
const MERGED = `#${128}`;
const SHOP = "/work/shop";
const COURSE = "/work/course";

/** The to-dos that stand for a reason of their own, one each. */
function reasons(now: number): Kept[] {
  return [
    todo(SHOP, 21, "로고 바꾸기", "todo", now - 6 * MINUTE, { task: { why: { kind: "start_failed", code: "agent_start.not_installed" } } }),
    todo(SHOP, 22, "배너 문구 다듬기", "todo", now - 7 * MINUTE, { task: { why: { kind: "agent_closed" } } }),
    todo(SHOP, 23, "후기 정렬 고치기", "working", now - MINUTE, { task: { why: { kind: "starting" } } }),
    todo(SHOP, 24, "결제 안내 고치기", "ended_today", today(now, 10, 2), { task: ended({ kind: "merge" }, MERGED) }),
  ];
}

function seed(now: number, more: number, long: boolean, state: BoardState): Record<string, Kept[]> {
  const changed = state === "working" || state === "why";
  return {
    [SHOP]: [
      todo(SHOP, 8, "할인 쿠폰 규칙", "turn", now - 60 * MINUTE, { work: "쿠폰 조건 고치기, 안내 문구 바꾸기", criterion: { kind: "said", text: "쿠폰 시험이 모두 통과하면" }, task: { pane_id: "shop:coupon" } }),
      todo(SHOP, 7, "주소 검색 고치기", "working", now - 40 * MINUTE, { work: "도로명으로 찾기, 옛 주소도 찾기", body: "우편번호만 넣는 사람도 있음", criterion: { kind: "said", text: "우편번호로도 찾아지면" }, task: { pane_id: "shop:address", ...(changed ? { spec_changed: true, why: { kind: "spec_changed" } } : {}) } }),
      ...(state === "said" || state === "why" ? [todo(SHOP, 6, "겨울 배너 고르기", "turn", now - 30 * MINUTE, { work: "겨울 배너 세 장 고르기", criterion: { kind: "confirm" }, task: { pane_id: "shop:banner", why: { kind: "said", text: SAID } } })] : []),
      ...(state === "why" ? reasons(now) : []),
      todo(SHOP, 9, long ? "첫 화면에 걸린 겨울 사진을 세 장으로 줄이고 휴대폰에서 얼굴이 잘리지 않는지 하나씩 확인하기" : "첫 화면 사진 바꾸기", "todo", now - MINUTE, { work: "겨울 사진 세 장 고르기\n휴대폰에서 안 잘리는지 보기", body: "너무 어두운 사진은 빼기. 지난번 것은 사람 얼굴이 잘렸음.", criterion: { kind: "confirm" } }),
      todo(SHOP, 4, "지난주 주문 정리", "todo", now - 30 * HOUR),
      todo(SHOP, 3, "영수증 날짜 넣기", "ended_today", today(now, 13, 5), { work: "주문 화면, 메일, 파일", criterion: { kind: "said", text: "세 화면에 모두 날짜가 나오면" }, task: state === "ended-merge" ? ended({ kind: "merge" }, MERGED) : ended({ kind: "agent", agent: "claude" }, "주문, 메일, 내려받은 파일 세 화면에 모두 날짜가 나와요.") }),
      todo(SHOP, 2, "배송비 안내 문구", "past", now - 50 * HOUR),
      ...Array.from({ length: more }, (_, index) => todo(SHOP, 100 + index, `주문 ${index + 1}번 확인하기`, "todo", now - 31 * HOUR - index * MINUTE)),
    ],
    [COURSE]: [todo(COURSE, 5, "강의 3장 오타 고치기", "todo", now - 20 * HOUR)],
    "": [
      todo("", 2, "치과 예약하기", "todo", now - 2 * HOUR),
      todo("", 1, "세금계산서 보내기", "ended_today", today(now, 11, 20), { task: ended({ kind: "operator" }) }),
    ],
  };
}

function agentRow(paneId: string, title: string, group: AgentRow["group"], status: AgentRow["status_code"], since: number, over: Partial<AgentRow> = {}): AgentRow {
  const blank = blankAgentRow();
  return { ...blank, id: paneId, pane_id: paneId, device_id: "local", device_pane_id: paneId, identity_label: title, agent_kind: "claude", group, status_code: status, turn: turnOf(status), last_prompt_at_unix_ms: since, changed_at_unix_ms: since, thread_capability: "ready", thread_identity: `talk-${paneId}`, session_id: `talk-${paneId}`, mark: status === "question" || status === "error" ? "turn" : status === "working" ? "going" : "done", ...over, state: { ...blank.state, request_since: since, ...over.state } } as AgentRow;
}

const QUESTION = "첫 주문만 할인할까요?";
const SAID = "세 장을 골랐어요. 봐 주세요";

/** An agent at rest with something to look at, as the core stands it. */
const lookRow = (now: number) => agentRow("shop:banner", "겨울 배너 고르기", "needs_you", "idle", now - 30 * MINUTE, { detail: SAID, mark: "turn", state: { needs_you: true, ask: null } as unknown as AgentRow["state"] });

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

const COLUMNS: readonly TodoColumn[] = ["turn", "todo", "working", "ended_today", "past"];
const source = { kind: "local", label: "Local", name: null, reading: false, failure: null, last_read_at_unix_ms: null, chosen: false };

/** The scene's snapshot from what its core keeps. */
function snapshot(kept: Record<string, Kept[]>, rows: AgentRow[], { state, lang, board, lens, now }: { state: BoardState; lang: string; board: boolean; lens: "projects" | "tasks"; now: number }): SnapshotRest {
  // The core's order (`tasks::task_board`).
  const todos = Object.values(kept).flat().map(({ task }) => task).sort((a, b) => COLUMNS.indexOf(a.column) - COLUMNS.indexOf(b.column) || (b.since_unix_ms ?? 0) - (a.since_unix_ms ?? 0));
  const project = (id: string, label: string, panes: string[]): Workspace => {
    const main = checkout({ id: `${id}:main`, workspace: id, branch: "main", primary: true, age: 300, panes }, now / 1000);
    return { ...blankWorkspace(), id, label, branches: ["main"], default_branch: "main", start_base: "main", path: `/work/${id}`, device_id: "local", is_git: true, registered: true, checkouts: [main], tasks: { source: null, sources: [source], tasks: [], overflow: false } } as Workspace;
  };
  const cards = rows.map((row) => card(row.pane_id, row.group === "working" ? "working" : row.group === "done" ? "done" : "needs_you", row.status_code === "error" ? "blocked" : row.group === "working" ? "working" : row.group === "done" ? "done" : "needs_you", "shop:main", row.state.request_since ?? now));
  const scope = { ...emptyScope(), ...(state === "loading" ? {} : { tasks: { cards, needs_you: cards.filter((one) => one.group === "needs_you").length, recency: "" } }) };
  return {
    navigator: {
      agent_scope: scope, task_board: board ? { todos, unread: false } : null, workspaces: state === "empty" ? [project("shop", "쇼핑몰", [])] : [project("shop", "쇼핑몰", rows.map((row) => row.pane_id)), project("course", "강의", [])], agents: rows, focused_device_id: "local",
      devices: [{ ...blankDevice(), id: "local", kind: "local", agent_scope: scope }], siblings_shown: 5, notices: { items: [], tiles: {}, app_icon: 0 },
    } as unknown as SnapshotRest["navigator"],
    status: { remote: [], background_ai: { providers: [{ agent: "claude-code", state: "ready", device_id: null, models: ["opus", "sonnet"], model_labels: { opus: "Opus 5.6", sonnet: "Sonnet 5.6" }, efforts: ["low", "medium", "high", "xhigh"] }] } }, missions: { items: [] },
    ui_state: { interface_language: lang, sidebar_lens: lens, task_view: "status", task_board: board, agent_start: { kind: "claude", models: { claude: "opus" }, efforts: { claude: "high" } }, device_rail_visible: true, left_sidebar_visible: true, agent_logo_mode: "shown", sidebar_width: 232 },
    issue_work: { detail: null, name: null, update: null },
  } as unknown as SnapshotRest;
}

export function TaskBoardScene({ theme, scale, state, lang, window, todos, long }: TaskBoardParams) {
  const scene = useMemo(() => {
    const now = Date.now();
    const kept = state === "empty" || state === "loading" ? {} : seed(now, todos, long, state);
    const stopped = agentRow("shop:app", "앱 시험", "needs_you", "error", now - 5 * MINUTE, { demand: "error", detail: "로그인이 풀려서 멈췄어요", state: { needs_you: true, ask: { verb: "fix", what: "로그인이 풀려서 멈췄어요", more: 0 } } as unknown as AgentRow["state"] });
    const finished = agentRow("shop:mail", "주문 메일 다시 쓰기", "done", "done", now - 12 * MINUTE, { unread: true, detail: "세 가지 메일을 새로 썼어요" });
    const rows = state === "empty" || state === "loading" ? [] : [...agentsOf(now), ...(state === "said" || state === "why" ? [lookRow(now)] : []), ...(state === "stopped" || state === "why" ? [stopped, finished] : [])];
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
      const stand = (task: Partial<TodoSnapshot>) => { one.task = { ...one.task, why: undefined, spec_changed: undefined, told: undefined, since_unix_ms: Date.now(), updated_at_unix_ms: Date.now(), ...task }; };
      if (event.kind === "issue_set_open") {
        const open = payload.open === true;
        stand(open ? { column: one.task.pane_id ? "working" : "todo" } : { column: "ended_today", ...ended({ kind: "operator" }) });
        return draw();
      }
      if (event.kind === "todo_take_back") { stand({ column: "todo", pane_id: undefined }); return draw(); }
      if (event.kind === "todo_tell") { one.task = { ...one.task, told: true }; return draw(); }
      if (event.kind === "todo_start") {
        const start = (phase: "working" | "ready" | "failed", code?: string) => ({ issue_work: { ...useShellStore.getState().rest!.issue_work!, start: { request_id: String(payload.request_id), task_key: one.task.key, phase, failure: code ? { code } : null } } });
        if (state === "hand-failed") return draw(start("failed", "agent_start.unknown_model"));
        stand({ column: "working", why: { kind: "starting" } });
        draw(start("working"));
        setTimeout(() => {
          const pane = `shop:${one.task.key}`;
          scene.rows.push(agentRow(pane, one.task.title, "working", "working", Date.now(), { detail: "명세를 읽는 중", activity: "working", state: { working: true } as AgentRow["state"] }));
          stand({ column: "working", pane_id: pane });
          useShellStore.setState({ agents: [...scene.rows] });
          draw(start("ready"));
        }, 1200);
        return;
      }
      if (event.kind === "local_issue_update") {
        if (typeof payload.title === "string") one.task = { ...one.task, title: payload.title.trim() };
        if (typeof payload.work === "string") one.work = payload.work.trimEnd();
        if (typeof payload.body === "string") one.body = payload.body.trimEnd();
        const criterion = payload.criterion as TodoCriterion | undefined;
        if (criterion) one.criterion = criterion.kind === "said" && !criterion.text.trim() ? null : criterion;
        const key = one.task.key;
        if (typeof payload.move_to === "string" && payload.move_to !== payload.workspace_id) {
          const path = pathOf(payload.move_to);
          const number = Math.max(0, ...(kept[path] ?? []).map(({ task }) => Number(task.key.split("#").at(-1)))) + 1;
          kept[pathOf(payload.workspace_id)] = kept[pathOf(payload.workspace_id)]!.filter((other) => other !== one);
          one.task = { ...one.task, project_path: path, key: `local:${path}#${number}` };
          kept[path] = [...(kept[path] ?? []), one];
        } else if (one.task.pane_id) one.task = { ...one.task, spec_changed: true, told: false, ...(one.task.column === "working" ? { why: { kind: "spec_changed" } } : {}) };
        const at = { workspace_id: payload.move_to ?? payload.workspace_id, task_key: one.task.key };
        draw({ issue_work: { ...work!, detail: detailOf(at), update: { request_id: String(payload.request_id), task_key: key, phase: "ready", failure: null, ...(key === one.task.key ? {} : { moved_to: one.task.key }) } } });
      }
    };
    const made = createActions((event) => { queueMicrotask(() => answer(event)); return true; });
    configureTodoEdits(made.updateLocalIssue);
    return made;
  }, [scene, state, lang]);
  useLayoutEffect(() => {
    const shop = (number: number) => ({ kind: "todo" as const, workspaceId: "shop", key: `local:${SHOP}#${number}` });
    const open: Partial<Record<BoardState, BoardPlace["open"]>> = {
      todo: shop(9), hand: { ...shop(9), hand: "place" }, "hand-failed": { ...shop(9), hand: "place" }, "hand-own": { kind: "todo", workspaceId: "", key: "local:#2", hand: "place" },
      ended: shop(3), "ended-merge": shop(3), working: shop(7), turn: shop(8), said: shop(6),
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

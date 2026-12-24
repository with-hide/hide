// A snapshot shaped like the one ⌘K's design scenario draws (PRD
// cmdk-navigation): issue 273, the checkout that works on it with pull
// request 275 and a child agent there, tied to that pull request as its PR
// mark draws it, whose parent sits in `main`, and a second agent in `main`
// outside that lineage.

import type { AgentRequest, AgentRow, AutomationsSection, DeskSection, DeskThreadRow, DeskThreadsSection, GithubSearchResult, RequestVerb, SnapshotRest } from "../snapshot";
import scopes from "./cmdkScopes.json";
import { galleryAgentState } from "./agentStates";
import { blankAgentRow, turnOf } from "../blankRows";

/** When the fixture's projects were last read from GitHub; the gallery scene moves it to a few minutes before it opens. */
export const READ_AT = 1_000_000;

/** The hash of an issue number, kept out of the literals so the token check does not read a number after it as a color. */
const HASH = "#";

export const PR_275 = { number: 275, title: "Surface mailbox sandbox refusals", url: "https://github.com/acme/hide/pull/275", badge: "open", review: null, is_draft: false, checks: "pending", head_branch: "fix/mailbox-sandbox-letters", closing_issues: [{ repository: "acme/hide", number: 273 }], state: "pending" as const };
export const PR_260 = { number: 260, title: "Terminal links click path", url: "https://github.com/acme/hide/pull/260", badge: "merged", review: null, is_draft: false, checks: "passing", head_branch: "feat/terminal-links", state: "merged" as const };

/** The core's request block for an agent tied to each of `pulls` (its branch has it), as its PR mark draws them. */
export const requestWith = (verb: RequestVerb, pulls: { number: number; title: string; url: string; head_branch: string }[]): AgentRequest => ({
  verb, verb_since_unix_ms: 0, request: null, later_by: null,
  pull_requests: pulls.map(({ number, title, url, head_branch }) => ({ number, title, url, head_branch, badge: "open", checks: "pending", review: null, closing_issues: [], live: true, duty: true, created: false, settled_at_unix_ms: null })), request_summary: null, recent_turns: [],
});

const agent = (pane: string, label: string, extra: Partial<AgentRow> = {}): AgentRow =>
  ({ ...blankAgentRow(), turn: turnOf("working"), state: galleryAgentState(pane, extra.detail, Date.now() - 60_000), id: `a-${pane}`, pane_id: pane, identity_label: label, agent_kind: "claude", mark: "going", group: "working", status_code: "working", changed_at_unix_ms: Date.now() - 60_000, activity: "working", ...extra });

export const PARENT = agent("p-parent", "codex workspace-write 원인 조사", { lineage_child_pane_ids: ["p-child"] });
export const CHILD = agent("p-child", "mailbox 쓰기 명령 sandbox 오류 해결", { group: "done", status_code: "done", activity: "stopped", emphasized: true, lineage_parent_pane_id: "p-parent", request: requestWith("result", [PR_275]) });
export const OTHER = agent("p-dag", "그래프 다이어그램 DAG 시각화");

const pane = (id: string) => ({ id, engine_label: null, terminal_title: null, cwd: "/repo", status_code: "unknown", requires_close_confirmation: false, requires_close_status_check: false, identity_label: null });
const tab = (checkout: string, panes: string[]) => ({ id: `t-${checkout}`, workspace_id: "w1", checkout_id: checkout, label: "Tab", empty: false, delegated: false, panes: panes.map(pane) });

export const RICH = {
  navigator: {
    siblings_shown: 5,
    agent_scope: scopes.overall,
    focused_device_id: "local",
    devices: [{ agent_scope: scopes.device, id: "local", label: "This Mac", kind: "local", state: "local", message: null, ssh_alias: null, agent_count: 0, test: null }],
    agents: [PARENT, CHILD, OTHER],
    workspaces: [
      {
        agent_scope: scopes.project,
        id: "w1",
        label: "hide",
        path: "/repo",
        device_id: "local",
        registered: true,
        temporary: false,
        pinned: false,
        is_git: true,
        tasks: {
          source: { kind: "github", label: "GitHub", name: "acme/hide", reading: false, failure: null, last_read_at_unix_ms: READ_AT },
          tasks: [{ key: `github:acme/hide${HASH}273`, source: "github", id: `${HASH}273`, url: "https://github.com/acme/hide/issues/273", title: "mailbox 쓰기 명령이 sandbox 거부를 internal로 숨김", open: true }],
          overflow: false,
        },
        pull_requests: [PR_275, PR_260],
        inactive_checkouts: { expanded: false, checkout_ids: [] },
        checkouts: [
          { agent_scope: scopes.checkouts["c-main"], id: "c-main", workspace_id: "w1", label: "main", path: "/repo", branch: "main", purpose: null, is_worktree: false, exists: true, has_panes: true, pull_request: null, tabs: [tab("c-main", ["p-parent", "p-dag"])], active_tab_id: null, strip: [], next_tab_label: "Tab 2", github: { failure_category: null, available: true, loading: false, stale: false, last_success_at_unix_ms: READ_AT } },
          { agent_scope: scopes.checkouts["c-sand"], id: "c-sand", workspace_id: "w1", label: "mailbox-sandbox-letters", path: "/repo.worktrees/sand", branch: "fix/mailbox-sandbox-letters", purpose: null, is_worktree: true, exists: true, has_panes: true, pull_request: PR_275, task_key: `github:acme/hide${HASH}273`, closes_task_keys: [`github:acme/hide${HASH}273`], changed_file_count: 14, ahead: 1, tabs: [tab("c-sand", ["p-child"])], active_tab_id: null, strip: [], next_tab_label: "Tab 2" },
        ],
      },
    ],
  },
} as unknown as SnapshotRest;

/** A course's work the scene adds beside RICH, so `인프런` finds more agents than one kind shows, a mission and an automation. */
export const COURSE_AGENTS = [
  "인프런 강의 1-5 슬라이드 제작",
  "인프런 라이브 링크드인 글 다듬기",
  "인프런 1-4 강의 슬라이드 덱 만들기",
  "인프런 초안 상세소개와 커리큘럼 반영",
  "인프런 지식공유자 소개 편집",
  "인프런 1-3 하네스란 슬라이드 덱 제작",
  "인프런 Part 3 커리큘럼 정리 문서",
].map((label, index): AgentRow => ({ ...OTHER, id: `a-p-course-${index}`, pane_id: `p-course-${index}`, identity_label: label }));
export const COURSE_MISSION = { id: "mission-course", title: "인프런 Part 3 강의 정리", project: "creator", device_id: "local", nodes: [{ status: "done" }, { status: "running" }, { status: "pending" }] };
export const COURSE_AUTOMATIONS = {
  unseen: 0,
  items: [{ id: "auto-reviews", name: "인프런 수강평 정리", task: "새 수강평을 모아 고칠 점을 정리해 줘", schedule: { kind: "weekly", days: ["mon"], time: "09:00" }, reads_as: { kind: "weekly", days: ["mon"], time: "09:00" }, next_run_at_unix_ms: null, agent: { kind: "claude" }, running: false, done: false, unseen: 0, records: [] }],
} as unknown as AutomationsSection;

/** The scene's bots, and what the operator last asked of their threads, a bot's own conversation and the sessions, for 이어서. */
export const CMDK_DESK = {
  settings: { enabled: true }, selection: { agent: null }, lane: {},
  bots: [{ id: "hide", default: true, name: "Hide", look: null, photo: null }, { id: "creator", default: false, name: "크리에이터", look: { animal: "frog", color: "teal" }, photo: null }, { id: "keeper", default: false, name: "지킬", look: { animal: "cat", color: "coral" }, photo: null }],
} as unknown as DeskSection;
export function cmdkThreads(now: number): DeskThreadsSection {
  const row = (number: number, bot: string, title: string, minutes: number, extra: Partial<DeskThreadRow>): DeskThreadRow => ({
    number, bot, opener: { kind: "operator" }, at_unix_ms: now - minutes * 60_000, last_at_unix_ms: now - minutes * 60_000, operator_at_unix_ms: now - minutes * 60_000,
    agent: "claude", title, text: title, text_cut: false, files: 0, attachments: [], preview: null, summary: null, replies: 2, sessions: 0,
    state: "done", wait: null, unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 1, projects: [], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: now - minutes * 60_000, ...extra,
  });
  const none = { asking: 0, reads: 0, active: 0 };
  return {
    rows: [row(41, "creator", "인프런 상세 페이지 문구 다듬기", 3, { state: "working", mark: "going" }), row(118, "keeper", "부엉이 창 위치 버그 확인", 25, { unread: true, mark: "done" })],
    more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: none, asking: [], active: [], unread: true, asks: [], unreadable: false,
    bots: [{ bot: "creator", unread: false, turn: false, counts: none, more: false, conversation: row(900, "creator", "크리에이터", 130, { source: "conversation" }), desk: 4_503_599_627_370_497, rows_rev: 1, parts: [], listed: 0, opened: { room: 0, automation: 0, outside: 0 }, outside: [], outside_unread: false }], sources: [], resting: [], reads: [],
  };
}
/** When the scene's sessions were last asked something, in minutes before it opens. */
export const CMDK_ASKED: Readonly<Record<string, number>> = { "p-child": 1, "p-dag": 12, "p-parent": 60 };

/** What the explicit GitHub search finds for the scene: a pull request and an issue this Mac does not hold. */
export const CMDK_RESULTS: GithubSearchResult[] = [
  { kind: "pr", repository: "acme/hide", number: 118, title: "Close stale sandbox watches", state: "merged", url: "https://github.com/acme/hide/pull/118", pr_state: "merged" },
  { kind: "issue", repository: "acme/hide", number: 96, title: "mailbox sandbox 거부 로그가 비어 있음", state: "closed", url: "https://github.com/acme/hide/issues/96", pr_state: null },
];

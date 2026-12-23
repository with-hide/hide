// The snapshot's largest rows with nothing in them, as the core writes a field that says nothing: a test or a drawn
// scene spreads one and names only what it is about.
import type { AgentScope, AgentTreeScope } from "./agentScope";
import type { Peer, WorkspaceView } from "./generated/snapshot";
import type { AgentRow, Checkout, Device, Mission, MissionNode, PaneRow, RemoteStatus, Tab, Workspace } from "./snapshot";

const emptyTree = (): AgentTreeScope => ({ rows: [], visible_rows: [], shown: [], more: 0, needs_you: false, turn_kind: null });

/** A scope no agent is in. */
export function emptyScope(): AgentScope {
  return {
    overview_needs_you: 0, has_working: false, relations: {}, listed: [], places: {}, places_live: false, closes: {},
    prs: { rows: [], groups: [], needs_you: 0 }, raised: [], connection_requests: [],
    own_groups: { mission_asks: "needs_you", automation_asks: "needs_you", automation_looks: "done", desk_asks: "needs_you", desk_reads: "done", connection_requests: "needs_you", peer_updates: "needs_you" },
    needs_you_lines: 0, owners: {}, badge_total: 0, rows: [], total: 0, overview_total: 0, roots: [],
    groups: { needs_you: 0, done: 0, working: 0, seen: 0 }, group_rows: [], descendants: {}, children: {},
    marks: { turn: 0, going: 0, done: 0, unread: 0 }, sections: [], members: [], buckets: { turn: 0, working: 0, delegating: 0, resting: 0 },
    turns: { question: 0, approval: 0, error: 0, done: 0 },
    requests: { rows: [], groups: [], counts: { answer: 0, blocked: 0, fix: 0, review: 0, stopped: 0, result: 0, working: 0, waiting: 0, idle: 0 }, todo: 0, answer: 0 },
    folded: {}, tree: emptyTree(), sidebar_tree: emptyTree(), global_tree: emptyTree(),
  };
}

/** A project with no checkout. */
export function blankWorkspace(): Workspace {
  return {
    agent_scope: emptyScope(),
    home_issues: { repository: null, issues: [], overflow: false }, tasks: { source: null, sources: [], tasks: [], overflow: false }, id: "",
    label: "", path: "", remote_target_id: null, expanded: true, device_id: "", repo_name: "", is_git: false, default_branch: null, branches: [],
    registered: false, temporary: false, session_workspace_ids: [], last_activity_unix_ms: null, pinned: false, checkouts: [],
    inactive_checkouts: { expanded: false, checkout_ids: [] },
    session_folds: { empty: [], child_only: [], cleanup: [], empty_open: false, cleanup_open: false, open_prs: 0 },
    agent_presence: { working: false }, removal: { pane_count: 0, running_agent_count: 0 },
  };
}

/** A checkout with no tab. */
export function blankCheckout(): Checkout {
  return {
    agent_groups: null,
    agent_scope: emptyScope(),
    issue: null, task_key: null, closes_task_keys: [],
    github: { failure_category: null, available: false, loading: false, stale: false, last_success_at_unix_ms: null, unread_queries: [], host: null },
    agent_summary: { representative_pane_id: null, needs_you: 0, done: 0, working: 0, seen: 0, unknown: 0, marks: { turn: 0, going: 0, done: 0, unread: 0 } },
    id: "", workspace_id: "", label: "", path: "", branch: null, purpose: null, is_worktree: false, is_primary: false, exists: false,
    temporary: false, has_panes: false, dirty: false, changed_file_count: 0, base_branch: null, ahead: 0, behind: 0, added_lines: 0,
    removed_lines: 0, unpushed: null, pull_request: null, worktree: null, landed: false, tabs: [], active_tab_id: null, strip: [],
    next_tab_label: "",
  };
}

/** A tab with no pane. */
export function blankTab(): Tab {
  return {
    sidebar: { focused_pane_id: "", manual_name: null, number: 0, named_by_operator: false, program: null }, agent: null, id: null,
    workspace_id: null, checkout_id: null, label: null, empty: false, delegated: false, panes: [],
  };
}

/** A pane with no agent. */
export function blankPane(): PaneRow {
  return {
    device_id: "", device_pane_id: "", id: "", engine_label: null, terminal_title: null, cwd: "", status_code: "idle",
    requires_close_confirmation: false, requires_close_status_check: false, identity_label: null, activity_at_unix_ms: null,
    fork: { available: false, reason: null }, ports: [], servers: [], children: null, lineage_path: [],
  };
}

/**
 * A running mission with no node. The core always writes `asks` and `repos`, and this leaves them out: a scene or a test that
 * names none is drawn as a mission of a core from before them (`legacyTurnItems`, `repoWorkspace`), by what it does name.
 */
export function blankMission(): Mission {
  const mission: Omit<Mission, "asks" | "repos"> = {
    id: "", title: "", workspace_id: "", project: "", checkout_path: "", device_id: "", status: "running", scope: "pr", cap: 1,
    exempt: false, strength: null, conductor: { pane_id: "", name: "", agent_kind: "", session: null, present: false, takes_answers: false },
    nodes: [], merge_order: [], landing_order: [], stack_waiting: 0, check: null, github: null, decision: null, question: null, answer: null,
    answer_failed: null, end_asked: false, conductor_letters: null, delay: null, delay_until_unix_ms: null, report: null, safety_net: null,
    skipped_alone: [], created_at_unix_ms: 0, started_at_unix_ms: null, closed_at_unix_ms: null, running: 0, stale: false, github_stale: false,
    github_read_at_unix_ms: null,
  };
  return mission as Mission;
}

/** A change node not started. */
export function blankMissionNode(): MissionNode {
  return {
    key: "", title: "", kind: "change", depends_on: [], status: "planned", blocked: null, delivery: null, worker: null, agent_id: null,
    agent_runtime: null, launched: null, pane_id: null, machine: null, pr: null, prs: [], repos: [], base_pr: null, branch: null, pr_state: null,
    pr_url: null, pr_reference: null, stage: null, attempts: 0, line: null, change: null, review: null, criteria: [], steps: [], brief_bytes: null,
    criteria_met: 0, criteria_skipped: 0, external: null, unread: false, reopened: 0, started_at_unix_ms: null, finished_at_unix_ms: null,
    commit: null, landing: null, verdict: null, checks: null, plan: null, attention: null, hide: null, review_rounds: null, ready_at_unix_ms: null,
    worked_at_unix_ms: null, own_met_at_unix_ms: null, pushed_at_unix_ms: null, warnings: [], wait: null, waiting_on: null, work: null,
  };
}

/** The turn a row with this status is in, with nothing left running. */
export function turnOf(status: AgentRow["status_code"]): AgentRow["turn"] {
  const phase = status === "working" ? "working" : status === "question" || status === "approval" ? "asking" : status === "waiting" ? "waiting" : "resting";
  return { phase, left: { background: 0, children: 0, subagents: 0 } };
}

/** An agent at rest that never took a turn: no project, no parent and no child. */
export function blankAgentRow(): AgentRow {
  return {
    thread_capability: "none", device_id: "", device_pane_id: "",
    state: {
      session: { group: "idle", line: null, unfinished: false }, attention: false, needs_you: false, root: true,
      title_emphasized: false, selection_emphasizes_title: false, asking: false, working: false, waits_on_children: false,
      chip_tone: { kind: "subtle", read: false }, mark_tone: { kind: "subtle", read: false }, line: null, branch_badge: null, bucket: "resting", attention_rank: 0, search_tone: "muted",
      subtree: "quiet", link: "idle", link_rank: 0, verb: "idle", request_todo: false, descendant_asking: 0, request_since: null, ask: null,
      tree_rank: 0,
    },
    resolved: null, resolved_recent: false, escalation: null, raised: [], pulls: null, descendant_mark: null, id: "", pane_id: "",
    workspace_label: "", checkout_label: null, agent_kind: "", demand: "none", activity: "idle",
    turn: turnOf("idle"), unread: false, blocked: false, group: "seen", mark: "quiet",
    emphasized: false, status_code: "idle", requires_close_confirmation: false, requires_close_status_check: false, identity_label: "",
    detail: null, status_word_visible: false, changed_at_unix_ms: null, last_activity: "", own_find: false, delegated: false,
    lineage_parent_pane_id: null, lineage_path_pane_ids: [], lineage_sibling_pane_ids: [], descendant_counts: noDescendants(),
    direct_child_counts: noDescendants(), lineage_depth: 0, lineage_child_pane_ids: [], lineage_root_checkout_id: null,
    lineage_worktree_badge: null, lineage_orphan: false, lineage_hint: null, raised_hint: null, spawn_origin_pane_id: null,
    lineage_collapsed: false, notification_pending: false, notification_finalized: false,
  };
}

const noDescendants = (): AgentRow["descendant_counts"] => ({ error: 0, approval: 0, question: 0, working: 0, done: 0 });

/** A device with no agent and nothing said about its install kit. */
export function blankDevice(): Device {
  return {
    agent_scope: emptyScope(), id: "", label: null, kind: "local", state: "local", message: null, problem: null, sign_in: null, ssh_alias: null,
    wsl_distro: null, agent_count: 0, test: null,
    host: { consent: "none", helper_root: null, cli_dir: null, contract: 0, bound_identity: null, granted_at_unix_ms: null, state: "ready", message: null, platform: null, helper_path: null },
    kit: {
      unavailable: null, busy: false, components: [], agents: [], offers_reinstall: false, problems: [], shares_account_with: null, codex_daemon: null,
      codex_daemon_on: null, codex_daemon_off: null, checking: false, check_failed: null, refused: null, profiles: null, store: null, store_new_session: [],
    },
    machine_name: null, dials_in: false, peer_key: null,
  };
}

/** A paired machine that is away and opens nothing either way. */
export function blankPeer(): Peer {
  return { key: "", device_id: "", name: "", named: false, opens: null, opened_by: null, connected: false, settings_copy: false, path: null, reason: null, update: null, ssh: null };
}

/** A checkout's Workspace screen with no View and the lane closed. */
export function blankWorkspaceView(): WorkspaceView {
  return {
    device_id: "", path: "", open: false, tool: null, explorer: false, document_width: null, panel_width: null, lane_called: 0,
    lane_called_side: "view", lane_calls: 0, resumed: false, tray: { tab_id: "", shown: false, count: 0, floats: false },
    layout: { root: { area: { id: "", active: null, displays: [] } }, active_area: "", limits: { areas: 0, depth: 0, displays: 0 }, display_count: 0 },
    pair_mode: { on: false }, agent_layout: null,
  };
}

/** A device whose connection was never tried: no session and no file read. */
export function blankRemoteStatus(): RemoteStatus {
  return {
    target_id: "", state: "not_connected", message: null, session: null,
    files: { root_path: null, state: "", entries: [], message: null, generation: 0 },
    catalog: { state: "resolving", refused: [] },
  };
}

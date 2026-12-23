// The snapshot's largest rows with nothing in them, as the core writes a field that says nothing: a test or a drawn
// scene spreads one and names only what it is about.
import type { AgentScope, AgentTreeScope } from "./agentScope";
import type { Checkout, Mission, MissionNode, PaneRow, Tab, Workspace } from "./snapshot";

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

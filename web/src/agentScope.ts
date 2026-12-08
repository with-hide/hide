import type { AgentRow, DescendantCounts, MarkCounts, RequestVerb, SnapshotRest } from "./snapshot";

/** Core-owned membership, status counts and display order for one scope. */
export type AgentRef = { pane_id: string; occurrence: number };


/** A project's counts, worktrees and 흘린 것 as the core derived them (`agent_state/tally/project_status.rs`). */
export type ProjectStatus = {
  prs: { open: number; mergeable: number; failed: number; review: number; checking: number };
  git: {
    worktrees: number;
    behind?: number;
    changed: number;
    unpushed: number;
    removable: number;
    dots: { checkout_id: string; state: "changed" | "unpushed" | "removable" | "clean" }[];
  };
  /** 흘린 것: worktrees where work ended unfinished, the latest left first, capped (PRD project-panel-results B6-B8). */
  strays: ProjectStray[];
  /** Every such worktree, the ones past the core's cap included: the rail's number. */
  strays_total: number;
};

/** One 흘린 것 row as the core derived it (`project_status::Stray`). */
export type ProjectStray = {
  checkout_id: string;
  branch?: string | null;
  /** The task that last worked there, absent when nothing names it. */
  name?: string;
  /** The live pane of the session that last worked there. */
  pane_id?: string;
  changed_files: number;
  unpushed: number;
  failed_pr?: number;
  since_unix_ms?: number;
};

/** The group each kind of a scope's own lines, the items with no agent row, stands in. */
export type OwnGroups = { mission_asks: OwnGroup; automation_asks: OwnGroup; automation_looks: OwnGroup; desk_asks: OwnGroup; /** Absent from a core before a Hide Bot thread's finished reply was a line to read (mission-132 bot-reads). */ desk_reads?: OwnGroup; /** Absent from a core before a connection request was a Needs You line. */ connection_requests?: OwnGroup; /** Absent from a core before a paired machine's failed update was a Needs You line (with-hide/hide#3786). */ peer_updates?: OwnGroup };
/** One connection request that waits for the operator (`ConnectionRequestLine`, PRD external-connections B21): the request an answer names, the line a newer request of the name keeps, who asks and the bot it asks to talk with (absent for a full connection). */
export type ConnectionRequestLine = { id: string; line: string; name: string; bot?: string; since_unix_ms: number };
export type OwnGroup = "needs_you" | "done" | "working" | "seen";
/** An update this computer asked of a paired machine's app that did not happen (`PeerUpdateLine`, with-hide/hide#3786): the machine by its device id and name, how it ended, and since when. */
export type PeerUpdateLine = { device_id: string; name: string; update: import("./pairing").PeerUpdateState; since_unix_ms: number };

export type AgentScope = {
  /** Needs You on this scope, agents and, on a device's scope, the missions in `mission_asks`. */
  overview_needs_you: number;
  /** On a device's scope, the missions that are their own Needs You item (no Conductor or worker row carries what waits on the operator, PRD mission-node-simple B14), oldest first; counted in `overview_needs_you` and `groups.needs_you`. Absent when there are none. */
  mission_asks?: string[];
  /** On the scope of the machine that runs them, the automations stopped for a person to fix, each its own Needs You line (PRD automations D-12, B23), oldest first; counted in `overview_needs_you` and `groups.needs_you` as a mission's own ask is. Absent when there are none. */
  automation_asks?: string[];
  /** On the scope of the machine that runs them, the once automations whose last run ended and waits to be opened (mission-104), first ended first; each its own line to read, counted in `groups.done` beside the finished agents, never in Needs You (operator decision 2026-12-03). Absent when there are none. */
  automation_looks?: string[];
  /** On the scope of the machine that runs Hide Bot, the threads that ask the operator, each its own Needs You line (PRD hide-bot-threads D-29, B54), in `desk_threads.asks`' order, which holds each line's words; counted in `overview_needs_you` and `groups.needs_you` as `automation_asks` are, and never on the phone. Absent when there are none. */
  desk_asks?: number[];
  /** On the scope of the machine that runs Hide Bot, the threads whose finished reply no window has read, each its own line to read as a session's finished turn is (mission-132 bot-reads), in `desk_threads.reads`' order; counted in `groups.done` beside the finished agents, never in Needs You, and never on the phone yet. Absent when there are none. */
  desk_reads?: number[];
  /** On the scope of the core's machine, the connection requests that wait for the operator, each its own Needs You line, oldest first; counted in `overview_needs_you` and `groups.needs_you`, and never on the phone (PRD external-connections B21). Absent when there are none. */
  connection_requests?: ConnectionRequestLine[];
  /** On the scope of the core's machine, the updates this computer asked of a paired machine that did not happen, each its own Needs You line; counted as `connection_requests` are, never rung and never on the phone (with-hide/hide#3786). Absent when there are none. */
  peer_updates?: PeerUpdateLine[];
  /** The group each list above stands in, the core's one decision, which its lines are counted in and drawn in (operator decision 2026-12-03). */
  own_groups: OwnGroups;
  /** How many lines 내 차례 lists: on a device's scope its `needs_you` `raised` rows and the own lines `own_groups` puts there; on the navigator's scope every device's together, the one number the app icon shows (operator decision 2026-12-03). */
  needs_you_lines: number;
  has_working: boolean;
  relations: Record<string, { issues: string[]; project_id: string; checkout_id: string; rows: { pane_id: string; occurrence: number; depth: number; tag: "here" | "parent" | null; caption_parent: string | null }[] }[]>;
  listed: { pane_id: string; device_id: string; device_label: string | null; remote: boolean; index: number }[];
  places: Record<string, { project_id: string; checkout_id: string; kind: "folder" | "checkout" }>;
  places_live: boolean;
  /** A project's or, on a device's scope, every project's tasks (`agent_scope.tasks`, PRD overview-device-tasks D-05, sidebar-task-lens D-40); absent while there are none. */
  tasks?: ProjectTasksScope;
  closes: Record<string, CloseScope>;
  raised: { group: "needs_you" | "done"; shown: AgentRef[]; more: AgentRef[] }[];
  owners: Record<string, string>;
  badge_total: number;
  prs: PrBoard;
  /** A project's 현황 (PRD lane-two-columns D-15, D-16), derived by the core with its tasks and PRs; absent from a checkout's or a device's scope. */
  status?: ProjectStatus;
  /** A Git checkout's own mark, the rule its project's dots use, uncapped (PRD lane-two-columns B30); absent elsewhere and while its worktree is unread. */
  git_mark?: ProjectStatus["git"]["dots"][number]["state"];
  rows: AgentRef[];
  total: number;
  overview_total: number;
  roots: AgentRef[];
  groups: { needs_you: number; done: number; working: number; seen: number };
  marks: MarkCounts;
  group_rows: { group: string; rows: AgentRef[] }[];
  descendants: Record<string, number>;
  children: Record<string, string[]>;
  sections: { group: string; rows: (AgentRef & { depth: number; descendants: number })[]; count: number }[];
  members: { pane_id: string; project_id: string; checkout_id: string }[];
  buckets: { turn: number; working: number; delegating: number; resting: number };
  turns: { question: number; approval: number; error: number; done: number };
  folded: Record<string, {
    tiers: { key: string; candidates: string[]; branch: string | null; pull_request: number | null; device_id: string | null }[][];
    overflow: number;
    badge_descendants: number;
    badge_counts: DescendantCounts;
    badge_children: string[];
  }>;
  tree: AgentTreeScope;
  sidebar_tree: AgentTreeScope;
  global_tree: AgentTreeScope;
  requests: {
    rows: { member: number; children: string[] }[];
    groups: { verb: RequestVerb; rows: number[] }[];
    counts: Record<RequestVerb, number>;
    todo: number;
    answer: number;
  };
};

/** No snapshot yet means no known scope; a received scope is never rebuilt here. */
export function deviceScope(rest: SnapshotRest | null, id: string): AgentScope | null {
  return rest?.navigator?.devices?.find((device) => device.id === id)?.agent_scope ?? null;
}

export function scopeRows(ids: readonly string[], agents: readonly AgentRow[]): AgentRow[] {
  const byPane = new Map(agents.map((agent) => [agent.pane_id, agent]));
  return ids.map((id) => {
    const row = byPane.get(id);
    if (!row) throw new Error(`Agent scope references a missing row: ${id}`);
    return row;
  });
}

/** Resolve physical occurrences without changing their core-selected membership. */
export function scopeOccurrences(refs: readonly AgentRef[], agents: readonly AgentRow[]): AgentRow[] {
  const byPane = new Map<string, AgentRow[]>();
  for (const row of agents) { const found = byPane.get(row.pane_id) ?? []; found.push(row); byPane.set(row.pane_id, found); }
  return refs.map((ref) => {
    const row = byPane.get(ref.pane_id)?.[ref.occurrence];
    if (!row) throw new Error(`Missing agent occurrence: ${ref.pane_id}/${ref.occurrence}`);
    return row;
  });
}

export type AgentTreeScope = {
  rows: (AgentRef & { depth: number })[];
  visible_rows: (AgentRef & { depth: number })[];
  shown: string[];
  more: number;
  needs_you: boolean;
  turn_kind: "question" | "review" | null;
};

export type CloseScope = {
  decision: { action: "status_unknown"; label: string } | { action: "confirm" } | { action: "close" };
  stop_work: { rows: { pane_id: string; agent: boolean; label: string; state: "active" | "unknown" | "quiet" }[]; unknown: number | null };
  subtree: CloseSubtree | null;
  subtree_all: CloseSubtree | null;
};
export type CloseSubtree = {
  ids: string[];
  rows: { pane_id: string; depth: number; target: boolean; state: "working" | "waiting" | "unread" | "unknown" | "quiet" }[];
  counts: { working: number; waiting: number; unread: number; unknown: number };
  unknown: boolean;
  target_unknown: boolean;
};

/** Where a task stands, in the order its project's section draws it (`TaskState`, B7). */
export type TaskState = "needs_you" | "blocked" | "working" | "waiting" | "done" | "revisit" | "resting" | "cleanup";

/**
 * The group of the 태스크 list a task stands in (`tasks::TaskGroup`): the core's one rule, which the phone's list is cut by too.
 * 내 차례 holds a block, 작업 중 a wait; 쉬는 중 and 정리할 것 are folds.
 */
export type TaskGroup = "needs_you" | "done" | "revisit" | "working" | "resting" | "cleanup";

/** One task: a lineage root and every descendant on any device (`tasks::Card`, B8-B10). */
export type TaskCardScope = {
  root: string;
  state: TaskState;
  group: TaskGroup;
  /** The time the task stands by in its group, which the core orders the cards by (`tasks::Standing`); absent where its recency orders. */
  since_unix_ms?: number;
  /** `작업 → PR → 검토 → 머지` filled up to here; absent for a conversation with no worktree and no PR. */
  stage?: 1 | 2 | 3 | 4;
  /** In 내 차례 for an ask the operator read and has not answered, drawn dimmed; it calls for no notification (needs-you-cleanup D-10). */
  read?: true;
  /** Every pane of the task, the root first. */
  members: string[];
  /** This project's checkouts the task works in, the root's first. */
  checkouts: string[];
  out_devices?: { device_id: string; label: string | null; project_id: string; pane_ids: string[] }[];
  out_projects?: { project_id: string; label: string }[];
  recency: string;
};

/** Work a root on another device delegated into this project, drawn dashed and never counted (B14). */
export type IncomingTaskScope = {
  root: string;
  root_device_id: string;
  root_device_label: string | null;
  root_project_id: string;
  pane_ids: string[];
};

export type ProjectTasksScope = {
  cards: TaskCardScope[];
  incoming?: IncomingTaskScope[];
  needs_you: number;
  recency: string;
};

/** Why a pull request stands where it does, as a kind the web words (`Reason`, PRD work-tab-pr-lens D-16). */
export type PrReasonKind = "merge" | "update" | "assign_reviewer" | "assign_reviewer_optional" | "review" | "team_review" | "reply" | "check" | "working" | "conflict" | "failed" | "changes" | "ci" | "waiting_review" | "draft" | "queued" | "merged" | "checking" | "unjudged";

export type PrReason = {
  kind: PrReasonKind;
  /** A person, team, agent or check the reason is about. */
  name?: string;
  /** A question's first line; for `unjudged`, the question that went unanswered (`ExtraQuery`). */
  text?: string;
  count?: number;
  /** The instant the reason began; durations are drawn from it. */
  since_unix_ms?: number;
  /** The base branch a conflict or update names. */
  base?: string;
};

export type PrGroupId = "needs_you" | "working" | "blocked" | "waiting" | "drafts" | "bots" | "merged";

/** The PRs basis of one scope, decided by the core (`Board`). */
export type PrBoard = {
  rows: {
    number: number;
    group: PrGroupId;
    /** `team` or `old`: drawn as a folded line inside the group, never counted. */
    fold: "team" | "old" | null;
    reason: PrReason;
    /** The pull request's live agents, most urgent first. */
    agents: AgentRef[];
    agent_pane: string | null;
    checkout_id: string | null;
    checkout_ids: string[];
    issue: { key: string; label: string; url: string | null; task_key: string | null } | null;
  }[];
  groups: { group: PrGroupId; numbers: number[] }[];
  /** Needs You rows that are not folded. */
  needs_you: number;
};

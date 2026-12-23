import type { AgentScope } from "./agentScope";
import type { ProjectSettings, ProjectSettingsWrite } from "./projectSettings";
// The parts of the core's `rest` section the web shell reads, typed as the
// core serializes them (hide-core/src/model.rs), plus the pure selectors that
// resolve the operator's focused checkout, its visible tab and that tab's
// layout. Every selector is a lookup: the snapshot carries every tab's layout,
// so a tab switch never draws a waiting state (PRD S2 B3).

import type { AgentLogoMode, DeskMentionThread, DeskThreadHeadFlags, DeskThreadOpener, DeskThreadOrigin, DeskThreadPlace, DeskThreadsPage as WireThreadsPage, DeskThreadsRead, DeskOutsidePlace, LinkOpen, PaneTurnRowMode, ThreadSource, UsagePreferences } from "./generated/hided-ws";

export type { DeskOutsidePlace, DeskThreadHit, DeskThreadSpot, DeskThreadsRead, DeskThreadsSearch, DeskThreadOpener, DeskThreadOrigin, DeskThreadPlace, DeskThreadStart, ThreadSource } from "./generated/hided-ws";

/** The status codes the core sends in `status_code`; the catalogs name one word for each (agents.status.*). */
export type AgentStatusCode = "error" | "question" | "approval" | "working" | "done" | "idle" | "unknown" | "starting" | "waiting" | "unfinished" | "stopped" | "attached" | "sleeping" | "waking" | "sleep_failed";

/** Whose move is next (`RowMark`): the operator's, the operator's to look at a View the agent opened (PRD unseen-agent-views D-05), in progress (the agent works, or `waiting` on proven work, D-25), unread as finished, unread otherwise, nothing (resting), a state Hide cannot read, or asleep (status-marks D-21). */
export type RowMark = "turn" | "look" | "going" | "waiting" | "done" | "unread" | "quiet" | "unknown" | "asleep";

/** What a quiet row waits on (`AgentWait`): its descendants, a background job its session proves is running, the reply to a Hide request it sent, its pull request's checks, or the subagents its session still runs. */
export type AgentWait = "children" | "background" | "reply" | "checks" | "subagents";

/**
 * One subagent an agent runs inside its own session, as its hook reported it
 * (docs/UI_BEHAVIOR.md, Subagents): what kind it is and what it was asked to
 * do when the agent says, and when it started. It has no pane, so nothing
 * about it opens anything.
 */
export type SubagentRow = {
  id: string;
  /** The agent's own name for its kind (`Explore`); absent when the agent names none worth showing. */
  kind?: string;
  /** What it was asked to do, one short line; absent when the agent does not say. */
  task?: string;
  /** When the hook first heard it run; absent for one it heard of before it kept the time. */
  started_unix_ms?: number;
};

/** Why a row's second line is on screen (`RowLine::mode`); see agentRow.ts. */
export type LineMode = "request" | "news" | "waiting" | "kept" | "quiet" | "vanished" | "checks_passed" | "checks_failed";

export type StatusTone = { kind: "warning" | "working" | "success" | "subtle" | "news"; read: boolean };

/** Agent decisions are projected by hide-core::agent_state, never reconstructed by the shell. */
export type AgentState = {
  session: { group: SessionGroup; line: string | null; unfinished: boolean };
  attention: boolean; needs_you: boolean; root: boolean;
  title_emphasized: boolean; selection_emphasizes_title: boolean;
  asking: boolean; working: boolean; waits_on_children: boolean;
  chip_tone: StatusTone; mark_tone: StatusTone;
  line: { text: string; mode: LineMode; tone: StatusTone; pull_request?: number; subject?: AskSubject } | null;
  branch_badge: string | null;
  bucket: "turn" | "working" | "delegating" | "resting";
  attention_rank: number;
  search_tone: "attention" | "working" | "done" | "muted";
  subtree: "working" | "waiting" | "unread" | "unknown" | "quiet";
  link: "working" | "question" | "idle"; link_rank: 0 | 1 | 2;
  verb: RequestVerb; request_todo: boolean; descendant_asking: number; request_since: number | null;
  /** A Needs You row's second line: a verb and what to do; `more` counts the other asks under the same root. */
  ask: { verb: RaiseVerb; what: string | null; more: number; subject?: AskSubject } | null;
  /** Where the row stands among its siblings in a tree: asking, working, finished unread, the rest. */
  tree_rank: number;
};

/** What the operator does about a raised descendant, in lead order (`escalation::Verb`). */
export type RaiseVerb = "approval" | "answer" | "confirm" | "draft";
/** The one state every PR mark draws, worst first (`model::PrState`, docs/status-model.md, Pull request visual states). */
export type PrState = "failed" | "pending" | "mergeable" | "draft" | "merged" | "closed";
/**
 * One pull request of a session's list (`family::SessionPull`): `own` when the session itself holds or made it,
 * `holders` naming who does, `stale` when GitHub could not be read again or its list no longer holds it.
 */
export type SessionPull = { url: string; number: number; title: string; state: PrState; own: boolean; holders: string[]; stale: boolean; last_read_at_unix_ms: number | null; reference?: ChangeRequestRef | null };
/** A repository as its code host's unit names it (`code_host::RepositoryRef`): the host's key, its server and its path there. */
export type RepositoryRef = { host: string; authority: string; path: string };
/**
 * A change request as its host's unit named it (`code_host::ChangeRequestRef`): the screen compares two by `key`, writes the
 * number as `label` (`#12`, `!12`) and opens the pages the unit made; it never reads an address again to find these. Absent
 * beside an address no registered host reads, and from a core older than references.
 */
export type ChangeRequestRef = { repository: RepositoryRef; number: number; key: string; label: string; url: string; checks_url: string; files_url: string };
/** A session's pull requests and every descendant's, worst first; `omitted` counts those past the core's cap. */
export type SessionPulls = { pulls: SessionPull[]; omitted?: number };

/** One raised descendant as its lineage root shows it (`escalation::RaisedAsk`). */
export type RaisedAsk = {
  verb: RaiseVerb;
  what: string | null;
  /** A question the core asks for the raised descendant (`AskSubject`), worded in place of `what`. */
  subject?: AskSubject;
  /** The raised descendant itself, where a tree draws the ask. */
  raised_pane_id: string;
  /** The raised descendant's title; drafts may name its parent as the holder. */
  origin_title?: string;
  /** The agent the band names: the raised descendant, or for a draft the parent holding it. */
  pane_id: string;
  title: string;
  agent_kind: string;
  open_pane_id: string;
  /** The device that pane is on; absent for the core's own machine. A device that is not connected publishes no rows to look it up in. */
  open_device_id?: string;
  since_unix_ms: number | null;
  unreceived_by?: string;
  path: string[];
  checkout: string | null;
  human_notice: boolean;
};

/** What Hide AI started an agent for, as codes the screen words (`memory_promote`, the card `m72`). */
export type HideAiTask = { kind: string; target?: string };

/**
 * The screen that owns what a Hide AI task does (PRD hide-ai-work-home D-10); a kind the core has no home for carries none.
 * A Memory promotion or a suggestion's home is the Hide AI tool's 제안 tab, where it is one of the rows (PRD hide-ai-suggestions D-02, B2);
 * an automation run's is the automation screen, where its terminal is (PRD automations D-11, B15).
 */
export type HideAiHome = "suggestions" | "automations";

/** What the home waits for the operator to do, beyond what the agent itself asks (D-14); the core decides it. */
/** `branch_ready`: the agent committed on its branch and the operator decides (PRD hide-ai-branch-first-apply B3). */
export type HomeTurn = { kind: "pr_review" | "ci_failed"; pr_number: number } | { kind: "branch_ready" };

/**
 * Hide AI started this agent (PRD hide-ai-origin-mark D-01); `task` is absent for a start that named none.
 * With a `home` the row belongs to that screen: it is listed only while the operator has something to do,
 * `workspace_id` names the catalog Project whose home shows it and `turn` what that home waits for.
 */
export type HideAi = { task?: HideAiTask; home?: HideAiHome; workspace_id?: string; turn?: HomeTurn; once?: boolean };

/**
 * The connection that started a row's root (PRD hide-external-control D-09, D-15): it names where the work came from and owns nothing, since every connection's work is the operator's (PRD external-connections D-12).
 */
export type ToolWork = { connection: string; name: string };

/** A checkout Hide AI made for an agent it started, joined to a checkout by device and path. */
/** A checkout Hide made for Hide AI's agent, or for one a connection started (`tool`, its name). */
export type HideAiCheckout = { device_id: string; path: string; task?: HideAiTask; tool?: string };

export type ThreadCapability = "none" | "pending" | "ready";

/** One agent's turn as the core makes it (`AgentTurnSnapshot`). Waiting is not working: nothing of it can be stopped. */
export type RowTurn = {
  phase: "working" | "asking" | "waiting" | "resting" | "unknown";
  asks?: "permission" | "question";
  waits_on?: "background" | "children" | "subagents" | "reply";
  /** When the core saw this turn begin (epoch ms); absent at rest and for a turn whose start it did not see. */
  started_at_unix_ms?: number;
  /** At rest, the start of the last turn (else the session's latest request), which a resting row counts from; absent while a turn runs and from a core that predates it. */
  rested_start_unix_ms?: number;
  ended?: "done" | "interrupted" | "never_ran";
  left: { background: number; children: number; subagents: number };
};

/** A Hide Bot thread a press opens (`BotThreadRef`): its bot, absent for the default bot's, and its number. */
export type BotThreadRef = { bot?: string; thread: number };

export type AgentRow = {
  /** Absent on older cores; the shell offers no conversation toggle then. */
  thread_capability?: ThreadCapability;
  /** Opaque identity, also for readers whose reference is a path. */
  thread_identity?: string;
  /** Set by the core from the coordination record of the spawn, never from a branch name. */
  hide_ai?: HideAi;
  /** An external tool started this agent, or an agent of the tool started it under itself; set by the core from the same record. */
  tool?: ToolWork;
  /** The operator's lists leave this row out (`agent_state::listed_for_operator`); the core's scopes already did, and the phone reads it. */
  unlisted?: boolean;
  resolved?: { at_unix_ms: number; source: "operator" | "automatic" } | null;
  /** Resolved within the last 24 hours, so Sessions still lists it. */
  resolved_recent?: boolean;
  /** The operator's ★ or a read, unanswered ask, and since when it waits (PRD revisit-group). */
  revisit?: { starred: boolean; read_ask: boolean; since_unix_ms: number } | null;
  escalation?: { cause: "parent_blocked" | "draft" | "child_blocked" | "observer_unconfirmed" | "input_unconfirmed" | "human_turn"; letter_id: string | null; since_unix_ms: number | null; human_notice: boolean } | null;
  /** How many letters wait on this pane for a possible draft or a composer no read finds, once it has rested; absent while none waits (docs/delivery.md). */
  letters_waiting?: number;
  /** How many of Hide's own notices wait there for the same reasons, on the same mark; absent while none waits. */
  notices_waiting?: number;
  /** Why they wait: `draft`, which Deliver now lets through, or `unreadable`, a pane too narrow or covered for its composer to be read. */
  letters_reason?: MissionLettersHeldFor;
  /** On a lineage root: every raised descendant, lead first. */
  raised?: RaisedAsk[];
  /** The one mark a folded parent wears for its descendants: raised, else working, else none. */
  descendant_mark?: { kind: "raised" | "working"; count: number } | null;
  /** The pull requests this row's session holds or made and every descendant's, live or ended (`agent_state::work::family`); every PR mark of the row draws this list. */
  pulls?: SessionPulls | null;
  state: AgentState;
  id: string;
  pane_id: string;
  identity_label: string;
  /** The name of the profile the agent runs with (`b`), absent on its agent's built-in default; the title stays the default's (PRD agent-profiles B17). */
  profile?: string;
  /** Conversation display provenance, independent of lifecycle and hook health. */
  record_connection?: "checking" | "confirmed" | "unconfirmed";
  record_summary?: string;
  /** The name the engine knows the agent by (`hide agent spawn --name`); absent when it was given none. */
  given_name?: string;
  agent_kind: string;
  /** The checkout that physically owns this pane. */
  checkout_label?: string | null;
  /** The machine the row's pane is on and the id that machine gives the pane (`w9J:p52`), published by the core on every row. */
  device_id: string;
  device_pane_id: string;
  /** Presentation-only device name attached by `allAgents`. */
  device_label?: string;
  mark: RowMark;
  group: string;
  /** The Views this agent opened that the operator has not looked at (PRD unseen-agent-views D-14); absent when none. */
  look?: LookAt;
  status_code: AgentStatusCode;
  detail?: string | null;
  /** Everything the agent last said through its hooks, uncut: the request, then the progress, one per line; absent when it said nothing. */
  message?: string | null;
  /** Native unanswered question/plan, bounded and session/state-proven by the core. */
  user_turn?: UserTurnFact;
  /** What the permission request the agent waits on asks to run, as its hook named it (Codex); the phone's approval card shows it. */
  asked?: { command: string; cut?: boolean };
  /** A question the core asks on this row for the agent (`AskSubject`); the row then has no sentence of its own. */
  ask_subject?: AskSubject;
  /** The questions the session put to the operator that still wait and that the operator sent nothing since, oldest first (`OpenAsksSnapshot`, status-model.md: A question still waiting): the row's `?N`, the pane's mark and the turn card's list; absent while none does. */
  open_asks?: OpenAsks;
  /** The person's turn this row leads with, its own or a descendant's (PRD ask-human); absent when none stands. */
  human_turn?: HumanTurnLead;
  /** When the core last saw this agent change state (epoch ms), retained for state ordering. */
  changed_at_unix_ms: number | null;
  /** Latest actual native request in the proven session (epoch ms). Absent when unknown; never fall back to state observation time. */
  last_prompt_at_unix_ms?: number | null;
  /** The core's ordering key: `changed_at_unix_ms` as thirteen digits, else the engine's state sequence zero-padded, so it sorts as text. */
  last_activity?: string;
  emphasized: boolean;
  unread: boolean;
  requires_close_confirmation?: boolean;
  requires_close_status_check?: boolean;
  unknown?: boolean;
  demand?: string;
  activity?: string;
  /** The agent's turn, the one answer for whether it works, asks, waits or rests and since when (`AgentTurnSnapshot`,
   * docs/adr/0064-one-turn-per-agent.md). */
  turn?: RowTurn;
  /** Work another agent delegated; ordinary children are Working or Seen, with core escalation as the exception (docs/status-model.md). */
  delegated?: boolean;
  lineage_parent_pane_id?: string | null;
  /** Present on a fork the operator made with Fork agent: where it came from (PRD fork-operator-root). */
  forked_from?: ForkSource | null;
  /** The ancestors from the lineage root down to the parent, root first. */
  lineage_path_pane_ids?: string[];
  lineage_child_pane_ids?: string[];
  /** Every live descendant pane in the order closing this row takes them, deepest first; absent when none (PRD close-agent-subtree D-20). */
  close_descendant_pane_ids?: string[];
  /** What every live descendant is doing, counted by state; unknown activity is in none. */
  descendant_counts?: DescendantCounts;
  direct_child_counts?: DescendantCounts;
  /** Why a quiet row waits instead of being done or stopped: drawn as the still working dot in Working (docs/status-model.md); absent when it does not. */
  wait?: AgentWait;
  /** The background tasks a finished turn left running, which its line ends with (status-marks D-19); absent when none. */
  background_left?: number;
  /** The descendants still working under a root whose finished turn the operator has not read, which its line ends with; absent when none. */
  children_left?: number;
  /** How many subagents its session runs inside itself now, counted on its children chip; absent when none run and when Hide cannot read the count (docs/UI_BEHAVIOR.md, Subagents). */
  subagents?: number;
  /** The subagents counted in `subagents`, oldest first, as many as the core lists (it may list fewer than it counts); absent when none run. */
  subagent_rows?: SubagentRow[];
  /** The subagents still running under a finished turn the operator has not read, which its line ends with; absent when none. */
  subagents_left?: number;
  /** The open questions the operator already read that wait behind an unread row's own news or ask, `외 N건` at its line's end; absent at none and on every read row (docs/status-model.md, A question still waiting). */
  asks_behind?: number;
  /** How many things its `wait` waits on, which its line counts (`자식 2개 기다림`); absent for running checks and when it waits for nothing. */
  wait_count?: number;
  /** How many of its own subagents its wait waits on too, which a children wait's line adds (`자식 1개 · 서브에이전트 2개 기다림`); absent when none. */
  wait_subagents?: number;
  /** How deep under its lineage root; a root is 0. */
  lineage_depth?: number;
  /** Whether the operator has this row's descendants folded away; folded is the default. */
  lineage_collapsed?: boolean;
  /** The checkout this row runs in, set only when it differs from its parent's. */
  lineage_worktree_badge?: string | null;
  /** Present only while Hide holds this agent asleep (PRD agent-sleep); absent when awake. */
  sleep?: AgentSleep;
  /** The conversation id the engine recorded for this agent; absent when it recorded none. */
  session_id?: string | null;
  /** The agent searches its own conversation, so ⌘F asks the core where the search goes (`pane_find_open`). */
  own_find?: boolean;
  /** The request view's block (`AgentRequestSnapshot`); absent on a row the core has not laid it on. */
  request?: AgentRequest;
};

export const USER_TURN_KINDS = ["plan_approval", "question"] as const;
export type UserTurnFact = {
  kind: typeof USER_TURN_KINDS[number];
  /** `notes` is each choice's line under its label, absent when the agent wrote none; `pick_one` says the record asks one question whose one choice is picked (`hide_session::turns::UserTurnContent`). */
  content: { text: string; choices: string[]; notes?: string[]; pick_one?: boolean; truncated: boolean } | null;
};

export const ASK_SUBJECT_CAUSES = ["plan_review", "mission_decision", "mission_attention", "input_unconfirmed", "human_turn", "open_ask", "child_unanswered", "screen"] as const;
/** What stopped an agent on a screen only a person ends, as the rule its screen matched names it (`hide_screen_rules::Asks`, `screen_asks` in snapshot-wire-enums.json). */
export const SCREEN_ASKS = ["folder_trust", "sign_in", "another_account", "refused_send", "usage_limit"] as const;
export type ScreenAsks = (typeof SCREEN_ASKS)[number];
/** A question the core asks on a row for the agent (`AskSubject`), which every surface words in the interface language: a plan waiting for review, the decision a Conductor's mission waits on, a mission node waiting on the operator to look (its title and why), a brief or letter Hide typed that the agent never took, or a step only a person can take that the agent declared (`hide agent ask-human`, PRD ask-human): its declaration, kind, place and the device's name, absent for this machine, or what stopped the agent on a screen only a person ends (`screen`). */
export type AskSubject = { cause: "plan_review"; steps: number } | { cause: "mission_decision"; line: string; views?: number } | { cause: "mission_attention"; node: string; reason: MissionAttentionReason; unmet?: number } | { cause: "input_unconfirmed"; input: "brief" | "letter"; spent: boolean; held: boolean } | { cause: "human_turn"; id: string; kind: HumanKind; place: string; device?: string } | { cause: "open_ask"; id: string; line: string; quote?: string } | { cause: "child_unanswered"; child: string; answer_here?: boolean } | { cause: "screen"; asks: ScreenAsks };
/** The questions a row's session put to the operator that still wait (`OpenAsksSnapshot`). */
export type OpenAsks = { session: WorkSession; items: OpenAsk[] };
/** One question that still waits on the operator; `id` is the record's, which 무시하기 names; `quote` is the sentence of the agent's answer that asks it, absent on one recorded before Hide kept it. */
export type OpenAsk = { id: string; text: string; at_unix_ms: number; quote?: string };

export const HUMAN_KINDS = ["auth", "permission", "install"] as const;
/** What a person's turn asks for (`contracts/snapshot-wire-enums.json`: `human_kind`): a sign-in or unlock, a permission, or the confirm of an install an agent asked for with `hide skill` / `hide mcp`, which the core lays itself. */
export type HumanKind = typeof HUMAN_KINDS[number];

/**
 * The person's turn a row leads with (`HumanTurnLead`, PRD ask-human D-09,
 * D-17, D-20): on the agent that declared it and on its lineage root. Done
 * settles `id`; `device_id` is where the declaring pane runs, absent for
 * this machine, and Done waits while it is not connected (D-21).
 */
export type HumanTurnLead = { id: string; kind: HumanKind; place: string; pane_id: string; title: string; device_id?: string; since_unix_ms: number | null; own: boolean };

/** How the label read a turn's end (`LabelEnd`). */
export type LabelEnd = "working" | "question" | "blocked" | "done" | "waiting" | "unfinished" | "limited";

/** What a row asks of the operator now (`RequestVerb`), in the order the request view draws its groups. */
export type RequestVerb = "answer" | "blocked" | "fix" | "review" | "stopped" | "result" | "working" | "waiting" | "idle";

export type SessionGroup = "needs_you" | "working" | "done" | "idle" | "resolved";

/** Who sent the request a row shows (`RequestSender`). */
export type RequestSender = { kind: "operator" } | { kind: "named"; name: string } | { kind: "agent" };

/** The request view's part of an agent row (`AgentRequestSnapshot`, PRD overview-request-view). */
export type AgentRequest = {
  verb: RequestVerb;
  /** When the row took this verb; kept across a restart (D-40). */
  verb_since_unix_ms: number;
  /** The label's line for the turn (B18, B47); absent with summaries off or no analysis. */
  line?: string;
  /** How the label read the turn's end (`contracts/snapshot-wire-enums.json`: `label_end`). */
  end?: LabelEnd;
  /** The operator's last request, else the last one another agent sent. */
  request: { text: string; cut: boolean; images: number; at_unix_ms: number; sender: RequestSender } | null;
  /** The shown request in one line: the label's summary of it, or its own first line until there is one (PRD pane-last-request D-16). */
  request_summary?: string | null;
  /** Up to two turns before the shown request, newest first, for the turn card. */
  recent_turns?: AgentTurn[];
  /** Who sent a request after the operator's last one (B4). */
  later_by: RequestSender | null;
  /** The chip first (D-46), then the other live ones, then settled ones. */
  pull_requests: AgentPullRequest[];
  /** The agent's answer to the shown request once its turn is over (`TurnAnswerSnapshot`), for the turn card. */
  answer?: TurnAnswer;
  /** The letters and started agents since the shown request (`LettersSinceSnapshot`). */
  letters?: LettersSince;
};

/** The agent's answer to the shown request: the label's line and the head of its last message. */
export type TurnAnswer = {
  /** The shown request's offset, which names the turn when the whole answer is read (`turn_answer_read`). */
  offset: number;
  end?: LabelEnd;
  line?: string;
  head?: string;
  /** The message says more than `head` and can be read whole. */
  whole: boolean;
  at_unix_ms: number;
};

/** Which way a card line went, seen from the row's pane (`LetterDirection`). */
export type LetterDirection = "sent" | "received" | "started";

/** What a card line is marked with (`LetterMark`). */
export type LetterMark = "waiting_answer" | "reply" | "block" | "report" | "question" | "progress";

/** One line of the turn card's letter list (`LetterLineSnapshot`). */
export type LetterLine = { direction: LetterDirection; peer: RequestSender; mark?: LetterMark; line?: string; at_unix_ms: number };

/**
 * One agent the pane worked with since the request (`PeerLineSnapshot`): what
 * it last said that matters, or what the pane last sent it, with how many
 * blocks went between them and whether the pane started it.
 */
export type PeerLine = { peer: RequestSender; mark?: LetterMark; line?: string; at_unix_ms: number; blocks?: number; started?: boolean };

/**
 * The letters since the shown request: a line per agent (at most six, the
 * rest counted), and for the whole list the newest eight lines oldest first,
 * interim reports only counted.
 */
export type LettersSince = { total: number; progress: number; letters: number; recent: LetterLine[]; peers: PeerLine[]; more_peers: number };

/** A question a later turn put to the operator (`AskedSnapshot`); `current` when it ended the newest turn. */

/** The whole answer the operator opened on a turn card (`turn_answer`), one at a time. */
export type TurnAnswerRead = { pane_id: string | null; offset: number | null; phase: "reading" | "ready" | "failed" | null; text: string | null };

/** A turn before the shown request (`TurnSnapshot`): the label's summary of its request and how it ended. */
export type AgentTurn = {
  request: string | null;
  end: LabelEnd | null;
  line: string | null;
  at_unix_ms: number;
};

/** One of a row's pull requests (`AgentPullRequestSnapshot`). */
export type AgentPullRequest = {
  number: number;
  /** The reference its host's unit made, by which its lines name it (`MR !12`); absent while the list carried none. */
  reference?: ChangeRequestRef;
  title: string;
  url: string;
  badge: PullRequest["badge"];
  checks: NonNullable<PullRequest["checks"]>;
  review?: PullRequest["review"];
  head_branch: string;
  closing_issues: IssueReference[];
  /** Drawn as the row's chip or counted in its `+N` (D-43). */
  live: boolean;
  /** This row holds the pull request's duty (D-31). */
  duty: boolean;
  /** The row's session made it, as opposed to its branch having it. */
  created: boolean;
  settled_at_unix_ms: number | null;
};

/** A sleeping agent's state (`AgentSleepSnapshot`): the row and the pane draw it. */
export type AgentSleep = {
  state: "sleeping" | "waking" | "failed";
  /** Why the last wake failed, in plain words or as a start refusal code (`startReason`); set only when `failed`. */
  reason?: string | null;
  /** When it fell asleep, in Unix milliseconds. */
  since_unix_ms: number;
  /** The last progress line it reported before it slept. */
  progress?: string | null;
  /** Why Hide put it to sleep, when its hover says so; absent otherwise. */
  cause?: SleepCause | null;
  /** The open wait it sleeps on, the line under its row (PRD core-wait D-15, B18); absent for one asleep with no wait. */
  wait?: SleepWait | null;
};

/** What a sleeping agent waits on (`WaitLine`): its target, its deadline and, for a pull request or its CI, how its code host writes it. */
export type SleepWait = {
  target: MissionWaitTarget;
  until_unix_ms: number;
  reference?: MissionWaitReference | null;
  /** The value a wait on free memory's machine cannot give now; absent while it reads. */
  unread?: MemoryUnread;
  /** A wait on a command's last run, while it has one (mission-151). */
  last_run?: RunSeen;
  /** A wait on a command's command on one short line, as the core cuts it for every list (operator decision d1). */
  run_short?: string;
};

/** Why Hide put an agent to sleep (`contracts/snapshot-wire-enums.json`: `sleep_cause`): its machine was short of memory. */
export type SleepCause = "memory_pressure";

/**
 * Where a fork came from (`ForkSourceSnapshot`): the source's pane and title while
 * the source runs the conversation it was forked from; both absent once it closed
 * or moved on, and the mark then names no pane and opens nothing.
 */
export type ForkSource = { pane_id?: string | null; label?: string | null };

/**
 * What the pane menu and header know about forking this pane (`PaneForkSnapshot`):
 * `available` offers Fork agent and Fork agent to the side, `reason` says why a
 * forkable agent cannot fork yet, and `forked_from` is present on a fork.
 */
/** Why Sleep agent or Fork is disabled now, as a code (`AgentActionRefusal`); the web words it by `agentActionRefusal.<code>`. */
export type AgentActionRefusal = "unsupported" | "core_machine_only" | "asleep" | "working" | "waiting_for_you" | "unknown_activity" | "no_conversation";

export type PaneFork = { available: boolean; reason?: AgentActionRefusal | null; forked_from?: ForkSource | null };

/** Where the pane menu's fork puts the fork: its own tab, or beside the source. */
export type ForkPlacement = "tab" | "side";

/** The pane menu's Sleep agent item (`AgentSleepActionSnapshot`); absent where it does not apply. */
export type AgentSleepAction = { available: boolean; reason?: AgentActionRefusal | null };

export type DescendantCounts = { error: number; approval: number; question: number; working: number; done: number };

/** One agent in a line of them: a pane header chip or a lineage step's sibling (`AgentChipSnapshot`). */
export type AgentChip = {
  tone: StatusTone;
  pane_id: string;
  label: string;
  checkout_label?: string | null;
  detail: string | null;
  status_word_visible: boolean;
  agent_kind: string;
  demand: string;
  activity: string;
  emphasized: boolean;
  mark: RowMark;
  status_code: AgentStatusCode;
  delegated: boolean;
};

/** What a pane's agent delegated (`PaneChildrenSnapshot`); absent on a pane with no agent. */
export type PaneChildren = {
  instrumented: boolean;
  uninstrumented_reason: string | null;
  uninstrumented_label: string | null;
  chips: AgentChip[];
  /** Whether Hide hears this pane's session; absent for an agent with no connection to judge. */
  connection?: PaneConnection | null;
};

/**
 * Why a session is not connected: `codex_shared_server`, `started_before_hide`, `setup_needed` (fix it in Settings, no
 * Reopen), `update_agent` (the machine's copy of the agent is older than Hide's minimum; `update` says how to update it),
 * `session_unreadable` (Hide cannot read the session, so letters and mission answers to it wait; a new session fixes it),
 * or `in_background` (the agent moved its conversation to its own background session outside the pane, so no letter
 * reaches it; resuming the session in the pane brings it back, no Reopen).
 */
export type PaneConnectionReason =
  | "codex_shared_server"
  | "started_before_hide"
  | "setup_needed"
  | "update_agent"
  | "session_unreadable"
  | "in_background";

/** `PaneConnectionSnapshot`: `reason` is present exactly when `connected` is false; `reopen` is the last Reopen of the pane. */
export type PaneConnection = {
  connected: boolean;
  /** Whether the popover offers Reopen: false for `setup_needed` and for a pane on another device. */
  can_reopen: boolean;
  reason: PaneConnectionReason | null;
  reopen: { state: "pending" } | { state: "failed"; reason: PaneReopenFailure } | null;
  /** What updates the agent, present exactly when `reason` is `update_agent`. */
  update?: AgentUpdate | null;
};

/**
 * `hide_kit::AgentUpdate`: the found copy of an agent's CLI is older than Hide's minimum. `command` is the vendor's
 * command for how that copy was installed, absent when Hide cannot tell; the screen then links the install page.
 */
export type AgentUpdate = { installed: string; minimum: string; path: string; command?: string | null };

export type PaneReopenFailure = "start_refused" | "session_gone" | "codex_unread" | "agent_busy" | "end_refused";

/** One step of a pane's lineage, root first and ending at the pane itself. */
export type LineageStep = { pane_id: string; label: string; siblings: AgentChip[] };

/** The core's outcome of the latest pane focus that carried a request id. */
export type PaneFocusRequest = {
  request_id: string;
  target_pane_id: string;
  phase: "pending" | "succeeded" | "failed" | string;
  message: string | null;
  retryable: boolean;
};

export type PullRequest = {
  number: number;
  title: string;
  url: string;
  /** `url` as its host's unit names it, with the label and the pages the screen opens. */
  reference?: ChangeRequestRef | null;
  badge: "merged" | "closed" | "review" | "open";
  review: "review_required" | "changes_requested" | "approved" | null;
  is_draft: boolean;
  /** The CI rollup; unknown and absent checks never read as a pass (`PullRequestChecks`). */
  checks?: "unknown" | "none" | "pending" | "failed" | "passing";
  merged_at_unix_ms?: number | null;
  updated_at_unix_ms?: number | null;
  /** When GitHub made it: the timeline's `PR 열림` row (PRD pr-card-and-session-record-redesign B5). */
  created_at_unix_ms?: number | null;
  /** The branch the pull request comes from. */
  head_branch?: string;
  /** The issues its body closes when it merges, as GitHub reads the body. */
  closing_issues?: IssueReference[];
  /** The one state its mark draws, decided by the core (`PrState::of`). */
  state: PrState;
  /** The branch it merges into. */
  base_branch?: string;
  /** The GitHub values the PRs tool's list and the card read (`PullRequestWork`). */
  work?: PullRequestWork;
};

export type MergeState = "unknown" | "clean" | "has_hooks" | "unstable" | "dirty" | "behind" | "blocked" | "draft";

/** The values `gh` gave beyond badge, checks and review (`PullRequestWork`). */
export type PullRequestWork = {
  author: string | null;
  author_is_bot: boolean;
  /** The signed-in account wrote it; null while the account could not be read. */
  mine: boolean | null;
  merge_state: MergeState;
  review_requests: { kind: "user" | "team"; name: string }[];
  /** `unknown` while the question that tells could not be answered. */
  asked_of_me: "unknown" | "none" | "direct" | "team";
  failed_checks: { name: string | null; url: string | null }[];
  pending_checks: number;
  /** Disjoint counts from the open head's GitHub rollup; absent until read. */
  check_counts?: { total: number; passed: number; failed: number; running: number; waiting: number; skipped: number; unknown: number } | null;
  /** Its place in the base branch's merge queue; `unknown` while the queue could not be read. */
  queue: { state: "unknown" | "not_queued" | "unsupported" } | { state: "at"; position: number };
  review_requested_at_unix_ms: number | null;
  /** Each reviewer and where they stand, approvals and change requests first; null while unknown (never "nobody"). Settled pull requests have none (PRD pr-review-status). */
  reviewers?: PrReviewer[] | null;
  /** Reviewers past the list's cap, counted only (`+N`). */
  reviewers_more?: number;
  /** The approvals the base requires; null when review is not required or the count could not be read (no `n/m` then). */
  required_approvals?: number | null;
};

/** Where one reviewer stands (`PrReviewerState`): a pending request wins over an earlier review. */
export type PrReviewerState = "changes_requested" | "approved" | "requested" | "commented" | "dismissed";

/** One person or team a pull request's review involves (`PrReviewer`). */
export type PrReviewer = { login: string; team: boolean; state: PrReviewerState; at_unix_ms: number | null };

/** What a pull request's card reads beyond the list, per head commit (`PrCardSnapshot`). */
export type PrCard = {
  workspace_id: string;
  number: number;
  /** The pull request's host and the operations it offers (`HostDeclaration`); absent until a card read placed the project, and from a core older than hosts, which read GitHub alone. */
  host?: HostDeclaration | null;
  reading: boolean;
  head: string | null;
  body: string | null;
  files: { path: string; additions: number; deletions: number; generated: boolean }[] | null;
  files_total: number;
  threads: { reviewer: string | null; path: string; line: number | null; text: string }[] | null;
  /** `host_sets_method`: the host merges by its own settings' method and applies none Hide sends, so the confirm line names none; absent from GitHub and an older core. */
  merge: { methods: PrMergeMethod[]; queue: boolean; can_merge: boolean; host_sets_method?: boolean } | null;
  /** Parts the last read could not get. */
  failed: ("body" | "files" | "threads")[];
  /** When the head's last check run finished, for the timeline's check row (PRD pr-card-and-session-record-redesign D-15); absent until the card read it or when no check ran. */
  checks_completed_at_unix_ms?: number;
  /** When the latest approval or change request was submitted, for the timeline's review row; absent until read or without one. */
  review_at_unix_ms?: number;
  write: PrWrite | null;
};

export type PrMergeMethod = "merge" | "squash" | "rebase";

/** The Merge or branch update asked for from a card, and how it went (`PrWriteSnapshot`). */
export type PrWrite = {
  action: "merge" | "update_branch";
  head: string;
  method: PrMergeMethod | null;
  phase: "working" | "done" | "failed";
  reason: "head_moved" | "denied" | "conflict" | "not_mergeable" | "unreachable" | "unsupported" | "auto_merge" | "budget_spent" | "failed" | null;
};

/** Why a `gh` lookup failed, as the core names it; the catalogs word each (issueSettings.gh*). */
export type GithubFailureCategory = "not_installed" | "outdated" | "not_logged_in" | "no_github_remote" | "network_or_rate_limit";

/** How a repository's `gh` lookup is doing, apart from what it found (`GithubStatusSnapshot`). */
export type GithubStatus = {
  failure_category: GithubFailureCategory | null;
  available: boolean;
  loading: boolean;
  stale: boolean;
  last_success_at_unix_ms: number | null;
  /** The extra questions of the last read that went unanswered while the pull request list was read (`ExtraQuery`). */
  unread_queries?: ExtraQuery[];
  /** The host whose read this is; absent before any host answered, for a project no host reads, and from a core older than hosts, which read GitHub alone. */
  host?: HostDeclaration | null;
  /** The repository the read named, as its host stores it (`owner/name`, `gitlab.com/group/project`), with its own page; absent before a read named it or while its server is not known. */
  repository?: { name: string; url: string } | null;
};

/** A code host as the core declares it (`code_host::HostDeclaration`): its key, the optional operations it offers (an action not named here is refused by the core), and how it is reached. */
export type HostDeclaration = {
  key: string;
  /** The host as the screen names it (`GitHub`, `GitLab`). */
  name: string;
  operations: HostOperation[];
  access: { program: string; minimum_version: string; sign_in: string };
};

export type HostOperation =
  | "merge"
  | "update_branch"
  | "edit_body"
  | "merge_proof"
  | "base_policy"
  | "commit_checks"
  | "failed_log"
  | "by_number"
  | "handover"
  | "issues"
  | "search"
  | "watch";

/** A question the pull request read asks beside the list: the signed-in account, the review requests, the merge queue, each reviewer's latest review. */
export type ExtraQuery = "account" | "review_requests" | "merge_queue" | "reviews";

export type IssueReference = { repository: string; number: number };

/** One GitHub issue as `gh` reported it (`IssueSnapshot`); `state` is `OPEN` or `CLOSED`. */
export type Issue = {
  reference: IssueReference;
  title: string;
  url: string;
  state: string;
  project_status: string | null;
  updated_at_unix_ms: number | null;
  created_at_unix_ms: number | null;
  /** Absent when the issue has none; the web reads a task's labels, not these. */
  labels?: IssueLabel[];
};

/** The issue a checkout is linked to and where the link came from (`IssueLinkSnapshot`). */
/** `source` is where the link came from, as a code (`manual`, `pane_token`, `branch_setting`, `pr_body`, `branch_name`). */
export type IssueLink = { issue: Issue; source: string };

/** A project's open issues, capped by the core (`ProjectIssuesSnapshot`). */
export type ProjectIssues = { repository: string | null; issues: Issue[]; overflow: boolean };

/**
 * One task of a project's source, in the core's source-neutral shape
 * (`TaskSnapshot`, PRD task-agents-views D-14). The web reads no source's own
 * shape: `source` is `github` or `local`, and a later source is drawn the same way.
 */
export type Task = {
  key: string;
  source: string;
  /** The id the source shows (`#N`, `owner/repo#N` for another repository, `L-N` for a local issue), or null when it has none. */
  id: string | null;
  url: string | null;
  title: string;
  open: boolean;
  /** When the source last changed it, for the backlog's order and age. */
  updated_at_unix_ms?: number | null;
  created_at_unix_ms?: number | null;
  /** Actual closure time; editing a closed issue does not reset it. */
  closed_at_unix_ms?: number | null;
  /** The open tasks this one waits on, possibly of another project (`TaskRefSnapshot`). */
  blocked_by?: TaskRef[];
  /** GitHub's sub-issues of this task with its own progress count; absent when it has none (`TaskSubIssuesSnapshot`). */
  sub_issues?: TaskSubIssues | null;
  /** The source's labels in its order, read with the list; absent when it has none, as every Local issue (`TaskLabel`). */
  labels?: IssueLabel[];
  author?: string | null;
  assignees?: string[];
};

/** GitHub's `completed` of `total` sub-issues, and the sub-issues themselves. */
export type TaskSubIssues = { total: number; completed: number; items: TaskSubIssue[] };

/** One sub-issue, by the key a pull request's closing reference names it with. */
export type TaskSubIssue = { key: string; id: string | null; title: string; open: boolean };

/** Another task, by its key and the id this task's source shows for it. */
export type TaskRef = { key: string; id: string | null };

/** Where a project's tasks come from and how the last read went (`TaskSourceSnapshot`). */
export type TaskSource = {
  kind: string;
  label: string;
  name: string | null;
  /** No read has answered yet. */
  reading: boolean;
  /** The last read failed; the tasks are the answer before it. */
  failure: string | null;
  last_read_at_unix_ms: number | null;
  /** The operator chose this source from the project's Issue source menu rather than the default. */
  chosen?: boolean;
  /** A GitHub source's repository is public; absent when GitHub has not said (`공개일 수 있음`) and for Local. */
  public?: boolean;
};

/** A project's tasks (`ProjectTasksSnapshot`); `source` is null only for a device's project. */
export type ProjectTasks = {
  source: TaskSource | null;
  sources?: TaskSource[];
  tasks: Task[];
  overflow: boolean;
};

/** How starting work from an issue behaves (`IssueSettingsSnapshot`, Settings › Issues). */
export type IssueSettings = {
  ai_worktree_name: boolean;
  closes_instruction: boolean;
};

/**
 * The agent kind and each kind's model the last start chose (`ui_state.agent_start`,
 * PRD home-device-rail D-18): every start surface preselects them. Null kind and no
 * model mean the CLI's own default.
 */
export type AgentStartChoice = {
  kind: string | null;
  models: Partial<Record<string, string>>;
};

/** A label as the issue's source colours it (`TaskLabel`); `color` is six hex digits. */
export type IssueLabel = { name: string; color: string | null };

export type IssueComment = { author: string | null; created_at_unix_ms: number | null; body: string };

/**
 * One issue as its panel and the Start dialog read it (`IssueDetailSnapshot`):
 * the body, and for a GitHub issue its labels, author, assignees and latest
 * comments. The fields past `message` are empty until `ready`.
 */
export type IssueDetail = {
  workspace_id: string;
  device_id: string;
  task_key: string;
  phase: "reading" | "ready" | "failed";
  body: string | null;
  /** A `local_issue.*` code, or `issue_detail.read_failed` for a GitHub read; `gh`'s words stay in the core's log. */
  failure: string | null;
  labels: IssueLabel[];
  author: string | null;
  created_at_unix_ms: number | null;
  assignees: string[];
  /** Absent for a source with no comments (Local). */
  comment_count: number | null;
  comments: IssueComment[];
  comments_cursor?: string | null;
  comments_has_more?: boolean;
  comments_limited?: boolean;
  comments_loading?: boolean;
};

/** The Overview's issue work in flight (`IssueWorkSnapshot`), one slot each. */
export type IssueWork = {
  /** Items the backlog added this run, by the web's intent key (PRD overview-device-tasks D-10, D-34). */
  backlog?: BacklogItem[];
  /** The last `되돌리기`. */
  undo?: BacklogUndo | null;
  /** Where each selected workspace/device/item came from (`backlog_origin`); kept while any window shows that owner. */
  origins?: BacklogOrigin[];
  /** Local flags belong to their device; GitHub repository/number flags have a null device (B27). */
  missed_keys?: { task_key: string; device_id: string | null }[];
  /** Every GitHub issue key Hide made for the backlog: only these and memos show `되돌리기` (D-21, B31). */
  made_keys?: string[];
  detail: IssueDetail | null;
  name: { request_id: string; phase: "working" | "ready" | "failed"; name: string | null; message: string | null } | null;
  /** The answer to a Local issue's edit, by the web's request id. */
  update?: { request_id: string; task_key: string; phase: "ready" | "failed"; failure: CodedFailure | null } | null;
  /** ⌘K's explicit GitHub search, by the web's request id (`github_search`). */
  search?: GithubSearch | null;
};

/** Why a backlog item was not made or not undone (`BacklogFailure`). */
export type BacklogFailure = "not_installed" | "outdated" | "not_logged_in" | "no_github_remote" | "network_or_rate_limit" | "queue_full" | "unconfirmed" | "repository_changed" | "unavailable" | "refused";

/** One item the backlog add made or is making (`BacklogItemSnapshot`). */
export type BacklogItem = {
  intent: string;
  workspace_id: string;
  title: string;
  phase: "waiting" | "creating" | "created" | "failed";
  /** The item's task key once it exists. */
  task_key: string | null;
  failure: BacklogFailure | null;
  /** Whether `backlog_retry` can act on this failed row; a refusal, or a repository that changed, cannot. */
  retry: boolean;
  /** The missed line it came from. */
  missed: { session: WorkSession; id: string } | null;
  at_unix_ms: number;
};

export type BacklogUndo = { workspace_id: string; device_id: string; task_key: string; phase: "working" | "done" | "failed"; failure: BacklogFailure | null };

export type BacklogOrigin = {
  workspace_id: string;
  device_id: string;
  task_key: string;
  phase: "reading" | "ready" | "failed";
  session: WorkSession | null;
  session_title: string | null;
  missed_text: string | null;
  flow_name: string | null;
  request: string | null;
  answer: string | null;
  /** The Hide Bot thread the missed line came from, with its item, named by a thread chip in place of the session (PRD bot-thread-analysis B11). Absent for a session's line and from an older core. */
  thread?: ThreadSource;
};

/** One pull request or issue the core found on GitHub for ⌘K's search (`GithubSearchResultSnapshot`). */
export type GithubSearchResult = {
  kind: "pr" | "issue";
  repository: string;
  number: number;
  title: string;
  state: string;
  url: string;
  /** A pull request's one state, decided by the core with no checks or review read; null for an issue. */
  pr_state?: PrState | null;
};

/** The answer to the latest `github_search`: working while it runs, then ready with its results or failed. */
export type GithubSearch = {
  request_id: string;
  query: string;
  phase: "working" | "ready" | "failed";
  results: GithubSearchResult[];
  message: string | null;
};

/** Why an operation failed (`CodedFailure`): a code the web words (`local_issue.*`, `pr_link.*`, `explorer.*`, `host.*`, `link.*`) and the limit its sentence names. */
export type CodedFailure = { code: string; limit?: number };

/** A pull request linked to an issue (`PrLinkSnapshot`): the issue made, Hide's link, then `Closes #N` in the body. */
export type PrLink = {
  request_id: string;
  workspace_id: string;
  pr_number: number;
  /** The step working now, or the one that failed. */
  step: "create" | "link" | "body";
  phase: "working" | "ready" | "failed";
  issue_key: string | null;
  /** The id the source shows for the issue (`#12`, `L-3`). */
  issue_id: string | null;
  /** This request made the issue. */
  created: boolean;
  /** Why it failed, as a code the web words (`issueFailure.ts`). */
  failure: CodedFailure | null;
};

/** A pull request's body, failed checks and standing change requests, read for a new issue made from it or an agent's first prompt (`PrFeedbackSnapshot`). */
export type PrFeedback = {
  request_id: string;
  pr_number: number;
  phase: "reading" | "ready" | "failed";
  /** The body once read. */
  body: string | null;
  failed_checks: { name: string | null; url: string | null }[];
  change_requests: { author: string | null; body: string }[];
  /** `project_settings_repository_changed` or `pr_feedback.read_failed`. */
  failure: string | null;
};

/** The Overview's pull-request work in flight (`PrWorkSnapshot`), one slot each. */
/** `branch_diffs`: the Hide AI branch files read now, a card tab's and the open 제안 row's, at most two. */
export type PrWork = { link: PrLink | null; feedback: PrFeedback | null; cards?: PrCard[]; branch_diffs?: BranchDiff[] };

/** One file's committed diff on a Hide AI branch against its base, read on the Project's machine (PRD hide-ai-branch-first-apply B4). */
export type BranchDiff = { workspace_id: string; row: string; path: string; reading: boolean; failed: boolean; text: string | null; notice: DiffNotice | null };

export type Purpose = { text: string; origin: string };

/** A checkout's agents by state; `unknown` is a subset of `seen`, not a fifth group. */
export type CheckoutAgentSummary = {
  representative_pane_id: string | null;
  needs_you: number;
  done: number;
  working: number;
  seen: number;
  unknown: number;
  /** How many agents here draw each mark on their own row. */
  marks: MarkCounts;
};

/** How many rows draw each status mark (`MarkCountsSnapshot`); a quiet row draws none and is in none. */
export type MarkCounts = { turn: number; going: number; done: number; unread: number };

export type PaneRow = {
  /** The machine the pane is on and the id that machine gives it, published by the core on every row. */
  device_id: string;
  device_pane_id: string;
  terminal_id?: string | null;
  failed_terminal_id?: string;
  /** With `failed_terminal_id`: the shell ended with a conversation still to resume, which Retry resumes. */
  conversation_kept?: boolean;
  ports?: number[];
  servers?: { host: string; port: number }[];
  id: string;
  engine_label: string | null;
  terminal_title: string | null;
  cwd: string;
  status_code: AgentStatusCode;
  requires_close_confirmation: boolean;
  requires_close_status_check: boolean;
  identity_label: string | null;
  children?: PaneChildren | null;
  lineage_path?: LineageStep[];
  sleep?: AgentSleep;
  sleep_action?: AgentSleepAction;
  fork?: PaneFork;
};

export type TabAgent = Pick<AgentRow, "agent_kind" | "mark" | "demand" | "activity" | "emphasized" | "wait" | "status_code" | "profile"> & { state: Pick<AgentState, "mark_tone"> };

export type Tab = {
  /** `named_by_operator`: the manual name is one the operator gave through Rename, which keeps the tab when its agents leave; `program` is what the focused pane runs in front of its shell, absent while the shell waits. */
  sidebar?: { manual_name: string | null; number: number; named_by_operator: boolean; focused_pane_id?: string; program?: string | null };
  agent?: TabAgent | null;
  id: string | null;
  workspace_id: string | null;
  checkout_id: string | null;
  label: string | null;
  empty: boolean;
  delegated: boolean;
  /** Every pane is an automation run's: neither the strip nor the project's tree lists it (absent when false). */
  automation?: boolean;
  panes: PaneRow[];
};

export type StripTab = {
  id: string;
  kind: "engine" | "file" | "diff" | "session";
  source_id: string;
  label: string;
  preview: boolean;
};

/**
 * Why a worktree cannot be deleted at all (`WorktreeDeletionBlock`): `main`, `locked` (with the branch or folder `name`
 * and Git's lock `reason`, empty when it was given none) or `ignored_scan_unavailable`. `deletionGate.ts` words it.
 */
export type DeletionBlock = { code: string; name?: string; reason?: string };

/**
 * One warning badge in the deletion confirmation (`WorktreeDeletionWarning`): `uncommitted` (`files`, 0 when Git gave
 * no count), `nested`, `base`, `status_unknown`, `unmerged` (`ahead`), `not_pushed`, `ignored_repositories` (`count`).
 */
export type DeletionWarning = { code: string; files?: number; ahead?: number; count?: number };

/**
 * What deleting the branch with the folder loses (`WorktreeBranchLoss`): `commits` the `base` does not have (`count`;
 * `base` null when unknown), `not_merged` with none ahead, or `unknown` when Git could not tell.
 */
export type BranchLoss = { code: string; count?: number; base?: string | null };

/** What the folder's removal would lose, which the operator accepts (`WorktreeDiscard`). */
export type DeletionDiscard = {
  /** Present when the folder has uncommitted changes; 0 when Git gave no count. */
  changed_files: number | null;
  nested: boolean;
  status_unknown: boolean;
  ignored_repositories: string[];
};

/** The removal gate the core computed for a linked worktree (`WorktreeDeletionGateSnapshot`): facts and codes, no sentence. */
export type DeletionGate = {
  /** Main, locked or unavailable ignored-repository measurement. */
  blocked: DeletionBlock | null;
  warnings: DeletionWarning[];
  /** The panes the deletion closes first. */
  pane_count: number;
  can_delete_branch: boolean;
  /** What deleting the branch loses; present means the core deletes it with `git branch -D`. */
  branch_loss: BranchLoss | null;
  /** What the folder would lose; present means deletion waits for the operator to accept it. */
  discard: DeletionDiscard | null;
};

/** The parts of the core's worktree row the removal confirmation reads. */
export type WorktreeRow = {
  lock_reason?: string | null;
  ignored_repositories?: string[];
  ignored_scan_unavailable?: string | null;
  path: string;
  branch: string | null;
  head_sha: string | null;
  last_commit_unix_seconds?: number | null;
  is_main: boolean;
  missing: boolean;
  dirty: boolean;
  changed_file_count: number;
  /** Whether the branch is merged into its base; null when it could not be told. */
  merged?: boolean | null;
  /** Commits the upstream has that this branch does not, as of the last fetch; null when unread or no upstream. */
  behind_upstream?: number | null;
  pane_count: number;
  deletion_gate: DeletionGate;
  /** What the core measured of this checkout's folder; its `layers` split the size by what a build tool remakes. */
  disk?: WorktreeDisk;
};

/** One layer's share of a checkout: allocated bytes, how many folders, the biggest one's name (never a path). */
export type DiskCell = { bytes: number; folders: number; largest_name: string | null };

/** A checkout's allocated bytes split into the layers cleanup names; Git-visible files are `source_bytes`. */
export type DiskLayers = { build_cache: DiskCell; dependencies: DiskCell; other: DiskCell; source_bytes: number };

/** The two layers a cleanup may empty; `other` is size only (PRD disk-layers D-10). */
export type CacheLayer = "build_cache" | "dependencies";

export type WorktreeDisk = {
  path?: string | null;
  /** Null until measured and when a part could not be read. */
  total_bytes: number | null;
  unavailable_reason: string | null;
  measured_at_unix_ms?: number | null;
  largest_child_name?: string | null;
  largest_child_bytes?: number | null;
  layers?: DiskLayers | null;
  volume_free_bytes?: number | null;
};

export type Checkout = {
  agent_groups?: import("./agentLayout").CheckoutAgentGroups;
  agent_scope: AgentScope;
  id: string;
  workspace_id: string;
  label: string;
  path: string;
  branch: string | null;
  purpose: Purpose | null;
  is_worktree: boolean;
  /** Core-owned home choice; absent in snapshots from older daemons. */
  is_primary?: boolean;
  exists: boolean;
  /** A checkout Hide opened outside every registered project. */
  temporary?: boolean;
  has_panes: boolean;
  /** Who works here, counted by state, and the one agent that speaks for them (`CheckoutAgentSummary`). */
  agent_summary?: CheckoutAgentSummary;
  /** The worktree row behind a Git checkout, or null for a plain folder. */
  worktree?: WorktreeRow | null;
  /** The work done here is in the base: Git finds HEAD there and the link record ties its sessions to a merged pull request and to none still open. Git alone cannot say so, since a checkout with no commits of its own is in its base too. Absent from older daemons. */
  landed?: boolean;
  pull_request: PullRequest | null;
  /** The issue this checkout's work is linked to. */
  issue?: IssueLink | null;
  /** The key of the task in its project's `tasks` this checkout works on. */
  task_key?: string | null;
  /** The other tasks this checkout's pull request closes; each shows the same pull request. */
  closes_task_keys?: string[];
  github?: GithubStatus;
  changed_file_count?: number;
  /** Commits on this branch since its base. */
  ahead?: number;
  tabs: Tab[];
  active_tab_id: string | null;
  strip: StripTab[];
  next_tab_label: string;
};

export type Workspace = {
  agent_scope: AgentScope;
  id: string;
  label: string;
  path: string;
  device_id: string;
  /** Set for a project on a registered SSH device; local projects carry null. */
  remote_target_id?: string | null;
  /** False while the operator has this project's checkouts folded (`ui_state.collapsed_workspace_ids`). */
  expanded?: boolean;
  is_git?: boolean;
  default_branch?: string | null;
  branches?: string[];
  registered: boolean;
  temporary: boolean;
  pinned: boolean;
  /** An automation's own folder, registered only so its runs start there: no list draws it (PRD automations D-08, B30). Absent while false. */
  unlisted?: boolean;
  last_activity_unix_ms?: number | null;
  /** What `Remove project…` would close, counted by the core (D-10). */
  removal?: { pane_count: number; running_agent_count: number };
  checkouts: Checkout[];
  inactive_checkouts: { expanded: boolean; checkout_ids: string[] };
  session_folds?: { empty: string[]; child_only: string[]; cleanup: string[]; empty_open: boolean; cleanup_open: boolean; open_prs: number };
  /** What the project's agents are doing, as the core decided it (`ProjectAgentPresenceSnapshot`, PRD sidebar-titlebar-refresh D-20). */
  agent_presence?: ProjectAgentPresence;
  /** The repository's open issues, in the shape older readers read. */
  home_issues?: ProjectIssues;
  /** The project's tasks, which the sidebar's 태스크 list and the Overview's backlog read. */
  tasks?: ProjectTasks;
  /**
   * The project's pull requests for the PRs tool and the PR card, one per branch:
   * every open one, and a merged one while its worktree is recorded here or
   * for 14 days after it merged (PRD overview-lenses-prs D-52). A local Git
   * project's only; absent while it has none.
   */
  pull_requests?: PullRequest[];
  /**
   * The project's allocated disk: a Git project's every worktree and shared
   * Git directory counted once, a folder project's folder. Filled by the
   * Projects tab's sweep (`disk_watch`); absent on a dialed device.
   */
  disk?: ProjectDisk;
  /** The project's disk cleanup: its review, its progress and its result, present on the project the last `cleanup_review` named. */
  cleanup?: DiskCleanup | null;
};

export type DiskCleanupPhase = "loading" | "review" | "removing" | "complete" | "failed";

/** Why a worktree cannot be removed by the sheet; the shell words each code. */
export type CleanupExclusionCode =
  | "main"
  | "locked"
  | "unavailable"
  | "missing"
  | "alias"
  | "current"
  | "contains_worktree"
  | "in_use"
  | "pane_open"
  | "main_unavailable"
  | "detached"
  | "dirty"
  | "not_merged"
  | "merge_unverified"
  | "nested_repository"
  | "unverified";

/** `unverified` is a checkout the core has no facts about, which is never read as idle. */
export type CleanupInUse = { code: "agent_working" | "agent_waiting" | "descendant_busy" | "process" | "port" | "unverified"; name: string | null; port: number | null };

export type CleanupRow = {
  path: string;
  branch: string | null;
  head: string | null;
  is_main: boolean;
  exclusion_code: CleanupExclusionCode | null;
  exclusion_count: number | null;
  in_use: CleanupInUse | null;
  /** How many live panes of the checkout close with it: finished agents and shells nothing here is using. */
  pane_count: number;
  /** The worktree's own outcome once confirmed: `skipped` when a recheck found it changed or busy, `failed` when Git refused. */
  result: "removed" | "skipped" | "failed" | null;
  /** Why a skipped or failed worktree stayed: an exclusion code, `changed`, `not_found`, `unverified`, `close_refused` (a pane would not close) or `remove_refused`. */
  result_code: CleanupResultCode | null;
  /** The allocated size of the worktree this run removed. */
  bytes: number | null;
};

export type CleanupResultCode = CleanupExclusionCode | "changed" | "not_found" | "unverified" | "close_refused" | "remove_refused";

export type CleanupCellSkip = "in_use" | "changed" | "tracked_files" | "nested_repository" | "symlink" | "not_found" | "unverified";

export type CleanupCellResult = {
  path: string;
  layer: CacheLayer;
  outcome: "removed" | "skipped" | "failed";
  bytes: number;
  folders: number;
  /** What kept a folder of the cell (or all of it): a recheck code, or `io` when a move failed. */
  reason_code: CleanupCellSkip | "io" | null;
};

export type DiskCleanup = {
  id: number;
  workspace_id: string;
  repository_root: string;
  phase: DiskCleanupPhase;
  main_head: string | null;
  message: string | null;
  /** Set when in-use could not be read (no engine connection, a failed process read): nothing is selectable. */
  usage_error: string | null;
  /** The in-use reads are in: cache cells may be ticked while worktree checks still run (phase `loading`). */
  usage_ready: boolean;
  free_bytes: number | null;
  progress: { done: number; total: number } | null;
  rows: CleanupRow[];
  cell_results: CleanupCellResult[];
  free_before: number | null;
  free_after: number | null;
};

export type ProjectDisk = {
  /** Known only once every part is measured. */
  total_bytes: number | null;
  unavailable_reason: string | null;
  /** The Projects tab's sweep is measuring it now. */
  measuring: boolean;
  /** The sweep will measure it: what is shown is old or missing. */
  queued?: boolean;
  /** Free space on the volume the project sits on, as of the last measurement. */
  free_bytes?: number | null;
  /** The size of that volume. */
  volume_total_bytes?: number | null;
  /** What the checkouts that could be measured add up to; the entrance shows it as a subtotal while `total_bytes` is null. */
  confirmed_bytes?: number | null;
  /** The layers of the checkouts that could be measured, summed; absent only while none was. */
  layers?: ProjectDiskLayers | null;
};

export type ProjectDiskLayers = { build_cache: number; dependencies: number; source: number; other: number; shared_git: number };

export type InactiveProjectGroup = { device_id: string; expanded: boolean; project_ids: string[] };

/**
 * `working` while an awake agent draws a mark, not quiet (the row's name is
 * heavy); `asleep` while every agent sleeps, with the newest sleep's time and
 * whether the operator opened the fold since (D-02, D-03, D-19).
 */
export type ProjectAgentPresence = { working: boolean; asleep?: { since_unix_ms: number; expanded: boolean } };

export type LayoutNode =
  | { type: "pane"; pane_id: string }
  | { type: "split"; direction: "right" | "down"; ratio: number; first: LayoutNode; second: LayoutNode };

/** Why a split right is refused: a pane would be under the floor, or the window has not measured the tab yet. */
export type PaneFloorRefusal = "too_narrow" | "unmeasured";

/** The pane floor's answers (`hide-core` `PaneFloorSnapshot`): each pane whose split right is refused, and each tab's least width in CSS pixels. */
export type PaneFloor = {
  split_right: Record<string, PaneFloorRefusal>;
  min_width_px: Record<string, number>;
};

export type PaneLayout = {
  workspace_id: string;
  tab_id: string;
  focused_pane_id: string;
  zoomed: boolean;
  root: LayoutNode;
};

export type PaneHeader = {
  working: boolean;
  /** Why the terminal is not live, drawn in the pane's body. */
  notice: PaneNotice | null;
  /** What waits on the operator in this pane, drawn on its second row. */
  band: PaneBand | null;
  /** The current pane agent's own live working sentence, or a finished turn's result sentence, selected by the core. */
  progress?: string | null;
  /** The request the second row leads with, present only while the row shows the turn (PRD pane-last-request B1). */
  request?: PaneTurnRequest;
  /** The turn finished and the operator has not looked at the pane since (B10). */
  finished?: boolean;
  /** The agent waits on its children: how many descendants work, said after the request. */
  waiting_on_children?: number;
  /** The agent rests while subagents run inside its session: how many, said after the request. */
  waiting_on_subagents?: number;
  /** The turn, waiting or finished and not looked at, left background tasks running: how many, by its turn's work left. */
  waiting_on_background?: number;
};
/** The shown request in one line and its images, which the row counts. */
export type PaneTurnRequest = {text: string | null; images: number};
export type PaneNotice = {kind: string; tone: "muted" | "warning" | "error"; reason: string | null; since_unix_ms: number | null; exit_code: number | null};
/** The pane's own approval, answer, block or stop, or a raised descendant's ask; `read` once the operator has looked. */
export type PaneBand = {kind: "approval" | "answer" | "blocked" | "stopped" | "raised"; reason: string | null; since_unix_ms: number | null; read: boolean; action: {pane_id: string; label: string} | null; more: number; raised?: RaisedAsk; subject?: AskSubject};

export type TerminalPane = {
  pane_id: string;
  closed: boolean;
  exit_code: number | null;
  transport_state: string;
  transport_message: string | null;
  /** Core transport identity; absent in older snapshots and fixtures. */
  transport_generation?: number;
  /** True while an operator-requested Retry on a failed pane is running. */
  retrying?: boolean;
  /** Pane-local error from the last failed Retry, when any. */
  retry_error?: string | null;
};

/** Where keys sent against a creation request go (PRD instant-pane-topology D-11). */
export type InputRequest = {
  request_id: string;
  state: "pending" | "ready" | "discarded";
  /** The pane a pending request's keys wait for while it has the keyboard: a fork's pane until its agent starts. */
  held_for?: string | null;
};

export type AsyncOperation = {
  related_scope_ids?: string[];
  id: string;
  kind: string;
  target_id: string;
  scope_id: string;
  phase: string;
  stage: string;
  message: string | null;
  retryable: boolean;
};

export type RecentClosedPending = {
  key: string;
  target_id: string;
  label: string;
  phase: string;
  checking: boolean;
  message: string | null;
  retryable: boolean;
};

export type RecentClosed = {
  count: number;
  top_label: string | null;
  restoring: boolean;
  pending: RecentClosedPending[];
  can_reopen: boolean;
  reopen_blocked_reason: string | null;
};

/**
 * One entry of ⌘K's Recent list: the ids that open the checkout and the names
 * its row is drawn from while its device has no catalog to read them from.
 */
export type RecentCheckout = { device_id: string; checkout_id: string; project_name: string; branch: string };

/** The explorer's most recent filesystem change and how far it got. */
export type ExplorerOperation = {
  id: number;
  kind: string;
  phase: string;
  path: string;
  destination: string;
  /** Why it failed, as a code `fileFailure.ts` words (`explorer.*`, `host.*`, `link.*`). */
  failure: CodedFailure | null;
};

export type WorkspaceRegistration = {
  primary_checkout_id?: string | null;
  id: string;
  label: string;
  path: string;
  device_id: string;
  pinned: boolean;
  /** Present while the project is one an agent added with `hide <path>` and nobody took as theirs: it leaves the list once nothing works there, and adding its folder takes it. */
  temporary?: { opener?: string | null } | null;
};

export type PaneFind = {
  pane_id: string | null;
  term: string;
  index: number;
  total: number;
  truncated: boolean;
  unavailable_reason: string | null;
  /** Where the last `pane_find_open` sent the search, named by the request that asked. */
  opened?: { request_id: string; route: PaneFindRoute };
};

/** `agent`: the agent's own search took the pane; `bar`: Hide's find bar opens (`contracts/snapshot-wire-enums.json`). */
export type PaneFindRoute = "agent" | "bar";

/** What kind of document the core decided an open file is (`files::open`). */
export type DocumentKind = "text" | "markdown" | "image" | "pdf" | "binary";

export type EditorTabKind = "file" | "diff" | "session";

/** One editor tab the core holds. Its id is the strip entry's `source_id`. */
export type EditorTabSnapshot = {
  id: string;
  /** The machine the tab's checkout is on, published by the core. */
  device_id: string;
  workspace_id: string;
  checkout_id: string;
  path: string;
  label: string;
  kind: EditorTabKind;
  /** Which Changes group a diff tab shows; present only for diff tabs. */
  diff_committed: boolean | null;
  markdown_live: boolean;
  wrap: boolean;
  dirty: boolean;
  /** The checkout's one replaceable tab: a single click opens it, a double click promotes it. */
  preview: boolean;
  /** Why a View tab restored after a restart has no document (file gone, device unreachable); it only offers Close (S6 B20). */
  unavailable_reason?: string | null;
};

/** The disk state that makes a save a choice rather than a write: the draft's base revision and what the file holds now (null when it was removed). */
export type EditorConflictSnapshot = {
  opened_revision: string;
  disk_revision: string | null;
};

/** A save without a landed result: `saving`, `waiting` (for the device's helper), `unknown` (the answer was lost), `checking` (being read back), `refused` (refused or never sent) or `not_applied` (read back unchanged: not reached the file yet). */
export type EditorSaveSnapshot = {
  state: "saving" | "waiting" | "unknown" | "checking" | "refused" | "not_applied";
  message: string | null;
};

export type EditorDocumentSnapshot = {
  path: string;
  language: string | null;
  document_kind: DocumentKind;
  contents_utf8: string | null;
  /** The content revision (`sha256:<hex>`) the draft is based on; present for an editable document. */
  revision: string | null;
  dirty: boolean;
  /** Why an editable document takes no edits: its size or its permissions. */
  readonly_reason: string | null;
  conflict: EditorConflictSnapshot | null;
  save: EditorSaveSnapshot | null;
};

/** A file a device is still reading; its tab shows when the answer arrives. */
export type EditorOpeningSnapshot = { workspace_id: string; checkout_id: string; path: string };

/**
 * The core's editor section: every open document (one buffer per device,
 * checkout and document, S5.5) and the document of the active View area's
 * active display. The web shell reads documents from the `documents` section
 * instead (`DocumentsSection`); the wire's `document` field serves a
 * client without View areas and is always null here.
 */
export type EditorSnapshot = {
  tabs: EditorTabSnapshot[];
  active_tab_id: string | null;
  opening?: EditorOpeningSnapshot[];
};

/**
 * The documents the front Workspace's visible displays show (S7 contract
 * 3.1), a delta section of its own beside `editor`: `visible` names every
 * document on screen, `changed` carries only those past this reader's cursor.
 */
export type DocumentsSection = {
  visible: string[];
  changed: { tab_id: string; document: EditorDocumentSnapshot }[];
};

export type SidebarLens = "projects" | "tasks";

/** The sidebar's movable sections in default order (`contracts/snapshot-wire-enums.json`: `sidebar_section`, mission-170). */
export const SIDEBAR_SECTIONS = ["shortcuts", "bots", "list"] as const;
export type SidebarSection = (typeof SIDEBAR_SECTIONS)[number];
export type SidebarSections = {
  order: SidebarSection[];
  folded: SidebarSection[];
  hidden: SidebarSection[];
};

const DEFAULT_SIDEBAR_SECTIONS: SidebarSections = {
  order: [...SIDEBAR_SECTIONS],
  folded: [],
  hidden: [],
};

/** Returns the core's validated `ui_state.sidebar_sections`, or the default layout when absent. */
export function sidebarSectionsOf(raw?: SidebarSections | null): SidebarSections {
  return raw ?? DEFAULT_SIDEBAR_SECTIONS;
}

/** The sidebar's lists in ⇧⌘B's order: 프로젝트 and 태스크. */
export const SIDEBAR_LENSES: readonly SidebarLens[] = ["projects", "tasks"];

/**
 * Normalizes a sidebar lens from the wire; a retired `"prs"` value opens as
 * 태스크. Keep this transition branch until no older core or snapshot sends
 * `"prs"` (the current core maps it on load in `SidebarLens::parse_stored`).
 */
export function sidebarLensOf(lens: string | undefined): SidebarLens {
  return lens === "tasks" || lens === "prs" ? "tasks" : "projects";
}

/** The list ⇧⌘B turns to after `lens`. */
export function nextSidebarLens(lens: SidebarLens | string | undefined): SidebarLens {
  const current = sidebarLensOf(lens);
  return SIDEBAR_LENSES[(SIDEBAR_LENSES.indexOf(current) + 1) % SIDEBAR_LENSES.length]!;
}
export type TaskView = "status" | "project";

/** The one project the sidebar's 태스크 list shows, on its machine. */
export type SidebarProject = { device_id: string; workspace_id: string };

/** One 마무리 맡기기 and where it stands (`status.stray_hand_offs`). */
/** One add's receipt: `refused` carries the core's error kind and message. */
export type ProjectAddReceipt = { request_id: string; device_id: string; path: string } & (
  | { state: "pending" | "added" }
  | { state: "refused"; kind: string; message: string }
);
export type StrayHandOff = { request_id: string; checkout_id: string; state: "sending" | "sent" | "failed" };

/** One card a desk tab shows (`DetailItem`, PRD sidebar-task-lens D-50; lane-desk-pair-view D-13). */
export type DetailItem =
  | { kind: "pull_request"; workspace_id: string; number: number }
  | { kind: "record"; session: WorkSession }
  /** A session itself, its terminal or its conversation, opened beside the one it was pressed in: by its terminal, with the native session it ran last (`sessionCard.ts`). */
  | { kind: "session"; device_id: string; terminal_id: string; session?: WorkSession | null }
  /** A Conductor's mission map, opened wherever a mission is pressed outside the mission screen's table. */
  | { kind: "mission"; mission: string }
  /** A project's worktrees and their disk use, from the Project tool's Git tile (PRD lane-two-columns B30). */
  | { kind: "worktrees"; workspace_id: string }
  /** A project's last seven days of cost, from the Project tool's cost tile (B31). */
  | { kind: "cost"; workspace_id: string }
  /** What a worktree left unfinished: its changed files and unpushed commits (PRD project-panel-results B9). */
  | { kind: "remains"; workspace_id: string; checkout_id: string }
  | { kind: "plan"; session: WorkSession }
  /** A Hide AI branch waiting for a decision, by its 제안 row: its files, or one file's diff (PRD hide-ai-branch-first-apply B4). */
  | { kind: "branch"; workspace_id: string; row: string; path?: string | null }
  /** An automation run's summary: the fixed first tab of its desk, which cannot be closed or moved (operator choice 2026-11-24). */
  | { kind: "automation_run"; automation: string; run: number };

/**
 * Which Agent tab's desk a card opens on, where it was pressed (PRD
 * lane-desk-pair-view D-12, B6, B7): `here` the desk in front, beside what
 * it holds, for what a card opens inside a card; `{ pane }` the desk of the
 * tab of the agent whose row, head or chip was pressed, that pane taking the
 * keyboard; `owner` the desk of the tab of the agent that owns the item,
 * pressed where no agent is.
 */
export type DetailPlace = "here" | "owner" | { pane: string };

/** Whether two 보기 items show the same thing: a record by its session, a session by its terminal (`DetailItem::same_card`), the rest by their fields. */
export function sameDetailItem(a: DetailItem | null | undefined, b: DetailItem): boolean {
  if (!a || a.kind !== b.kind) return false;
  switch (a.kind) {
    case "pull_request": return b.kind === "pull_request" && a.workspace_id === b.workspace_id && a.number === b.number;
    case "record": return b.kind === "record" && a.session.device_id === b.session.device_id && a.session.agent === b.session.agent && a.session.session_id === b.session.session_id;
    case "session": return b.kind === "session" && a.device_id === b.device_id && a.terminal_id === b.terminal_id;
    case "mission": return b.kind === "mission" && a.mission === b.mission;
    case "worktrees": return b.kind === "worktrees" && a.workspace_id === b.workspace_id;
    case "cost": return b.kind === "cost" && a.workspace_id === b.workspace_id;
    case "remains": return b.kind === "remains" && a.workspace_id === b.workspace_id && a.checkout_id === b.checkout_id;
    case "plan": return b.kind === "plan" && a.session.device_id === b.session.device_id && a.session.agent === b.session.agent && a.session.session_id === b.session.session_id;
    case "branch": return b.kind === "branch" && a.workspace_id === b.workspace_id && a.row === b.row && (a.path ?? null) === (b.path ?? null);
    case "automation_run": return b.kind === "automation_run" && a.automation === b.automation && a.run === b.run;
  }
}

/** A mission's state (`contracts/snapshot-wire-enums.json`: `mission_status`). */
export type MissionStatus = "planning" | "running" | "merge_wait" | "done" | "cancelled";
/** How far a mission goes (`mission_scope`): ready pull requests, or through the merge. */
export type MissionScope = "pr" | "merge";
/** How strongly the Conductor has a mission's nodes checked (`mission_strength`); guidance for the Conductor, never a gate. */
export type MissionStrength = "fast" | "normal" | "thorough";
/** A node's kind (`mission_node_kind`), each done by its own rule (D-15): a code node (`change`), a general node whose `preset` says its work (PRD node-presets D-01), or `wait`, which waits on a pull request, its CI, a branch, another mission or its node (PRD core-wait D-02, D-18). */
export type MissionNodeKind = "change" | "general" | "wait";
/** A general node's preset (`mission_node_preset`, PRD node-presets D-02); a general node may have none. */
export type MissionNodePreset = "research" | "verify" | "deploy";
/** How a change node's work lands (`mission_delivery`). */
export type MissionDelivery = "pr" | "direct";
/** A registered agent's life (`hide agent show`'s `runtime`): running, put to sleep by Hide, or ended. */
export type AgentRuntime = "running" | "asleep" | "ended";
/** A node's state (`mission_node_status`): not started, in progress (code, CI, review and the merge alike), done, or dropped (PRD mission-node-simple D-01). */
export type MissionNodeStatus = "planned" | "working" | "done" | "dropped";
/** Why a node waits on an earlier one (`mission_blocked`, D-46). */
export type MissionBlocked = "upstream_dropped";

/** Why a node waits on someone to look (`mission_attention_reason`, PRD mission-node-simple D-04). */
export const MISSION_ATTENTION_REASONS = ["merged_unproven", "worker_ended", "pr_closed", "unplanned_pr", "conductor_failed", "wake_refused", "close_refused", "human_gate", "not_started", "warning_stood", "wait_stood", "ci_failed", "mission_cancelled", "node_dropped", "wait_expired"] as const;
export type MissionAttentionReason = typeof MISSION_ATTENTION_REASONS[number];
/** A standing cell that is not a raise, as the safety net's row names it (`mission_health::CellReason`, PRD letters-missions-simplify D-23). The core sends `warning_stopped`, and since 2026-11-28 `warning_review_fails` again for a node stopped at its review round limit, which waits on its Conductor; a waiting node's failed wait is a raise (PRD core-wait D-17), and the other four stay because a phone reads a Mac of the same `PHONE_PROTOCOL` built before then. */
export const MISSION_HELD_CELL_REASONS = ["ci_failed", "ci_cancelled", "changes_requested", "outside_failed", "warning_review_fails", "warning_stopped"] as const;
export type MissionHeldCellReason = typeof MISSION_HELD_CELL_REASONS[number];
/** Who a raised node waits on (`mission_attention_to`, D-05). */
export type MissionAttentionTo = "conductor" | "operator";
/** The `!` a node carries (`AttentionView`): why, the pull request it is about, who looks and since when, and, waiting on the operator, whether a Needs You row carries it; without one the mission itself is the Needs You item (D-19, B14). */
/** `item`: the mission itself is a Needs You item for it, decided by the core (waits on the operator, no row carries it, the mission still asks, the node is not dropped). */
/** `choices`: the operator's choices for it, in the order drawn, decided by the core (`AttentionReason::choices`); the screen draws them and decides none. */
export type MissionAttention = { reason: MissionAttentionReason; pr: number | null; /** The key of the repository `pr` is in (PRD mission-multi-repo D-7); absent with none and from an older core. */ repo?: string | null; /** `pr` as its host's unit names it; absent with none and from an older core, which reads as `#n`. */ reference?: ChangeRequestRef | null; to: MissionAttentionTo; since_unix_ms: number; choices: MissionOperatorAction[]; unmet_nodes?: number };
/** What Hide itself did to a node (`mission_hide_action`, D-03). */
export type MissionHideAction = "done" | "attached" | "woke";
/** Why Hide woke a worker (`mission_fix_reason`, D-13). */
export type MissionFixReason = "ci_failed" | "conflict" | "changes_requested";
/** What Hide did to a node last (`HideMark`, D-07, D-15). */
export type MissionHideMark = { action: MissionHideAction; pr?: number; why?: MissionFixReason; at_unix_ms: number };
/** What the operator chose for a node that waits on them (`mission_operator_action`, B15, B16). */
export type MissionOperatorAction = "done" | "drop" | "attach" | "leave" | "resume" | "hand_back";
/** One of a node's pull requests (`NodePrView`), the current one last: `base` is the branch it merges into as GitHub last answered, absent until it answered and from a core before it. */
export type MissionNodePr = { number: number; /** The key of the repository it is in (`Mission.repos`); absent from an older core. */ repo?: string; state: PrState | null; url: string | null; base?: string; reference?: ChangeRequestRef | null };

/** A pull request with its repository (`RepoPr`, PRD mission-multi-repo D-7): two repositories of a mission may each have a `#12`. */
export type RepoPr = { repo: string; number: number };

/** One repository of a mission (`MissionRepoView`): its home first, then the ones its plan names (PRD mission-multi-repo D-1). `label` is its folder's name; `workspace_id` the project row its pull request cards open in, absent for one no row holds; `worked`, a node works in it. */
export type MissionRepo = { key: string; label: string; root: string; git: boolean; destination?: string; workspace_id?: string; worked: boolean };

/** One repository a node works in (`NodeRepoView`), its first first, with where its work there goes. */
export type MissionNodeRepo = { key: string; destination?: string; landing?: MissionLanding | null; stack?: MissionNodeStack | null };

/** Who merges a node's pull request (`mission_merge_by`, PRD mission-destination D-10, D-35). */
export type MissionMergeBy = "operator" | "conductor";
/** Where that merge stands, decided by the core (`mission_merge_step`): `due` is the operator's turn, only for a node whose own plan gives them its merge. */
export type MissionMergeStep = "ahead" | "due" | "merged";
/** Who merges a change delivered by pull request and where it stands (`NodeMerge`, D-45): `why` is the plan's reason when the node's own value gives the operator its merge, absent when the scope decides. */
export type MissionNodeMerge = { by: MissionMergeBy; why?: string; state: MissionMergeStep; /** Still-open held PRs, in held order; older cores omit it. A summary of `pulls`. */ prs?: number[]; /** The same pull requests with their repositories, the authority (PRD mission-multi-repo D-7); older cores omit it. */ pulls?: RepoPr[] };

/** A verify node's verdict (`mission_verdict`, PRD mission-plan-visibility B33). */
export type MissionVerdict = "pass" | "fail";

/**
 * A node's way to main as the core decides it (B17, B27): in main with how
 * Hide knows (a merged pull request, its branch read in main at a commit, an
 * outside node done), left for the operator to merge or join, or waited on
 * without Hide having read where it is. Absent for work that never goes to
 * main, a node not done and a pull request closed unmerged.
 */
export type MissionLandingAction = "merge" | "join";
export type MissionLanding =
  | { state: "landed"; proof: { by: "merged" } | { by: "in_main"; commit: string } | { by: "outside" } }
  | { state: "left"; action: MissionLandingAction }
  | { state: "unread"; action: MissionLandingAction };

/** A finish line's kind (`mission_criterion_kind`, PRD mission-map-git-criteria D-09-D-11, D-21). */
export type MissionCriterionKind = "own" | "check" | "ci" | "review" | "verify" | "defect" | "human";
/** A finish line's state as it stands now (`mission_criterion_state`); a check passed on an older commit reads open (B7). */
export type MissionCriterionState = "open" | "pass" | "fail" | "skipped";
/** Who recorded a line (`mission_recorded_role`, D-23). */
export type MissionRecordedRole = "worker" | "checker" | "conductor" | "hide" | "operator";
/** How several checkers decide (`mission_check_rule`, D-07). */
export type MissionCheckRule = "all" | "majority";

/** One agent of a review or verification: what the plan asked, the registration bound to it and its own answer. */
/** One checker of a review or verify line; `pane_id` and `machine` are the bound checker's pane now, as the core resolves it from `agent_id` (B29). */
export type MissionChecker = { worker: MissionWorker; agent_id?: string; state: MissionCriterionState; evidence?: string; summary?: string; at_unix_ms?: number; commit?: string; pane_id?: string; machine?: string };

/** One finish line of a node (`Criterion`): only the fields its kind carries are present. */
export type MissionCriterion = {
  key: string;
  kind: MissionCriterionKind;
  /** The Conductor's words, for an own line or a defect. */
  text?: string;
  state: MissionCriterionState;
  by?: { role: MissionRecordedRole; name: string; agent_id?: string; at_unix_ms: number };
  evidence?: string;
  /** One line for the operator, in their language, beside the evidence (`--summary`). */
  summary?: string;
  commit?: string;
  reruns?: number;
  rerunning?: boolean;
  /** The CI on `commit` failed after its rerun and sent the node back to work, once per head. */
  sent_back?: boolean;
  /** `decision` is the operator's answered question a check command or CI skip rests on (`⤳ operator 결정`). */
  skip?: { reason: string; decision?: number };
  rule?: MissionCheckRule;
  checkers?: MissionChecker[];
  /** Of the checkers that decide the line, how many passed, as the core counts them; absent while one or none decides (`Tally`). */
  tally?: { passed: number; total: number };
  /** The node whose work found a defect; absent on a defect the operator's answer to the node's gate wrote. */
  found_by?: string;
  /** Where the operator answered from, on a passed gate (`human`) and on the defect their answer to it wrote (`mission_gate_via`, PRD mission-human-gate D-21). */
  via?: MissionGateVia;
  /** On a gate: the key of the decision that asks it now. */
  asked?: number;
  /** On a gate: when it asks, before its node starts, or once the Conductor shows it or its node's own lines are met, before review and CI (PRD node-presets D-06); absent for `end` and from a core before start gates. */
  when?: MissionGateWhen;
};

/** Where the operator's answer to a gate came from (`mission_gate_via`). */
export type MissionGateVia = "card" | "phone" | "pane";
/** Where a node's gate stands, derived by the core (`mission_gate_state`, PRD mission-human-gate D-09). */
export type MissionGateState = "ahead" | "open" | "passed";
/** When a gate asks (`mission_gate_when`, PRD node-presets D-06): before its node starts, or before its review and CI once shown or once its own lines are met. */
export type MissionGateWhen = "start" | "end";
/** The place the operator looks before a node is done (`GateView`): what to look at, the decision that asks it (`ask`, its question's key), since when it waits, when it has waited long (`오래 기다림`, compared with the clock), and once passed where the answer came from and the words. */
export type MissionGate = {
  state: MissionGateState;
  look: string;
  /** Absent from a core before start gates, which asks every gate at the end. */
  when?: MissionGateWhen;
  ask: number | null;
  since_unix_ms: number | null;
  long_wait_at_unix_ms: number | null;
  via: MissionGateVia | null;
  said: string | null;
  /** How many cells of the node's steps bar stand before its 👤 pin, decided by the core for the desktop and the phone (`gate_pin`); absent with no bar and from a core before it, which draws no pin. */
  pin?: number;
};

/** A waiting node's pull request or branch (`external`), the shape the branch line reads. */
export type MissionExternal = { pr: number } | { branch: string };

/** What a wait on free memory asks (`MemoryAsk`, mission-151): `true`, normal pressure, or a size as written, `"4GB"`, normal pressure and that much memory available. */
export type MemoryAsk = true | string;
/** The value a memory wait's machine cannot give now (`wait_memory_unread` in snapshot-wire-enums.json). */
export type MemoryUnread = "level" | "available";
/** What a waiting node waits on (`WaitTarget`, PRD core-wait D-02); `memory` is free memory on its machine (mission-151). */
/** What a wait on a command line runs (`RunAsk`, mission-151): the command exactly as written, how long after a run ends the next starts, and how long one run may take. */
export type RunAsk = { command: string; every_secs: number; timeout_secs: number };
/** How a run wait's last run ended (`wait_run_ended` in snapshot-wire-enums.json), and when (`RunSeen`). */
export type RunSeen = { at_unix_ms: number } & ({ ended: "exited"; code: number | null } | { ended: "timed_out" } | { ended: "not_run" });
export type MissionWaitTarget = { pr: number } | { ci: number } | { branch: string } | { mission: string } | { node: { mission: string; node: string } } | { memory: MemoryAsk } | { run: RunAsk };
/** How a waiting node's wait failed (`wait_outcome`, D-17); met and open carry none. */
export type MissionWaitOutcome = "closed_unmerged" | "ci_failed" | "mission_cancelled" | "node_dropped" | "expired";
/** The change request a pull request or CI target names, as its code host writes it (`#12`, `!12`) and its page. */
export type MissionWaitReference = { label: string; url: string };

/** Where an outside node's work goes (`OutsideView`, PRD mission-destination D-14): its pull request's base and state as GitHub last answered, or the default branch its branch is judged against; each absent until read. */
export type MissionOutside = { base?: string; state?: PrState; /** An outside pull request as its host's unit names it; absent for a branch and from an older core, which reads as `↗#n`. */ reference?: ChangeRequestRef };

/** What the Conductor asked beside its decision (`Question`, B25, B32); `key` names it, so an answer to a changed question is refused. */
export type MissionQuestion = {
  key: number;
  why: string | null;
  options?: string[];
  /** The recommended option, counted from 1. */
  recommend: number | null;
  /** The node the decision stopped. */
  node: string | null;
  /** The other nodes the decision is about, beside `node`, whose raises wait on it with the Conductor; absent when it names none, and from an older core. */
  nodes?: string[];
  asked_at_unix_ms: number;
  /** The operator asked the Conductor for something to look at (`자료 요청`); absent until then. */
  material_asked?: boolean;
};

/** A View linked to a mission's open decision or to a done node's `결과`, open or closed (`LinkedView`): on a decision the Conductor's, named with `--show` or opened since the question before, or the stopped node's worker's in its current attempt; on a node what its worker opened in its current attempt. */
export type LinkedView = {
  device_id: string;
  checkout_path: string;
  display_id: string;
  /** The name a press asks for its View by, which says no path (`ViewLink::token`). */
  view: string;
  kind: ViewDisplaySnapshot["kind"];
  label: string;
  /** The operator has not looked at it since it was opened; absent once they have. */
  unseen?: boolean;
  /** It closed since the decision linked it: the row stays and opens it again from what the link kept (`display_id` is then the link's). */
  closed?: boolean;
  /** Who linked it (`contracts/snapshot-wire-enums.json`: `mission_decision_view_by`). */
  by: "conductor" | "worker";
  /** The pane of the agent that opened it, while that agent is open. */
  pane_id?: string;
  /** Each kept press that asked it to open again, by request id: refused when nothing will open; open again is `closed` gone. */
  reopens?: ViewReopen[];
  /** The name of the kept picture of a node's page as it last drew (`linkedView.still` in `contracts/hided-ws.schema.json`): read as a JPEG with `requestStillBytes` (`web/src/fileBytes.ts`) on the token-gated shell socket, open or closed; a newer picture comes under a new name. Absent on a decision's row, for a file or diff, and for a page that has no picture: the row draws its name. */
  still?: string;
};

/** What became of a press that asked a linked View to open again (`ViewReopen`). */
export type ViewReopen = { request_id: string; refused?: boolean };

/** Where the operator's answer is (`mission_answer_state`, B26, B28). */
export type MissionAnswerState = "sending" | "waiting" | "unconfirmed";
/** The operator's answer from the banner (`AnswerView`); `option` counts from 1, none for a written answer. */
/** What a waiting answer waits for (`mission_answer_hold`, `AnswerHold`): the Conductor works, the operator's own typing is in its input, the quiet period just after either, a menu of its own waits, another wait that ends on its own, or `지금 보내기` was pressed. */
export type MissionAnswerHold = "working" | "typing" | "recent" | "approval" | "other" | "forced";
export type MissionAnswer = { key: number; text: string; option: number | null; /** Absent for a Hide Bot thread Conductor's answer, which its next turn takes: nothing is typed, so there is no delivery to say (PRD bot-thread-conductor D-07). */ state?: MissionAnswerState; /** Absent from an older core and from the phone's relay. */ hold?: MissionAnswerHold };
/** Why the last answer did not reach the Conductor, or why one still waits (`session_unreadable`) (`mission_answer_failure`, B28, B39). */
export type MissionAnswerFailure = "conductor_gone" | "device_disconnected" | "answers_pending" | "send_failed" | "session_unreadable";

/** What a mission event records (`mission_event_kind`, B31). */
export type MissionEventKind = "planned" | "replanned" | "node" | "retried" | "pr_opened" | "pr_merged" | "landed" | "asked" | "answered" | "answer_undelivered" | "answer_unconfirmed" | "reported" | "cancelled" | "skipped" | "reopened" | "strength" | "hide" | "hide_closed" | "raised" | "raised_to_operator" | "resolved";

/** One event of a mission (`MissionEvent`, D-15): only the fields its kind carries are present. */
export type MissionEvent = {
  at_unix_ms: number;
  kind: MissionEventKind;
  node?: string;
  status?: MissionNodeStatus;
  line?: string;
  options?: string[];
  count?: number;
  pr?: number;
  /** The key of the repository `pr` is in when it is not its node's first (PRD mission-multi-repo D-14); absent for the first. */
  repo?: string;
  /** Where an `answered` event's answer came from; an `answered` event with none is a Hide Bot thread Conductor's question taken back (거둠). */
  source?: "banner" | "conversation";
  /** A skipped line's key, or for `reopened` the node that found the defect. */
  criterion?: string;
  /** For `strength`, the verification strength the plan changed to. */
  strength?: MissionStrength;
  /** For `hide`, what Hide did, and for a wake why. */
  hide?: MissionHideAction;
  why?: MissionFixReason;
  /** For `raised` and `raised_to_operator`, why. */
  reason?: MissionAttentionReason;
  /** For `resolved`, what the operator chose. */
  action?: MissionOperatorAction;
};

/** The events of the mission open as a card tab on a desk (`MissionEventsSnapshot`, D-22): `dropped` past the 500 kept (B21). */
export type MissionEventsSnapshot = { mission: string | null; events: MissionEvent[]; dropped: number };

/** The brief of the node whose folded box the operator opened (`mission_brief`): one node at a time, `text` null when the node holds none. */
export type MissionBriefSnapshot = { mission: string | null; node: string | null; text: string | null };

/** The agent item a node's plan or a checker names, with its model and effort: `profile` is a profile's id on the mission's machine, absent for the agent's built-in default (PRD agent-profiles-phase2 D-08). */
export type MissionWorker = { agent: string; profile?: string | null; model?: string | null; effort?: string | null; effort_auto?: boolean };

/** The agent item, model and effort Hide started a node's worker with (`missions::NodeLaunch`): `profile` is the profile it started with, by its id on the worker's machine and its name then; none for the built-in default. */
export type MissionNodeLaunch = { agent_id: string; agent: string; profile?: { id: string; name: string } | null; model?: string | null; effort?: string | null };

/**
 * An issue a node works on as its host's unit names it (`mission_issues::NodeIssue`, issue 3466): its label (`#12`),
 * the path of its repository when that is not the mission project's, and its page, which none has while Hide has not read the
 * project's repository.
 */
export type MissionIssue = { label: string; repository?: string | null; url?: string | null };

/** One node of a mission's map, with what the map draws and nothing the shell works out (`NodeView`). */
export type MissionNode = {
  key: string;
  /** The title shown: the one a person gave (`hide mission rename`, the map's 이름 바꾸기, issue 3465), else the plan's. */
  title: string;
  /** The plan's title while a person's stands instead; absent otherwise and from an older core. */
  planned_title?: string | null;
  /** The issues it works on, the project's own first; absent with none and from an older core. */
  issues?: MissionIssue[];
  kind: MissionNodeKind;
  /** A general node's preset, and the icon key the core's preset table names for a general node (PRD node-presets D-02, D-08); absent on other nodes and from an older core. */
  preset?: MissionNodePreset | null;
  icon?: string | null;
  /** What it waits on, as the plan wrote it: `<node>`, or `<node>:<line>` for one finish line of that node (`missionDependency` reads it). */
  depends_on: string[];
  status: MissionNodeStatus;
  blocked: MissionBlocked | null;
  delivery: MissionDelivery | null;
  worker: MissionWorker | null;
  agent_id: string | null;
  /** The worker's life as `hide agent show` gives it: a worker Hide put to sleep is `asleep` (`NodeView.agent_runtime`); none with no registration or from an older core. */
  agent_runtime?: AgentRuntime | null;
  /** What the node's current worker was proven launched with (`NodeView.launched`): kept by the core for that registration, so it outlives the worker's pane; none until proven, for a start on the CLI's defaults, or from an older core. */
  launched?: MissionNodeLaunch | null;
  /** The worker's pane on `machine`, which its status mark and 터미널로 이동 follow. */
  pane_id: string | null;
  machine: string | null;
  /** The current pull request, the last of `prs`. */
  pr: number | null;
  /** Every pull request the node holds, the current one last (PRD mission-node-simple D-10). */
  prs: MissionNodePr[];
  /** The repositories it works in, its first first (PRD mission-multi-repo D-1): `pr`, `base_pr`, `stack` and `landing` stay a summary of them all. Absent from an older core. */
  repos?: MissionNodeRepo[];
  base_pr: number | null;
  /** `base_pr` as its host's unit names it (`!12` on gitlab.com); absent with none and from an older core, which reads as `#n`. */
  base_reference?: ChangeRequestRef | null;
  /** The node it stacks on while that one's work is not in main: it starts from that node's branch and its pull request is based there (`NodeStack`); absent when not stacked and from an older core. */
  stack?: MissionNodeStack | null;
  branch: string | null;
  pr_state: PrState | null;
  pr_url: string | null;
  /** The current pull request as its host's unit names it; absent while the project's repository is not read and from an older core, which reads as `#n`. */
  pr_reference?: ChangeRequestRef | null;
  /** The node's step of four (D-42, D-48); none for a node without a pull request or branch (D-53). */
  stage: number | null;
  attempts: number;
  line: string | null;
  /** The first line of its worker's last report to the Conductor (`MissionNode::reported`): a done node's `결과` shows it as the conclusion while `line` is none. */
  reported?: string;
  /** A done node's documents (issue 2637): the Views its worker and the agents under it opened in its current attempt, open or closed; absent on any other node. */
  views?: LinkedView[];
  change: string | null;
  review: string | null;
  /** The node's finish lines as they stand now (PRD mission-map-git-criteria B32). */
  criteria: MissionCriterion[];
  /** The steps its Conductor planned for the node (at most 8): what the card and the panel show until the worker's own `plan` exists, and what a step of that plan is compared with. */
  steps: string[];
  /** The size in bytes of the brief its worker was started on; none until a worker is bound. The text is read when the panel's folded box opens (`mission_brief`). */
  brief_bytes: number | null;
  /** Lines that pass or were skipped of `criteria` (what the gate counts), and how many were skipped; B28's `기준 n/m ⤳k` shows `criteria_met - criteria_skipped` as `n`. */
  criteria_met: number;
  criteria_skipped: number;
  external: MissionExternal | null;
  /** What a waiting node waits on, when it is due and how it failed (PRD core-wait D-15-D-17); absent on every other node and from a core before waits. */
  wait_target?: MissionWaitTarget;
  /** The value a wait on free memory's machine cannot give now, beside `unread`; absent otherwise and from a core before it. */
  wait_unread?: MemoryUnread;
  /** A wait on a command line's last run, while it has one; absent otherwise and from a core before it. */
  wait_last_run?: RunSeen;
  wait_until_unix_ms?: number;
  /** The progress of the mission it waits on, `끝 2/7` (D-16). */
  wait_progress?: { done: number; total: number };
  wait_outcome?: MissionWaitOutcome;
  /** The checks a failed CI wait named (at most eight), for `CI 실패 · build 외 1`; absent for any other outcome. */
  wait_checks?: string[];
  /** Where an outside node's work goes, for its branch line; absent for any other node and from a core before it. */
  outside?: MissionOutside;
  /** An outside node Hide could not read: it stays waiting, the reason is in the diagnostic log (`확인 못 함`, B20). */
  unread: boolean;
  /** How often a later node's defect opened it again (`↻n`, B21). */
  reopened: number;
  started_at_unix_ms: number | null;
  finished_at_unix_ms: number | null;
  /** A direct change's commit on main, as the Conductor recorded it (B33): its shown result, never proof it is there. */
  commit: string | null;
  /** Where its work is on its way to main, as the core decides it (`hide-core/src/runtime/mission_landing.rs`). */
  landing: MissionLanding | null;
  verdict: MissionVerdict | null;
  checks: { passed: number; total: number } | null;
  /** The worker's own plan (PRD hide-plan D-17, D-18). */
  plan?: PlanView | null;
  /** What waits on someone to look, and who (PRD mission-node-simple D-02). */
  attention: MissionAttention | null;
  /** What Hide itself did to the node last (D-07, D-15). */
  hide: MissionHideMark | null;
  /** Its review's or verification's rounds against the mission's limit (`ReviewRounds`): null before a checker answered, absent from an older core. */
  review_rounds?: MissionReviewRounds | null;
  /** When it could have started, the mission's start or its last dependency done (`ready_at`); null while it cannot, absent from an older core. */
  ready_at_unix_ms?: number | null;
  /** When it last went to work, its start or back from a finish (`MissionNode::worked_at_unix_ms`): its work counts from here (`nodeSpans`); null for a node of a book from before it, absent from an older core. */
  worked_at_unix_ms?: number | null;
  /** When the lines its worker answers first all stood met in this run of its work (`MissionNode::own_met_at_unix_ms`): its work ends and its review and CI begin here (`nodeSpans`); null before then and for a node of a book from before it. */
  own_met_at_unix_ms?: number | null;
  /** When Hide last read a new head on one of its pull requests. */
  pushed_at_unix_ms?: number | null;
  /** The warnings it carries, its Conductor's alone: the card's `⚠`. */
  warnings?: MissionNodeWarning[];
  /** Who or what it waits on now, decided once by the core (`WaitingOn`); absent from an older core. */
  waiting_on?: MissionWaitingOn | null;
  /** Whether a node in progress is worked now (`NodeWork`, hide-private issue 680): null when it is not in progress or Hide cannot see its worker's row, absent from an older core. */
  work?: MissionNodeWork | null;
  /** The node's gate (PRD mission-human-gate); absent for a node without one. */
  gate?: MissionGate;
  /** Who merges its pull request and where that stands (`NodeMerge`); absent for a node that is no change by pull request, and from a core before it. */
  merge?: MissionNodeMerge;
  /** What it waits on that its Conductor set (`Mission::wait_of`): its own hold (`hide mission node --hold`) or the mission's delay (`hide mission delay`, `mission` true), why and until when; no warning or stall rises on it until then. Null while nothing holds it, absent from an older core. */
  wait?: MissionNodeWait | null;
};

/** A node's wait as the core decides it (`NodeWait`): the map's and the phone's `기다리는 중 · <why> · <time>`. */
export type MissionNodeWait = { why: string; until_unix_ms: number; mission: boolean };

/** A node in progress as the core reads its worker (`NodeWork`): working, resting while the node waits on `on`, asleep while Hide holds its worker asleep (a sleep, not a wait), stopped with nothing to wait on since `since_unix_ms` (why when its hook said), or with no worker since `since_unix_ms` (absent until a warning judgment saw it, and from a core before it). */
export type MissionNodeWork =
  | { state: "working" }
  /** A waiting node has no worker and no work (`node_work`), so a worker never waits on a target. */
  | { state: "waiting"; on: Exclude<MissionWaitingOn, { kind: "target" }> }
  | { state: "asleep" }
  | { state: "stopped"; cause: MissionStopCause | null; since_unix_ms: number }
  | { state: "no_worker"; since_unix_ms?: number | null };
/** Why a node's worker stopped (`StopCause`): the provider refused its turn on a usage limit or with an API error, with the agent's own first line for it. */
export type MissionStopCause = { kind: "limit"; line: string } | { kind: "error"; line: string };

/** What the operator does to let a Conductor's held letters through (`delivery::held::HeldFor`, `contracts/snapshot-wire-enums.json`: `mission_letters_held_for`). */
export type MissionLettersHeldFor = "approval" | "draft" | "unreadable";
/** The letters to a running mission's Conductor only the operator can let through (`HeldLetters`, hide-private issue 678), and Hide's own notices held with them (`notices`, absent with none). */
export type MissionHeldLetters = { count: number; notices?: number; reason: MissionLettersHeldFor; since_unix_ms: number };

/** The node a node stacks on, its branch and its current pull request (`NodeStack`). */
export type MissionNodeStack = { on: string; branch: string | null; pr: number | null };

/** Who or what a node waits on now (`WaitingOn`): the map's card reads the nodes before it, `hide mission show` every kind. */
export type MissionWaitingOn =
  | { kind: "attention"; to: MissionAttentionTo; reason: MissionAttentionReason }
  | { kind: "nodes"; keys: string[] }
  /** The merge of the pull request it stacks on comes first (`WaitingOn::Below`). */
  | { kind: "below"; node: string }
  /** A waiting node's target while its wait is open (`WaitingOn::Target`); its card says the target from `wait_target`. */
  | { kind: "target"; target: MissionWaitTarget }
  | { kind: "decision" | "blocked" | "start" | "worker" | "review" | "verify" | "ci" | "merge" | "conductor" };

/** A node's review or verification rounds (`ReviewRounds`): the line, the distinct heads its checkers answered, and the rounds the mission's strength allows. */
export type MissionReviewRounds = { line: string; rounds: number; limit: number };

/** What a node's warning is about (`WarningKind`): its review or verification failing at the strength's round limit, or its worker stopped. */
export type MissionWarningKind = "review_fails" | "stopped";
/** A warning a node carries (`NodeWarning`): raised at `since_unix_ms`, standing on the fact at `from_unix_ms`, its letter queued for the Conductor at `told_unix_ms` (none while the queue was full). */
export type MissionNodeWarning = { kind: MissionWarningKind; from_unix_ms: number; since_unix_ms: number; told_unix_ms?: number | null; cause?: MissionStopCause | null };

/** One node the safety net holds (`HeldNodeView`): its unresolved cell (a raise's reason or a standing cell's fact) and since when it stands. */
export type MissionHeldNode = { key: string; title: string; reason: MissionAttentionReason | MissionHeldCellReason; pr: number | null; /** `pr` as its host's unit names it; absent with none and from an older core, which reads as `#n`. */ reference?: ChangeRequestRef | null; since_unix_ms: number; /** The row's one-press choices (`resume`, `drop`), each sent as `mission_attention` with this node and `since_unix_ms`; absent from an older core, which offers none. */ choices?: MissionOperatorAction[] };
/** The Conductor's parent Hide told of the safety net first (`ParentToldView`): a pane agent by its registration name, a Hide Bot thread by `thread` (`name` is then `#<n>`). */
export type MissionNetParent = { agent_id: string; name: string; thread?: number | null; told_at_unix_ms: number };
/** The safety net (`SafetyNetView`): whether a Conductor holds the mission, what its minutes count from, and the held nodes oldest first. */
/** `notice_held`: why the Conductor has not got Hide's notice about a held node, when the operator lifts it; absent otherwise. */
/** One thing a mission asks of the operator (`MissionAskView`): its kind, the node it is about, a merge's nodes, a raised worker's cause and blocked line, a worker's person's turn, and when it was asked. */
export type MissionTurnAsk = {
  kind: "decision" | "takeover" | "safety_net" | "letters" | "attention" | "worker_blocked" | "human_turn" | "merge";
  node?: string;
  nodes?: string[];
  cause?: NonNullable<AgentRow["escalation"]>["cause"];
  line?: string;
  human?: { kind: HumanKind; place: string };
  since_unix_ms: number;
};

/** `parent_told`: the parent told first in this episode, which did not settle it either; absent when none was and from an older core. */
/** `choices`: the card's own one-press choices (`hand_back` while a Conductor holds the mission), sent as `mission_attention` with no node and the card's `since_unix_ms`; empty or absent from an older core, whose card offers only the Conductor's terminal. */
export type MissionSafetyNet = { conductor_present: boolean; since_unix_ms: number; nodes: MissionHeldNode[]; notice_held?: MissionLettersHeldFor; parent_told?: MissionNetParent | null; choices?: MissionOperatorAction[] };
/** A line the Conductor skipped on its own, with no decision of the operator's (`SkippedAloneView`); `text` is the words of a line the plan wrote. */
export type MissionSkip = { node: string; title: string; line: string; kind: MissionCriterionKind; text?: string; reason: string; by: string; at_unix_ms: number };

/**
 * One place of the core's recent place order (`ui_state.recent_places`): a
 * terminal pane the keyboard was in (a device's by its device-scoped id), a
 * mission or an automation whose detail was in front, or a bot's room in Desk,
 * with `thread` one of its threads at the room's right (operator 2026-12-18).
 */
export type RecentPlace =
  | { kind: "pane"; pane_id: string }
  | { kind: "mission"; mission_id: string }
  | { kind: "automation"; automation_id: string }
  | { kind: "desk"; bot: string; thread?: number };

/** One mission as the map draws it (`MissionView`). */
export type Mission = {
  id: string;
  /** The title shown: the one a person gave, else the plan's (issue 3465). */
  title: string;
  /** The plan's title while a person's stands instead; absent otherwise and from an older core. */
  planned_title?: string | null;
  /** The external tool whose agent conducts it (PRD hide-external-control B30, D-15): listed and answered as any mission, its row and map head name the tool. */
  tool?: ToolWork;
  /** The bot's name in place of a project when the mission uses its own folder. */
  bot_folder_name?: string;
  workspace_id: string;
  project: string;
  checkout_path: string;
  device_id: string;
  status: MissionStatus;
  scope: MissionScope;
  /** The branch the mission's results go to, the one the core judges it against (`Runtime::judged_destination`): what it records, else the project's default branch; absent only while neither can be read, and from a core before destinations, so the map names no branch then. */
  destination?: string;
  cap: number;
  /** Its repositories, its home first (PRD mission-multi-repo D-1); `project`, `workspace_id` and `destination` stay the home's. Absent from an older core. */
  repos?: MissionRepo[];
  /** Made before node criteria: its nodes show their sentence only and nothing is gated (B23). */
  exempt: boolean;
  /** Settings › Mission's default when the mission was created, then what its plan names; null for one from before verification strength. */
  strength: MissionStrength | null;
  /**
   * `takes_answers`: it takes the banner's answer, a Hide Bot thread always and a pane only when the doorbell rings its agent (B26).
   * `thread`: the Hide Bot thread that conducts, where a press on the Conductor goes in place of its pane, whose bot's face and name and
   * `#n` it wears (PRD bot-thread-conductor D-15, D-23); absent for a pane Conductor and from a core before it.
   */
  conductor: { pane_id: string; name: string; agent_kind: string; session: WorkSession | null; present: boolean; takes_answers: boolean; thread?: BotThreadRef };
  nodes: MissionNode[];
  merge_order: string[];
  /** The nodes left to merge or join, by key, in the order to take them; the core orders them (B18, B25). */
  landing_order: string[];
  /** The stacked pull requests still waiting on the one below, as the core counts them from what GitHub last answered. */
  stack_waiting: number;
  check: string | null;
  github: string | null;
  decision: string | null;
  /** What the Conductor said beside `decision`; null for a decision from before it. */
  question: MissionQuestion | null;
  /** The Views linked to that decision that are still open; absent when none. */
  decision_views?: LinkedView[];
  answer: MissionAnswer | null;
  /** The operator asked the Conductor to end the mission and it has not closed it yet (`미션 종료`). */
  end_asked?: boolean;
  /** Letters to the Conductor only the operator can let through, while the mission runs; absent from an older core. */
  conductor_letters?: MissionHeldLetters | null;
  answer_failed: MissionAnswerFailure | null;
  delay: string | null;
  /** When the delay ends by itself; every delay has an end (`Mission::delay_until_unix_ms`). */
  delay_until_unix_ms?: number | null;
  report: string | null;
  /**
   * The mission's one card for the raises its Conductor has not settled (`SafetyNetView`): none while nothing is held, with no Conductor at
   * once, and with one once the oldest held raise stood 20 minutes. The operator's turn for raised nodes is this, never a card per node
   * (hide-private docs/missions.md, the principle of 2026-11-11). Absent from an older core.
   */
  safety_net?: MissionSafetyNet | null;
  /**
   * Everything the mission asks of the operator now, the first asked first (`MissionAskView`, `runtime/mission_asks.rs`): its one 내 차례
   * row leads with the first and counts the rest, and the Conductor's own row carries none of it. Empty while it asks nothing; absent
   * from an older core, which the phone reads by the older rule (`turnItems`).
   */
  asks?: MissionTurnAsk[];
  /** The lines the Conductor skipped on its own, oldest first: the map's `Conductor가 정한 것` (`SkippedAloneView`). Absent from an older core. */
  skipped_alone?: MissionSkip[];
  created_at_unix_ms: number;
  started_at_unix_ms: number | null;
  closed_at_unix_ms: number | null;
  /** Workers counted against the cap now (D-29). */
  running: number;
  /** The project's device does not answer; the map dims its last values (B20). */
  stale: boolean;
  github_stale: boolean;
  github_read_at_unix_ms: number | null;
};

/**
 * What the mission rules both screens share read of a node (`missionEntry`, `turnItems`, `missionCells`): the desktop's `MissionNode` and the
 * phone's trimmed one (`hided/src/mobile/missions.rs`) both carry it, so one rule groups a mission wherever it is drawn.
 */
/** The phone's nodes carry no choices: it takes none (`attention` without `choices`). */
export type MissionNodeBrief = Pick<MissionNode, "key" | "title" | "kind" | "preset" | "icon" | "depends_on" | "status" | "blocked" | "pr" | "pr_reference" | "pr_state" | "landing" | "agent_runtime" | "gate" | "merge" | "wait"> & { attention: Omit<MissionAttention, "choices"> | null; work?: { state: MissionNodeWork["state"] } | null; repos?: readonly ({ key: string } | string)[] };
/** What those rules read of a mission, and so what the phone receives of one. */
export type MissionBrief<N extends MissionNodeBrief = MissionNodeBrief> = Pick<Mission, "id" | "status" | "decision" | "answer" | "answer_failed" | "landing_order" | "created_at_unix_ms" | "closed_at_unix_ms" | "conductor_letters" | "safety_net" | "skipped_alone" | "question" | "asks"> & {
  conductor: Pick<Mission["conductor"], "present">;
  nodes: N[];
};

/** The missions the core keeps; `failed` when the record could not be read (B21). */
export type MissionsSnapshot = { items: Mission[]; failed?: string };

/** A plan step's state (`contracts/snapshot-wire-enums.json`: `plan_step_status`, PRD hide-plan D-03). */
export type PlanStepStatus = "planned" | "working" | "done" | "dropped";
/** Whether the plan waits for the operator's review (`plan_review`, D-04). */
export type PlanReview = "approved" | "proposed";
/** What a step leaves behind, the tail of its card (`plan_output`, D-02). */
export type PlanOutput = "pr" | "file" | "none";
/** Where a handed step's current attempt stands (`plan_delegation_state`, PRD hide-plan-delegate D-07, D-22): working, its report came (보고 옴), it sent a block (막힘), or its pane closed for good without a report (닫힘). */
export type PlanDelegationState = "working" | "reported" | "blocked" | "closed";
/** What a finished step left, checked when its done was recorded (`plan_evidence_kind`, D-13, D-19): a pull request by repository and number, or a file by its path below the session's checkout. A step done before evidence existed carries none. */
export type PlanEvidence = { kind: "pr"; repo: string; number: number } | { kind: "file"; path: string };
/** The child a step is handed to, or was when it finished (B20): its pane while shown and its session, by which the child's own plan is found in `PlansSnapshot.items`. `agent_id` is null while the child is still being started. */
export type PlanDelegation = {
  state: PlanDelegationState;
  attempt: number;
  agent_id: string | null;
  name: string;
  agent: string;
  pane_id: string | null;
  session: WorkSession | null;
};

/** One step as the map draws it (`StepView`). */
export type PlanStep = {
  key: string;
  title: string;
  depends_on: string[];
  status: PlanStepStatus;
  line: string | null;
  output: PlanOutput | null;
  /** The last `set` changed this step (B6), with `change` saying why when the agent did. */
  changed: boolean;
  change: string | null;
  /** A step it waits on is neither done nor dropped: the card is dashed (B7). */
  waiting: boolean;
  /** 맡길 예정: the agent means to hand the step to another agent (PRD hide-plan-delegate B3). */
  delegate: boolean;
  evidence: PlanEvidence | null;
  /** Null for a step the main does itself or took back. */
  delegation: PlanDelegation | null;
};

/** The current and next step and the count, as the core reads them (D-03, D-25). */
export type PlanProgress = { current: string | null; next: string | null; done: number; total: number; finished: boolean };

/** A session's own plan, on the pane that runs it (`PlanView`, PRD hide-plan). */
export type PlanView = {
  pane_id: string;
  session: WorkSession;
  steps: PlanStep[];
  review: PlanReview;
  ask: string | null;
  progress: PlanProgress;
  created_at_unix_ms: number;
  updated_at_unix_ms: number;
};

/** The plans the core keeps for the panes on screen, and the plans of the children their steps are handed to, whether or not those panes are shown (`pane_id` empty then). */
export type PlansSnapshot = { items: PlanView[] };

/** Settings › Mission (D-31): the cap, the default scope, a new mission's verification strength, and the agent list Settings › Models by purpose edits. */
/** A candidate's `profile` is a profile's id on this machine, absent for the agent's built-in default (PRD agent-profiles-phase2 D-08, B14). */
export type ConductorCandidate = { agent: string; profile?: string | null; model?: string | null; effort?: string | null; purpose: string };
/** Which way every mission's map runs: what a node waits on above it, or to its left. */
export type MissionMapFlow = "down" | "across";
export type ConductorSettings = { concurrency: number; default_scope: MissionScope; candidates: ConductorCandidate[]; default_strength: MissionStrength; clean_merged: boolean; map_flow?: MissionMapFlow };

/** Which sessions the Overview map lights (`contracts/snapshot-wire-enums.json`: `overview_graph_focus`). */
export type OverviewGraphFocus = "all" | "turn" | "working" | "results";
export type GraphProjectKey = { device_id: string; workspace_id: string };
/** A session by machine, engine pane and session digest (or native id), so a reused pane is never taken for it. */
export type GraphSessionKey = { device_id: string; pane_id: string; session: string | null };
/** One device's map of every project, or one project's own map (PRD overview-graph-remembered D-07). */
export type GraphScope = { kind: "all"; device_id: string } | { kind: "project"; device_id: string; workspace_id: string };
/** A dropped place in map units at interface scale one (D-08). */
export type GraphPlace<K> = { scope: GraphScope; key: K; x: number; y: number };
/** The Overview Work map's remembered choices (`ui_state.overview_graph`, D-05); each list keeps the most recently changed last. */
export type OverviewGraphChoices = {
  focus: OverviewGraphFocus;
  include_resting: boolean;
  hidden_projects: GraphProjectKey[];
  folded_projects: GraphProjectKey[];
  /** Only the teams the operator folded or opened by hand. */
  team_folds: { session: GraphSessionKey; folded: boolean }[];
  project_places: GraphPlace<GraphProjectKey>[];
  session_places: GraphPlace<GraphSessionKey>[];
};
/** One operator action on the map, sent as one `overview_graph_change` event (D-10). */
export type OverviewGraphChange =
  /** A field left out keeps its value. */
  | { kind: "focus"; focus?: OverviewGraphFocus; include_resting?: boolean }
  | { kind: "project_hidden"; project: GraphProjectKey; hidden: boolean }
  | { kind: "project_folded"; project: GraphProjectKey; folded: boolean }
  | { kind: "fold_all"; projects: GraphProjectKey[] }
  | { kind: "unfold_all"; projects: GraphProjectKey[]; teams: GraphSessionKey[] }
  | { kind: "team_folded"; session: GraphSessionKey; folded: boolean }
  | { kind: "place"; scope: GraphScope; projects: { key: GraphProjectKey; x: number; y: number }[]; sessions: { key: GraphSessionKey; x: number; y: number }[] }
  | { kind: "reset_places"; scope: GraphScope };

/** What a display shows now (S7 contract 3): its document, a read in flight, a root not readable yet, or a read that failed. */
export type ViewDisplayState = "open" | "opening" | "waiting" | "unavailable";

/** One place a file or diff is shown in a View area; several displays may show one document. */
export type ViewDisplaySnapshot = {
  id: string;
  /** The editor tab (document buffer) it shows; null while it is opening or waiting. */
  tab_id: string | null;
  /** The file or diff it shows; empty for a browser display and an outside file. */
  path: string;
  /** The document's name, a browser page's title (its host until it has one), or an outside file's name. */
  label: string;
  kind: "file" | "diff" | "browser" | "external" | "card";
  /** On Desk's own desk, the checkout a file's document belongs to (PRD desk-own-desk D-10); absent on a Workspace's desk, whose checkout it is. */
  origin?: { device_id: string; path: string };
  /** Which History group a diff shows; null for a file. */
  committed: boolean | null;
  preview: boolean;
  state: ViewDisplayState;
  /** Why it is waiting or unavailable. */
  reason: string | null;
  /** A browser display's address as the core last recorded it; absent for a file or diff. */
  url?: string | null;
  /** A browser display's page title as the core last recorded it. */
  title?: string | null;
  /** A browser display's load stamp: it moves when the core asks the page to load `url` (an open or a navigate). */
  load?: number | null;
  /** The agent that last opened it (PRD view-opener-feedback D-03); absent for a View the operator opened. */
  opener?: ViewOpener;
  /** Its unsent comments, and of those the ones whose letter expired (B14, B29); absent for none. */
  comments?: number;
  not_delivered?: number;
  /** An agent opened it and the operator has not looked at it since (PRD unseen-agent-views B10); absent once they have. */
  unseen?: boolean;
  /** An outside file's desktop grant, name and viewer (PRD outside-path-in-hide), and whether an agent's own open put it here, which another machine's screen shows; absent for every other kind. */
  external?: { grant: string; name: string; kind: import("./host").ExternalKind; agent_opened?: boolean };
  /** A card tab's card (PRD lane-desk-pair-view D-13); absent for every other kind. */
  card?: DetailItem;
  /** The pane of the agent this desk tab belongs to (PRD lane-desk-pair-view B24, D-41): an agent's View its opener's, a card its owner's; absent for what the operator opened. */
  owner_pane?: string | null;
  /** A file that is an image the operator pasted into a terminal; its tab and path line name it so (`displayName`). Absent for every other. */
  pasted?: boolean;
  /** A file's path below its machine's home folder as `~/<names>`, which the path line shows for a file outside the checkout; absent outside that home. */
  home_relative?: string | null;
};

/** An agent that opened a View (`ViewOpenerSnapshot`). */
export type ViewOpener = {
  name: string;
  /** The agent's kind as the engine reports it, for its logo and product name. */
  provider: string;
  device_id: string;
  /** The pane the agent is in now; absent while it is closed (B6). */
  pane_id?: string | null;
  /** Whether `Reopen and send` can start its session again (D-10). */
  resumable: boolean;
};

export type ViewRect = { x: number; y: number; width: number; height: number };

/** Where a comment points (`view_feedback::Anchor`). A region is in fractions of its image or PDF page. */
export type ViewCommentAnchor =
  | { kind: "lines"; start: number; end: number; lines: string[]; side?: "old" | "new" }
  | { kind: "element"; selector: string; text: string; rect: ViewRect; source?: string }
  | { kind: "area"; rect: ViewRect }
  | { kind: "region"; page?: number; rect: ViewRect };

export type ViewComment = {
  id: string;
  /** The displays of the layout it shows on. */
  display_ids: string[];
  kind: "file" | "diff" | "browser";
  path: string;
  url?: string;
  committed?: boolean;
  anchor: ViewCommentAnchor;
  note: string;
  shot: boolean;
  changed: boolean;
  not_delivered: boolean;
  revision?: string;
  /** The group it is sent with, `""` for a View no agent opened. */
  group: string;
  /** Its place in its group's letter, from 1 (B11). */
  number: number;
};

/** Everyone with open comments in the checkout (B30). */
export type ViewFeedbackGroup = {
  key: string;
  recipient?: ViewOpener;
  comments: number;
  views: number;
  not_delivered: number;
  display_ids: string[];
};

/** A View an agent opened that the layout shows, once per thing shown (B8). */
export type OpenedView = {
  pane_id: string;
  view_id: string;
  kind: "file" | "diff" | "browser";
  label: string;
  path: string;
  url?: string;
  comments: number;
  /** The operator has not looked at it since the agent opened it (PRD unseen-agent-views B10); absent when they have. */
  unseen?: boolean;
  /** When it was last opened, in unix milliseconds: the stamp the list is ordered by; absent for a View stored before opens were stamped. */
  opened_unix_ms?: number;
};

/**
 * What a row says about the Views its agent opened that the operator has not
 * looked at (`LookSnapshot`): the newest, which a press brings forward, and
 * how many there are. `group` is the row's group with nothing to look at,
 * which notices follow (D-13).
 */
export type LookAt = { group: string; count: number; view_id: string; label: string; workspace_id: string | null; checkout_id: string | null };

/** Where a Send stands (`contracts/snapshot-wire-enums.json`: `view_feedback_send_state`). */
export type ViewFeedbackSendState = "sending" | "sent" | "waiting" | "reopening" | "failed";
/** Why a Send did not go (`contracts/snapshot-wire-enums.json`: `view_feedback_send_reason`). */
export type ViewFeedbackSendReason = "attachments_full" | "letter_unsaved" | "letters_full" | "shot_copy" | "reopen_failed" | "closed";

export type ViewFeedbackSend = {
  request_id: string;
  state: ViewFeedbackSendState;
  count: number;
  to: string;
  pane_id?: string;
  device?: string;
  reason?: ViewFeedbackSendReason;
  at_unix_ms: number;
};

/** The operator's comments on the front Workspace's Views (`ViewFeedbackSnapshot`). */
export type ViewFeedback = {
  comments: ViewComment[];
  groups: ViewFeedbackGroup[];
  opened: OpenedView[];
  send?: ViewFeedbackSend;
  /** The comment the last delete removed, which Undo brings back (B43). */
  deleted?: string;
};

export type ViewAreaSnapshot = import("./areaLayout").Area<ViewDisplaySnapshot>;
export type ViewSplitSnapshot = import("./areaLayout").AreaSplit<ViewDisplaySnapshot>;
export type ViewNode = import("./areaLayout").AreaNode<ViewDisplaySnapshot>;
export type ViewLayoutSnapshot = import("./areaLayout").AreaLayout<ViewDisplaySnapshot>;

/** Why a diff is short or absent (`DiffNotice`); `diffNotice.ts` words it. */
export type DiffNotice = { code: string; limit_kb?: number; root?: string };

export type DiffSnapshot = { path: string; committed: boolean; text: string; notice: DiffNotice | null };

/** The six working-tree states the core presents (ChangedFileStatus). */
export type ChangedFileStatus = "modified" | "added" | "deleted" | "untracked" | "renamed" | "conflict";

export type ChangedFileSnapshot = {
  /** Absolute, so a row needs no second join against the root. */
  path: string;
  /** Relative to the checkout root, which is what the row shows. */
  relative_path: string;
  previous_relative_path: string | null;
  status: ChangedFileStatus;
  added_lines: number | null;
  removed_lines: number | null;
};

/**
 * One checkout's Git state. The core computes this only while the Changes or
 * Explorer surface is visible, so the web asks for it by sending that ui state
 * rather than by opening a second read path (PRD B1).
 */
/** `남은 것`'s read with the checkout it was read for; a nested worktree's folder lies inside its primary's, so the view matches the checkout. */
export type RemainsSnapshot = ChangesSnapshot & { workspace_id: string; checkout_id: string };

export type ChangesSnapshot = {
  root_path: string | null;
  entries: ChangedFileSnapshot[];
  committed: ChangedFileSnapshot[];
  base_branch: string | null;
  selected_path: string | null;
  selected_committed: boolean;
  /** The selected diff of a client without View areas; the web shell reads `diffs`. */
  diff: { path: string; text: string; notice: DiffNotice | null } | null;
  /** One bounded patch per visible diff display of the front Workspace (S7 contract 3.2); absent when none shows. */
  diffs?: DiffSnapshot[];
  unavailable_reason: string | null;
  /** The reason is only that Git finds no repository here: nothing to repair, so the Explorer draws no mark (issue 570). Absent when false. */
  not_a_repository?: boolean;
  /** Why the latest read failed while these entries, from the last good read, are still shown (S5.5 B22). */
  stale_reason?: string | null;
};

export type DeviceTestStage = { stage: string; state: string; detail: string };

/**
 * Where a device's file and Git work runs (`DeviceHostSnapshot`). consent is
 * `this_machine`, `none`, `granted` or `outdated`; state is `ready`,
 * `connecting`, `not_allowed`, `identity_changed`, `unsupported` or
 * `unavailable`, with message saying why and what to do.
 */
export type DeviceHost = {
  consent: "this_machine" | "none" | "granted" | "outdated";
  helper_root: string | null;
  /** The folder the device's `hide` command is linked in, named like `helper_root`. */
  cli_dir: string | null;
  contract: number;
  bound_identity: string | null;
  granted_at_unix_ms: number | null;
  state: "ready" | "connecting" | "not_allowed" | "identity_changed" | "unsupported" | "unavailable";
  message: string | null;
  platform: string | null;
  helper_path: string | null;
  /** Where a WSL device shows its Windows PC's drives (`/mnt`); absent on any other machine (`DeviceHostSnapshot::windows_drives`). */
  windows_drives?: string | null;
};

export type Device = {
  agent_scope: AgentScope;
  id: string;
  /**
   * The name the operator registered the device under; null on the core's
   * own row, which the shell names as its system does (`machineName`).
   */
  label: string | null;
  /** `local` for the daemon's own machine, `remote` for an SSH device. */
  kind: string;
  /** `local`, or for an SSH device `ready`, `unavailable` or `disabled`. */
  state: string;
  message: string | null;
  /** Why the last attempt did not connect, as the row draws it; null while ready or connecting. */
  problem?: DeviceProblem | null;
  /** What the connection attempt waits on from the operator now (B4-B12); null when it waits on nothing. */
  sign_in?: DeviceSignIn | null;
  ssh_alias: string | null;
  /** The WSL distribution of this PC the device is (PRD wsl-device D-20); absent from an older daemon. */
  wsl_distro?: string | null;
  agent_count: number;
  test: { state: string; checked_at_unix_ms: number | null; stages: DeviceTestStage[] } | null;
  host?: DeviceHost;
  /** What Hide's install kit has put on this machine (`KitSnapshot`). */
  kit?: Kit;
  /** The machine's own name, when the core knows it (`DeviceSnapshot::machine_name`). */
  machine_name?: string | null;
  /** A node that dials the core rather than a device the core dials (`DeviceSnapshot::dials_in`). */
  dials_in?: boolean;
  /** The connection id of the paired machine this device is (`DeviceSnapshot::peer_key`): its Settings row is the pairing's, and this device serves its rail tile and panes. */
  peer_key?: string | null;
  /** How many of the device's terminals its move could not take up again and closed (`DeviceSnapshot::not_carried`); absent when none. */
  not_carried?: number | null;
  /** The step its switch to the Hide on its machine is at while one runs (`DeviceSnapshot::switch_step`; `contracts/snapshot-wire-enums.json`: `device_switch_step`); absent otherwise and from an older daemon. */
  switch_step?: DeviceSwitchStep | null;
  /** It was a device reached over SSH or WSL, switched to its machine's own Hide (`DeviceSnapshot::switched`); absent for a machine paired by a link. */
  switched?: boolean;
};

/** The steps of a device's switch, in the order hided runs them (`contracts/snapshot-wire-enums.json`: `device_switch_step`). */
export type DeviceSwitchStep = "checking" | "starting" | "pairing" | "connecting" | "projects";

/**
 * Why a device's SSH connection did not come up, by what the operator does
 * about it (`contracts/snapshot-wire-enums.json`: `device_problem`): sign in
 * (needed or refused), check the changed server key in a terminal, or retry.
 * A retry over ssh's last line, in `message`, is `cannot_connect`; the
 * retries ssh says nothing useful for carry their own value, for a sentence.
 */
export type DeviceProblem = "sign_in_needed" | "sign_in_refused" | "host_key_changed" | "cannot_connect" | "ssh_missing" | "openssh_old" | "unsupported" | "hide_updated" | "windows_not_started";

/**
 * What a device's connection waits on (`contracts/snapshot-wire-enums.json`:
 * `device_sign_in_kind`): a masked answer, trust in a server the
 * operator has not met, a yes or no, a security key's touch or a page in the
 * browser. The words are ssh's own; an answer is never part of it.
 */
export type DeviceSignIn = { question: number; key_command: string | null } & (
  | { kind: "secret"; prompt: string; key_file?: string }
  | { kind: "host_key"; host: string; fingerprint: string }
  | { kind: "confirm"; prompt: string }
  | { kind: "touch"; prompt: string }
  | { kind: "browser"; url: string }
);

/** The operator's reply to what ssh asks, on whichever screen shows it: the device row, a node window's strip, the move dialog. */
export type SignInReply = { reply: "text"; text: string } | { reply: "accept" } | { reply: "cancel" };


/** One part of the install kit (`contracts/snapshot-wire-enums.json`: `kit_component_id`). */
export type KitComponentId = "cli" | "claude_code_hook" | "codex_hook" | "coordination_retirement";

/** What a part is on its machine (`contracts/snapshot-wire-enums.json`: `kit_component_state`). */
export type KitComponentState = "installed" | "outdated" | "not_installed" | "removed" | "failed" | "absent" | "off";

/** Whether an agent can be switched on where a machine runs (`contracts/snapshot-wire-enums.json`: `kit_agent_availability`). */
export type KitAgentAvailability = "available" | "not_installed" | "unsupported_system";

/** The first-run wizard's steps (`contracts/snapshot-wire-enums.json`: `first_run_step`). */
export type FirstRunStep = "agents" | "devices" | "notifications" | "project" | "done";

export type FirstRun = { version: number; step: FirstRunStep };
export type FirstRunProjectForm = { view?: "add" | "clone" | "create" | ""; url?: string; parent?: string; name?: string };
/** The two ways of working the last step offers; the chosen one only decides where the wizard takes the operator first. */
export type FirstRunWay = "terminal" | "bot";
export type FirstRunChoices = { agents?: string[] | null; /** Null until a device row is checked or unchecked (PRD wsl-device B1). */ devices?: string[] | null; project_device?: string | null; project_form?: FirstRunProjectForm; notifications_answered?: boolean; /** Null until a way is pressed, and again after Back to the picker. */ way?: FirstRunWay | null };
export type MachineProfileRefusal = "no_consent" | "invalid_target" | "discovery_pending" | "device_limit";

/** A machine the first-run Devices step offers: an ssh config Host, or this PC's WSL. */
export type MachineProfile = {
  id: string; label: string; target: string;
  /** The ssh config Host the row is. */
  ssh_host: string | null;
  /** `user@host:port` as `ssh -G` resolved the Host. */
  address: string | null;
  /** Set on the one row that is this PC's default WSL distribution, not a Host (PRD wsl-device B1). */
  wsl_distro?: string | null;
  added_as: string | null; problem: string | null; device_id: string | null;
  connect_state: string;
  /** Why Hide declined to connect it (`profile_refusal`); a tried connection that failed has none. */
  connect_refusal: MachineProfileRefusal | null;
};
export type MachineProfiles = { state: "idle" | "loading" | "ready" | "failed"; error: string | null; profiles: MachineProfile[]; truncated: boolean };

/** The flow version this build draws; the core keeps the same number (`FIRST_RUN_VERSION`). */
export const FIRST_RUN_VERSION = 1;

/** The screens introduced once (`contracts/snapshot-wire-enums.json`: `screen_intro`). */
export type ScreenIntro = "factory";

/** One piece of an agent (its skill or its hook) on its machine. */
/**
 * Why a kit part or an agent's piece is in its state (`hide_kit::PartWhy`): a cause the web words, with the one
 * value its sentence names (a path, a name, a version). Absent from a helper that predates it.
 */
export type KitWhy = { cause: string; value?: string };

export type KitPiece = {
  state: KitComponentState;
  why?: KitWhy | null;
  location: string | null;
  /** Whether Reinstall repairs this piece, judged once in the core (`reinstall_repairs`). */
  repairs: boolean;
};

/**
 * One agent on one machine (`KitAgentSnapshot`): its switch, and what Hide put
 * there for it. `hook` is null for an agent that gets the skill only.
 */
export type KitAgent = {
  id: string;
  label: string;
  availability: KitAgentAvailability;
  enabled: boolean;
  /**
   * The machine's record holds the operator's own choice for this agent
   * (`KitAgentSnapshot.chosen`). An agent that is on only by default (Claude
   * Code, Codex) has none, so it is not kept under Installed once its
   * program is gone (B9).
   */
  chosen: boolean;
  skill: KitPiece;
  hook: KitPiece | null;
  /** Hide does only some of what it does for Claude Code with this agent: the row wears the Partial chip, on or off. */
  partial?: boolean;
  /** Every feature of the Partial popover in the table's order (`hide_kit::Feature` ids); `supported` is what this build does. */
  features?: { id: KitFeatureId; supported: boolean }[];
  /** How many of the agent's sessions run on this machine now, a sleeping agent not counted; null for an agent whose sessions Hide does not read (Partial agents) and before the machine's sessions are read. */
  sessions?: number | null;
  /** The found copy is older than Hide's minimum and Hide puts in none of its hook, plugin or extension until it is updated; absent from an older helper. */
  update?: AgentUpdate | null;
  doc_url: string;
};

export type KitFeatureId =
  | "skill"
  | "guidance"
  | "letters"
  | "bell"
  | "memory"
  | "sleep"
  | "fork"
  | "start"
  | "titles";

/** How the last turn-off of Codex's shared server on a machine ended (`CodexDaemonOffSnapshot`). */
export type CodexDaemonOff =
  | { state: "pending" }
  | { state: "done" }
  | { state: "failed"; reason: "codex_missing" | "codex_refused" | "timed_out" | "unreachable" | "stop_failed" };

export type KitComponent = {
  id: KitComponentId;
  label: string;
  state: KitComponentState;
  why?: KitWhy | null;
  location: string | null;
  /** Whether Reinstall repairs this part, judged once in the core (`reinstall_repairs`). */
  repairs: boolean;
};

/** One thing Reinstall repairs on a machine, as its row names it (`KitProblemSnapshot`). */
export type KitProblem = {
  label: string;
  state: KitComponentState;
  why?: KitWhy | null;
};

/** Why a machine's kit does not run at all (`contracts/snapshot-wire-enums.json`: `kit_unavailable`). */
export type KitUnavailable = "standalone" | "no_consent" | "consent_outdated" | "unsupported_platform" | "installer_unavailable" | "unreadable";

/**
 * A machine's install kit (PRD device-parity B7): the same parts on This Mac
 * and every device. `unavailable` says why the kit does not run there at all;
 * `offers_reinstall` is true only while `problems`, what Reinstall repairs, is not empty; `shares_account_with`
 * names another registered device that reaches the same account there.
 */
/** What stopped a machine's kit pass before it changed anything (`contracts/snapshot-wire-enums.json`: `kit_refusal_cause`). */
export type KitRefusalCause = "unsafe" | "record" | "busy" | "projects" | "other";

/** The variable that chose Hide's state folder (`kit_state_variable`), named so the operator knows what to change or unset. */
export type KitStateVariable = "HIDE_STATE_DIR" | "XDG_STATE_HOME";

/** A pass that stopped before changing anything; the kit's own words stay in the log. */
export type KitRefusal = {
  cause: KitRefusalCause;
  path: string | null;
  variable: KitStateVariable | null;
  /** With `variable`, on the machine whose app ran the pass: the command that stops its background service, which reads the variable only when it starts. */
  stop?: string | null;
};

export type Kit = {
  unavailable: KitUnavailable | null;
  busy: boolean;
  /** The machine's last pass or read stopped before changing anything; its parts and agents are then empty. */
  refused?: KitRefusal | null;
  components: KitComponent[];
  /** Every agent Hide has an adapter for; empty until the machine was checked. */
  agents: KitAgent[];
  /** A kit read asked with Check again is under way on this machine (B10). */
  checking?: boolean;
  /** Why the machine's last read failed, a code; null when it did not (B10). */
  check_failed?: string | null;
  offers_reinstall: boolean;
  /** What Reinstall repairs on this machine, one line per thing, judged once in the core: the line its row draws. */
  problems: KitProblem[];
  shares_account_with: string | null;
  /** What the machine's Codex answered about its shared daemon: true has it, false is older, null no answer. */
  codex_daemon?: boolean | null;
  /** Whether that Codex starts the shared server on its own now: true is the reason a pane reads not connected; null no answer or an older Codex. */
  codex_daemon_on?: boolean | null;
  /** The last turn-off of the shared server on this machine; absent until one was asked. */
  codex_daemon_off?: CodexDaemonOff | null;
  /** The machine's agent profiles as its node lists them (PRD agent-profiles D-04); null until first read. */
  profiles?: MachineAgentProfiles | null;
  /** The machine's store of skills and MCP items as its kit last reported it (PRD skill-mcp-manager); null until the machine was read. */
  store?: StoreReport | null;
  /** The cells whose change waits for a new agent session (B17). */
  store_new_session?: { item: string; column: string }[];
};

/** What a store item is (`store_item_kind`). */
export type StoreItemKind = "skill" | "mcp";

/** Where an item came from (`hide_kit::store::Source`). */
export type StoreSource =
  | { kind: "git"; url: string; path?: string; reference?: string | null; commit: string; tag?: string | null }
  | { kind: "folder"; path: string }
  | { kind: "copy"; from: string }
  | { kind: "pasted" };

/** The short version a row shows beside the name (B36). */
export type StoreVersion =
  | { kind: "tag" | "commit" | "pinned"; value: string }
  | { kind: "folder" | "copy" | "remote" | "npm_latest" | "unpinned" };

/** One cell column of a kind's rows: a skill folder or an agent (`Column`). */
export type StoreColumn = { id: string; agents: string[]; also?: string[] };

/** One file of a skill (`FileEntry`); `executable` is the ▲ of the confirm screens. */
export type StoreFile = { path: string; size: number; executable: boolean };

/** One agent's cell of an item's row (`store_cell_state`). */
export type StoreCellState = "on" | "off" | "waiting" | "hand_written" | "failed" | "unsupported" | "agent_off";

/** What kind of failure a failed cell's is (`store_cell_failure`), which the screen words in one line. */
export type StoreCellFailure = "unreadable" | "unwritable" | "keys" | "pending";
export type StoreCell = {
  column: string;
  state: StoreCellState;
  /** The kit's own sentence, for the log; the screen words the state and the failure. */
  reason?: string | null;
  failure?: StoreCellFailure | null;
  /** The real path of `place`, the agent's file or folder. */
  path?: string | null;
  changed_at_unix_ms?: number | null;
  /** The key of the place the state speaks of, which a take-over names (decisions 2026-11-19). */
  place?: string | null;
  /** A hand-written MCP cell's server as that place holds it, key names only: what a take-over brings in (B20). */
  server?: McpServer | null;
};

/** How an MCP server is reached; the names of its keys, never a value. */
export type McpReach =
  | { kind: "local"; command: string; args?: string[]; env?: string[] }
  | { kind: "remote"; transport: "http" | "sse"; url: string; headers?: string[] };

export type McpServer = { name: string; reach: McpReach };

/** One item's row (`ItemReport`). */
export type StoreItem = {
  id: string;
  kind: StoreItemKind;
  name: string;
  /** The GitHub account a git source belongs to, whose kept picture is in `StoreReport.avatars`. */
  owner?: string | null;
  source: StoreSource;
  version: StoreVersion;
  update?: StoreVersion | null;
  on: boolean;
  folder_missing?: boolean;
  files?: StoreFile[];
  /** A skill's own description, when its SKILL.md gives one. */
  description?: string | null;
  server?: McpServer | null;
  /** The MCP server's keys that hold no value on this machine, as a copy from another machine leaves them until they are typed. */
  empty_keys?: string[];
  /** What another machine compares its own item with: a skill's files or an MCP server's spec, never a key value. */
  digest?: string;
  /** The columns the operator switched off while the item is on. */
  off_for?: string[];
  cells: StoreCell[];
};

/** One copy of an entry Hide did not write (`FoundCopy`). */
/** An agent's copy Hide does not manage; an MCP copy carries its server as that place holds it, key names only (B20). */
export type StoreFoundCopy = { place: string; agents: string[]; profiles?: string[]; path: string; link?: string | null; digest: string; refused?: string | null; server?: McpServer | null };

/** What agents hold that Hide does not manage ('에이전트에만 있음', B19). */
export type StoreUnmanaged = { kind: StoreItemKind; name: string; copies: StoreFoundCopy[]; same: boolean };

export type StoreTrashCause = { kind: "deleted" } | { kind: "replaced"; place: string; path: string };

export type StoreTrash = { id: string; kind: StoreItemKind; name: string; at_unix_ms: number; cause: StoreTrashCause };

/** What the operator gave as a source (B3, B5). */
export type StoreSourceSpec = { kind: "git"; url: string } | { kind: "folder"; path: string };

export type StoreFoundSkill = { name: string; path: string; description?: string | null; digest: string; taken?: boolean };

/** What a source answered (B3-B6). */
export type StorePreview = {
  id: string;
  source: StoreSourceSpec;
  url?: string | null;
  commit?: string | null;
  tag?: string | null;
  reference?: string | null;
  skills: StoreFoundSkill[];
  agents: string[];
  at_unix_ms: number;
};

/** What an update would change (B23). */
export type StoreUpdateDiff = {
  id: string;
  item: string;
  from: StoreVersion;
  to: StoreVersion;
  commit: string;
  summary: string[];
  at_unix_ms: number;
};

/** One server a paste read as (B8, B9). */
export type McpPastedServer = { server: McpServer; given?: string[]; taken?: boolean; agents?: string[] };

export type McpPreview = { id: string; servers: McpPastedServer[]; at_unix_ms: number };

/** Why a store pass could not run at all (`store_pass_refusal`); the sentence stays in the log. */
export type StorePassRefusal = "keys_secret_gone" | "unreadable";

/** A machine's store after a pass or a read (`StoreReport`). */
export type StoreReport = {
  columns: Partial<Record<StoreItemKind, StoreColumn[]>>;
  items: StoreItem[];
  unmanaged: StoreUnmanaged[];
  trash: StoreTrash[];
  previews: StorePreview[];
  diffs: StoreUpdateDiff[];
  mcp_previews?: McpPreview[];
  checked_at_unix_ms?: number | null;
  follows?: boolean;
  refused?: string | null;
  refusal?: StorePassRefusal | null;
  /** The machine's home folder, which the screen spells as `~`. */
  home?: string | null;
  /** The kept pictures of the items' GitHub owners, as data addresses: the screen never loads one from the web. */
  avatars?: Record<string, string>;
};

/** Why a change was refused (`store_refusal_cause`). */
export type StoreRefusalCause = "not_found" | "no_skills" | "no_access" | "unreachable" | "no_git" | "too_large" | "name_taken" | "differs" | "too_many" | "unsupported" | "failed";

/** The operator's change to a machine's store (`StoreChange`), as the screen sends it. */
export type StoreAdoptConfirmation = { kind: "skill"; digest: string } | { kind: "mcp"; server: McpServer };

export type StoreChange =
  | { op: "inspect"; source: StoreSourceSpec }
  | { op: "install"; preview: string; names: string[] }
  | { op: "set"; item: string; column?: string; on: boolean }
  | { op: "delete"; item: string }
  | { op: "restore"; entry: string }
  | { op: "forget"; entry: string }
  | { op: "adopt"; kind: StoreItemKind; name: string; from?: string; confirmed?: StoreAdoptConfirmation }
  | { op: "check_updates" }
  | { op: "preview_update"; item: string }
  | { op: "update"; item: string; commit: string }
  | { op: "read_mcp"; text: string }
  | { op: "add_mcp"; server: McpServer; keys?: Record<string, string>; from?: { preview: string; index: number } }
  | { op: "cancel_mcp"; preview: string }
  | { op: "set_mcp"; item: string; server: McpServer; keys?: Record<string, string> }
  | { op: "receive"; item: unknown };

/** How one change of a pass ended; `made` names what it made for its asker to show (an inspect's preview, a paste's MCP preview, an update preview's diff). */
export type StoreChangeOutcome = { change: StoreChange; refused?: { cause: StoreRefusalCause; reason: string } | null; made?: string | null };

/** What one store request came to (`status.store_answers`), found by its request id. */
export type StoreAnswer = { request_id: string; device_id: string; state: "pending" | "done" | "refused"; outcomes: StoreChangeOutcome[]; refused?: { cause: StoreRefusalCause; reason: string } };

/** An install or update an agent asked for with `hide skill` / `hide mcp`, waiting on the operator's confirm (B32). */
export type StoreAsk = {
  id: string;
  device_id: string;
  /** The asking agent's pane. */
  pane_id: string;
  since_unix_ms: number;
} & (
  | { what: "install"; preview: string; names: string[] }
  | { what: "update"; item: string; diff: string }
  | { what: "add_mcp"; server: McpServer }
  | { what: "set_mcp"; item: string; server: McpServer }
);

/** Whether a machine's profiles could be read (`contracts/snapshot-wire-enums.json`: `profiles_state`). */
export type AgentProfilesState = "listed" | "unsupported" | "unreadable";
/** Where a profile's pieces are (`profile_install`): the agent's own account, one of its own, or a state of removal. */
export type AgentProfileInstall = "default" | "own" | "refused" | "removing" | "remove_failed";

/** One profile as the core lists it (`ProfileSnapshot`): no variable's value. */
export type AgentProfileWire = {
  id: string;
  /** The agent's id. */
  kind: string;
  name: string;
  /** The folder or omp name it runs in; null for the agent's own account. */
  account: string | null;
  program: string | null;
  env_keys: string[];
  version: number;
  /** Null until the kit judged this version. */
  install: AgentProfileInstall | null;
  folder: string | null;
  hook: KitPiece | null;
  skill: KitPiece | null;
  /** Whether its account is signed in (`profile_login`); null where nothing is shown: a program of its own, the agent's default account, no way to look (B10). */
  login?: AgentProfileLogin | null;
  /** Its last start ran in another of the machine's accounts: its program sets a folder of its own (B25). */
  wrapper_folder?: boolean;
  /** A new start may take it now (`ProfileSnapshot::startable`): the core's one judgment, which an automatic preselection follows (D-30). */
  startable: boolean;
};

/** What a node found of a profile account's sign-in (`contracts/snapshot-wire-enums.json`: `profile_login`). */
export type AgentProfileLogin = "signed_in" | "signed_out" | "unknown";

export type MachineAgentProfiles = {
  state: AgentProfilesState;
  version: number;
  profiles: AgentProfileWire[];
  /** Each agent's default profile where it is not the built-in one, by agent id. */
  defaults: Record<string, string>;
};

/** What Settings › Agents' last profile request came to (`status.agent_profile_answer`). */
export type AgentProfileAnswer = {
  request_id: string;
  device_id: string;
  state: "pending" | "done" | "refused";
  code?: string;
  field?: "kind" | "name" | "account" | "program" | "env" | "profile";
  env_key?: string;
  /** The machine's English words, for the log and the CLI; the screen words `reason`. */
  text?: string;
  reason?: "kind_unknown" | "profiles_full" | "name_empty" | "name_long" | "name_control" | "name_builtin" | "name_taken" | "program_long" | "profile_builtin" | "profile_missing" | "profile_removing" | "profile_other_kind" | "node_variable" | "account_home_missing" | "account_unsupported" | "account_needs_folder" | "account_needs_name" | "account_empty" | "account_relative" | "account_is_default" | "account_name" | "account_unprepared" | "env_too_many" | "env_name" | "env_reserved" | "env_repeated" | "env_value" | "other";
  /** The bound a `*_long`, `profiles_full` or `env_too_many` reason crossed. */
  limit?: number;
  /** Agents running with it, and starts holding it with no pane yet (`starting`). */
  in_use?: { pane_id: string; title: string; place: string; asleep: boolean; starting?: boolean }[];
  projects?: string[];
  /** How many of Settings › Mission's candidates name the profile (PRD agent-profiles-phase2 B22). */
  candidates?: number;
  /** Hide AI's Runs on or fallback list names the profile (PRD agent-profiles-phase2 B22). */
  hide_ai?: boolean;
  values?: [string, string][];
  added?: string;
};

/** One pane's rectangle in a remote tab, as fractions of the tab's area (`RemotePaneLayoutFrame`). */
export type RemotePaneFrame = { pane_id: string; x: number; y: number; width: number; height: number };

/** A remote tab's geometry: the device's engine reports rectangles, not the local split tree (`RemotePaneLayoutSnapshot`). */
export type RemotePaneLayout = {
  workspace_id: string;
  tab_id: string;
  focused_pane_id: string;
  zoomed: boolean;
  frames: RemotePaneFrame[];
};

/**
 * What the core projected from one SSH device's engine (`RemoteSessionSnapshot`).
 * Every id is scoped to the target (`remote:<target>:workspace:…`, `…:tab:…`,
 * `…:pane:…`), so a remote id can never name a local pane, and the focus
 * fields are that engine's own.
 */
export type RemoteSession = {
  workspaces: Workspace[];
  agents: AgentRow[];
  active_tab_ids: Record<string, string>;
  focused_workspace_id: string | null;
  focused_checkout_id: string | null;
  focused_tab_id: string | null;
  focused_pane_id: string | null;
  pane_layouts: RemotePaneLayout[];
};

export type RemoteStatus = {
  target_id: string;
  /** `connected`, `not_connected`, `stale`, `disabled`, `socket_missing`, or a failure word. */
  state: string;
  message: string | null;
  /** The last session read from that host; kept while `stale`. */
  session?: RemoteSession | null;
  /** How far the device's helper has confirmed its projects (`device_catalog`). */
  catalog?: DeviceCatalog;
  /** Since when the device has not answered; absent while it is connected (Overview B4). */
  unreachable_since_unix_ms?: number;
};

/**
 * `resolving`: the helper is being asked; `ready`: every directory is
 * confirmed; `unavailable`: the helper cannot be asked now (why is in the log).
 * An unconfirmed directory is listed as its engine workspace alone.
 */
export type DeviceCatalog = {
  state: "resolving" | "ready" | "unavailable";
  refused: { path: string; message: string }[];
};

export type EngineStatus = {
  state?: string;
  message?: string | null;
  expected_protocol?: number | null;
  received_protocol?: number | null;
  received_version?: string | null;
};

/**
 * What this machine's Herdr save offers to import into Hide's own engine, and what the last import came to (PRD
 * engine-bundle-4-herdr-removal D-7, D-8). `import` for a save, read only; `result` when only the last import's
 * left-out workspaces wait to be read. `herdr_running` says a Herdr runs on with the save's conversations open, so an
 * import opens them as shells.
 */
export type HerdrImport = {
  kind: "import" | "result";
  stage: "offered" | "moving" | "failed" | "moved";
  workspaces: number;
  tabs: number;
  agents: number;
  /** Conversations an earlier import left open in their Herdr, which an import resumes now that it is closed (B15). */
  waiting: number;
  herdr_running: boolean;
  failure: "unreadable" | null;
  reason: string | null;
  refused: { label: string; reason: string }[];
  /** The device whose save this is; absent for this machine's (B18). */
  device?: string;
};

export type EnvironmentStatus = {
  key: string;
  required: boolean;
  format: string;
  state: string;
  absent_behavior: string;
  message: string;
};

export type CoreDiagnostic = { kind: string; message: string; occurred_at: number };

export type AiProvider = {
  id: string;
  /** The connected device this row's agent runs on; null or absent is the core's own machine. */
  device_id?: string | null;
  label: string;
  /** The id the logos key the same agent by: the install kit's adapter id (`claude-code`, `codex`, `grok`, `pi`, `antigravity`). */
  agent: string;
  /** `ready`, `needs_login`, `usage_limited`, `not_installed`, `unavailable`, `unsupported`, or `unread`. */
  state: string;
  headline: string;
  /** The provider layer's own reason code (`model_not_offered:<model>`), never prose. */
  message: string | null;
  /** The agent's program was found. */
  installed: boolean;
  /** Runs on and Add agent offer it: installed, signed in, a backend, and a call that cannot change files. */
  selectable: boolean;
  /** When a usage limit ends (unix ms), when the agent said. */
  retry_at_ms: number | null;
  /** Every current provider checks sign-in; false or absent remains readable from older peers. */
  login_checked?: boolean;
  /** The model it is asked for; empty is the CLI's own default. */
  model: string;
  models: string[];
  /** The name the agent shows for a listed model where it differs from the model a start passes (Claude Code's `displayName`); absent with none. */
  model_labels?: Record<string, string>;
  /** The model a session started with a listed model records where it differs (Claude Code's `resolvedModel`: `opus` runs as `claude-opus-5-5`); absent with none and from an older daemon. */
  model_runs?: Record<string, string>;
  /** The list is documented rather than queried, as an older peer may report. */
  models_fixed: boolean;
  /** "CLI default" can be chosen: the agent is asked with no `--model`. */
  cli_default: boolean;
  /** Why the list is empty: a code (`not_asked`, `not_observed`, or the provider's own). */
  models_unavailable_reason: string | null;
  /** The weekly usage the toolbar read for this agent; null when it gave no figure. Absent from an older daemon. */
  weekly?: AiWeekly | null;
  /** The figure is at or past the usage limit, so Hide AI does not ask this agent (the core decides). Absent from an older daemon. */
  past_limit?: boolean;
  /** Each of the machine's profiles of this agent, its list read as that profile runs, in the list's order; absent with none and while no screen reads model lists. */
  profile_models?: AiProfileModels[];
};

/** One profile's model list, read with its own account, variables and wrapper. */
export type AiProfileModels = {
  /** The profile's id. */
  profile: string;
  /** The profile's version the list was read for; a list of another version than the profile's now is not its list. */
  version: number;
  /** Empty when the list could not be read, which `models_unavailable_reason` says; a screen then offers the agent's own list. */
  models: string[];
  model_labels?: Record<string, string>;
  model_runs?: Record<string, string>;
  models_fixed: boolean;
  models_unavailable_reason: string | null;
  /** The profile's sign-in as its agent's row says it (`AiProvider.state`), read with the profile's own account. Absent from a peer that predates profile items. */
  state?: string;
  message?: string | null;
  /** Runs on and Add agent offer the item. */
  selectable?: boolean;
  /** The weekly usage of the profile's own account; null for a profile with no figure of its own. */
  weekly?: AiWeekly | null;
  past_limit?: boolean;
};

/** One agent's weekly usage: a percent and when the week resets (unix ms), when the agent said. */
export type AiWeekly = { used_percent: number; resets_at_ms: number | null };

/** The agents tried, in this order, when Runs on cannot answer. */
export type AiFallback = {
  provider: string;
  /** The profile of the agent it runs as (PRD agent-profiles-phase2 D-07); null or absent is its built-in default. */
  profile?: string | null;
  /** `profile` is one its machine no longer lists (B21): shown as a missing profile, passed over by Hide AI. */
  profile_missing?: boolean;
  /** The connected device it runs on; null or absent is the core's own machine. */
  device?: string | null;
  model: string;
};

/** Why Runs on is not answering, and who answers instead; absent while it answers. */
export type AiRefusal = {
  provider: string;
  /** The profile Runs on runs as; null or absent is its built-in default. */
  profile?: string | null;
  /** `usage_limited`, `past_limit`, `needs_login`, `not_installed`, `unavailable`, `unsupported` or `profile_missing`. */
  reason: string;
  /** When a usage limit or the week ends (unix ms), when the agent said. */
  retry_at_ms: number | null;
  /** The listed agent answering instead; null when none can. */
  using: string | null;
  /** The profile `using` runs as; null or absent is its built-in default. */
  using_profile?: string | null;
  /** With `past_limit`: the agent's weekly percent and the limit it is past. */
  used_percent?: number | null;
  limit?: number | null;
};

/** One concrete Host of `~/.ssh/config`: where `ssh -G` says it leads and the device that already uses it. */
export type SshHost = {
  alias: string;
  /** `user@host:port`; null when it could not be resolved (`problem` says why). */
  address: string | null;
  /** The name of the registered device using this alias or reaching the same address. */
  added_as: string | null;
  problem: "ssh_missing" | "ssh_failed" | "timed_out" | null;
};

/** One WSL distribution of this PC, listed beside the Hosts (PRD wsl-device B4). */
export type WslDistribution = {
  name: string;
  /** The name the device gets when it is added: `WSL Ubuntu` (D-20). */
  device_name: string;
  wsl_version: number;
  /** The distribution `wsl.exe` runs when none is named. */
  default: boolean;
  /** The name of the registered device that already is this distribution. */
  added_as: string | null;
  /** Why it cannot be connected: its first-run setup has not finished (B28), or it runs on WSL 1. */
  problem: "setup_unfinished" | "wsl1" | null;
};

/** What the last read of `~/.hide/agents` left out: each file with one line that starts with its name, and why the folder itself could not be listed. */
export interface AgentDefinitions {
  /** Each file left out, `path` its whole path on the core's machine (absent from a core before mission-164). */
  rejected: { file: string; path?: string; reason: string }[];
  unreadable: string | null;
  /** The operator's copies of built-in agents; absent when there is none. */
  copies?: AgentCopy[];
  /** Settings › Agents' 직접 추가 (mission-164): each agent a definition file adds, in the catalog's order; absent from an older core. */
  added?: AddedAgent[];
  /** Each added agent's picture by its id, a `data:` address; absent when none has one. */
  logos?: Record<string, string>;
  /**
   * The names of the files 빼기 moved aside into `~/.hide/agents/removed`, one per name, the newest first, each with
   * 되돌리기: at most 64, `set_aside_total` counting them all; absent from an older core.
   */
  set_aside?: string[];
  set_aside_total?: number;
}

/**
 * One agent a definition file adds: `file` and `path` name the operator's file (null for one that ships with Hide),
 * `talk` how Hide Bot talks to it, null when its file names no `[acp]`, and `on` its switch, kept in this machine's
 * kit record (always on with no `talk`, which has no switch).
 */
export type AddedAgent = {
  id: string;
  name: string;
  file: string | null;
  path: string | null;
  /**
   * `reason` is a failed test's own words, or the program a `program_missing` names; `cause` why an `untested` one was
   * not run (`bot_off`, `program_missing`, `switched_off`, `no_acp`), absent from a core before it.
   */
  talk: { test: "passed" | "failed" | "pending" | "untested"; reason: string | null; cause?: "bot_off" | "program_missing" | "switched_off" | "no_acp" | null } | null;
  on: boolean;
};

/** A copy (`based_on`) of a built-in agent: its kind, its definition's name and the built-in agent whose runtime it speaks (ADR 0018). */
export type AgentCopy = { id: string; name: string; based_on: string };

/** `idle` before the first `ssh_hosts_list`, `loading` while one runs (the last answer stays), `ready` once it is in. */
export type SshHosts = {
  state: "idle" | "loading" | "ready";
  hosts: SshHost[];
  /** The config names more concrete aliases than are listed. */
  truncated: boolean;
  /** This PC's WSL distributions; none off Windows. Absent from an older daemon. */
  wsl?: WslDistribution[];
  /** The distributions could not be read, which is never "no WSL" (B25). */
  wsl_problem?: "unreadable" | null;
};

export type BackgroundAi = {
  /** Use Hide AI; off, no model is asked anything. Absent from an older daemon, which is on. */
  enabled?: boolean;
  /** Runs on; null when nobody chose and none can be chosen yet. */
  provider: string | null;
  /** The profile of Runs on's agent it runs as (PRD agent-profiles-phase2 D-07); null or absent is its built-in default. */
  profile?: string | null;
  /** `profile` is one its machine no longer lists, or the machine keeps no profiles (B6, B21). */
  profile_missing?: boolean;
  /** The model Runs on is asked for; empty is the CLI's own default. Absent from an older daemon, which keeps it on Runs on's row. */
  model?: string;
  /** The connected device Runs on's agent runs on; null or absent is the core's own machine. */
  device?: string | null;
  chosen: boolean;
  /** The `에이전트 요약` switch; absent from an older daemon, which always summarizes. */
  agent_summary?: boolean;
  /** The share of an agent's week Hide AI may use (Settings › Hide AI › Usage limit); null is No limit. Absent from an older daemon, which has none. */
  usage_limit?: number | null;
  providers: AiProvider[];
  fallback?: AiFallback[];
  refusal?: AiRefusal | null;
  unavailable_reason: string | null;
};

/** Each machine's hook parts are its kit rows (`Device.kit`); this section keeps what only the panes say. */
export type AgentHooks = {
  last_report_failure: string | null;
};

/** The core's one task slot: a worktree creation, an agent start, a purpose write. */
export type TaskOperation = {
  id: number;
  /** The device the task runs on; null is the daemon's own machine. */
  device_id?: string | null;
  kind: string;
  /** `working`, `ready` or `failed`. */
  phase: string;
  repository_root: string | null;
  branch: string | null;
  base_branch: string | null;
  path: string | null;
  pane_id: string | null;
  agent_kind: string | null;
  /** Why the task failed, as a code (`task_operation.*`, `agent_start.*`, `checkout_purpose.*`, a start reason), worded by `coreErrorText` or `startFailure`. */
  failure: string | null;
  /** `starting`, `started`, `failed` or `unknown`; null when no agent was chosen. */
  agent_phase: string | null;
  /** Why the agent did not start: a code (`agent_start.*`, or a session check's), worded by `agentFailure`. */
  agent_reason: string | null;
  /** The pane screen's last line for `agent_start.shell_starting`, quoted as the terminal showed it. */
  agent_line: string | null;
  /** The id the start surface sent (`agent_start_in_checkout.request_id`), so each surface reads only its own answer. */
  request_id?: string | null;
};

/**
 * The core's one repository clone, from Add a project's Clone from URL. The
 * URL is never here (it can carry credentials); `host` is what is shown.
 */
export type RepositoryClone = {
  id: number;
  /** The machine the clone runs on and registers its project on; absent from an older daemon, whose clones ran on the core's machine. */
  device_id?: string;
  host: string;
  /** The folder the clone creates, canonical; the registration carries the same path. */
  path: string;
  /** `cloning`, `cancelling`, then `finished`, `failed` or `cancelled`. */
  phase: string;
  /** Git's own stage, `Receiving objects` and the like. */
  stage: string | null;
  percent: number | null;
  /** Why a `failed` clone failed (`authentication`, `not_found`, `git`, ...), worded by the shell. */
  failure: string | null;
  /** Git's own last `fatal:` line when `failure` is `git`, quoted as what Git said. */
  git_line: string | null;
};

/** One worktree deletion: `checking` before any close, `closing` panes, `removing` on the core's worker, then `finished` or `failed`. */
export type WorktreeRemoval = {
  id: number;
  /** The device the worktree is on; null is the daemon's own machine. */
  device_id?: string | null;
  repository_root: string;
  checkout_path: string;
  branch: string | null;
  delete_branch: boolean;
  force_delete_branch?: boolean;
  discard_changes?: boolean;
  phase: string;
  /** How it ended or why it stopped (`WorktreeRemovalNotice`); `removalNotice.ts` words it. */
  notice: RemovalNotice | null;
};

/**
 * Why the repository's host stopped a removal (`hide_node_link::worktrees::RemovalStop`): `locked` names the branch or
 * folder and Git's lock reason, `changed` the files that changed, `ignored_repositories` their names and
 * `not_moved_back` where the folder was left.
 */
export type RemovalStop = { code: string; name?: string; reason?: string; files?: number; names?: string[]; path?: string };

/**
 * How a worktree removal ended, or why it stopped (`WorktreeRemovalNotice`): `removed` with what became of the branch
 * (`kept`, `deleted`, `remains`), `stopped` by the host, `still_running` programs in the folder, `host_failed` with a
 * `host.*` or `link.*` reason, and the core's own `pane_appeared`, `changed_while_closing`, `close_failed`,
 * `result_unknown` and `worker_unavailable`.
 */
export type RemovalNotice = {
  code: string;
  branch?: "kept" | "deleted" | "remains";
  stop?: RemovalStop;
  panes_closed?: boolean;
  programs?: { name: string; pid: number }[];
  reason?: string | null;
};

/** A card's kind (`contracts/snapshot-wire-enums.json`: `memory_card_kind`). */
export type MemoryCardKind = "rule" | "decision" | "lesson" | "fact" | "preference";

/** Where a card's promotion into the repository stands (`memory_promotion_state`). */
/**
 * `building`: the card's decision is not built yet and another branch builds it; that branch's pull request carries the card in.
 * `unbuilt`: nothing builds it, and `물어볼 것` asks once.
 */
export type MemoryPromotionState = "running" | "pr_open" | "merged" | "failed" | "unconfirmed" | "building" | "unbuilt";

/** What the Memory tab's operator asks for (`memory_action`). */
export type MemoryAction = "enable" | "disable" | "delete" | "forget" | "undo" | "promote" | "dismiss" | "card_right" | "doc_right" | "revive" | "recheck" | "undo_change";

/** Why a history row cannot be taken back (`memory_undo_blocked`). */
export type MemoryUndoBlocked = "later_change" | "merged_card_changed" | "merged_card_gone" | "recheck_finished";

/** One row of a card's change history (`memory_change_kind`, PRD memory-self-improve B34); `id` is what `undo_change` names. */
export type MemoryChange = { id: number; at_unix_ms: number; undone: boolean; undo_blocked: MemoryUndoBlocked | null } & (
  | { kind: "stale" | "archive" | "revive" }
  | { kind: "alias"; aliases: string[] }
  | { kind: "merge"; cards: number[] }
  /** `letters` and `unreadable` are counted once the sources were read again. */
  | { kind: "recheck"; by_agent: boolean; letters: number | null; unreadable: number | null }
);

/** One card of the opened Project, as its two-line row shows it. */
export type MemoryRow = {
  number: number;
  title: string;
  kind: MemoryCardKind;
  /** At most 512 characters, only for cards in an active promotion. */
  body_preview?: string;
  human_source_count: number;
  /** Sessions the card was given to in full. */
  provided_session_count: number;
  /** Times an agent read it with `hide memory show`. */
  pull_count: number;
  updated_at_unix_ms: number;
  /** Waiting to be checked against the repository again; agents are not given it meanwhile (`확인 중`). */
  verifying: boolean;
  /** Neither given nor said for 30 days; still given (`30일 안 씀`). Absent on older daemons. */
  stale?: boolean;
  /** Null for an ordinary card, a dismissed one, or one whose pull request closed unmerged. */
  document_comparison?: MemoryDocument | null;
  promotion: {
    state: MemoryPromotionState;
    /** The durable promotion attempt's start; absent on older daemons. */
    started_at_unix_ms?: number;
    /** The agent putting it in the repository, while it runs, or the one at work on the branch that builds a `building` card; `pane_id` is null once the agent ended. */
    agent: { name: string; pane_id: string | null } | null;
    pr_number: number | null;
    /** Original repository-qualified target; unknown on legacy attempts. */
    pr_url?: string | null;
    /** `pr_url` as its host's unit names it. */
    pr_reference?: ChangeRequestRef | null;
    target_path: string | null;
    /** Why GitHub could not say whether an `unconfirmed` attempt's pull request came, when it said. */
    github_failure: GithubFailureCategory | null;
  } | null;
};

/** What `물어볼 것` asks: a card to promote (with its reasons) or a promotion that ended with no pull request. */
export type MemoryQuestion =
  | { kind: "promote"; number: number; title: string; human_session_count: number; pulled_session_count: number }
  | { kind: "docs_disagree"; number: number; title: string; document: MemoryDocument }
  | { kind: "failed"; number: number; title: string; start_failure: MemoryStartFailure | null }
  /** The card's decision is not built and nothing builds it; `reason` is what the agent placing it saw. */
  | { kind: "unbuilt"; number: number; title: string; reason: string | null };

/**
 * Why a failed promotion's agent never started (`memory_start_failure_code`):
 * `detail` is the line its new pane's shell stopped at, for `shell_starting`.
 */
export type MemoryStartFailure = { code: "shell_starting" | "agent_not_started" | "agent_hook_not_ready" | "card_not_processed" | "other"; detail: string | null };

export type MemoryDocument = {
  authority: "outdated" | "card_newer" | "ask";
  document: string;
  document_at_unix_ms: number | null;
  operator_at_unix_ms: number | null;
  /** The first line of the operator's words behind the comparison; null when the conversation cannot be read. Absent on older daemons. */
  operator_line?: string | null;
  /** The document's current sentence the correction replaces; null until a comparison answer carried the pair. Absent on older daemons. */
  document_sentence?: string | null;
  /** The sentence that replaces `document_sentence`; set and cleared with it. */
  replacement?: string | null;
};
export type MemoryDocumentComparison = MemoryDocument & { document_text: string; operator_text: string; source_session: string | null };

/** The card shown in full (`memory_expand`). */
export type MemoryCard = {
  document_comparison?: MemoryDocumentComparison | null;
  number: number;
  body: string;
  cited_paths: string[];
  sources: { provider_label: string; at_unix_ms: number | null; human: boolean }[];
  /** The text the current one replaced, which Undo brings back. */
  previous: { body: string; changed_at_unix_ms: number } | null;
  /** What Hide changed by itself or on a recheck, newest first. Absent on older daemons. */
  changes?: MemoryChange[];
};

/** One opened Project's Memory (`memory.project`), keyed by the catalog Project a shell opened. */
export type ProjectMemory = {
  workspace_id: string;
  /** Why this Project has no Memory here; null when it has. */
  unavailable: { reason: "unregistered" } | { reason: "unreadable" } | null;
  loading: boolean;
  enabled: boolean;
  capacity_reached: boolean;
  /** Cards forgotten automatically to make room for new ones since the tab last said so. */
  evicted_cards: number;
  /** When the newest of those was forgotten; the tab names it back once it said so. */
  evicted_through_unix_ms: number | null;
  rows: MemoryRow[];
  questions: MemoryQuestion[];
  /** `memory_analysis_state`. */
  analysis: "idle" | "analyzing" | "ai_not_ready" | "checking" | "check_budget_exhausted";
  consent_required: boolean;
  usable_cards: number;
  checking_card: number | null;
  check_resume_at_unix_ms: number | null;
  /** The card just forgotten, offered back with Undo. */
  forgotten: number | null;
  pending_action: MemoryAction | null;
  preparing_hooks?: boolean;
  action_failure?: MemoryAction | null;
  expanded: MemoryCard | null;
  search: { query: string; numbers: number[] } | null;
  /** Cards out of the hooks after 60 quiet days, newest first. Absent on older daemons. */
  archived?: { number: number; title: string; archived_at_unix_ms: number }[];
};

/** The `memory` section: absent until a shell opens a Project's Memory. */
export type MemorySection = { project: ProjectMemory | null };

/** What a suggestion rests on (`contracts/snapshot-wire-enums.json`: `suggestion_signal`). */
export type SuggestionSignal = "failed_tool" | "agent_wait" | "correction" | "label_missed" | "improvement" | "check_failed" | "change_request" | "repeated_request" | "memory_ignored";
/** `suggestion_improvement_kind`: how a turn lost time at an improvement point (D-55). */
export type SuggestionImprovementKind = "no_doc" | "searched_again" | "wrong_guess" | "tool_friction";
/** `suggestion_quantity`: how many suggestions come up a week (PRD hide-ai-suggestions D-09, D-10). */
export type SuggestionQuantity = "few" | "normal" | "many";
/** `suggestion_apply_mode`: whether a new suggestion waits for `문서 고치는 PR 열기` or opens its pull request by itself (D-28). */
export type SuggestionApplyMode = "confirm" | "auto_pr";
/** `suggestion_outcome`: what applying a suggestion makes (D-15, D-50); `local` writes a line of the Hide global instruction (PRD memory-self-improve D-07). */
export type SuggestionOutcome = "pr" | "issue" | "local";
/** `suggestion_local_failure`: why the last press on a global instruction row wrote or took back nothing (PRD memory-self-improve B7-B10, B29). */
export type SuggestionLocalFailure = "no_room" | "too_large" | "unreadable" | "changed" | "edited" | "write_failed" | "evidence_unconfirmed" | "bad_line";
/** `global_instruction_unusable`: why sessions are not given the Hide global instruction (B5). */
export type GlobalInstructionUnusable = "too_large" | "unreadable";
/** `suggestions_status`: the tab's one line (D-44). */
export type SuggestionsStatus = "first_run_pending" | "investigating" | "none_today" | "not_investigated" | "idle" | "off";
/** `suggestion_group`: 고를 것, 반영 중 and the folded 반영됨 (D-07). */
export type SuggestionGroup = "choose" | "applying" | "applied";
/** `suggestion_state`: a row's mark (D-37). */
export type SuggestionState = "new" | "my_turn" | "hide_ai_working" | "watching" | "effective" | "applied";
/** `suggestion_attempt_phase`: where applying a row stands. */
/** `ready`: the agent committed on its branch and the operator decides; `merging`: Hide merges it now (PRD hide-ai-branch-first-apply); `syncing`: Hide moves the base to GitHub's, its own commits kept on a new branch. */
export type SuggestionAttemptPhase = "starting" | "working" | "ready" | "merging" | "syncing" | "pr_open" | "ci_failed" | "failed" | "issue_open" | "merged";

/** What the attempt's agent was asked: commit on the branch, push it as one pull request, or make it again on its base. */
export type SuggestionAttemptPurpose = "branch" | "pr" | "rebase";

/** A ready branch as its row and a branch card tab draw it (B3, B4). */
export type SuggestionBranch = {
  name: string;
  base: string | null;
  /** The attempt's worktree on the Project's machine; none once it is gone. */
  checkout: string | null;
  files: { path: string; added: number; removed: number; binary: boolean }[];
  files_total: number;
  added: number;
  removed: number;
  /** Whether GitHub's base takes a direct push, which offers `{base}에 바로 올리기` while GitHub is connected. */
  push: "allowed" | "pr_only" | "unknown";
  /** How many commits of its own the local base had that GitHub's did not, as the last push found. */
  base_unpushed: number | null;
  /** The branch a sync kept the local base's own commits on. */
  moved_to: string | null;
  /** The files a sync found unsaved where the base is checked out. */
  base_unsaved: string[];
};

export type SuggestionBasis = { signal: SuggestionSignal; tag: string };

/** One piece of evidence a row links; a `gone` one is dimmed and cannot be opened (B10). */
export type SuggestionEvidence = {
  kind: "session" | "pr";
  signal: SuggestionSignal;
  /** An improvement's kind, drawn as a chip (B25). */
  improvement: SuggestionImprovementKind | null;
  agent: string | null;
  session_id: string | null;
  pr_number: number | null;
  url: string | null;
  /** A pull request's `url` as its host's unit names it. */
  reference?: ChangeRequestRef | null;
  at_unix_ms: number;
  gone: boolean;
  /** The operator's words, masked and cut, once the row was opened (PRD memory-self-improve B7). Absent on older daemons. */
  excerpt?: string | null;
  /** They could not be read again (`근거 확인 불가`). */
  unreadable?: boolean;
  /** The Hide Bot thread a session's evidence is, with the item of its words, named by a thread chip in place of the session (PRD bot-thread-analysis D-10, B15). Absent for a session and from an older core. */
  thread?: ThreadSource;
  /** How an ignored memory had been given to that session, in its start list or in full (memory-self-improve B15). */
  given?: "index" | "body" | null;
};

/** A global instruction row's own state (PRD memory-self-improve B6-B11). */
export type SuggestionLocal = {
  /** The line the press writes, or wrote. */
  line: string;
  /** The token `apply` sends back, naming this line in this file, so another line or a file changed since is refused with a new one; null when the line cannot be written now (`failure` says why) or is already there. */
  preview: string | null;
  /** The file already has the line, by an earlier fix or by hand. */
  present: boolean;
  applied_at_unix_ms: number | null;
  /** Said again in a session that was given it, so offered again (B11). */
  recurred: boolean;
  failure: SuggestionLocalFailure | null;
};

export type SuggestionPlan = { title: string; path: string; new_file: boolean; draft: string };

export type SuggestionMemory = { body: string | null; human_sessions: number; pulled_sessions: number };

/** One row of the 제안 tab, in the core's drawing order; `id` (`s12`, `m72`) names it in every `suggestion_action`. */
export type SuggestionRow = {
  id: string;
  /** A notebook line, or a Memory card's way into the documents (D-02). */
  source: "notebook" | "memory";
  group: SuggestionGroup;
  state: SuggestionState;
  /** 불편, in a person's words. */
  discomfort: string | null;
  /** 놓친 것, one sentence. */
  cause: string | null;
  /** 고칠 것 in one text: an issue's, and a document fix written before fixes carried a plan. */
  fix: string | null;
  /** A document fix as the row shows it before the press: the result, the file (a new one when the repository has none) and the words it writes. Absent on older daemons. */
  plan?: SuggestionPlan | null;
  /** A Memory card offered for the documents: its text and how much the operator leaned on it. Absent on older daemons. */
  memory?: SuggestionMemory | null;
  outcome: SuggestionOutcome;
  basis: SuggestionBasis | null;
  /** Hide applied it by itself (`자동`, D-29). */
  auto: boolean;
  /** `suggestion_hold`: why a new suggestion waits instead of being applied. */
  hold: "github_needed" | "auto_pr_unreviewed" | null;
  /** The problem came back after its fix merged (`문서로는 안 됐어요`); level 1 is a script or a check, 2 a hook. */
  escalated: { level: number; previous_pr_url: string | null; previous_pr_reference?: ChangeRequestRef | null } | null;
  /** It rose again after a skip because new evidence piled up as much as before (`넘어갔지만 다시 생겼어요`, D-43). */
  returned_after_skip: boolean;
  evidence: SuggestionEvidence[];
  attempt: {
    phase: SuggestionAttemptPhase;
    started_at_unix_ms: number;
    pr_number: number | null;
    url: string | null;
    /** `url` as its host's unit names it, when it is a pull request's. */
    reference?: ChangeRequestRef | null;
    /** The applying agent's pane while it lives, as the agent lists name it. Absent on older daemons. */
    agent_pane?: string | null;
    /** Why a failed attempt failed, as a code; on a ready branch, why the last merge did not happen. */
    failure: string | null;
    /** The branch while it waits for the operator's decision. Absent on older daemons. */
    branch?: SuggestionBranch | null;
    purpose?: SuggestionAttemptPurpose;
  } | null;
  watch: { sessions_seen: number; sessions_needed: number } | null;
  /** A global instruction line's state; null for other rows. Absent on older daemons. */
  local?: SuggestionLocal | null;
  /** The row's evidence was opened and none of its words could be read, so it cannot be applied (B7). */
  evidence_unconfirmed?: boolean;
  /** The Memory cards a promotion batch's row carries (`정정 N개 문서에 반영`); empty for a notebook line. */
  memory_cards?: number[];
};

export type SuggestionSignalSetting = { signal: SuggestionSignal; enabled: boolean; unavailable: "no_github" | "memory_off" | "analysis_off" | null };

/** The ⚙ sheet's 제안 group (D-26). */
export type SuggestionSettings = {
  suggestions_enabled: boolean;
  quantity: SuggestionQuantity;
  apply_mode: SuggestionApplyMode;
  signals: SuggestionSignalSetting[];
  /** Lines skipped with `넘어가기`, which ⚙ restores (D-43); `may_return` while one rise is still left to it. */
  dismissed: { id: string; discomfort: string | null; basis: SuggestionBasis | null; may_return: boolean }[];
};

/** One Project's 제안 tab (`suggestions.project`), opened by the same `memory_open` as its Memory tab. */
export type ProjectSuggestions = {
  workspace_id: string;
  loading: boolean;
  unavailable: "unregistered" | "unreadable" | null;
  /** The tool head's switch for the whole of Hide AI in this Project (B3). */
  enabled: boolean;
  /** The one-time `내 구독 사용량을 씀` line was shown (B3). */
  intro_seen: boolean;
  status: SuggestionsStatus;
  /** `suggestions_ai` (B19). */
  ai: "ready" | "not_ready";
  /** `suggestions_github` (D-41). */
  github: "connected" | "missing";
  settings: SuggestionSettings;
  rows: SuggestionRow[];
  /** The 제안 tab's number and the rail's, which adds the Memory tab's own; both 0 while the head switch is off (D-01). */
  counts: { suggestions: number; rail: number };
  /** The Hide global instruction's file and why sessions are not given it (PRD memory-self-improve B5); absent before the worker read it. */
  global?: { path: string; unusable: GlobalInstructionUnusable | null } | null;
};

/**
 * An agent Desk talks to over ACP, by its kind name (PRD Desk 1차, D-79): one of the catalog's (`contracts/snapshot-wire-enums.json`
 * `desk_agent`) or the id of a definition file that names `[acp]`. Any other kind a store or a later build names arrives as written,
 * and is an agent only while `desk.agents` lists it.
 */
export type DeskAgentId = string;
/** `desk_agent_state`; `off` is a chosen agent Settings › Agents has since switched off. */
export type DeskAgentState = "checking" | "ready" | "not_fetched" | "preparing" | "install_failed" | "node_missing" | "cli_missing" | "off";
/** `desk_answered`: what a Hide Bot thread's agent did in a session's prompt: typed words, picked with Enter, or refused with Esc or Ctrl-C; which choice it picked is never named. */
export type DeskAnswered = "typed" | "chose" | "refused";
/** `desk_approval_state`: how a card was answered; `chosen` on the card says which kind of the agent's options was pressed. */
export type DeskApprovalState = "waiting" | "allowed" | "rejected" | "closed";
/** `desk_option_kind`: the kind ACP gives one of the agent's own options. */
export type DeskOptionKind = "allow_once" | "allow_always" | "reject_once" | "reject_always" | "other";
/** One of the agent's own answers to a request, in the agent's order: `desk_approval` sends its `id` back. */
export type DeskOption = { id: string; kind: DeskOptionKind; name: string };
/** A message sent while a reply was being written, waiting for the turn before it whole: its words, chips and files (`attachments`, absent when it has none); `desk_queued_remove` takes it out, and none is in `items` until its turn starts. */
/** `once`: it goes ahead of its stopped line alone (a reply to a stopped thread, or `보내기`); absent otherwise. */
export type DeskQueuedMessage = { id: number; text: string; at_ms: number; mentions: DeskMention[]; attachments?: DeskAttachment[]; once?: boolean; /** Absent for the operator without a source. */ author?: DeskThreadOpener; /** Spoken in talk mode; absent when typed and from an older core. */ spoken?: boolean; /** `지금 전달` gives it to the turn that runs (with-hide/hide issue 4185); absent when it cannot, its agent taking none mid-turn, and from an older core. */ deliverable?: boolean; /** On its way to the running turn; absent otherwise. */ delivering?: boolean; /** Why it did not go: `uncertain`, no one can say whether the running turn took it, so the line stopped at it; absent otherwise. */ failure?: InputQueueFailure };
/** `command_left_out`: the message starts with a command Desk keeps from this agent (its definition's `[desk] left_out`), so it was not sent; `restart_in_room`: in a bot's conversation it starts with a command that starts the agent's session over (`[desk] restart`), so it was not sent and the room starts over with `새 주제로 시작` (mission-163); `switch_failed`: the agent picked for the thread could not open, so it stays on its own agent, held, `agent` naming the one that failed. */
export type DeskNotice = "preparing" | "host_stopped" | "resume_failed" | "login_needed" | "profile_login_needed" | "install_failed" | "turn_failed" | "attachments_gone" | "command_left_out" | "restart_in_room" | "switch_failed" | "history_gap" | "guest_joined" | "guest_left" | "seats_full" | "bot_refused";
export type DeskLocation = "desk" | "worktree" | "checkout";
/**
 * A model or an effort a session offers; for a model, the one a session started with it records where that is not its id
 * (`runs`, Claude Code's `opus` runs as `claude-opus-5-5`, from this machine's model list), absent with none and from an
 * older core.
 */
export type DeskChoice = { id: string; label: string; runs?: string };
export type DeskMention = { kind: "session" | "project" | "thread"; id: string; name: string };
/** A session a conversation line names, drawn as a chip with its row's mark now (`null` once it has no row or the line is past the newest 64). */
export type DeskSessionChip = { pane_id: string; name: string; agent_kind: string | null; mark: RowMark | null };
/** A mission a reply names as `@mission(<id> <title>)`, read by the core: its id and the title the reply wrote. */
export type DeskMissionMention = { id: string; title: string };

/** An automation a reply names as `@automation(<id> <name>)` (PRD bot-automation B7), read by the core: its id and the name the reply wrote. */
export type DeskAutomationMention = { id: string; name: string };

export type DeskAgent = {
  id: DeskAgentId;
  label: string;
  state: DeskAgentState;
  /** What the state names: the Node version found, the install's last line, the missing CLI. */
  detail: string | null;
  /** The sign-in Settings › Agents reads for this agent (D-81): `null` while it is unread. */
  signed_in: boolean | null;
  /** The agent's own sign-in command, for the `login_needed` notice. */
  login_command: string;
  /** What the agent's last session offered; empty until one opened. */
  models: DeskChoice[];
  efforts: DeskChoice[];
  /** Its profiles on this machine besides its built-in one, in the machine's order, each with why a bot cannot take it (mission-132); absent from a core before them. */
  profiles?: DeskAgentProfile[];
};

/** Why a bot's session cannot open in a profile (`desk_profile_refusal`): gone from this machine, being removed, its account signed out, or a program of its own the agent's bot process has no place for. */
export type DeskProfileRefusal = "gone" | "removing" | "signed_out" | "program";

/** One profile of a Desk agent as a bot's box lists it (mission-132). */
export type DeskAgentProfile = { id: string; name: string; refused: DeskProfileRefusal | null; /** A message in it waits for its sign-in (the core's `desk_login_blocked`); absent while none does. */ login_blocked?: boolean };

/** A file the operator sent to Desk's agent with a message (PRD desk-2-ui B41). */
export type DeskAttachment = { name: string; bytes: number; path: string };

/** How a bot's stopped reply ended (`contracts/snapshot-wire-enums.json`: `session_end`) and how long its turn worked. */
export type DeskReplyEnd = { reason: "interrupted" | "error" | "limit" | "exited"; worked_ms: number };

/** One line of the Desk conversation. A message's text holds a mention as `@session(<id> <name>)` or `@project(<path> <name>)`. */
export type DeskItem =
  /** `attachments` are the files sent with it, each staged at `path` on the core's machine; absent when none. */
  | { kind: "user"; id: number; text: string; at_ms: number; mentions: DeskMention[]; attachments?: DeskAttachment[]; /** Absent for the operator without a source. */ author?: DeskThreadOpener; /** Spoken in talk mode and sent as the operator stopped: drawn with 🎤 (docs/ui-behavior/voice-input.md, Talk mode); absent when typed and from an older core. */ spoken?: boolean; /** A bot's call: the bot it woke and its place in the talk (`@로 깨움 · n`, PRD bot-to-bot-talk); absent on every other message and from an older core. */ call?: DeskCall }
  /**
   * `thought_ms` is how long the agent thought before its first words (`생각 1분 40초` on the turn's first gray line);
   * `lines` what it did besides its words, in order, each at its place in `text`, absent on a reply kept before them;
   * `lines_cut` how many of its oldest lines a cap dropped; `compactions` where its agent compacted, beside the lines
   * (`DeskCompaction`), absent when none; `mentions` are the sessions its text names as
   * `@session(<pane> <name>)`; `end` why a `stopped` reply ended short and how long it worked, the turn's end line,
   * absent on one that finished, failed (its notice says it), was cut at a size cap, or was kept before it.
   */
  | { kind: "reply"; id: number; agent: DeskAgentId; text: string; at_ms: number; state: "done" | "stopped"; thought_ms: number | null; end?: DeskReplyEnd; lines?: DeskTurnLine[]; lines_cut?: number; compactions?: DeskCompaction[]; mentions: DeskSessionChip[]; missions: DeskMissionMention[]; automations?: DeskAutomationMention[]; /** Automation drafts the agent put on the reply (`hide automation draft`, round-3 카드); absent from a core before them. */ automation_drafts?: AutomationDraftCard[]; /** The bot automations' threads whose run results this reply of the main bot tells (round-3 decision 13), each drawn as its thread line under it; absent on any other reply and from a core before them. */ automation_threads?: number[]; /** The bot automations its agent changed in its turn (round-3 정한 것 3), whose cards stand under it as they are now; absent on any other reply and from a core before them. */ changed_automations?: string[]; /** The bot that wrote it when it is not the thread's seat bot: a guest's reply placed in the thread (PRD bot-to-bot-talk); absent for the thread's own (`lead`, else `bot`) and from an older core. */ bot?: string }
  | { kind: "model"; id: number; model: string | null; effort: string | null }
  /** The room's new topic began here (`새 주제로 시작`, mission-163): the divider, and the boundary nothing before it is carried past. */
  | { kind: "topic"; id: number; at_ms: number }
  /** The thread's profile changed: its next turn opens a new session in that profile's account, carrying the conversation; `name` is null for the built-in one (mission-132). */
  | { kind: "profile"; id: number; name: string | null; agent?: DeskAgentId }
  /**
   * A request the agent made that waits for the operator (D-92): `options`
   * are the agent's own answers in its order, `chosen` the kind of the one
   * pressed (null on a card kept from before it was sent), and `refusal` the
   * line the operator sent with 거절.
   */
  | { kind: "approval"; id: number; card: DeskCardKind; command: string; folder: string | null; reason: string | null; options: DeskOption[]; state: DeskApprovalState; chosen: DeskOptionKind | null; /** The agent's own name for the option pressed; absent where `chosen` is null and from an older core. */ answer?: string; refusal: string | null; /** The command lines the line would have Hide run in `folder`, each whole (a `hide wait run`, a plan's run waits, mission-151); absent when none and from an older core. */ runs?: string[]; /** The command lines the plan the line reads would have Hide run in the mission's checkout, each whole; absent when none and from an older core. */ plan_runs?: string[]; /** The bot of another device whose agent asks (`DeskDeviceBot.id`): the command runs there and the answer (`desk_approval`, as any card's) applies there; absent for this machine's bots and from an older core. */ bot?: string }
  /** `detail` is the install's last line, the sign-in command for `login_needed`, or the agent's own reason for `turn_failed` when it gave one. */
  | { kind: "notice"; id: number; notice: DeskNotice; agent: DeskAgentId | null; detail: string | null; /** On `bot_refused`, the bot of another device the message never reached (`DeskDeviceBot.id`), `detail` its code (`desk_bot_unknown`, `desk_off`, `agent_not_ready`, `machine_not_permitted`, `update_needed`); absent on every other and from an older core. */ bot?: string; /** On a `turn_failed` whose agent said its account has no usage left; absent on every other and from an older core. */ limit?: DeskLimit }
  /** A letter Desk sent a running session (B16): handed work when `letter_kind` is `request`; no state, no place. `line` is its first line and `body` the whole letter (cut at 4 KiB; absent on one kept before it was); `read` once its runtime took it in; `mark` is the recipient row's now, for its chip. */
  | { kind: "handed"; id: number; thread?: number; agent_id: string; pane_id: string; name: string; project: string | null; letter_kind: string; line: string; body?: string; letter_id: string | null; read: boolean; agent_kind: string | null; mark: RowMark | null }
  /** A letter a session the thread started sent the thread, its parent (PRD Hide Bot 2 B16): the sender's line, not the operator's post; `body` the whole letter, absent when it is its first line. */
  | { kind: "letter"; id: number; thread?: number; agent_id: string; pane_id: string; name: string; letter_kind: string; line: string; body?: string; letter_id: string; at_ms: number; agent_kind: string | null; mark: RowMark | null }
  /**
   * Hide's line for a session the thread started that ended its turn without a report, a question or a block to the
   * thread (operator decision 2026-12-03): `end` is how (`contracts/snapshot-wire-enums.json`: `session_end`; `done`,
   * or stopped: `interrupted`, `error`, `limit`, and `exited` when its program ended mid-turn), `turn` when the turn that ended began, `at_ms` when it ended.
   */
  | { kind: "session_end"; id: number; agent_id: string; pane_id: string; name: string; end: "done" | "interrupted" | "error" | "limit" | "exited"; turn: number; at_ms: number }
  /**
   * The thread's agent answered a prompt of one of its sessions in that session's pane (B17): `sent` the text and then
   * each key by its name, what a reader older than `answer` draws; `answer` what the send did and `words` the text it
   * typed. A line kept before 2026-12-04 has only `sent` (`answeredLine`).
   */
  | { kind: "answered"; id: number; agent_id: string | null; pane_id: string; name: string; sent: string; answer?: DeskAnswered; words?: string; at_ms: number }
  /**
   * The thread's agent asks the operator (`hide thread ask`, B18, B46): `choices` in its order, `session` the session it
   * is about when it named one; `answer` once the operator answered, `choice` the one pressed by its place, null for
   * their own words.
   */
  | { kind: "ask"; id: number; question: string; choices: string[]; session: DeskAskSession | null; at_ms: number; answer: DeskAskAnswer | null; replaced?: boolean; /** Hide's own question for using the screen: the desktop host's request its mini binds to (mission-156 takeover); absent for the agent's own. */ screen?: string; /** The bot that asks when it is not the thread's lead, or whose work Hide asks about: this machine's by its id, another device's by its `DeskDeviceBot.id`; absent for the lead's own, and from an older core for any of this machine's. */ bot?: string; /** Hide's own question about work that went when that bot's device stopped: `choices` holds the two answers (go on, stop), answered as any question's (`send` with `ask`, `way` `choice`). */ lost?: DeskLostWork }
  /**
   * The operator answered a question of a mission the thread records (mission-149), written by the core where it was
   * given: `question` the decision's own words (cut at 512 bytes), `answer` as the mission took it, `option` the one
   * pressed from 1 (absent for words of their own), `key` the question's key, under which the mission's own answer says
   * where it is, and `node` the plan node it is about, when it names one. It starts no turn and makes nothing unread.
   */
  | { kind: "mission_answer"; id: number; mission: string; question: string; answer: string; option?: number; key: number; node?: string; at_ms: number }
  /** Desk started or queued a job; its card is `jobs`' entry `job_id`. */
  | { kind: "job"; id: number; job_id: string };

/** The session a bot's ask is about. */
/** The session a bot's ask is about; `agent_id` is null while that session is still being started. */
export type DeskAskSession = { agent_id: string | null; pane_id: string; name: string };
/** The operator's answer to a bot's ask. */
export type DeskAskAnswer = { choice: number | null; text: string; at_ms: number; message: number; /** Absent for the operator without a source. */ author?: DeskThreadOpener };

/** `contracts/snapshot-wire-enums.json` `desk_job_state`: where a job stands for Desk; what its agent does is `DeskJobActivity`. */
/** What an approval card asks to do. */
export type DeskCardKind = "command" | "edit" | "read" | "other";

export type DeskJobState = "queued" | "starting" | "open" | "ended" | "failed" | "cancelled" | "closed" | "moved_out" | "archived";
/** `desk_job_activity`: what a job's agent does, read from its session's sidebar row (`row.state`), whatever its place. */
export type DeskJobActivity = "working" | "asking" | "done" | "sleeping";
/** `desk_ask_kind`: the verb an asking job's line starts with. */
export type DeskAskKind = "question" | "approval" | "decision" | "plan_review" | "blocked";
/**
 * One thing Desk's agent did in a turn besides its words (mockup v3 section 8), at `at`, the UTF-8 bytes of the reply's
 * text written before it: a tool call as a session's thread keeps it (an ACP `tool_call` update, its updates merged), a
 * thought, or the conversation's item `id` that came while the turn ran (a session it started, a letter, a card).
 */
export type DeskTurnLine =
  | { kind: "tool"; at: number; call: ThreadUpdate }
  | { kind: "thought"; at: number; text: string }
  | { kind: "item"; at: number; id: number };
/** `desk_job_reason`. */
export type DeskJobReason = "spawn_failed" | "device_disconnected";
/** `desk_job_failure`: why a start failed, grouped by what the operator can do (`desk.jobFailure.*`). */
export type DeskJobFailure = "device_unavailable" | "agent_not_installed" | "agent_hook_not_ready" | "branch_in_use" | "project_unavailable" | "already_started" | "busy" | "not_started" | "invalid_request" | "other";
/** `desk_output_kind`. */
export type DeskOutputKind = "image" | "page" | "doc" | "pr";
/**
 * A job's result; `pr_state` is a pull request's one state, its PR mark's.
 * A View's file is read from `path` under `checkout` on `device_id`, so the
 * lane shows it without a View of its own (B31); a page and a pull request
 * carry `url`.
 */
export type DeskOutput = { id: string; kind: DeskOutputKind; label: string; thumb: string | null; seen: boolean; pr_state: PrState | null; device_id: string | null; checkout: string | null; path: string | null; url: string | null };
/**
 * A thread, or 개요, folded (`▯|`) or not. `session` and `from` are an older window's session beside the room, which this
 * window reads past and sends as null since a session opens at the left (operator decision 2026-12-09, thread #66).
 */
/** A bot room's right side as the core keeps it: the thread open in 스레드, the tab in front (absent for 개요) and the panel's fold. */
export type DeskBotSide = { thread?: number; session?: string; from?: number; tab?: "overview" | "threads" | "files" | "automations"; glance_folded?: boolean; /** `확인할 것` over its room's main box is folded to its head. */ checks_folded?: boolean };
/** The widths of Desk's two panels and a thread's list column as the operator last dragged them, in CSS pixels; null until dragged (PRD desk-2-ui B22, B23). */
export type DeskLane = {
  view_width: number | null;
  session_width: number | null;
  /** A thread's list column's width, kept while it is folded to its rail; null (or absent from an older core) until dragged. */
  list_width?: number | null;
  /** The thread's list column folded to its icon rail; absent while unfolded. */
  list_folded?: boolean;
  /**
   * Each bot room's right side, by bot id; a bot with none shows 개요, unfolded. The core still keeps 한눈에's tab and
   * group folds, which no screen reads since 개요 (PRD Hide Bot 2 D-47).
   */
  bot_sides?: Record<string, DeskBotSide>;
  /** Each bot room's project filter, by bot id (B11); a bot with none shows every project. */
  bot_filters?: Record<string, DeskBotFilter>;
  /** Where each bot room's 스레드 tab takes its threads from (mission-168 T1, `거르기 › 어디서 연 스레드`), by bot id; a bot with none lists every one. */
  bot_opened?: Record<string, DeskThreadsOpened>;
};
/** The mission a Conductor job runs, as its `미션 k/n` chip (B34). */
/** What of an open mission waits on the operator, as every mission chip marks it: its decision, or a node raised to the operator (a stall among them). */
export type MissionTurn = "decision" | "attention";

export type DeskMission = { id: string; title: string; status: MissionStatus; done: number; total: number; turn: MissionTurn | null; delay: string | null; delay_until_unix_ms?: number | null };
/** One session Desk started or queued; `id` is the spawn's intent, `pane_id` its thread's key. */
export type DeskJob = {
  id: string;
  /** The Hide Bot thread that started it (D-28), none for a session no thread holds. */
  thread?: number | null;
  /** That thread's bot (PRD Hide Bot 2 B21, B50). */
  bot?: string | null;
  agent_id: string | null;
  pane_id: string | null;
  title: string;
  agent_kind: string;
  project: { workspace_id: string | null; label: string };
  location: { kind: "checkout" | "worktree"; label: string };
  state: DeskJobState;
  /** What its agent does, from its session's sidebar row; null while it has none. */
  activity: DeskJobActivity | null;
  queue_position: number | null;
  now: string | null;
  plan: { done: number; total: number } | null;
  question: string | null;
  /** What stopped it on a screen only a person ends, while `asking` (`AskSubject` `screen`), worded in place of `question`; absent otherwise and from an older core. */
  subject?: AskSubject | null;
  summary: string | null;
  pull_requests: { number: number; state: PrState }[];
  /** Newest opened first, at most 32; `outputs_more` says older ones were left out (B27). */
  outputs: DeskOutput[];
  outputs_more?: boolean;
  joined: boolean;
  reason: DeskJobReason | null;
  /** Why a failed start failed. */
  failure: DeskJobFailure | null;
  ask: DeskAskKind | null;
  /** The sidebar row's mark, drawn with `StatusMark`; `mark_read` dims it as a read ask. */
  mark: RowMark | null;
  mark_read: boolean;
  machine: string | null;
  disconnected: boolean;
  changed_at_unix_ms: number;
  read: boolean;
  mission: DeskMission | null;
  /** The panes of a Conductor's workers. */
  workers: string[];
};

/** One of the agent's own commands (ACP slash commands): `name` as the operator types it to run it (`/compact`, or Codex's `$skill` as the agent names it); `hint` is what follows it. */
export type DeskCommand = { name: string; description: string; hint?: string };

/**
 * Why one of Desk's agents has no command list yet: Hide is reading it (or will once the agent is in place), the agent
 * wants its sign-in, it is not installed on this computer, it is switched off in Settings › Agents (Hide starts it for
 * nothing), it sent none, the read failed (why is in the log), or Desk is off.
 */
export type DeskCommandsUnread = "reading" | "sign_in" | "not_installed" | "agent_off" | "no_list" | "failed" | "desk_off";

/**
 * The `desk_commands` section, the `/` menus: each agent's commands as it
 * last listed them, read by Hide ahead of the operator or sent by its Desk
 * session, saved across a restart, with what Desk keeps from the agent already
 * gone. Desk's composer reads its selected agent's, and a session's input its
 * session's agent's. An agent is absent from `lists` until it has ever sent
 * one, with why in `unread`, and its list empty while its open session has
 * sent none.
 */
export type DeskCommands = { lists: Partial<Record<DeskAgentId, DeskCommand[]>>; unread: Partial<Record<DeskAgentId, DeskCommandsUnread>> };

/**
 * The `desk_mentions` section, the `@` menu: recent sessions, then projects with their running sessions' panes.
 * A session's `parent` is the pane it was spawned from, always one listed too (D-84); `project` and `branch` are its second line's.
 */
export type DeskMentions = {
  sessions: { id: string; name: string; agent_kind: string; mark: RowMark; detail: string | null; parent: string | null; project: string; branch: string | null; last_prompt_at_unix_ms: number | null }[];
  projects: { id: string; name: string; sessions: string[] }[];
  /**
   * Each bot's newest threads, at most 200 a bot, newest first, with their bot (D-14, PRD Hide Bot 2 B15).
   * The menu matches `title` and `text`, its first post (PRD bot-thread-analysis B4); `bot` and `text` are absent from a core before them.
   */
  threads?: (Omit<DeskMentionThread, "bot" | "text" | "state"> & { bot?: string; text?: string; state: DeskThreadState })[];
};

/** Bot invitations and joined connections on this computer. Older snapshots can also contain retired modes. */
export type { AccessConnection, AccessInvite, AccessMode, AccessSnapshot as AccessSection } from "./generated/hided-ws";

/** Dictation (`contracts/hided-ws.schema.json` `voice`): a window streams its microphone to its own machine's daemon and reads the text back phrase by phrase. Its frames go to the window that dictates, never into the snapshot. */
export type { VoiceAudioHeader, VoiceError, VoiceFinal, VoiceModel, VoicePhrase, VoiceSession, VoiceStart, VoiceUtteranceEnd } from "./generated/hided-ws";

/** A day of the week as a schedule names it (`contracts/snapshot-wire-enums.json` `automation_weekday`). */
export type AutomationWeekday = "sun" | "mon" | "tue" | "wed" | "thu" | "fri" | "sat";

/**
 * When an automation runs (PRD automations D-06, B6): one of the form's
 * choices or a five-field cron line, `HH:MM` in the zone of the machine that
 * runs it. The core reads a cron line that equals a choice as that choice
 * (`reads_as`); the screen only words it.
 */
export type AutomationSchedule =
  | { kind: "daily"; time: string }
  | { kind: "weekdays"; time: string }
  | { kind: "weekly"; days: AutomationWeekday[]; time: string }
  | { kind: "every_minutes"; minutes: number }
  | { kind: "every_hours"; hours: number; time: string }
  | { kind: "cron"; expr: string }
  /** Once, at `date` (`YYYY-MM-DD`) and `time` on the machine's wall clock (mission-104): it runs one time and is then done. */
  | { kind: "once"; date: string; time: string }
  /**
   * A bot automation's wait (mission-169): no time, but a pull request merged, its CI ended, a branch in its default branch,
   * a mission or node done, or a check command exiting 0, which wakes its thread; once unless `repeat` (CI or a command).
   */
  | { kind: "wait"; target: MissionWaitTarget; repeat?: boolean };

/** When a bot automation's wait last woke its thread, and how the wait ended (`wait_outcome`); a CI end names its head. */
export type AutomationWoke = { at_unix_ms: number; outcome: string; checks?: string[]; head?: string };

/** The agent, profile, model and effort every run starts with (D-07), as the agent start names them. */
export type AutomationAgent = { kind: string; profile?: string; model?: string; effort?: string };

/** Why an automation does not run on schedule (`automation_pause_reason`): only `operator` is quiet; the rest are its own Needs You line (D-12). */
export type AutomationPauseReason = "operator" | "login_expired" | "folder_missing" | "agent_missing" | "folder_detached" | "machine_changed" | "folder_in_repository" | "bot_deleted" | "thread_deleted" | "unchecked";

/** Where a bot automation's finding goes (`automation_notify`, round-3 decision 6): the main bot says it, it stays in its thread, or each run calls the operator; absent reads `found`. */
export type AutomationNotify = "found" | "collect" | "call";

/** How a bot automation's run ended as its agent reported it (`automation_outcome`, round-3 decision 4); a run that reported nothing counts as `found`. */
export type AutomationOutcome = "found" | "nothing" | "unchecked" | "done";

/** When a bot automation ends by itself: through a day (`YYYY-MM-DD`), or once a run reports `done`, with the condition as the bot wrote it; absent runs until it is turned off. */
export type AutomationUntil = { date: string } | { done: string };

/** How a bot automation's runs check what they look at, as the operator reads it: the card's 확인 line and its steps under 자세히. */
/** How a bot automation's run checks (`--method`, `--method-step`), and when a run reports it could not check (`--method-miss`, round-3 카드 `못 봄` rule). */
export type AutomationMethod = { line: string; steps?: string[]; miss?: string };

/** What a bot automation's runs reported so far (round-3 decision 12): the last report (마지막 확인), the quiet runs since one last found something, when that was, and the runs in a row that could not check. */
export type AutomationOutcomes = {
  last?: { at_unix_ms: number; outcome: AutomationOutcome; note?: string };
  quiet?: number;
  found_at_unix_ms?: number;
  unchecked?: number;
};

/** The question a bot automation's thread puts to the operator, whole: the bottom of the bot's conversation shows it, and its buttons answer the thread's one question (`item`, absent for a reply Hide AI read as one, which any reply answers); `call` is the automation's own call, whose two answers wake no agent. */
/** `id` names it for `×` and `답하기` (`desk:<thread>:<item>`); absent for Hide's own question for using the screen and from an older core, whose card offers neither. */
export type AutomationQuestion = { id?: string; item?: number; question: string; choices?: string[]; at_ms: number; call?: boolean };

/** The bot's reply that holds an automation's card, and the draft there it was registered from (round-3 decision 13). */
export type AutomationOrigin = { thread: number; item: number; draft?: number };

/**
 * A bot automation's draft on a reply (round-3 카드): every line of the card, `schedule` absent while 언제 is the blank the
 * operator fills. Registering it is one `automation_call` `add` with these fields, the filled schedule, `run_now` for
 * `등록하고 지금 한 번 해보기`, and `card: {thread, item, draft}`; the automation whose `origin` equals that card is it, registered.
 */
export type AutomationDraftCard = {
  name: string;
  task: string;
  bot: AutomationBot;
  schedule?: AutomationSchedule;
  notify?: AutomationNotify;
  until?: AutomationUntil;
  method?: AutomationMethod;
};

/** The thread a bot automation wakes, its state now and the question it puts to the operator (round-3). */
export type AutomationThread = { number: number; bot: string; state: DeskThreadState | null; ask?: AutomationQuestion };

/** A run's mark on its message in a bot automation's thread: the run, and how it ended as its agent reported it; no `outcome` once a reply follows is a run that ended without reporting, which counts as found. */
export type AutomationRunMark = { number: number; outcome?: AutomationOutcome; note?: string };

/**
 * A bot automation's bot and its own picks (PRD bot-automation B1, D-04, D-15): the agent, model and effort its posts take,
 * absent to follow the bot's settings, and a registered project's folder (the core also takes its id, and shows the id it
 * keeps once no project has it), absent to follow the bot's default project.
 */
export type AutomationBot = { id: string; agent?: { agent: DeskAgentId | null; model: string | null; effort: string | null; /** The agent's profile by id, absent for its built-in one (mission-132). */ profile?: string | null }; project?: string };

/** A bot automation's run's thread and its state now (PRD bot-automation B13); `state` null once the thread is gone. */
/** A bot run's post: its thread, the bot whose room holds it (the run's own, whatever the automation writes to since), and its state now. */
export type AutomationRunThread = { number: number; bot: string; state: DeskThreadState | null; /** The run's own message in the thread, which a press on the run opens; absent for a run before one thread per automation. */ item?: number };

export type AutomationRunState = "starting" | "running" | "succeeded" | "failed" | "stopped";

export type AutomationRun = {
  number: number;
  trigger: "scheduled" | "manual" | "missed";
  due_unix_ms?: number;
  started_at_unix_ms: number;
  ended_at_unix_ms?: number;
  state: AutomationRunState;
  /** The attempt going now or last (D-17), from 1. */
  attempt: number;
  /** Why the last attempt failed or the run ended, a code the screen words. */
  reason?: string;
  /** The terminal the screen shows for the run: its agent's pane while it runs or its terminal is open, else its conversation's opened again (B16, B17). */
  pane_id?: string;
  /** Its conversation is open again: `이어서 대화 중` (B17). */
  opened: boolean;
  /** Its conversation can be opened again. */
  resumable: boolean;
  conversation_missing: boolean;
  branch?: string;
  seen: boolean;
  /** What its conversation spent, absent until Hide's usage ledger read it (D-26, B39). */
  spend?: AutomationSpend;
  /** The agent's last answer, one paragraph, only while a window shows the run (operator decision 2026-11-21). */
  answer?: string;
  /** What the run's agent opened for the operator, newest first, only while a window shows the run (operator choice 2026-11-24); a row is pressed by its `key`. */
  results?: AutomationRunResult[];
  /** Its agent opened something for the operator, which put the run in Needs You (B15); said for every run, absent when it opened nothing. */
  has_results?: boolean;
  /** A bot automation's run: the thread its post opened, whose state is its mark (PRD bot-automation B13). */
  thread?: AutomationRunThread;
  /** What a bot run's agent reported, and its line (round-3 decision 4). */
  outcome?: AutomationOutcome;
  note?: string;
};

/** One row of a run's 결과: the View's kind and name, and the key a press names it by (`automation_run_result_open`). */
export type AutomationRunResult = { key: string; kind: "file" | "diff" | "browser"; label: string };

/**
 * What a run's conversation spent as Hide's usage ledger read it from the agent's own records (D-26, B39): its new
 * tokens and their price in millionths of a dollar; `unpriced` when some calls had no price, so the price is a lower bound.
 */
export type AutomationSpend = { tokens: number; micro_usd: number; unpriced: boolean };

/**
 * One record of an automation, newest first: a run, the times skipped one after another for the same reason
 * (`count` from `at_unix_ms` to `last_unix_ms`, one time when 1), or the times missed while nothing could run them (D-15).
 */
export type AutomationRecord =
  | ({ kind: "run" } & AutomationRun)
  | { kind: "skipped"; at_unix_ms: number; last_unix_ms: number; count: number; reason: { kind: "previous_running" } | { kind: "usage_limit"; agent: string } | { kind: "bot_off" } | { kind: "seats_full" } }
  | { kind: "missed"; first_unix_ms: number; last_unix_ms: number; count: number; reason: "core_off" | "asleep" };

export type Automation = {
  id: string;
  name: string;
  task: string;
  /** As chosen, which the form opens on. */
  schedule: AutomationSchedule;
  /** The choice it reads as. */
  reads_as: AutomationSchedule;
  /** None while it is paused, and for a once automation from the start of its run on. */
  next_run_at_unix_ms: number | null;
  /** The agent its runs start; a bot automation's is what its next post takes, its own pick or its bot's settings (PRD bot-automation B4). */
  agent: AutomationAgent;
  /** An agent automation's own folder (`default`) or a project's; `worktree` makes one per run. Absent for a bot automation. */
  folder?: { path: string; default: boolean; worktree: boolean };
  /** A bot automation's bot (PRD bot-automation B1); absent for an agent automation. */
  bot?: AutomationBot;
  paused?: { reason: AutomationPauseReason; at_unix_ms: number };
  /** A run goes now: [지금 실행] is refused (B19). */
  running: boolean;
  /** A once automation whose time ran: it runs no more on its own (mission-104); a run by hand still goes (`running` says so). */
  done: boolean;
  /** The run of a done once automation whose end waits in Needs You (`automation_looks`); its record carries the agent's `answer`. */
  look_run?: number;
  unseen: number;
  /** What the runs its records keep spent together, and how many of them the ledger read (B39); absent while it read none. */
  recent_spend?: AutomationSpend & { runs: number };
  records: AutomationRecord[];
  /** A bot automation's thread, absent before its first run made it (round-3). */
  thread?: AutomationThread;
  /** The bot's reply that holds its card, and the draft there it was registered from. */
  origin?: AutomationOrigin;
  notify?: AutomationNotify;
  until?: AutomationUntil;
  method?: AutomationMethod;
  outcomes?: AutomationOutcomes;
  /** It ended by itself: its day passed or a run reported `done`. */
  ended_at_unix_ms?: number;
  /** A call asked again later runs then. */
  again_at_unix_ms?: number;
  /** When its wait last woke its thread (`마지막으로 깨운 때`); absent before the first wake and for a schedule. */
  woke?: AutomationWoke;
};

/**
 * The `automations` section (PRD automations D-02): the automations of this
 * window's core, which runs them on its own machine (D-21). Its own section,
 * absent until the core restored its book.
 */
export type AutomationsSection = {
  items: Automation[];
  /** Finished runs not looked at, over every automation: the sidebar row's number (B1). */
  unseen: number;
  /** The agent last chosen, the form's default (D-07). */
  last_choice?: AutomationAgent;
  /** The zone the schedules are read in, by its IANA name. */
  zone?: string;
  /** `~/hide/automations` on this machine, which the form names under its default folder (B5). */
  own_folder_root?: string;
  /** The saved automations could not be read and are kept as `file`, set aside or in its place; gone once an automation is made. */
  unreadable?: { file: string; at_unix_ms: number };
};

/** The `desk` section: absent until hided starts Desk. */
export type DeskSection = {
  /** `profile` is the agent's profile by id, absent for its built-in one (mission-132). */
  selection: { agent: DeskAgentId | null; model: string | null; effort: string | null; profile?: string | null };
  agents: DeskAgent[];
  /** `enabled` is Settings › 봇's Hide Bot switch, on by default (PRD external-connections B43): off, no entry to Desk is drawn. */
  settings: { enabled: boolean; location: DeskLocation; /** How many threads answer at once, 1..1000, or `null` for no limit, the default (PRD hide-bot-threads D-07, mission-135). */ threads_cap: number | null; };
  /** The panels' widths the core keeps (PRD desk-2-ui B23); which session, panel and tab show is the window's. */
  lane: DeskLane;
  /** This machine's bots (PRD Hide Bot 2 D-06, D-08), the default bot `hide` first; absent from a core before many bots. */
  bots?: DeskBot[];
  /** This core keeps whether a message was spoken in talk mode, so a window may send `spoken`; absent from a core before it, which would refuse the field. */
  spoken_posts?: boolean;
  /** This core lets bots call bots and a person call another bot with `@` (PRD bot-to-bot-talk): a window sends `send.to` and `talk_more` only then, since an older core refuses them. */
  bot_talk?: boolean;
  /** The bots of the devices this one opens that run a Hide of their own (PRD bot-other-device), which the `@` menu lists after `bots`, the ones that cannot be reached now included; `id` is what `send.to` takes. Absent while there are none and from an older core. */
  device_bots?: DeskDeviceBot[];
};

/** Why a bot of another device cannot be called now (`desk_bot_unreachable`): its device is not connected, may not be opened, runs a Hide too old for it, or keeps no such bot now. */
export type DeskBotUnreachable = "not_connected" | "not_permitted" | "update_needed" | "gone";

/**
 * A bot of another device, as the `@` menu lists it and as a thread it takes part in names it (PRD bot-other-device). `id` is
 * `core:<device id>:bot:<its id there>`: what a row's `lead` and `participants`, a reply's `bot`, a call's `to`, a card's `bot`,
 * an ask's `asker` and a send's `to` name it by, so one lookup over `bots` and this answers all of them.
 */
export type DeskDeviceBot = {
  id: string;
  device_id: string;
  /** The device's name, drawn beside the bot's. */
  device: string;
  name: string;
  /** Its face; absent for that device's default bot, which wears Hide's icon, and for one this build cannot draw. */
  look?: DeskBotLook;
  /** The first sentence of its words, in the menu's list alone. */
  role?: string;
  /** Absent while a message reaches it. */
  unreachable?: DeskBotUnreachable;
};

/** The work of a bot of another device that went when its device stopped, on the question Hide asks about it (PRD bot-other-device, 화면 5): when this machine heard of it. */
export type DeskLostWork = { at_unix_ms: number };

/** A bot's drawn face (D-19): one of seven animals (`desk_bot_animal`) on one of seven tile colours (`desk_bot_color`). */
export type DeskBotAnimal = "fox" | "cat" | "otter" | "penguin" | "rabbit" | "frog" | "koala";
export type DeskBotColor = "slate" | "coral" | "teal" | "lavender" | "mustard" | "sage" | "charcoal";
export type DeskBotLook = { animal: DeskBotAnimal; color: DeskBotColor };

/** One bot as its tile, its room's head, its settings and the `@` menu show it (PRD Hide Bot 2 B4-B9, B28, B29). */
export type DeskBot = {
  id: string;
  name: string;
  /** The default bot, Hide: renamed but never deleted, wearing Hide's own icon. */
  default: boolean;
  /** The animal and colour picked, else read from its name; null for the default bot. */
  look: DeskBotLook | null;
  look_picked: boolean;
  /** The picture the operator gave it, read back as a sent file by its name; drawn over `look`. */
  photo: DeskAttachment | null;
  /** The agent, model and effort a new post takes unless its box picks another for that post (D-10, B8). */
  agent: DeskAgentId | null;
  model: string | null;
  effort: string | null;
  /** The agent's profile by id; null for its built-in one, absent from a core before profiles (mission-132). */
  profile?: string | null;
  /** What its room's box picked for the next post. */
  selection: DeskSection["selection"];
  /** Where a session of a post that names no project starts (D-15, B9); `gone` once no registered project has its id. */
  project: { id: string; name: string; gone: boolean } | null;
  /** Words every new thread of it is told, shown as its 역할 (PRD bot-to-bot-talk). */
  words: string;
  /** The first sentence of `words`, what other bots and the `@` menu read of its role; absent for empty words and from an older core. */
  role?: string | null;
  /** How it answers in the operator's own words, shown as its 답변 스타일 and added to the default; empty for the default alone, absent from an older core. */
  answer_style?: string;
  /** How many times bots may call each other in a talk that starts in its room, 0 to 20 (0 turns it off there); absent from an older core. */
  talk_limit?: number;
  memory: boolean;
  /** Why its Memory is not kept while the switch is on. */
  memory_problem?: "desk_bot_memory_not_own" | "desk_bot_memory_failed" | null;
  /** Its threads, and its sessions still running (a mission's Conductor and workers among them), which a delete names (B28). */
  threads: number;
  running: number;
};

/**
 * How many threads stand in each of the groups a session's row stands in (operator decision 2026-12-10, thread #85),
 * each thread in one: 내 차례 (`asking`), 읽을 것 (`reads`) and 작업 중 (`active`), as the section's lists of the same
 * names hold them. The core counts them in one place (`desk_thread_counts`, `hide-core/src/runtime/desk/threads.rs`);
 * a screen reads them and counts nothing itself.
 */
export type DeskThreadCounts = { asking: number; reads: number; active: number };

/**
 * One thing that waits on the operator over a bot's main box (`확인할 것`, the core's `desk_checks`), read or not, until
 * answered or put away. `thread` is where its answer goes, a guest's own seat for a guest's card, whose thread `in_thread`
 * names; absent for an automation that stopped before it had one. `folds` says `×` puts it away.
 */
export type DeskCheck = {
  /** A thread's is `desk:<thread>:<item>`, the name its own `확인할 것` and `desk_ask_fold` know it by. */
  id: string;
  thread?: number;
  in_thread?: number;
  title: string;
  since_unix_ms: number;
  what: DeskCheckKind;
  folds: boolean;
  /** An automation wakes the thread, or is what stopped. */
  automation?: boolean;
} & Pick<DeskThreadAsk, "asker" | "device_bot" | "lost">;

/**
 * What a check asks. `question` is whole and answered by a choice or, where `writes`, in the operator's words; `item` its card,
 * absent for a reply Hide AI read as one. A session's `pane_id` is absent on a phone.
 */
export type DeskCheckKind =
  | { kind: "question"; question: string; choices?: string[]; item?: number; writes: boolean; more?: boolean; /** A phone's alone: only its first line is here, answered in its thread. */ cut?: boolean }
  | Extract<DeskThreadAsk["ask"], { kind: "approval" | "mission" }>
  | (Omit<Extract<DeskThreadAsk["ask"], { kind: "session" }>, "pane_id"> & { pane_id?: string })
  | { kind: "blocked"; line: string }
  | { kind: "stopped"; /** Its agent's account has no usage left. */ limit?: DeskLimit }
  | { kind: "automation_stopped"; id: string; reason: AutomationPauseReason; note?: string };

/**
 * One bot's threads over all of them (B2, B7): its tile's dots, its room's head and 개요's groups
 * (`counts`) and its 개요's parts, which the core composes from every thread of the bot (absent from a core before them).
 */
export type DeskBotThreads = { bot: string; /** What waits on the operator over its main box, the oldest first; absent while nothing does and from a core before it. */ checks?: DeskCheck[]; desk?: number; rows_rev?: number; conversation?: DeskThreadRow | null; unread: boolean; turn: boolean; counts: DeskThreadCounts; more: boolean; parts?: DeskBotPart[]; parts_more?: number; /** How many threads it started in Hide, the room's and automations'; a core that sends it takes `threads` (contract B20). */ listed?: number; /** Its threads by where each was opened, as the 스레드 tab's `거르기` counts them; absent from a core before it. */ opened?: DeskOpenedCounts; /** Where talk from outside came from (`외부 대화`, contract B17), its hotkey first, then the one that moved last first. */ outside?: DeskOutsidePlace[]; outside_more?: number; /** A thread from outside has an answer not read yet; it counts in no group but 내 차례 (`counts`), so 외부 대화's line says it. */ outside_unread?: boolean };

/**
 * A project a thread worked in as every screen names it (operator 2026-12-04, drawing ⑫): the catalog's name while
 * Hide lists it, else the name it was recorded under, and `gone` while it is one of this machine's Hide no longer lists,
 * drawn dimmed; the core judges it (`GoneProjects`), a device's never, and a core before it sends none.
 */
export type DeskThreadProject = { id: string; label: string; gone?: boolean };

/** A thread in a part of 개요, as its row there draws it. */
export type DeskPartThread = { number: number; title: string; replies: number; last_at_unix_ms: number };

/**
 * One part of a bot room's 개요 as the core composes it from every thread of the bot (operator 2026-12-04, drawing
 * `overview-by-project`): a project, null for `프로젝트 없음`, whether it is the bot's start folder, every thread that
 * worked there, and the newest of them, at most ten, newest first.
 */
export type DeskBotPart = { project: DeskThreadProject | null; start: boolean; threads: number; recent: DeskPartThread[] };

/** What a bot room's list shows (B11): one registered project's threads, or the threads that went to none. */
export type DeskBotFilter = { kind: "project"; id: string } | { kind: "no_project" };
/** Where a thread was opened (`거르기 › 어디서 연 스레드`): in the room, by an automation, from outside, or in one place outside as `DeskOutsidePlace` names it. */
export type DeskThreadsOpened = NonNullable<DeskThreadsRead["opened"]>;
/** A bot's threads by where each was opened (`desk_threads.bots[].opened`): the hotkey's conversations count as outside. */
export type DeskOpenedCounts = { room: number; automation: number; outside: number };

/**
 * The `desk_view` rest section (PRD desk-own-desk D-01, D-02): Hide Bot's desk in front, the room's own or a
 * thread's (`thread`, null for the room's; operator decision 2026-12-04), under the reserved workspace
 * `{device_id: <the core's node>, path: "hide:desk"}` or `"hide:desk/thread/<n>"` every `view_layout`, `browser_open`
 * and `browser_state` names it by. Absent while Desk is off. `opened` grows each time Desk's agent puts a file in front
 * of this desk (B35), so a window showing it shows the desk; `in_front_since` is the open number when a window last
 * named this desk to bring it in front, so a window that just came to it shows an open made after that.
 */
export type DeskViewSnapshot = { device_id: string; path: string; thread: number | null; layout: ViewLayoutSnapshot; opened: number; in_front_since: number };

/** The `session_cards` section: the sessions the open session conversation names, newest first and at most 32, as Desk's cards read from their sidebar rows, Desk on or off. */
export type SessionCardsSection = { cards: DeskJob[] };

/** The `desk_jobs` section: Desk's sessions as cards, newest first and at most 64, apart so a card's change never resends the conversation. */
export type DeskJobsSection = {
  jobs: DeskJob[];
  /** The workers of the missions Desk's jobs conduct, as cards of their own: listed under their Conductor and opened from a mission map's node, never drawn in the chat (B28, B34). */
  workers: DeskJob[];
  /** The other sessions the newest lines of the conversation name, as cards read from their sidebar rows: a chip's hover card and the thread it opens (D-86); never drawn in the chat or listed in Threads. */
  named: DeskJob[];
  /** The sessions the newest lines name whose pane is gone, as Hide's record keeps them (feedback 2, frame K): a chip draws its record and opens it beside Desk; a session with no record has none. */
  records: DeskRecord[];
  /** The sessions the newest lines name whose pane is gone and that run now in another pane, the same session on the same machine (one `이어서 하기` resumed): a chip naming the gone pane is the live session's, drawn from its row and opening it, with no record. */
  moved: DeskMoved[];
  /** 한눈에 at Desk's right: the sessions Desk started or the operator opened beside it, and the Views they and Desk's agent opened. */
  glance: DeskGlance;
};
/** 한눈에's section (`desk_jobs.glance`). */
export type DeskGlance = {
  /** The sessions by pane, newest first, at most 32; each has its card among `jobs`, `workers` and `named`. */
  sessions: string[];
  /** The Views those sessions and Desk's agent opened: not looked at first, then newest first, at most 32 of each bot's. */
  files: DeskGlanceFile[];
  /** How many more of each bot's Views there are than `files` holds, by bot id; 개요 lists only `files`, so no screen reads it. Absent from an older core. */
  bot_files_more?: Record<string, number>;
};
/**
 * What the sessions a Hide Bot thread started made (`DeskThreadMade`, PRD Hide Bot 2 D-43, B47; mission-135), decided once in
 * the core: the Views they and its bot opened, no pull request among them, each file or page once, those not looked at first,
 * then the newest, at most 12 (`more` says the rest were left out), each with the project of the session that opened it; the
 * missions they lead, by id, open first; their pull requests with their descendants', each once, worst state first, with the
 * pane of the session whose list holds it. `cut` says a missions or pull request list past its cap, which no screen shows.
 */
export type DeskThreadMade = { outputs?: (DeskOutput & { project?: string | null })[]; more?: boolean; missions?: string[]; pulls?: (SessionPull & { pane: string })[]; cut?: boolean };
/**
 * One View 한눈에 lists, with the pane of the session that opened it, null for Desk's own agent; `thread` the thread
 * whose agent opened it and `bot` that thread's or that session's bot (PRD Hide Bot 2 B47, B51).
 */
export type DeskGlanceFile = DeskOutput & { pane_id: string | null; thread?: number | null; bot?: string | null; /** When an agent last opened it (B51); absent from an older core and for a View stored before it was kept. */ opened_at_unix_ms?: number | null };
/** A chip's gone pane and the pane its session runs in now (`desk_jobs.moved`). */
export type DeskMoved = { pane_id: string; live_pane_id: string };
/**
 * A session whose pane is gone, as its record keeps it: what its chip, its
 * hover card and its read-only thread draw, and where `이어서 하기` resumes it.
 * `thread` is whether Hide kept where its conversation is read.
 */
export type DeskRecord = {
  pane_id: string;
  session: WorkSession;
  agent_kind: string;
  title: string;
  started_at_unix_ms: number | null;
  ended_at_unix_ms: number | null;
  line: string | null;
  pull_requests: { number: number; state: PrState }[];
  cwd: string | null;
  path: string | null;
  project: string | null;
  thread: boolean;
};

/** The `desk_live` section: the reply being written, `null` between turns. */
/** What Desk's agent does with its newest tool call, in the working line's words. */
export type DeskStepKind = "sessions" | "files" | "letters" | "starts" | "other";
/** Each running turn by its thread's number (PRD hide-bot-threads), and the boxes whose process opens ahead of their next message (mission-132). */
export type DeskLive = { threads?: Record<string, DeskLiveTurn>; opening?: DeskOpening };

/** The boxes written in whose seat's process the core opens ahead of the message (mission-132): a thread's by its number, a bot's new post by the bot's id; each box reads `준비 중` until it opened. Absent while none opens. */
export type DeskOpening = { threads: number[]; bots: string[] };

/** How full a Hide Bot thread's session context is, as its agent last told it: `used` tokens of its model's window, `size`. */
export type DeskContextUsage = { used: number; size: number };

/**
 * One turn being written in a thread (`desk_live.threads`): its reply so far, when it started, what its newest tool
 * call does while the agent has written nothing since, what it did so far besides its words (`lines`, as its reply
 * will keep them, and `lines_cut`), and the sessions and missions its reply names so far, each read once its token
 * closed; `context`, newer than the thread page's while the turn runs, absent while unknown. `sent_at_ms` is when its
 * message was sent, which the working line counts from (mission-132), and `loading` says its seat's process still opens;
 * both absent from a core before them.
 */
export type DeskLiveTurn = { text: string; started_at_ms: number; sent_at_ms?: number; loading?: boolean; step: DeskStepKind | null; lines: DeskTurnLine[]; lines_cut: number; compactions?: DeskCompaction[]; mentions: DeskSessionChip[]; missions: DeskMissionMention[]; automations?: DeskAutomationMention[]; context?: DeskContextUsage };

/**
 * Where Desk's agent compacted its conversation during a turn, kept beside its lines so an older screen draws the turn
 * as before: `at` is the bytes of the turn's words written before it, `before` how many of its lines stand before it,
 * `at_ms` when the agent's record wrote it.
 */
export type DeskCompaction = { at: number; before: number; at_ms?: number | null };

/** A thread's state (D-11), first that holds: asking, thinking, waiting, stopped, working, done (`snapshot-wire-enums.json` `desk_thread_state`). */
export type DeskThreadState = "asking" | "thinking" | "waiting" | "stopped" | "working" | "done";

/** Why a thread's agent cannot take a message now (D-10; `desk_thread_blocked`). */
/** The usage limit a turn stopped at, only as far as its agent said it: when it opens, or that it opens bit by bit over a rolling window. */
export type DeskLimit = { agent: DeskAgentId; opens_at_unix_ms?: number; rolling_hours?: number; /** The agent's own line of it, where nothing says when it opens. */ said?: string; /** The thread runs on its automation's bot's own agent: only a retry goes on. */ fixed?: boolean };

export type DeskThreadBlocked = "agent_off" | "not_installed" | "signed_out" | "node_missing" | "install_failed";

/** The last reply's preview: its first line of words, else its session card or the letter it handed. */
export type DeskThreadPreview = { kind: "text"; text: string } | { kind: "job"; job_id: string } | { kind: "handed"; name: string; line: string };

/** One thread's row (PRD hide-bot-threads, structure 4.2); `rev` moves on every change of the thread, so a window holding it reads it again. */
/**
 * What deleting a thread can end with it (`DeskThreadEnding`, issue 3784): the sessions it started itself,
 * which `세션도 끝내기` ends as `hide agent end` ends each, with their rows' marks.
 */
export type DeskThreadEnding = {
  /** `working`: its work goes on now, which ending it stops, its own turn, what it started or a background task (the core's read). */
  sessions: { pane_id: string; title: string; mark: RowMark; project: string; working: boolean }[];
};

/** Where a bot's source conversation comes from (`DeskThreadSource`, mission-156): one thread per bot and place, off the room's list. */
export type DeskThreadSource = "hotkey";

export type DeskThreadRow = {
  number: number;
  /** The bot whose room it is in (PRD Hide Bot 2 D-06); absent from a core before many bots, which is the default bot's. */
  bot?: string;
  /** Who wrote its post: the operator, or an automation, with its name and the day it posted (PRD bot-automation D-07, D-16). */
  opener: DeskThreadOpener;
  /** Centre in bots[].conversation, hotkey in sources, outside posts in the pageable rows. */
  source?: DeskThreadPlace;
  origin?: DeskThreadOrigin;
  at_unix_ms: number;
  last_at_unix_ms: number;
  /** When the operator last wrote in it themselves, never a program, a bot or an automation; absent when they never did, and from an older core. */
  operator_at_unix_ms?: number;
  last_reply_at_unix_ms?: number;
  /** null only for thread 1 moved from an older Desk that named no agent, until its first reply. */
  agent: DeskAgentId | null;
  /**
   * Hide AI's short title, renamed when the conversation's flow changes as a session's is (PRD bot-thread-analysis D-05, B1);
   * the first line of the first post, 120 characters, before Hide AI named it, with it off, and for an automation's thread (B3).
   */
  title: string;
  /** The first post cut at 400 bytes: the title's hover shows it and the searches match it (D-06, B2, B4). */
  text: string;
  text_cut: boolean;
  /** Hide AI's line for the turn its bot runs now, its turn start's (D-07, B6); absent before it came, after the turn, and from an older core. */
  working_line?: string;
  /** Every file the first post carried. */
  files: number;
  /** The first of them, at most three, which the row draws; the rest count as `+n` (D-31). */
  attachments: DeskAttachment[];
  preview: DeskThreadPreview | null;
  /** Hide AI's one line about the reply `preview` shows (D-30): null before its read lands, with Hide AI off or failing, and for a reply with no words. */
  summary: string | null;
  replies: number;
  /** The projects the thread worked in, the core's record (operator 2026-12-04): its bot's start folder at the start, where its sessions started, where its bot opened files and pages; each once, in the order recorded, at most 64. */
  projects?: DeskThreadProject[];
  /** `projects` lost one at the core's cap (64 a thread), so it is not every project the thread worked in; no screen shows it (design 13). Absent while whole. */
  projects_cut?: boolean;
  sessions: number;
  /** Its sessions that still run, a mission's Conductor and workers among them, which keep running when it is deleted; absent from a core before it. */
  running?: number;
  /** What `스레드 지우기…` can end with it and what it leaves, while something it started runs; absent otherwise and from a core before it. */
  ending?: DeskThreadEnding;
  /**
   * The subagents and the background jobs its agent started and its record has not said ended, while the process that
   * runs them lives, counted and named as a pane row counts and names its subagents (`DeskRunningWork`): each kind
   * counted whole and named oldest first, 64 at most, the rest its `외 n개`; what the `도는 중` line over its box lists
   * after its sessions. Absent while none, and from an older core.
   */
  subagents?: number;
  subagent_rows?: SubagentRow[];
  background?: number;
  background_rows?: SubagentRow[];
  state: DeskThreadState;
  /** Its seat runs a turn, a card it waits on and its opening included: it is in `desk_live`, which a phone is not sent and reads here. Absent otherwise and from an older core. */
  answering?: boolean;
  /** The place in the seat line while `waiting`, from 1. */
  wait: number | null;
  /** Since when it waits for a seat, before a turn starts: what the room's working line counts from; absent from an older core. */
  waiting_since_unix_ms?: number | null;
  unread: boolean;
  /** Its state as the sidebar's status mark draws a task row's (D-30), its one dot: a finished reply not read is `done`. */
  mark: RowMark;
  /** A `turn` drawn dimmed: its ask has left Needs You (a read question Hide AI read). */
  mark_read: boolean;
  blocked: DeskThreadBlocked | null;
  /** The usage limit its last turn stopped at, until it goes on; absent otherwise and from an older core. */
  limit?: DeskLimit;
  /** What the sessions it started made, which its head draws as `뷰 N · 미션 · PR` on every screen (`DeskThreadMade`, mission-135); absent while they made nothing and from a core before it. */
  made?: DeskThreadMade;
  /** Its recorded missions that ask the operator now, the one that asked first first (with-hide/hide issue 3802): the one choice its 내 차례 line and its card read; absent while none asks. */
  asking_missions?: string[];
  /** Every mission its line records, oldest first, at most 64: each finished one leaves its completion card, which `made`'s chips, cut to the open and the newest, would lose; absent while it records none. */
  missions?: string[];
  /**
   * The missions its row stands for on every list, each worn as its chip (mission-147): those still open, the ones that ask
   * first, then those that closed since a window last showed the thread; absent while none and from an older core.
   */
  row_missions?: string[];
  /** When it last moved, or a session of a mission it stands for did (mission-147): the time its row at work shows; absent from an older core, which says `last_at_unix_ms`. */
  moved_at_unix_ms?: number;
  /** When the newest mission whose end it has to read closed (mission-147), which its line to read stands by when later than its reply; absent while none. */
  ended_at_unix_ms?: number;
  /**
   * What its missions and the sessions it started do now while any works or waits on the operator (`DeskThreadChildWork`,
   * operator decision 2026-12-10): the lines under its reply bar, whatever its bot does; absent while none does and from
   * an older core.
   */
  child_work?: DeskThreadChildWork;
  /** The bot that leads it when it is not its room's bot (PRD bot-to-bot-talk): its replies wear that bot's face and a message with no `@` goes to it; absent when the room's bot leads and from an older core. */
  lead?: string;
  /** The bots taking part, its lead first, while more than its room's bot alone does, at most two; absent otherwise. */
  participants?: DeskThreadParticipant[];
  /** Its talk between bots (`주고받기 used / total`, `받으면 끝`); absent while bots never called each other in it and from an older core. */
  talk?: DeskThreadTalk;
  /** The bots of other devices that take or took part in it, by the id its lead, participants, replies, calls and cards name (PRD bot-other-device), kept once one left; absent while there are none and from an older core. */
  device_bots?: DeskDeviceBot[];
  /** The device whose connection it waits for: a bot of it has work, an answer or a card of this thread under way there while the two are not connected (화면 4). It goes on by itself, and a card of that device takes no answer meanwhile; absent otherwise. */
  reconnecting?: { device_id: string; device: string };
  rev: number;
};

/** A bot taking part in a thread: `lead` takes messages with no `@` in its own seat, `guest` came in by a person's `@` or a bot's call, `caller` is the room's bot that called the lead from its conversation, where it speaks (PRD bot-to-bot-talk). */
export type DeskThreadParticipant = { bot: string; role: "lead" | "guest" | "caller"; state: DeskThreadState };
/** A thread's talk between bots (PRD bot-to-bot-talk 3, 4): `out` its count is used up with no conclusion, `more` `3번 더` stands on its question (`talk_more`), `ended` the reply that concluded it. */
export type DeskThreadTalk = { used: number; total: number; expect?: string; /** The bot that made its first call, which writes the question when the count runs out (`<starter>의 질문`). */ starter?: string; /** The item of the call the count stopped (`주고받기를 다 써서 멈춤`), which `talk_more` sends. */ held?: number; out?: boolean; more?: boolean; ended?: number };
/** A bot's message that woke another bot: the bot it woke and its place in the talk, from 1. */
export type DeskCall = { to: string; n: number };

/**
 * A thread's missions and sessions at work (`DeskThreadChildWork`), each list in the order its lines read it: `missions`
 * the open ones it records, the one that asks the operator first, then the newest, each drawn from the mission's own
 * record; `sessions` the ones it started that conduct none of them and work, newest started first, after the one its
 * 내 차례 line calls the operator about, which comes first with its `ask`. A session that asks only its bot is not listed,
 * so the lines and the row's dot never disagree on whose turn it is.
 */
export type DeskThreadChildWork = { missions?: string[]; sessions?: DeskThreadChildSession[] };

/**
 * One session a thread started at work (`DeskThreadChildSession`): its card's id, the pane a press opens (null while it
 * waits in Desk's queue or starts), its name, agent and sidebar mark, and `ask`, what it asks the operator, while its
 * thread's 내 차례 line calls them about it.
 */
export type DeskThreadChildSession = { job: string; pane_id: string | null; title: string; agent_kind: string; mark: RowMark | null; ask?: DeskAskKind; started_at_unix_ms: number };

/** A Hide Bot Needs You row (D-29): a waiting card, or a reply Hide AI read as a question while the operator has not read it. `id` is `desk:<thread>:<item>`, the card's or the reply's item, so a new card or question is a new id. */
export type DeskThreadAsk = {
  /** `desk:<thread>:<item>`, the item being the waiting card's or the reply read as a question (`deskAskItem`). */
  id: string;
  thread: number;
  /** The bot whose thread asks, whose face its line wears (PRD Hide Bot 2 B18). */
  bot?: string;
  title: string;
  since_unix_ms: number;
  /** The desktop menu can outlive the thread's full row in the bounded lists. */
  menu?: { replies: number; unread: boolean; running: number; ending?: DeskThreadEnding };
  /**
   * `approval` a card in its seat waits; `question` Hide AI read its last reply as one; `bot` its agent asks with its
   * card (`hide thread ask`); `session` a session it started asks and the thread cannot or did not take it up, or the
   * step is one only a person takes (B17, B19, B45); `mission` a mission a session it started conducts asks, which calls as this line
   * alone (with-hide/hide issue 3802), `line` its decision's words, absent for a gate, a merge or a raise.
   */
  ask: { kind: "approval"; card: DeskCardKind } | { kind: "question"; line: string } | { kind: "bot"; line: string } | { kind: "session"; name: string; pane_id: string; line: string; /** What stopped it on a screen only a person ends (`screen`), the session row's own subject, worded in place of `line`, then empty; absent otherwise and from an older core. */ subject?: AskSubject | null; /** What it waits on (an approval, a question, a block), worded after the name while `line` says nothing (mission-147); absent for a letter and from an older core. */ asks?: DeskAskKind | null } | { kind: "mission"; mission: string; title: string; line?: string };
  /** Every mission the thread records that asks now, first asked first; each calls as this line, not its own (with-hide/hide issue 3802). */
  missions?: string[];
  /** Hide's own question for using the screen: the desktop host's request (mission-156 takeover); absent for any other and from an older core. */
  screen?: string;
  /** A talk's last question, on which `3번 더` stands (PRD bot-to-bot-talk 4); absent otherwise and from an older core. */
  more?: boolean;
  /** The bot that asks when it is not the room's own (its lead, its guest, or the room's bot on a talk's last turn), whose face the line wears (PRD bot-to-bot-talk 5); absent otherwise. */
  asker?: string;
  /** The thread a guest's card stands in, when `thread` is the guest's own seat (PRD bot-to-bot-talk 5); absent for every other line. */
  in_thread?: number;
  /** `asker` when it is a bot of another device (PRD bot-other-device): its name, face and device, and why no answer reaches it now; absent for this machine's bots. */
  device_bot?: DeskDeviceBot;
  /** Hide asks about work that went when that bot's device stopped (화면 5), the card's own `lost`; absent for every other line. */
  lost?: DeskLostWork;
};

/**
 * The `desk_threads` section: the newest 50 rows, the live rows older than
 * them, the head's counts and the Needs You rows. A thread's body is read by
 * `desk_thread_call` `read`, never sent here.
 */
export type DeskThreadsSection = {
  /** The newest threads, oldest first; the list starts here. */
  rows: DeskThreadRow[];
  more: boolean;
  /** Live threads older than `rows[0]`, oldest first, at most 200; never drawn in the list. */
  live_rows: DeskThreadRow[];
  live_more: number;
  /** Every bot's source conversations, one per bot and place but Hide & Peek's, the newest 20 a bot's at rest, never in `rows`, `live_rows` or a list page (mission-156, E3); absent from a core before them. */
  sources?: DeskThreadRow[];
  /** A bot's Hide & Peek conversations at rest left out of `sources` past its cap, by bot; absent when none was. */
  sources_more?: Record<string, number>;
  /** Moves when the sweep deletes threads: read again every thread held in neither list. */
  sweep_rev: number;
  /** Every bot's threads in each group; each bot's own are its `bots[].counts`. */
  counts: DeskThreadCounts;
  /** 내 차례: the threads whose 내 차례 line asks (`asks`), when each began asking, oldest first; a line read (`resting`) is in no group. */
  asking: number[];
  /** 작업 중: the threads thinking, waiting for a seat or with a session they started at work that stand in neither 내 차례 nor 읽을 것 (`reads`), oldest first. */
  active: number[];
  unread: boolean;
  /** The threads' 내 차례 lines, oldest first. */
  asks: DeskThreadAsk[];
  /** The lines the operator read, which left 내 차례 and rest in the 태스크 list's 쉬는 중 (a question Hide AI read), oldest first; absent from a core before 2026-12-04. */
  resting?: DeskThreadAsk[];
  /** 읽을 것: the threads with a finished reply no window has read and no 내 차례 line, each a line to read as a session's finished turn (mission-132 bot-reads), one over a session it started at work included, by when that reply came, oldest first; absent from a core before them. */
  reads?: number[];
  /** The thread folder holds an index this build cannot read: nothing can be posted or read. */
  unreadable: boolean;
  /** Each bot's threads, in `desk.bots`'s order (PRD Hide Bot 2 B2, B7). */
  bots?: DeskBotThreads[];
};

/** A page of `threads`, its rows whole. */
export type DeskThreadsPage = Omit<WireThreadsPage, "rows"> & { rows: DeskThreadRow[] };

export type DeskThreadMessage = { item: number; text: string; mentions: DeskMention[]; attachments: DeskAttachment[]; at_unix_ms: number };

/** A page of a thread (`desk_thread_call` `read`). */
export type DeskThreadPage = {
  row: DeskThreadRow;
  agent: DeskAgentId | null;
  model: string | null;
  effort: string | null;
  /** The profile its session opens in, by id; null for the built-in one, absent from a core before profiles (mission-132). */
  profile?: string | null;
  /** The model and effort its box's bar shows, each with where it came from: `model` and `effort` as picked, else what its session ran with; absent where neither says and from an older core. */
  choice?: ThreadChoice;
  /** A hotkey conversation's own choice in its small window's bar, which its next messages carry; absent until chosen, on every other thread and from an older core. */
  next?: { agent: DeskAgentId | null; model: string | null; effort: string | null; profile?: string | null };
  /** Another agent the operator chose for the thread, which its next turn opens (mission-163); absent while it runs on its own and from an older core. */
  switch?: { agent: DeskAgentId | null; model: string | null; effort: string | null; profile?: string | null };
  /** The room's new topic was asked for while its answer runs; it stands once that answer ended. Absent otherwise and from an older core. */
  topic_due?: true;
  /** The first post; `item` is its id, which `다시 시도` sends as `again` (the head is never among `items`). */
  head: DeskThreadHeadFlags & DeskThreadMessage;
  start?: DeskThreadMessage & { author: DeskThreadOpener; agent: DeskAgentId | null };
  /** Threads started on these items. Re-read on rows_rev and keep the greater rev per number. */
  threads?: DeskThreadRow[];
  threads_more?: true;
  /** Oldest first: at most 100 items or 256 KiB; `more` when older items exist, read with `before` the first item's id. */
  items: DeskItem[];
  more: boolean;
  newer?: boolean;
  queued: DeskQueuedMessage[];
  queued_max: number;
  queued_paused: boolean;
  queued_held: boolean;
  queued_cleared: InputQueueCleared | null;
  spawned: { job_id: string; pane_id: string | null; card: DeskJob | null }[];
  cards: DeskJob[];
  records: DeskRecord[];
  gone_threads: number[];
  /**
   * What the thread asks the operator now, read or not, which stands over its input box (`확인할 것`) until answered or
   * folded: its one 내 차례 pick, the value its state reads, so a thread that asks always shows what (with-hide/hide issue 3838):
   * its agent's question, a reply Hide AI read as one, a card that waits, a mission's question, a session's ask or call.
   * Absent for none.
   */
  question?: DeskThreadAsk;
  /** `×` puts `question` away: a question the thread holds or a session's call folds, never a card or a mission's question. Absent when it does not. */
  question_folds?: boolean;
  /** The question the thread holds while `question` is another ask before it (a card, a mission's question, a session's call): the tray lists it second, where `×` folds it. */
  held_question?: DeskThreadAsk;
  /** The question cards on this page the operator folded with `×` (`desk_ask_fold`), by item: each draws as its `다시 보기` line everywhere until opened, answered or replaced. */
  folded_asks?: number[];
  /** How full the thread's session context is, which its reply box draws; absent while unknown. */
  context?: DeskContextUsage;
};

/** Older threads (`desk_thread_call` `list`), oldest first, at most 50. */
export type DeskThreadListPage = { rows: DeskThreadRow[]; more: boolean };

/** A waiting post taken back (`desk_thread_call` `cancel`); its files are held 10 minutes for the box. */
export type DeskThreadCancelled = { text: string; mentions: DeskMention[]; kept: DeskAttachment[] };

/**
 * ■ on a thread's turn (`desk_thread_call` `stop`): the operator's message that began it, given back when the agent had done
 * nothing but think, its files held 10 minutes for the box; null otherwise. It leaves the thread once the window says its
 * box holds it (`stop_taken` with `item`); absent `item` is an older core, which keeps the message. `thread_leaves`: the
 * thread holds nothing else and leaves with it; absent otherwise.
 */
export type DeskThreadStopped = { back: DeskThreadCancelled | null; item?: number; thread_leaves?: boolean };

/** The `suggestions` section: absent until the Hide AI tool opens a Project. */
export type SuggestionsSection = { project: ProjectSuggestions | null };

/** What the operator does to one row (`suggestion_action`). */
export type SuggestionAction = "apply" | "dismiss" | "restore" | "retry" | "revert" | "merge" | "merge_push" | "open_pr" | "discard" | "rebase" | "sync_base";

/** Where ⚙'s 읽을 곳 reads (D-52): the session records' four signals or GitHub's two; one switch turns its group. */
export type SuggestionSignalGroup = "session" | "github";

/** One ⚙ change (`suggestion_settings`); the fields left out stay as they are. */
export type SuggestionSettingsPatch = { suggestions_enabled?: boolean; quantity?: SuggestionQuantity; apply_mode?: SuggestionApplyMode; signal_group?: { group: SuggestionSignalGroup; enabled: boolean } };

/** Where a pull request's issue link comes from: GitHub's closing reference or Hide's branch link. */
export type LinkIssueSource = "closes" | "hide";
/** `created`: the session printed the pull request's address when GitHub made it; `reviewed`: a pre-check of the pull request started it. */
export type LinkSessionRole = "created" | "worked" | "reviewed";
/** Whether the session's own file is still there; `unknown` for a device's file. */
export type LinkFileState = "present" | "missing" | "unknown";
export type LinkTarget = { kind: "pr"; number: number } | { kind: "issue"; key: string };

/** One session line of a link panel: a session, or several joined by continuation (`ids`, oldest first). */
export type LinkedSession = {
  agent: string;
  id: string;
  ids: string[];
  device_id: string;
  role: LinkSessionRole;
  /** The pull request the line belongs to. */
  pr: number;
  request: string | null;
  started_at_unix_ms: number | null;
  ended_at_unix_ms: number | null;
  path: string | null;
  cwd: string | null;
  file: LinkFileState;
  parent: { name: string; agent: string; session_id: string; available: boolean } | null;
};

/**
 * The link record for the one pull request or issue a panel shows (PRD
 * link-graph D-45), on its own section of the wire. Failures are codes the
 * shell words.
 */
export type LinkPanel = {
  workspace_id: string;
  target: LinkTarget;
  loading: boolean;
  failure: string | null;
  pr: {
    number: number;
    branch: string;
    title: string;
    url: string;
    created_at_unix_ms: number | null;
    closed_at_unix_ms: number | null;
    merged_at_unix_ms: number | null;
    /** The one state the record can say (`PrState::of`): merged, closed, or open and pending. */
    state: PrState;
    issues: { key: string; source: LinkIssueSource }[];
    /** Recorded worktree paths for the branch, newest first. */
    worktrees: string[];
  } | null;
  /** The pull requests an issue target is linked to, newest first. */
  prs: number[];
  sessions: LinkedSession[];
  /** Every line the record holds for the target; `sessions` carries at most 200. */
  total: number;
};

/** Each Project's link counts and session chips by workspace id. */
export type LinkSummaries = {
  projects: Record<string, {
    prs?: Record<string, number>;
    issues?: Record<string, number>;
    sessions?: Record<string, { number: number; created: boolean }[]>;
    work?: SessionWorkSummary[];
    creators?: { source: WorkSession; kind: string; repository: string; number: number }[];
  }>;
  /** Session files are still being read for the first time. */
  filling: boolean;
};

/** Native identity retained by the link record, including ended sessions. */
export type WorkSession = { device_id: string; agent: string; session_id: string };
/**
 * One message the session was sent (PRD session-record-goal-flow D-18): its
 * words with attachment paths counted in `images` and a `/goal` command's
 * name in `goal_command`; a letter names its sender and is not counted as a
 * request; `count` is the same words sent again within a minute.
 */
export type WorkRequest = { offset: number; at_unix_ms: number; text: string; author: "operator" | "parent"; images: number; summary: string | null; answers: string | null; letter_from: string | null; count: number; repeats?: number[]; goal_command: boolean };
export type WorkEnd = "working" | "question" | "blocked" | "done" | "waiting" | "unfinished" | "limited";
export type MissedWork = { id: string; kind: "leftover" | "problem" | "follow_up" | "ask"; text: string; status: "open" | "resolved" | "issue" | "dismissed" | "backlog" | "folded"; at_unix_ms: number; turn_offset: number; issue_repository: string | null; issue_number: number | null; backlog_key: string | null; creating: boolean; /** Why Hide AI folded it; only on a folded question. */ reason?: string };
export type WorkOutput = { kind: "pr" | "issue"; repository: string; number: number; title: string; url: string; state: string; stale: boolean; last_read_at_unix_ms: number | null; created_at_unix_ms: number; source: WorkSession; source_name: string };
export type TurnOutcome = { end: WorkEnd; line: string; at_unix_ms: number };
/** Every pull request a flow made, merged or closed, from Hide's stored PR facts (PRD session-record-fact-status D-01). */
export type PrSettlement = { state: "merged" | "closed"; numbers: number[]; at_unix_ms: number };
/**
 * The last turn not stopped by a usage limit, and that limit's line when the newest turn was one (D-10);
 * `settled` stands for the line once the current flow's pull requests all settled after it (fact-status B2).
 */
export type RecordStatus = TurnOutcome & { limited: string | null; settled: PrSettlement | null };
/**
 * A flow's result (fact-status D-01, D-02, D-04): its last turn, the line the label that closed it gave,
 * a question or wait it moved on from, or its pull requests once all settled after its line.
 */
export type FlowResult =
  | ({ kind: "turn" } & TurnOutcome)
  | { kind: "closing"; line: string; at_unix_ms: number }
  | { kind: "moved_on"; line: string; at_unix_ms: number }
  | ({ kind: "settled" } & PrSettlement);
/** One goal flow, oldest first in the record; the last is the current one (D-03, D-05, D-11). */
export type WorkFlow = { id: string; name: string; at_unix_ms: number; requests: WorkRequest[]; request_count: number; result: FlowResult | null };
/** Pull requests of this session (`child` null) or of one direct child's whole subtree (D-14), from the list its row draws. */
export type PrGroup = { child: WorkSession | null; name: string; pulls: SessionPull[] };
export type SessionRecord = {
  session: WorkSession; title: string; fallback_title: string; native_title: string | null; manual_title: string | null; state: string | null;
  cwd: string | null; project?: string | null; repository?: string | null; path: string | null; started_at_unix_ms: number | null; ended_at_unix_ms: number | null;
  status: RecordStatus | null; asks: MissedWork[]; /** The current flow's questions Hide AI folded (status-model.md, A question still waiting). */ folded_asks: MissedWork[]; flows: WorkFlow[]; omitted_requests: number;
  outputs: WorkOutput[]; pr_groups: PrGroup[]; pr_omitted?: number; children: SessionRecord[];
  /** The session's own plan, kept after it ends (PRD hide-plan B9, B21); its `pane_id` is empty. */
  plan?: PlanView;
};
/**
 * One conversation's open work in a project. A Hide Bot thread's conversation (`session.agent` `"hide-bot"`, `session_id` its number) carries `thread`,
 * whose chip names its lines in place of a session's; each line's `turn_offset` is then the thread item the turn answered (PRD bot-thread-analysis D-08, D-09, B9, B10).
 */
export type SessionWorkSummary = { session: WorkSession; title: string; fallback_title: string; native_title: string | null; manual_title: string | null; cwd: string | null; ended_at_unix_ms: number | null; open_missed: number; subtree_open_missed: number; missed: MissedWork[]; thread?: ThreadSource };
/** A View a record's session or a descendant opened: one tile of its 결과물 gallery (`RecordViewSnapshot`, PRD session-docs-and-assistant D-40). */
export type RecordView = {
  device_id: string;
  /** The checkout whose View list holds it. */
  checkout_path: string;
  display_id: string;
  kind: ViewDisplaySnapshot["kind"];
  label: string;
  path: string;
  url?: string;
  /** The kind of the file its editor tab holds; absent while none does. */
  document_kind?: DocumentKind;
  /** The first lines of the text document its editor tab holds. */
  lines?: string[];
  session: WorkSession;
};
export type SessionRecordSection = {
  session: WorkSession | null; loading: boolean; failure: string | null; record: SessionRecord | null;
  /** The Views the record's session tree opened, the one looked at last first; absent while there are none. */
  views?: RecordView[];
  /** The Views past the core's cap, counted. */
  views_omitted?: number;
};
/**
 * A session thread (PRD session-docs-and-assistant B25-B29): the record of one
 * agent pane's session read as ACP session updates, `sessionUpdate` naming the
 * variant and fields in camelCase, and the input box's words to that pane.
 * The core sends its state and the live page in `session_thread`, the kept
 * pages before it in `session_thread_history`, each on its own revision.
 */
export type ThreadUpdate = { sessionUpdate: string } & Record<string, unknown>;
/** A `hide` command the session ran, by what it made (`contracts/snapshot-wire-enums.json`: `session_thread_part_kind`, `session_thread_view_kind`); the screen looks its part up by these names (B26). */
export type ThreadPart =
  | { kind: "plan" }
  | { kind: "spawn"; name: string | null; intent: string | null; agent_id: string | null }
  /** `letter_kind` is `--kind` as typed and `reply_to` the letter it answers; absent from an older reader. */
  /** `to` is null for a reply (`hide letter reply <id>`) until the answer the call printed names its addressee, or, for an answer the shell cut, until the core reads it from the letter the call sent (`address_replies`); it stays null for a refused one and one the core cannot tell. */
  | { kind: "letter"; to: string | null; body: string | null; letter_kind?: string | null; reply_to?: string | null }
  /** `view_id`: the View the call's answer named, by which the session's View is found; null when it printed none (a refused open, an older reader). */
  | { kind: "view"; view: "browser" | "file" | "diff"; target: string; view_id?: string | null }
  | { kind: "mission"; mission: string | null };
/** Where a session a thread names runs: its pane as the agent rows key it, on its machine. */
export type ThreadSession = { pane_id: string; machine: string; name?: string };
/**
 * One page: its updates in record order, the parts of its tool calls by tool
 * call id, and where each session a letter, a spawn or a letter's sender
 * names runs, by the name as written; a name no live session answers to is absent.
 */
export type ThreadPage = {
  /**
   * The record file the page was read from and where the page begins in it, a byte offset: together its name, which a
   * page read in above or the live page joining the kept ones never changes, and a record replaced at the same path
   * never shares.
   */
  record: string;
  start: number;
  updates: ThreadUpdate[];
  parts: Record<string, ThreadPart>;
  sessions: Record<string, ThreadSession>;
};
/** `contracts/snapshot-wire-enums.json`: `session_thread_state`. */
export type SessionThreadState = "closed" | "loading" | "ready" | "failed";
/** Why the record could not be read (B27; `session_thread_failure`). */
export type SessionThreadFailure = "no_record" | "refused";
/** Whether the pane still runs the thread's session (`session_thread_pane`); input goes only to `same`. */
export type SessionThreadPane = "same" | "changed" | "gone";
/** The read of the page before the oldest (`session_thread_older`). */
export type SessionThreadOlder = "idle" | "loading" | "failed";
/** What became of the input box's words (`session_thread_input_state`): `queued` took them into the pane's waiting line; `reason` is a refusal's code. */
export type SessionThreadInput = { request_id: string; state: "sending" | "sent" | "queued" | "refused"; reason?: string };
/** Why a waiting line did not go (`input_queue_failure`, PRD desk-queue B23, B24). */
export type InputQueueFailure = "uncertain" | "device_unreachable" | "file_missing" | "refused";
/** One of the operator's waiting lines: its words and the names of its files; `sending` is on its way and has no ✕. */
export type InputQueueLine = { id: number; text: string; files: string[]; sending: boolean; failure?: InputQueueFailure };
/** What `모두 지우기` took, while `되돌리기` brings it back (until `until_unix_ms`). */
/** What `모두 지우기` took, while `되돌리기` can bring it back; `refused` says why the last `되돌리기` could not, the lines kept. */
export type InputQueueCleared = { count: number; until_unix_ms: number; refused?: "queue_full" | "queue_files_full" };
/**
 * The operator's words that wait for the pane's agent to rest (PRD desk-queue D-01, D-05): `waiting` sends one at
 * each rest, `paused` none until a line's `보내기` or `▶ 이어 보내기` (`input_queue_state`). `full` holds `max`.
 */
/** A move on a waiting line: ✕ and `보내기` take a line's id; `▶ 이어 보내기`, `모두 지우기` and `되돌리기` the whole line. */
export type QueueAction = "remove" | "send" | "resume" | "clear" | "restore";
/** `stalled`: the line typed last opened no turn the core could see, so the next waits for `▶ 이어 보내기` or the agent's next move. */
export type InputQueue = { state: "waiting" | "paused"; lines: InputQueueLine[]; max: number; full: boolean; stalled?: boolean; cleared?: InputQueueCleared };
/** Words left in the pane's terminal input, as the strip above the box shows them; `refused` after a send the core held back for them (`docs/delivery.md`, Words left in the terminal's input). */
export type ThreadLeftover = { text: string; refused: boolean };
/**
 * One field of a session's choice: `picked` in Hide (at the start or in the bar), named by the session's records and
 * `replied` with, or named and only `recorded` so far, which no reply has shown it ran with.
 */
export type ThreadChoiceValue = { value: string; from: "picked" | "replied" | "recorded" };
/** The model and effort a session runs with, each with where it came from (`ThreadChoice` in `hide-core/src/model/session_thread.rs`); absent where nothing says, which a bar shows as the agent's default (`threadChoice.ts`). */
export type ThreadChoice = { model?: ThreadChoiceValue; effort?: ThreadChoiceValue };

export type SessionThreadSection = {
  /** Advances with every open; an older page or an input answers only this one. */
  generation: number;
  state: SessionThreadState;
  pane_id: string | null;
  machine: string | null;
  failure: SessionThreadFailure | null;
  pane: SessionThreadPane;
  /** Whether the machine's node answers now; a thread whose node does not keeps what it read. */
  connected: boolean;
  has_older: boolean;
  older: SessionThreadOlder;
  /** The kept pages end before the record does: a find moved them to an older hit, so no live page is read until reading newer reaches the end or the screen reopens at the newest. */
  detached?: boolean;
  /** The read of the page after the newest kept one, while detached; never `capacity`. Absent reads as `idle`. */
  newer?: SessionThreadOlder;
  /** The page the session is still writing. */
  tail: ThreadPage | null;
  input: SessionThreadInput | null;
  /** The pane's waiting line; null while it holds none. */
  queue: InputQueue | null;
  /** Words the pane's terminal input holds; null while it holds none, absent from a core before the strip. */
  leftover?: ThreadLeftover | null;
  /** The model and effort the session runs with, each with where it came from. */
  choice: ThreadChoice;
};
/** The whole pages before the live one, oldest first. */
export type SessionThreadHistorySection = { generation: number; pages: ThreadPage[] };
/** Where a find's hit stands: its page, named as a page is (`record`, `start`), and its update's place there. */
export type ThreadFindHit = { record: string; start: number; update: number };
/** A Hide Bot conversation a find reads in place of the open session's: one thread's replies, or one bot's room of posts. */
export type BotConversation = { thread: number } | { room: string };
/**
 * A find over the open thread's whole record (`session_thread_find`), or over a Hide Bot conversation's (`bot`): `index` counts from the newest hit (0 while none is shown); an empty `term` is no find.
 * `truncated`: the record holds more than was searched, so the count is of its newer part. `unavailable_reason` (`unavailable`, `record_changed`) says why the search stopped short.
 * A bot conversation's hit is `item`: a thread's item id (its first post's too), or a room's thread number.
 */
export type SessionThreadFindSection = { generation: number; term: string; index: number; total: number; truncated: boolean; searching: boolean; unavailable_reason?: "unavailable" | "record_changed"; current?: ThreadFindHit; bot?: BotConversation; item?: number };
export type SessionSearchStatus = "current" | "working" | "done" | "needs_you" | "archived" | "retained";
export type SessionSearchCursor = { at_unix_ms: number; device_id: string; agent: string; session_id: string };
export type SessionSearchOptions = { request_id?: string | null; device_id?: string | null; project_root?: string | null; agent?: string | null; since_unix_ms?: number | null; until_unix_ms?: number | null; status?: SessionSearchStatus | null; include_titles?: boolean; include_flows?: boolean; cursor?: SessionSearchCursor | null };
export type SessionSearchMatch = { kind: "request" | "title" | "flow"; text: string; at_unix_ms: number; request_offset: number | null };
export type SessionSearchHit = { session: WorkSession; title: string; matched: string; at_unix_ms: number; cwd: string | null; project_root?: string | null; status?: SessionSearchStatus; matches?: SessionSearchMatch[]; match_count?: number; request_count?: number };
export type SessionWorkSearch = { query: string; options?: SessionSearchOptions; loading: boolean; failure: string | null; results: SessionSearchHit[]; next_cursor?: SessionSearchCursor | null };

/** A durable conversation intent, never a current pane or delivery target. */
export type SleepingSession = {
  sleep_id: string;
  node_id: string;
  /** The agent's own conversation id the sleep keeps; absent from a core before it was sent. */
  session_id?: string;
  checkout_path: string;
  kind: string;
  identity_label: string;
  group: string;
  phase: "saving_close" | "saving_close_ready" | "closing" | "close_unknown" | "sleeping" | "saving_wake" | "creating" | "saving_start" | "starting" | "wake_unknown" | "failed";
  since_unix_ms: number;
  reason: string | null;
  wake_available: boolean;
  checking: boolean;
  /** Why Hide put it to sleep, when its hover says so; absent otherwise. */
  cause?: SleepCause | null;
  /** The open wait it sleeps on (PRD core-wait B18); absent for one asleep with no wait. */
  wait?: SleepWait | null;
};

/** One archived root and the descendants archived with it (`ArchivedSessionSnapshot`, PRD session-archive). */
export type ArchivedSession = {
  id: string;
  device_id: string;
  project_root: string;
  project_label: string;
  checkout_path: string;
  phase: "archiving" | "close_failed" | "unknown" | "archived" | "deleting";
  /** Whether the row stands in `보관됨`; otherwise its root is live and the members show in its record (B24). */
  listed: boolean;
  archived_at_unix_ms: number;
  reason: string | null;
  /** The root carries the operator's ★ (PRD revisit-group B15). */
  starred?: boolean;
  /** The root first. */
  members: ArchivedMember[];
};
export type ArchivedMember = {
  session: WorkSession;
  agent_kind: string;
  title: string;
  depth: number;
  parent_session_id: string | null;
  last_line: string | null;
  pulls: { url: string; number: number; title: string; state: PrState }[];
  resume: "archived" | "queued" | "starting" | "failed" | "unknown" | "resumed";
  reason: string | null;
};

/** Retained letter and passive direct-input metadata with exact session proof. No bodies. */
export type OverviewGraphParty = { device_id: string; pane_id: string; session: string };
export type OverviewGraphLetter = { id: string; sender: OverviewGraphParty; recipient: OverviewGraphParty; kind: string; at_unix_ms: number };
export type OverviewGraphMetadata = {
  available: boolean;
  limit: number;
  retained_count: number;
  truncated: boolean;
  retention_ms: number;
  letters: OverviewGraphLetter[];
  sessions: { device_id: string; pane_id: string; session_digest: string; launch_model: string | null; launch_effort: string | null }[];
};

/**
 * One guest machine and its panes on this machine. A pane is drawn and typed
 * into by its `id`, `guest:<device_id>:pane:<pane>`, which is not the
 * `remote:` address of a pane on that machine.
 */
export type GuestPanes = {
  /** The guest's device id, the id `navigator.peers` names it by. */
  device_id: string;
  /** Its connection id. */
  key: string;
  /**
   * `folder`: the folder the pane was started in on this machine, once its node said it.
   * `name`: what the guest's core shows the pane by (its agent's label, else its tab's name), once it told one.
   * `branch`: the branch the guest's core says the pane stands on, once it told one.
   * `mark`: the mark the guest's core draws the pane's row with, while it is connected and has told one.
   * `agent`: the agent kind the guest's core says runs in the pane (`claude`, `codex`, ...), once it told one; absent for a plain terminal or an earlier build.
   */
  panes: { id: string; pane: string; since_unix_ms: number; folder?: string | null; name?: string | null; branch?: string | null; mark?: string | null; agent?: string | null }[];
};

/**
 * One piece of another machine's own work that waits on a person or is done,
 * as that machine told it (hide-core `peer_work::WorkRow`). `id` is the
 * work's id on its own machine, never a pane of this core's.
 */
export type PeerWorkRow = {
  id: string;
  group: "needs_you" | "done";
  title: string;
  agent_kind: string;
  place?: string | null;
  mark: string;
  status_code: string;
  detail?: string | null;
  read?: boolean;
  changed_at_unix_ms?: number | null;
  /**
   * Its second line as that machine's phones receive it, and what else the shared row rules read to word it (`detailLine`,
   * `lineText`); absent from a build before them, which is worded by `detail` and its status as before (mission-135 peer).
   */
  line?: { text: string; mode: LineMode; tone?: "warning" | "news" | "subtle"; pull_request?: number; pull_reference?: ChangeRequestRef | null; subject?: AskSubject } | null;
  turn?: Pick<RowTurn, "phase" | "left"> | null;
  /** What it asks the operator, as that machine's raised rows draw it on their second line (`AskLine`). */
  ask?: AgentRow["state"]["ask"];
  wait?: AgentWait | null;
  wait_count?: number;
  wait_subagents?: number;
  background_left?: number;
  children_left?: number;
  subagents_left?: number;
  asks_behind?: number;
};

/**
 * One of another machine's own mission, automation or Hide Bot lines in its 내 차례, as that machine told it
 * (hide-peer-protocol `told::WorkLine`, mission-135 peer): `kind` and `id` name it there, never a line of this core's.
 */
export type PeerWorkLine = {
  kind: string;
  id: string;
  title: string;
  detail?: string | null;
  changed_at_unix_ms?: number | null;
  /** The project it works in, as its row there names it; absent when none, and from a build before it. */
  place?: string | null;
  /** A mission line's mission as that machine's phones receive it, which the shared mission rules word here; absent past its bytes and from a build before it. */
  mission?: MissionBrief | null;
};

/**
 * What one connected machine this one opens told of its own work (hide-core `peer_work::PeerWork`): its agent rows'
 * counts and first rows, and its own lines' count and first lines, absent from a build before them.
 */
export type PeerWork = {
  device_id: string;
  key: string;
  needs_you: number;
  done: number;
  rows?: PeerWorkRow[];
  lines_needs_you?: number;
  lines?: PeerWorkLine[];
};

export type SnapshotRest = {
  overview_graph?: OverviewGraphMetadata;
  /** Every mission and its map (PRD software-factory-conductor). */
  missions?: MissionsSnapshot;
  /** The events of the mission open as a card tab on a desk (PRD mission-plan-visibility D-22). */
  mission_events?: MissionEventsSnapshot;
  /** The brief of the one node whose folded box was opened; `text` is null when it holds none. */
  mission_brief?: MissionBriefSnapshot;
  /** The whole answer the operator opened on a turn card (`runtime/turn_answer.rs`). */
  turn_answer?: TurnAnswerRead;
  /** Each pane's own plan (PRD hide-plan). */
  plans?: PlansSnapshot;
  git_worktrees_loading?: boolean;
  /** The Project tool's `남은 것`: the shown worktree's changes, read by its own path (PRD project-panel-results B9). */
  remains?: RemainsSnapshot | null;
  navigator?: {
    agent_scope?: AgentScope;
    /** The one notice list every screen draws and what each device's tile counts (hide-core `agent_state::notices`, mission-135). */
    notices?: import("./notices").Notices;
    /** How many siblings a tree shows under one parent before its "N more" (PRD agent-hierarchy-screens B12), held by the core. */
    siblings_shown?: number;
    focused_workspace_id?: string | null;
    focused_checkout_id?: string | null;
    /** The focused checkout's root, which the Explorer reveals under. */
    root_path?: string | null;
    /** History's registered-folder scope; it may be narrower than root_path. */
    changes_root_path?: string | null;
    workspaces?: Workspace[];
    inactive_projects?: InactiveProjectGroup[];
    /** Each device's projects with no agent and no sleeping conversation (D-01); opened by the `no_agents/<device>` fold key. */
    no_agent_projects?: InactiveProjectGroup[];
    agents?: AgentRow[];
    hide_ai_checkouts?: HideAiCheckout[];
    sleeping_sessions?: SleepingSession[];
    /** Newest archived first (D-09). */
    archived_sessions?: ArchivedSession[];
    devices?: Device[];
    /** The Hides this machine is paired with, as its daemon settled them (`peer_machines`); absent while there are none. */
    peers?: import("./pairing").Peer[];
    /** How this machine's own Hide takes an update and whether it keeps itself matched to the machines that open it (hide-core `OwnUpdates`, issue 3786); absent before its daemon told. */
    own_updates?: { takes: "auto" | "manual" | "source"; auto_match: boolean };
    /** The panes other machines' work runs in on this machine, by guest (hide-core `guest_panes`); absent while there are none. */
    guest_panes?: GuestPanes[];
    /** Each connected machine this one opens, with its own Needs You and Done (hide-core `peer_work`); absent while none told any. */
    peer_work?: PeerWork[];
    focused_device_id?: string | null;
  };
  connection?: { kind: string; state: string; target_id: string | null };
  task_operation?: TaskOperation | null;
  issue_work?: IssueWork;
  pr_work?: PrWork;
  repository_clone?: RepositoryClone | null;
  worktree_removal?: WorktreeRemoval | null;
  tab?: Tab;
  zoomed?: string | null;
  focused?: {
    pane_id?: string | null;
    /** The last operator `focus_pane` number the core applied, per page (`operatorFocus.ts`). */
    operator_focus?: { client_id: string; sequence: number }[];
  };
  pane_layouts?: PaneLayout[];
  /** What the core's pane floor says of the tabs on screen (docs/UI_BEHAVIOR.md, The pane floor); the shell only draws it. */
  pane_floor?: PaneFloor;
  terminal?: { headers?: Record<string, PaneHeader>; pane_id?: string | null; panes?: TerminalPane[]; input_requests?: InputRequest[] };
  ui_state?: {
    left_sidebar_visible?: boolean;
    device_rail_visible?: boolean;
    right_panel_visible?: boolean;
    right_panel_section?: string;
    workspace_registrations?: WorkspaceRegistration[];
    pane_text_scales?: Record<string, number>;
    editor_text_scale?: number;
    expanded_paths?: string[];
    /** Each SSH device's expanded Explorer folders; this machine's are `expanded_paths`. */
    device_expanded_paths?: Record<string, string[]>;
    /** The folder Add a project's folder list last showed on the core's machine (PRD device-add-project D-04). */
    add_project_folder?: string | null;
    /** The same for each device, by device id. */
    device_add_project_folders?: Record<string, string>;
    /** Projects whose checkouts the sidebar folds. */
    collapsed_workspace_ids?: string[];
    /** Checkouts whose agent rows the Projects list opened; absence is closed, where line two names the agents. */
    expanded_checkout_ids?: string[];
    /** Heads of another machine's work the operator folded, by its device id and the folder of the place it stands in (`""` outside every project); absence is open. */
    folded_guest_work?: { device_id: string; folder: string }[];
    session_collapsed_checkout_ids?: string[];
    /** Agents whose children the sidebar tree opened; absence is folded. */
    expanded_agent_pane_ids?: string[];
    /** Agents whose children the sidebar's 태스크 list opened, kept apart from the 프로젝트 tree's (PRD sidebar-task-lens D-48). */
    sessions_expanded_agent_pane_ids?: string[];
    /** Which list the sidebar shows (`contracts/snapshot-wire-enums.json`: `sidebar_lens`, D-10); absent reads as projects, retired `"prs"` as tasks. */
    sidebar_lens?: SidebarLens;
    /** How the 태스크 list groups (`task_view`, D-11); absent reads as status. */
    task_view?: TaskView;
    /** The project the sidebar's 태스크 list is narrowed to; absent or null is every project. */
    sidebar_project?: SidebarProject | null;
    /** Whether the sidebar's 태스크 list keeps only rows carrying a pull request; absent reads as false. */
    task_pr_only?: boolean;
    /** Per-device order, folded and hidden state for the sidebar's sections (`바로가기`, `봇`, `목록`; mission-170). */
    sidebar_sections?: SidebarSections;
    /** Practice mode's progress by chapter id (`practice_progress_set`): the chapter version played, the step reached, and whether the end was reached; absent reads as none. */
    practice?: Record<string, { version: number; step: number; finished: boolean }>;
    /** The sidebar's invitation to practice was closed with its × (`practice_invite_close`); absent reads as open. */
    practice_invite_closed?: boolean;
    /** The Overview Work map's remembered choices; absent reads as the defaults. */
    overview_graph?: OverviewGraphChoices;
    selected_path?: string | null;
    selected_pane_id?: string | null;
    accent_hex?: string;
    /** `system`, `light` or `dark`; the page reads anything else as Dark. */
    theme?: string;
    /** Whether list rows and tabs draw the agent's logo (`contracts/snapshot-wire-enums.json`: `agent_logo_mode`); absent reads as hidden. */
    agent_logo_mode?: AgentLogoMode;
    /** How agent panes draw their turn row (`contracts/snapshot-wire-enums.json`: `pane_turn_row_mode`); absent reads as one line. */
    pane_turn_row_mode?: PaneTurnRowMode;
    /** `hide` or `neutral` (`contracts/snapshot-wire-enums.json`: `color_theme`); the page reads anything else as Hide. */
    color_theme?: string;
    /** Where a plain click on a web link opens (`contracts/snapshot-wire-enums.json`: `link_open`); absent, as from an older core, reads as Hide. */
    link_open?: LinkOpen;
    /** Core-confirmed explicit choice; null follows this client's system language. */
    interface_language?: "en" | "ko" | "zh-CN" | "ja" | null;
    /** The first-run agent choice (`contracts/snapshot-wire-enums.json`: `agent_onboarding`): absent until this Mac's kit answered, `pending` while its kit record waits for the operator's answer. */
    agent_onboarding?: "pending" | "done" | null;
    /** The agents left on in that choice. */
    agent_onboarding_agents?: string[];
    /** The first-run wizard's progress (PRD first-run-onboarding D-07): absent on a Mac that never had one; another flow `version` is not this build's to show. */
    first_run?: FirstRun | null;
    first_run_choices?: FirstRunChoices;
    /** Settings > Notifications' Notify me when an agent needs me (D-21); the desktop app shows agent notifications only while it is on. */
    desktop_notifications?: boolean;
    product_analytics_enabled?: boolean;
    /** Settings > General's gray counts on the tool rail's Project and Hide AI icons; absent reads as on. */
    rail_counts_shown?: boolean;
    usage?: UsagePreferences;
    /** The screens whose one-line introduction was shown (B43). */
    screen_intros_seen?: ScreenIntro[];
    font_size?: number;
    /** Every terminal's base size in pixels, 10 to 24, that a pane's own text scale multiplies. */
    terminal_font_size?: number;
    /** The installed font every terminal draws in ahead of the `--font-mono` token, as typed; empty for the token alone (`terminalFonts.ts`). */
    terminal_font_family?: string;
    /** The sidebar's width in CSS pixels, 220 to 440; the core refuses anything else (PRD sidebar-typography D-09). */
    sidebar_width?: number;
    /** The desktop app's macOS pane chords, in the removed native app's format. */
    shortcut_bindings?: Record<string, string>;
    browser_shortcut_bindings?: Record<string, string>;
    /** Sleep idle agents after this many hours; null or absent is Never (PRD agent-sleep). */
    agent_sleep_after_hours?: number | null;
    /** Each local project's chosen issue source (`github` or `local`) by path; absent is the default. */
    project_issue_sources?: Record<string, string>;
    project_base_branches?: Record<string, string>;
    project_settings?: Record<string, ProjectSettings>;
    project_settings_writes?: Record<string, ProjectSettingsWrite & { device_id: string; root: string }>;
    issue_settings?: IssueSettings;
    conductor_settings?: ConductorSettings;
    /** Settings › Agents › 권한 of this machine's agents by adapter id; an agent with none has full access. */
    agent_permissions?: Record<string, AgentPermission>;
    /** The same for each registered device's agents, by device id. */
    device_agent_permissions?: Record<string, Record<string, AgentPermission>>;
    agent_start?: AgentStartChoice;
    /** The checkouts last brought to the front, newest first, up to ten (PRD cmdk-recent). */
    recent_checkouts?: RecentCheckout[];
    /** The places the operator has been, newest first, up to fifty: the recent place cycle's order (issue 301). */
    recent_places?: RecentPlace[];
    [key: string]: unknown;
  };
  status?: {
    server_discovery?: { loading: boolean; failure: string | null };
    engine?: EngineStatus;
    /** What this machine's Herdr save offers to move into Hide's own engine; absent when nothing (B11). */
    herdr_import?: HerdrImport | null;
    /** What each device of Hide's own engine offers, each naming its `device` (B18). */
    herdr_import_devices?: HerdrImport[];
    remote?: RemoteStatus[];
    environment?: EnvironmentStatus[];
    agent_hooks?: AgentHooks;
    background_ai?: BackgroundAi;
    /** The Host entries Add device lists, read on an `ssh_hosts_list` event (PRD settings-cleanup D-19). */
    ssh_hosts?: SshHosts;
    /** The operator's agent definition files left out, with why (PRD engine-bundle-3-core-owns D-17, B24); absent until the core has read them. */
    agent_definitions?: AgentDefinitions | null;
    machine_profiles?: MachineProfiles;
    /** What Settings › Agents' last profile request came to; absent until one was made. */
    agent_profile_answer?: AgentProfileAnswer;
    /** Each computer copying its settings onto this one, by its key, while it is connected (mission-121): its preview, how each chosen item ended and what is left to do here. */
    settings_copy?: Record<string, import("./settingsCopy").SettingsCopy>;
    /** What the latest store requests came to, oldest first and bounded; a request finds its own by id (PRD skill-mcp-manager). */
    store_answers?: StoreAnswer[];
    /** The installs and updates agents asked for that wait on the operator's confirm (B32). */
    store_asks?: StoreAsk[];
    /** The core's final automatic start choice for each project and agent. */
    start_profiles?: Record<string, { device_id: string; root: string; profiles: Record<string, string> }>;
    diagnostics?: CoreDiagnostic[];
    async_operations?: AsyncOperation[];
    /** Bounded read-only hover text; never an attachment or a focus request. */
    pane_move_preview?: { request_id: string; tab_id: string; phase: "preparing" | "ready" | "failed"; panes: { pane_id: string; text: string }[]; message?: string | null } | null;
    tab_rename?: { request_id: string; tab_id: string; label: string; phase: "pending" | "succeeded" | "failed" } | null;
    /** The answer to the last `session_rename` (`SessionNameField`). */
    session_rename?: { request_id: string; phase: "succeeded" | "failed" } | null;
    /** The answer to the last `mission_rename` (`MissionTitleField`), with the refusal's code when it failed. */
    mission_rename?: { request_id: string; phase: "succeeded" | "failed"; reason?: string | null } | null;
    pane_focus_request?: PaneFocusRequest | null;
    /** The answers to the latest `browser_open` events that named themselves, oldest first and bounded. */
    browser_opens?: import("./viewLayout").BrowserOpenReceipt[];
    /** The latest 마무리 맡기기 presses, oldest first and bounded (PRD project-panel-results B12, B13). */
    stray_hand_offs?: StrayHandOff[];
    /** The adds that named a request id (Add a project's importable list), oldest first and bounded, each with its own outcome (PRD device-add-project B25). */
    project_adds?: ProjectAddReceipt[];
    /** The core's most recent failure; the shell logs its detail (B5). */
    last_error?: { kind: string; message: string; retryable: boolean; occurred_at: number; request_id?: string | null; confirm?: string | null; home?: true; /** The pane a terminal's failure is about. */ pane_id?: string } | null;
  };
  recent_closed?: RecentClosed;
  explorer_operation?: ExplorerOperation | null;
  /** The front Workspace's layout and tools (S6 D-10); absent when no Workspace is in front. */
  workspace_view?: import("./workspace").WorkspaceView | null;
  desk_view?: DeskViewSnapshot | null;
  /** All retained Browser Views, including those outside the front Workspace. */
  /**
   * `tray`: the Agent tab whose desk holds the page, absent for one on no desk, which still loads (PRD lane-desk-pair-view D-37).
   * `url` and `load`: a web page's address and the load the core last asked of it, so the host loads a page no desk on screen shows (B32); null and 0 for an outside HTML file.
   */
  browser_views?: { device_id: string; path: string; view_id: string; area_id: string; tray?: string | null; url?: string | null; load?: number }[];
  /** Positive connected Workspace area authority from the core, including empty areas; incarnation changes on revoke/regrant. */
  browser_scopes?: { device_id: string; path: string; area_id: string; incarnation: number }[];
  /** The desktop grants every outside file's tab stands on, across every Workspace; absent while none does. */
  external_grants?: string[];
};

/**
 * The SSH device the operator selected, or null while this machine is the
 * context. With one selected, the local tabs are not what the operator is
 * looking at, so the shell neither draws them nor sends them pane commands
 * (PRD S5 B19), the way the native shell's remote context works.
 */
/**
 * The core's own node id: the row of kind `local`, which the core names by
 * its machine's id. Before the snapshot names it the id is empty, which an
 * event carries as no `device_id`, and the core reads that as its own node.
 */
export function localDeviceId(rest: SnapshotRest | null): string {
  return rest?.navigator?.devices?.find((device) => device.kind !== "remote")?.id ?? "";
}

export function focusedRemoteDevice(rest: SnapshotRest | null): Device | null {
  const id = rest?.navigator?.focused_device_id;
  if (!id) return null;
  return rest?.navigator?.devices?.find((device) => device.id === id && device.kind === "remote") ?? null;
}

export function focusedCheckout(rest: SnapshotRest | null): Checkout | null {
  const id = rest?.navigator?.focused_checkout_id;
  if (!id) return null;
  for (const workspace of rest?.navigator?.workspaces ?? []) {
    const checkout = workspace.checkouts.find((c) => c.id === id);
    if (checkout) return checkout;
  }
  return null;
}

/**
 * The Agent tabs the front Workspace's screen can stand for: the focused checkout's, and those of every connected
 * device's session, whose pane a Workspace of that device shows (B31). Focus mode's left pane and the desk's list find
 * their tab here.
 */
export function frontTabs(rest: SnapshotRest | null): Tab[] {
  return [focusedCheckout(rest), ...(rest?.status?.remote ?? []).flatMap((row) => row.session?.workspaces.flatMap((workspace) => workspace.checkouts) ?? [])]
    .flatMap((checkout) => checkout?.tabs ?? []);
}

/**
 * Every project the core's catalog carries: this machine's and registered ones
 * in the navigator, then each device's engine session. The core looks a
 * checkout up in the same two places (`catalog_checkout`); device ids are
 * scoped, so one id never names checkouts on two machines.
 */
export function catalogWorkspaces(rest: SnapshotRest | null): Workspace[] {
  return catalogOf(rest?.navigator?.workspaces, rest?.status?.remote);
}

/** A listed checkout with its project and its machine (PRD desk-2-ui B19, B35, B37). */
export type CheckoutPlace = { device: string; workspace: string; checkout: Checkout };

/** Every listed checkout: this machine's, then each connected device's. */
export function checkoutPlaces(rest: SnapshotRest | null): CheckoutPlace[] {
  return catalogWorkspaces(rest).flatMap((workspace) => workspace.checkouts.map((checkout) => ({ device: workspace.device_id, workspace: workspace.id, checkout })));
}

/** The checkout at `root` on `device`, null when it is not listed. */
export function checkoutAtRoot(rest: SnapshotRest | null, device: string, root: string): CheckoutPlace | null {
  return checkoutPlaces(rest).find((place) => place.device === device && place.checkout.path === root) ?? null;
}

/** The checkout whose tab holds `paneId`, null when no listed tab does. */
export function checkoutOfPane(rest: SnapshotRest | null, paneId: string): CheckoutPlace | null {
  return checkoutPlaces(rest).find((place) => place.checkout.tabs.some((tab) => tab.panes.some((pane) => pane.id === paneId))) ?? null;
}

/** The pane row of `paneId` as its tab lists it, local or on a device, for the ancestor path (PRD desk-2-ui B47). */
export function paneRowOf(rest: SnapshotRest | null, paneId: string): PaneRow | null {
  for (const place of checkoutPlaces(rest)) {
    for (const tab of place.checkout.tabs) {
      const pane = tab.panes.find((one) => one.id === paneId);
      if (pane) return pane as PaneRow;
    }
  }
  return null;
}

const listedOf = new WeakMap<readonly Workspace[], Workspace[]>();

/**
 * The projects a person picks from: every one but an automation's own
 * folder, which the core registers only so its runs can start there (PRD
 * automations D-08, B30). The same array while none is unlisted, and one
 * kept list per source array, so a store selector that returns it is stable.
 */
export function listedWorkspaces(workspaces: Workspace[]): Workspace[] {
  if (!workspaces.some((workspace) => workspace.unlisted)) return workspaces;
  let listed = listedOf.get(workspaces);
  if (!listed) {
    listed = workspaces.filter((workspace) => !workspace.unlisted);
    listedOf.set(workspaces, listed);
  }
  return listed;
}

/** `catalogWorkspaces` as a person picks from it: every project but an automation's own folder (`listedWorkspaces`). */
export function listedCatalog(rest: SnapshotRest | null): Workspace[] {
  return listedWorkspaces(catalogWorkspaces(rest));
}

/** `catalogWorkspaces` from the two fields it reads, for a component that subscribes to those alone. */
export function catalogOf(workspaces: Workspace[] | undefined, remote: RemoteStatus[] | undefined): Workspace[] {
  return [...(workspaces ?? []), ...(remote ?? []).flatMap((row) => row.session?.workspaces ?? [])];
}

export function checkoutById(rest: SnapshotRest | null, id: string): Checkout | null {
  for (const workspace of catalogWorkspaces(rest)) {
    const checkout = workspace.checkouts.find((c) => c.id === id);
    if (checkout) return checkout;
  }
  return null;
}

/** The device a catalog checkout lives on; the core's own node for one it does not list. */
export function deviceOfCheckout(rest: SnapshotRest | null, id: string): string {
  return catalogWorkspaces(rest).find((workspace) => workspace.checkouts.some((c) => c.id === id))?.device_id ?? localDeviceId(rest);
}

/**
 * The checkout the operator is looking at: this machine's focus while it is
 * the selected device, otherwise that device's own engine focus, which the core
 * follows (`front_checkout`).
 */
export function frontCheckout(rest: SnapshotRest | null): Checkout | null {
  const device = focusedRemoteDevice(rest);
  if (!device) return focusedCheckout(rest);
  const session = rest?.status?.remote?.find((remote) => remote.target_id === device.id)?.session;
  const id = session?.focused_checkout_id;
  if (!id) return null;
  return session?.workspaces.flatMap((workspace) => workspace.checkouts).find((c) => c.id === id) ?? null;
}

export function visibleTab(checkout: Checkout | null): Tab | null {
  if (!checkout?.active_tab_id) return null;
  return checkout.tabs.find((tab) => tab.id === checkout.active_tab_id) ?? null;
}

export function layoutForTab(rest: SnapshotRest | null, tabId: string | null): PaneLayout | null {
  if (!tabId) return null;
  return rest?.pane_layouts?.find((layout) => layout.tab_id === tabId) ?? null;
}

/**
 * The core's editor section when the active View area shows an open
 * document, else null: a chord that could mean the document or the pane
 * (⌘F, text size) reads null as "the terminal owns it".
 */
export function editorFor(editor: EditorSnapshot | null): EditorSnapshot | null {
  return editor?.active_tab_id ? editor : null;
}

/** The editor tab (document) with this id, or null once the core closed it. */
export function editorTabFor(editor: EditorSnapshot | null, tabId: string | null): EditorTabSnapshot | null {
  if (!tabId) return null;
  return editor?.tabs.find((tab) => tab.id === tabId) ?? null;
}

const NO_PATHS: string[] = [];

/** One agent's 권한 on one machine (`hide-core/src/agent_permission.rs`). */
export type AgentPermission = { mode: "full" } | { mode: "ask" } | { mode: "custom"; text: string; options: string[] };

const FULL_ACCESS: AgentPermission = { mode: "full" };

/** An agent's 권한 on a machine; full access when the core has saved none. */
export function agentPermission(rest: SnapshotRest | null, deviceId: string, agentId: string): AgentPermission {
  const state = rest?.ui_state;
  const saved = deviceId === localDeviceId(rest) ? state?.agent_permissions : state?.device_agent_permissions?.[deviceId];
  return saved?.[agentId] ?? FULL_ACCESS;
}

/**
 * What the Explorer draws: the selected device, the checkout in front on it,
 * and that device's expanded folders. A path is only ever read against its
 * own device, so the same path on two machines never shares a row (S5.5 B2).
 */
export function explorerContext(rest: SnapshotRest | null): { device: string; checkout: Checkout | null; expanded: string[] } {
  const device = focusedRemoteDevice(rest)?.id ?? localDeviceId(rest);
  return {
    device,
    checkout: frontCheckout(rest),
    expanded: expandedOn(rest, device),
  };
}

/** One device's expanded Explorer folders, by absolute path (S5.5 B2); the same set for any checkout on it. */
export function expandedOn(rest: SnapshotRest | null, device: string): string[] {
  const state = rest?.ui_state;
  return (device === localDeviceId(rest) ? state?.expanded_paths : state?.device_expanded_paths?.[device]) ?? NO_PATHS;
}

/** The changes of the checkout a listing belongs to, or null when they are another checkout's. */
export function changesFor(changes: ChangesSnapshot | null, rootPath: string | null): ChangesSnapshot | null {
  if (!changes || !rootPath || changes.root_path !== rootPath) return null;
  return changes;
}

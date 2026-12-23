import type { AgentScope } from "./agentScope";
import type { ProjectSettings, ProjectSettingsWrite } from "./projectSettings";
// The parts of the core's `rest` section the web shell reads, typed as the
// core serializes them (hide-core/src/model.rs), plus the pure selectors that
// resolve the operator's focused checkout, its visible tab and that tab's
// layout. Every selector is a lookup: the snapshot carries every tab's layout,
// so a tab switch never draws a waiting state (PRD S2 B3).

import type { AgentLogoMode, DeskMentionThread, DeskThreadHeadFlags, DeskThreadOpener, DeskThreadOrigin, DeskThreadPlace, DeskThreadsPage as WireThreadsPage, DeskThreadsRead, DeskOutsidePlace, LinkOpen, PaneTurnRowMode, UsagePreferences } from "./generated/hided-ws";
import type {
  AddedAgent, AgentProfileAnswer, AgentSleep, AgentStatusCode, AgentWait, ArchivedSession, AskSubject,
  AsyncOperation, BackgroundAi, ChangeRequestRef, ChangesSnapshot, Checkout, ConductorSettings, DescendantCounts,
  DetailItem, EditorSnapshot, EditorTabSnapshot, ExplorerOperation, FirstRun, FirstRunChoices, ForkSource, HumanKind,
  InactiveProjectGroup, InputQueueCleared, InputQueueFailure, InputRequest, IssueReference, IssueSettings, IssueWork,
  Kit, LabelEnd, LookAt, MachineProfiles, Mission, MissionAttention, MissionAttentionReason, MissionBriefSnapshot,
  MissionEventsSnapshot, MissionGate, MissionLettersHeldFor, MissionNode, MissionNodeMerge, MissionNodePr,
  MissionNodeWork, MissionStatus, MissionWaitTarget, MissionsSnapshot, OverviewGraphChoices, OverviewGraphMetadata,
  PaneFloor, PaneFocusRequest, PaneHeader, PaneLayout, PaneRow, PlansSnapshot, PrState, PrWork, ProjectAddReceipt,
  PullRequest, RaiseVerb, RaisedAsk, RecentCheckout, RecentClosed, RecentPlace, RemainsSnapshot, RepositoryClone,
  RequestVerb, RowMark, ScreenAsks, ScreenIntro, SessionPull, SessionPulls, SidebarLens, SidebarProject,
  SidebarSection, SidebarSections, SleepCause, SleepWait, StatusTone, StoreAnswer, StoreAsk, StrayHandOff, Tab,
  TaskOperation, TaskView, TerminalPane, ThreadCapability, ThreadChoice, ThreadUpdate, ToolWork, ViewLayoutSnapshot,
  WorkSession, Workspace, WorkspaceRegistration, WorktreeRemoval, WslDistribution,
} from "./generated/snapshot";

export type { DeskOutsidePlace, DeskThreadHit, DeskThreadSpot, DeskThreadsRead, DeskThreadsSearch, DeskThreadOpener, DeskThreadOrigin, DeskThreadPlace, DeskThreadStart } from "./generated/hided-ws";

// Generated from the core's own types (contracts/README.md, Snapshot types).
export type {
  AddedAgent, AgentActionRefusal, AgentChip, AgentProfileAnswer, AgentProfileInstall, AgentProfileLogin,
  AgentProfileWire, AgentProfilesState, Runtime as AgentRuntime, AgentSleep, AgentSleepAction, AgentStatusCode, AgentUpdate,
  AgentWait, AiFallback, AiProfileModels, AiProvider, AiRefusal, AiWeekly, ArchivedMember, ArchivedSession,
  AskSubject, AsyncOperation, BackgroundAi, BacklogFailure, BacklogItem, BacklogOrigin, BacklogUndo, BotConversation,
  BotThreadRef, BranchDiff, BranchLoss, CacheLayer, ChangeRequestRef, ChangedFileSnapshot, ChangedFileStatus,
  ChangesSnapshot, Checkout, CheckoutAgentSummary, CleanupCellResult, CleanupCellSkip, CleanupInUse,
  CleanupResultCode, CleanupRow, CodedFailure, CodexDaemonOff, ConductorCandidate, ConductorSettings, DeletionBlock,
  DeletionDiscard, DeletionGate, DeletionWarning, DescendantCounts, DetailItem, DiffNotice, DiffSnapshot, DiskCell,
  DiskCleanup, DiskCleanupPhase, DiskLayers, DocumentKind, DocumentsSection, EditorConflictSnapshot,
  EditorDocumentSnapshot, EditorOpeningSnapshot, EditorSaveSnapshot, EditorSnapshot, EditorTabKind,
  EditorTabSnapshot, ExplorerOperation, ExtraQuery, FirstRun, FirstRunChoices, FirstRunProjectForm, FirstRunStep,
  FirstRunWay, FlowResult, ForkSource, GithubFailureCategory, GithubSearch, GithubSearchResult, GithubStatus,
  GlobalInstructionUnusable, GraphProjectKey, GraphScope, GraphSessionKey, HostDeclaration, HostOperation, HumanKind,
  InactiveProjectGroup, InputQueue, InputQueueCleared, InputQueueFailure, InputQueueLine, InputRequest, Issue,
  IssueComment, IssueDetail, IssueLabel, IssueLink, IssueReference, IssueSettings, IssueWork, Kit, KitAgent,
  KitAgentAvailability, KitComponent, KitComponentId, KitComponentState, KitFeatureId, KitPiece, KitProblem,
  KitRefusal, KitRefusalCause, KitStateVariable, KitUnavailable, KitWhy, LabelEnd, LabelEnd as WorkEnd, LayoutNode,
  LineageStep, LinkFileState, LinkIssueSource, LinkPanel, LinkSessionRole, LinkSummaries, LinkTarget, LinkedSession,
  LinkedView, LookAt, MachineAgentProfiles, MachineProfile, MachineProfileRefusal, MachineProfiles, MarkCounts,
  McpPastedServer, McpPreview, McpReach, McpServer, MemoryAction, MemoryAsk, MemoryCard, MemoryCardKind,
  MemoryChange, MemoryDocument, MemoryDocumentComparison, MemoryPromotionState, MemoryQuestion, MemoryRow,
  MemorySection, MemoryStartFailure, MemoryUndoBlocked, MemoryUnread, MergeState, MissedWork, Mission, MissionAnswer,
  MissionAnswerFailure, MissionAnswerHold, MissionAnswerState, MissionAttention, MissionAttentionReason,
  MissionAttentionTo, MissionBlocked, MissionBriefSnapshot, MissionCheckRule, MissionChecker, MissionCriterion,
  MissionCriterionKind, MissionCriterionState, MissionDelivery, MissionEvent, MissionEventKind,
  MissionEventsSnapshot, MissionFixReason, MissionGate, MissionGateState, MissionGateVia, MissionGateWhen,
  MissionHeldCellReason, MissionHeldLetters, MissionHeldNode, MissionHideAction, MissionHideMark, MissionIssue,
  MissionLanding, MissionLandingAction, MissionLettersHeldFor, MissionMapFlow, MissionMergeBy, MissionMergeStep,
  MissionNetParent, MissionNode, MissionNodeKind, MissionNodeLaunch, MissionNodeMerge, MissionNodePr,
  MissionNodePreset, MissionNodeRepo, MissionNodeStack, MissionNodeStatus, MissionNodeWait, MissionNodeWarning,
  MissionNodeWork, MissionOperatorAction, MissionOutside, MissionQuestion, MissionRecordedRole, MissionRepo,
  MissionReviewRounds, MissionSafetyNet, MissionScope, MissionSkip, MissionStatus, MissionStopCause, MissionStrength,
  MissionTurnAsk, MissionVerdict, MissionWaitOutcome, MissionWaitTarget, MissionWaitingOn, MissionWarningKind,
  MissionWorker, MissionsSnapshot, OpenedView, OverviewGraphChoices, OverviewGraphFocus, OverviewGraphLetter,
  OverviewGraphMetadata, OverviewGraphParty, PaneBand, PaneChildren, PaneConnection, PaneConnectionReason, PaneFind,
  PaneFindRoute, PaneFloor, PaneFloorRefusal, PaneFocusRequest, PaneFork, PaneHeader, PaneLayout, PaneNotice,
  PaneReopenFailure, PaneRow, PaneTurnRequest, PlanDelegation, PlanDelegationState, PlanEvidence, PlanOutput,
  PlanProgress, PlanReview, PlanStep, PlanStepStatus, PlanView, PlansSnapshot, PrCard, PrFeedback, PrGroup, PrLink,
  PrMergeMethod, PrReviewer, PrReviewerState, PrSettlement, PrState, PrWork, PrWrite, ProjectAddReceipt,
  ProjectAgentPresence, ProjectDisk, ProjectDiskLayers, ProjectIssues, ProjectMemory, ProjectSuggestions,
  ProjectTasks, PullRequest, PullRequestWork, Purpose, RaiseVerb, RaisedAsk, RecentCheckout, RecentClosed,
  RecentClosedPending, RecentPlace, RecordStatus, RecordView, RemainsSnapshot, RemovalNotice, RemovalStop, RepoPr,
  RepositoryClone, RepositoryRef, RequestVerb, RowMark, RunAsk, RunSeen, ScreenAsks, ScreenIntro, SessionPull,
  SessionPulls, SessionRecord, SessionRecordSection, SessionSearchCursor, SessionSearchHit, SessionSearchMatch,
  SessionSearchOptions, SessionSearchStatus, SessionThreadFailure, SessionThreadFindSection,
  SessionThreadHistorySection, SessionThreadInput, SessionThreadOlder, SessionThreadPane, SessionThreadSection,
  SessionThreadState, SessionWorkSearch, SessionWorkSummary, SidebarLens, SidebarProject, SidebarSection,
  SidebarSections, SleepCause, SleepWait, StatusTone, StoreAdoptConfirmation, StoreAnswer, StoreAsk, StoreCell,
  StoreCellFailure, StoreCellState, StoreChange, StoreChangeOutcome, StoreColumn, StoreFile, StoreFoundCopy,
  StoreFoundSkill, StoreItem, StoreItemKind, StorePassRefusal, StorePreview, StoreRefusalCause, StoreReport,
  StoreSource, StoreSourceSpec, StoreTrash, StoreTrashCause, StoreUnmanaged, StoreUpdateDiff, StoreVersion,
  StrayHandOff, StripTab, SuggestionApplyMode, SuggestionAttemptPhase, SuggestionAttemptPurpose, SuggestionBasis,
  SuggestionBranch, SuggestionEvidence, SuggestionGroup, SuggestionImprovementKind, SuggestionLocal,
  SuggestionLocalFailure, SuggestionMemory, SuggestionOutcome, SuggestionPlan, SuggestionQuantity, SuggestionRow,
  SuggestionSettings, SuggestionSignal, SuggestionSignalSetting, SuggestionState, SuggestionsSection,
  SuggestionsStatus, Tab, TabAgent, Task, TaskOperation, TaskRef, TaskSource, TaskSubIssue, TaskSubIssues, TaskView,
  TerminalPane, ThreadCapability, ThreadChoice, ThreadChoiceValue, ThreadFindHit, ThreadLeftover, ThreadPage,
  ThreadPart, ThreadSession, ThreadSource, ThreadUpdate, ToolWork, TurnOutcome, ViewAreaSnapshot, ViewComment,
  ViewCommentAnchor, ViewDisplaySnapshot, ViewDisplayState, ViewFeedback, ViewFeedbackGroup, ViewFeedbackSend,
  ViewFeedbackSendReason, ViewFeedbackSendState, ViewLayoutSnapshot, ViewNode, ViewOpener, ViewRect, ViewReopen,
  ViewSplitSnapshot, WorkFlow, WorkOutput, WorkRequest, WorkSession, Workspace, WorkspaceRegistration, WorktreeDisk,
  WorktreeRemoval, WorktreeRow, WslDistribution,
} from "./generated/snapshot";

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

/** A checkout Hide AI made for an agent it started, joined to a checkout by device and path. */
/** A checkout Hide made for Hide AI's agent, or for one a connection started (`tool`, its name). */
export type HideAiCheckout = { device_id: string; path: string; task?: HideAiTask; tool?: string };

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

/** Every screen only a person ends, which the compiler holds complete. */
const ASKS_ON_SCREEN: Record<ScreenAsks, true> = { folder_trust: true, sign_in: true, another_account: true, refused_send: true, usage_limit: true };
export const SCREEN_ASKS = Object.keys(ASKS_ON_SCREEN) as readonly ScreenAsks[];

/** The questions a row's session put to the operator that still wait (`OpenAsksSnapshot`). */
export type OpenAsks = { session: WorkSession; items: OpenAsk[] };
/** One question that still waits on the operator; `id` is the record's, which 무시하기 names; `quote` is the sentence of the agent's answer that asks it, absent on one recorded before Hide kept it. */
export type OpenAsk = { id: string; text: string; at_unix_ms: number; quote?: string };

/**
 * The person's turn a row leads with (`HumanTurnLead`, PRD ask-human D-09,
 * D-17, D-20): on the agent that declared it and on its lineage root. Done
 * settles `id`; `device_id` is where the declaring pane runs, absent for
 * this machine, and Done waits while it is not connected (D-21).
 */
export type HumanTurnLead = { id: string; kind: HumanKind; place: string; pane_id: string; title: string; device_id?: string; since_unix_ms: number | null; own: boolean };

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
  /** How the label read the turn's end. */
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

/** Where the pane menu's fork puts the fork: its own tab, or beside the source. */
export type ForkPlacement = "tab" | "side";

/**
 * The agent kind and each kind's model the last start chose (`ui_state.agent_start`,
 * PRD home-device-rail D-18): every start surface preselects them. Null kind and no
 * model mean the CLI's own default.
 */
export type AgentStartChoice = {
  kind: string | null;
  models: Partial<Record<string, string>>;
};

/** The sidebar's movable sections in default order (mission-170). */
export const SIDEBAR_SECTIONS = ["shortcuts", "bots", "list"] as const satisfies readonly SidebarSection[];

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

/** Every reason a node waits on someone to look (PRD mission-node-simple D-04), which the compiler holds complete. */
const ATTENTION_REASONS: Record<MissionAttentionReason, true> = {
  merged_unproven: true, worker_ended: true, pr_closed: true, unplanned_pr: true, conductor_failed: true, wake_refused: true, close_refused: true, human_gate: true,
  not_started: true, warning_stood: true, wait_stood: true, ci_failed: true, mission_cancelled: true, node_dropped: true, wait_expired: true,
};
export const MISSION_ATTENTION_REASONS = Object.keys(ATTENTION_REASONS) as readonly MissionAttentionReason[];

/** `T` as a build from before `K` writes it: those fields left out. */
type Older<T, K extends keyof T> = Omit<T, K> & Partial<Pick<T, K>>;

/** A standing cell only a build from before 2026-11-28 names in the safety net, which a phone or a paired machine may still read from one. */
export type OlderHeldCellReason = "ci_cancelled" | "changes_requested" | "outside_failed";

export type BriefAttention = Older<Omit<MissionAttention, "choices">, "unmet_nodes">;
export type BriefGate = Older<MissionGate, "when">;
/** A node's pull request as those rules read it. */
export type BriefPull = Older<MissionNodePr, "repo" | "reference">;
export type BriefMerge = Older<MissionNodeMerge, "prs" | "pulls">;

/**
 * What the mission rules both screens share read of a node (`missionEntry`, `turnItems`, `missionCells`): the desktop's `MissionNode` and the
 * phone's trimmed one (`hided/src/mobile/missions.rs`) both carry it, so one rule groups a mission wherever it is drawn. A phone reads a Mac of
 * the same `PHONE_PROTOCOL` built earlier, so a field added since may be left out; its nodes carry no `choices`, since it takes none.
 */
export type MissionNodeBrief =
  & Older<Pick<MissionNode, "key" | "title" | "kind" | "preset" | "icon" | "depends_on" | "status" | "blocked" | "pr" | "pr_reference" | "pr_state" | "landing" | "agent_runtime" | "wait">, "pr_reference" | "agent_runtime" | "wait">
  & {
    attention: BriefAttention | null;
    gate?: BriefGate;
    merge?: BriefMerge;
    work?: { state: MissionNodeWork["state"] } | null;
    repos?: readonly ({ key: string } | string)[];
  };
/** What those rules read of a mission, and so what the phone receives of one. */
export type MissionBrief<N extends MissionNodeBrief = MissionNodeBrief> =
  & Older<Pick<Mission, "id" | "status" | "decision" | "answer" | "answer_failed" | "landing_order" | "created_at_unix_ms" | "closed_at_unix_ms" | "conductor_letters" | "safety_net" | "skipped_alone" | "question" | "asks">, "conductor_letters" | "safety_net" | "skipped_alone" | "asks">
  & { conductor: Pick<Mission["conductor"], "present">; nodes: N[] };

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

/** The flow version this build draws; the core keeps the same number (`FIRST_RUN_VERSION`). */
export const FIRST_RUN_VERSION = 1;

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

/** One concrete Host of `~/.ssh/config`: where `ssh -G` says it leads and the device that already uses it. */
export type SshHost = {
  alias: string;
  /** `user@host:port`; null when it could not be resolved (`problem` says why). */
  address: string | null;
  /** The name of the registered device using this alias or reaching the same address. */
  added_as: string | null;
  problem: "ssh_missing" | "ssh_failed" | "timed_out" | null;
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

/** Each machine's hook parts are its kit rows (`Device.kit`); this section keeps what only the panes say. */
export type AgentHooks = {
  last_report_failure: string | null;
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
  | { kind: "ask"; id: number; question: string; choices: string[]; session: DeskAskSession | null; at_ms: number; answer: DeskAskAnswer | null; replaced?: boolean; /** Hide's own question for using the screen: the desktop host's request its mini binds to (mission-156 takeover); absent for the agent's own. */ screen?: string; /** The bot that asks when it is not the thread's lead, or whose work Hide asks about: this machine's by its id, another device's by its `DeskDeviceBot.id`; absent for the lead's own, and from an older core for any of this machine's. */ bot?: string; /** Hide's own question about work that went when that bot's device stopped: `choices` holds the two answers (go on, stop), answered as any question's (`send` with `ask`, `way` `choice`). */ lost?: DeskLostWork; /** Its bot said that the turn that asked finished nothing, so what it wrote beside the card went to no conversation as a result. */ no_result?: boolean }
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
  /** When its ask began, which its machine's own lists stand its own lines by; absent from a build before it. */
  request_since_unix_ms?: number;
  /** Where its task stands in that machine's 태스크 list, as one key that sorts as text (`tasks::Standing::key`); absent from a build before it. */
  standing?: string;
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
 * One of another machine's own mission, automation or Hide Bot lines in its 내 차례 or 읽을 것, as that machine told it
 * (hide-peer-protocol `told::WorkLine`, mission-135 peer, mission-181): `kind` and `id` name it there, never a line of this core's.
 */
export type PeerWorkLine = {
  kind: string;
  id: string;
  title: string;
  detail?: string | null;
  changed_at_unix_ms?: number | null;
  /** The project it works in, as its row there names it, or the bot a reply is from; absent when none, and from a build before it. */
  place?: string | null;
  /** A mission line's mission as that machine's phones receive it, which the shared mission rules word here; absent past its bytes and from a build before it. */
  mission?: MissionBrief | null;
  /**
   * What a Hide Bot line asks, as its own row there reads it, worded here as this computer's own row is (`deskAskLine`), with
   * the name of the bot whose room it is in; absent from a build before it, which is worded by `detail`, its notice's words.
   */
  ask?: (Pick<DeskThreadAsk, "device_bot" | "lost"> & { bot?: string; ask: import("./ownAsks").DeskAskWords }) | null;
  /** The mark a thread's reply to read wears there, finished or cut; absent when its group says it. */
  mark?: string | null;
  /** A thread's last reply as its own row there reads it, worded here as this computer's own row is (`previewText`). */
  reply?: Pick<DeskThreadRow, "summary" | "preview"> | null;
  /** An automation's ended run as that machine's phones receive it, which says how it ended as this computer's own row does (`LookLine`). */
  run?: Pick<AutomationRun, "state" | "attempt" | "reason" | "started_at_unix_ms" | "ended_at_unix_ms" | "thread"> | null;
};

/**
 * What one connected machine this one opens told of its own work (hide-core `peer_work::PeerWork`): its agent rows'
 * counts and first rows, and its own lines' count and first lines in 내 차례 and in 읽을 것, each absent from a build before them.
 */
export type PeerWork = {
  device_id: string;
  key: string;
  needs_you: number;
  done: number;
  rows?: PeerWorkRow[];
  lines_needs_you?: number;
  lines?: PeerWorkLine[];
  lines_done?: number;
  done_lines?: PeerWorkLine[];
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
    /** Which list the sidebar shows (D-10); absent reads as projects, retired `"prs"` as tasks. */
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

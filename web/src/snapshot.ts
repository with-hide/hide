// The parts of the core's `rest` section the web shell reads, typed as the
// core serializes them (hide-core/src/model.rs), plus the pure selectors that
// resolve the operator's focused checkout, its visible tab and that tab's
// layout. Every selector is a lookup: the snapshot carries every tab's layout,
// so a tab switch never draws a waiting state (PRD S2 B3).

import type { DeskThreadsRead } from "./generated/hided-ws";
import type {
  AgentPermission, AgentRow as WireAgentRow, ChangesSnapshot, Checkout, DeskAgent,
  DeskThreadPage, DetailItem, Device, EditorSnapshot,
  EditorTabSnapshot, Mission, MissionAttention, MissionAttentionReason, MissionGate, MissionNode, MissionNodeMerge,
  MissionNodePr, MissionNodeWork, NavigatorSections, PaneLayout, PaneRow, RemoteStatus, RestSections, ScreenAsks,
  SidebarLens, SidebarSection, SidebarSections, StatusSections, Tab, TerminalSections, UiState, Workspace,
} from "./generated/snapshot";

export type { DeskOutsidePlace, DeskThreadHit, DeskThreadSpot, DeskThreadsRead, DeskThreadsSearch, DeskThreadOpener, DeskThreadOrigin, DeskThreadPlace, DeskThreadStart } from "./generated/hided-ws";

// Generated from the core's own types (contracts/README.md, Snapshot types).
export type {
  AddedAgent, AgentActionRefusal, AgentChip, AgentCopy, AgentDefinitions, AgentHooks, AgentPermission,
  AccountSignIn, AgentProfileAnswer, AgentProfileInstall, AgentProfileLogin, AgentProfileWire, AgentProfilesState, AgentPullRequest,
  AgentRequest, AgentSleep, AgentSleepAction, AgentStartChoice, AgentState, AgentStatusCode, AgentTurn, AgentUpdate,
  AgentWait, AiFallback, AiProfileModels, AiProvider, AiRefusal, AiWeekly, ArchivedMember, ArchivedSession,
  AskSubject, AsyncOperation, Automation, AutomationAgent, AutomationBot, AutomationDraftCard, AutomationMethod,
  AutomationNotify, AutomationOrigin, AutomationOutcome, AutomationOutcomes, AutomationPauseReason,
  AutomationQuestion, AutomationRecord, AutomationRun, AutomationRunMark, AutomationRunResult, AutomationRunState,
  AutomationRunThread, AutomationSchedule, AutomationSpend, AutomationThread, AutomationUntil, AutomationWeekday,
  AutomationWoke, AutomationsSection, BackgroundAi, BacklogFailure, BacklogItem, BacklogOrigin, BacklogUndo,
  BotConversation, BotThreadRef, BranchDiff, BranchLoss, Bucket, CacheLayer, ChangeRequestRef, ChangedFileSnapshot,
  ChangedFileStatus, ChangesSnapshot, Checkout, CheckoutAgentSummary, CleanupCellResult, CleanupCellSkip,
  CleanupInUse, CleanupResultCode, CleanupRow, CodedFailure, CodexDaemonOff, ConductorCandidate, ConductorSettings,
  CoreDiagnostic, DeletionBlock, DeletionDiscard, DeletionGate, DeletionWarning, DescendantCounts, DeskAgent,
  DeskAgentProfile, DeskAgentState, DeskAnswered, DeskApprovalState, DeskAskAnswer, DeskAskKind, DeskAskSession,
  DeskAttachment, DeskAutomationMention, DeskBot, DeskBotAnimal, DeskBotColor, DeskBotFilter, DeskBotLook,
  DeskBotMemoryProblem, DeskBotPart, DeskBotSide, DeskBotThreads, DeskBotUnreachable, DeskCall, DeskCardKind,
  DeskCheck, DeskCheckKind, DeskChoice, DeskCommand, DeskCommands, DeskCommandsUnread, DeskCompaction,
  DeskContextUsage, DeskDeviceBot, DeskGlance, DeskGlanceFile, DeskItem, DeskJob, DeskJobActivity, DeskJobFailure,
  DeskJobReason, DeskJobState, DeskJobsSection, DeskLane, DeskLimit, DeskLive, DeskLiveTurn, DeskLocation,
  DeskLostWork, DeskMention, DeskMentionKind, DeskMentions, DeskMission, DeskMissionMention, DeskMoved, DeskNotice,
  DeskOpenedCounts, DeskOpening, DeskOption, DeskOptionKind, DeskOutput, DeskOutputKind, DeskPartThread,
  DeskProfileRefusal, DeskPullRequest, DeskRecord, DeskReplyEnd, DeskReplyState, DeskSection, DeskSessionChip,
  DeskStepKind, DeskThreadAsk, DeskThreadBlocked, DeskThreadCancelled, DeskThreadChildSession, DeskThreadChildWork,
  DeskThreadCounts, DeskThreadEnding, DeskThreadListPage, DeskThreadMade, DeskThreadPage, DeskThreadParticipant,
  DeskThreadPreview, DeskThreadProject, DeskThreadRow, DeskThreadSource, DeskThreadState, DeskThreadStopped,
  DeskThreadTalk, DeskThreadsPage, DeskThreadsSection, DeskTurnLine, DeskViewSnapshot,
  DeskWaitingMessage as DeskQueuedMessage, DetailItem, Device, DeviceCatalog, DeviceHost, DeviceProblem,
  DeviceSwitchStep, DeviceTestStage, DiffNotice, DiffSnapshot, DiskCell, DiskCleanup, DiskCleanupPhase, DiskLayers,
  DocumentKind, DocumentsSection, EditorConflictSnapshot, EditorDocumentSnapshot, EditorOpeningSnapshot,
  EditorSaveSnapshot, EditorSnapshot, EditorTabKind, EditorTabSnapshot, EngineStatus, EnvironmentStatus,
  ExplorerOperation, ExtraQuery, FirstRun, FirstRunChoices, FirstRunProjectForm, FirstRunStep, FirstRunWay,
  FlowResult, ForkSource, GithubFailureCategory, GithubSearch, GithubSearchResult, GithubStatus,
  GlobalInstructionUnusable, GraphProjectKey, GraphScope, GraphSessionKey, GuestPanes, HideAi, HideAiCheckout,
  HideAiHome, HideAiTask, HomeTurn, HostDeclaration, HostOperation, HumanKind, HumanTurnLead, InactiveProjectGroup,
  InputQueue, InputQueueCleared, InputQueueFailure, InputQueueLine, InputRequest, Issue, IssueAnswer, IssueComment,
  IssueDetail, IssueLabel, IssueLink, IssueReference, IssueSettings, IssueWork, Kit, KitAgent, KitAgentAvailability, KitComponent,
  KitComponentId, KitComponentState, KitFeatureId, KitPiece, KitProblem, KitRefusal, KitRefusalCause,
  KitStateVariable, KitUnavailable, KitWhy, LabelEnd, LabelEnd as WorkEnd, LayoutNode, LetterDirection, LetterLine,
  LetterMark, LettersSince, LineMode, LineageStep, LinkFileState, LinkIssueSource, LinkPanel, LinkSessionRole,
  LinkSummaries, LinkTarget, LinkedSession, LinkedView, LookAt, MachineAgentProfiles, MachineProfile,
  MachineProfileRefusal, MachineProfiles, MarkCounts, McpPastedServer, McpPreview, McpReach, McpServer, MemoryAction,
  MemoryAsk, MemoryCard, MemoryCardKind, MemoryChange, MemoryDocument, MemoryDocumentComparison,
  MemoryPromotionState, MemoryRow, MemorySection, MemoryUndoBlocked,
  MemoryUnread, MergeState, MissedWork, Mission, MissionAnswer, MissionAnswerFailure, MissionAnswerHold,
  MissionAnswerState, MissionAttention, MissionAttentionReason, MissionAttentionTo, MissionBlocked,
  MissionBriefSnapshot, MissionCheckRule, MissionChecker, MissionCriterion, MissionCriterionKind,
  MissionCriterionState, MissionDelivery, MissionEvent, MissionEventKind, MissionEventsSnapshot, MissionFixReason,
  MissionGate, MissionGateState, MissionGateVia, MissionGateWhen, MissionHalt, MissionHaltPlan, MissionHeldCellReason, MissionHeldLetters,
  MissionHeldNode, MissionHideAction, MissionHideMark, MissionIssue, MissionLanding, MissionLandingAction,
  MissionLettersHeldFor, MissionMapFlow, MissionMergeBy, MissionMergeStep, MissionNetParent, MissionNode,
  MissionNodeKind, MissionNodeLaunch, MissionNodeMerge, MissionNodePr, MissionNodePreset, MissionNodeRepo,
  MissionNodeStack, MissionNodeStatus, MissionNodeWait, MissionNodeWarning, MissionNodeWork, MissionOperatorAction,
  MissionOutside, MissionQuestion, MissionRecordedRole, MissionRepo, MissionReviewRounds, MissionSafetyNet,
  MissionScope, MissionSkip, MissionStatus, MissionStopCause, MissionStrength, MissionTurn, MissionTurnAsk,
  MissionVerdict, MissionWaitOutcome, MissionWaitTarget, MissionWaitingOn, MissionWarningKind, MissionWorker,
  MissionsSnapshot, OpenAsk, OpenAsks, OpenedView, OverviewGraphChoices, OverviewGraphFocus, OverviewGraphLetter,
  OverviewGraphMetadata, OverviewGraphParty, PaneBand, PaneChildren, PaneConnection, PaneConnectionReason, PaneFind,
  PaneFindRoute, PaneFloor, PaneFloorRefusal, PaneFocusRequest, PaneFork, PaneHeader, PaneLayout, PaneNotice,
  PaneReopenFailure, PaneRow, PaneTurnRequest, PeerLine, PeerWork, PlanDelegation, PlanDelegationState, PlanEvidence,
  PlanOutput, PlanProgress, PlanReview, PlanStep, PlanStepStatus, PlanView, PlansSnapshot, PrCard, PrFeedback,
  PrGroup, PrLink, PrMergeMethod, PrReviewer, PrReviewerState, PrSettlement, PrState, PrWork, PrWrite,
  ProjectAddReceipt, ProjectAgentPresence, ProjectDisk, ProjectDiskLayers, ProjectIssues, ProjectMemory,
  ProjectSuggestions, ProjectTasks, PullRequest, PullRequestWork, Purpose, RaiseVerb, RaisedAsk, RecentCheckout,
  RecentClosed, RecentClosedPending, RecentPlace, RecordStatus, RecordView, RemainsSnapshot, RemotePaneFrame,
  RemotePaneLayout, RemoteSession, RemoteStatus, RemovalNotice, RemovalStop, RepoPr, RepositoryClone, RepositoryRef,
  RequestSender, RequestVerb, RowMark, RowTurn, RunAsk, RunSeen, Runtime as AgentRuntime, SaveImport as HerdrImport,
  ScreenAsks, ScreenIntro, SessionCardsSection, SessionGroup, SessionPull, SessionPulls, SessionRecord,
  SessionRecordSection, SessionSearchCursor, SessionSearchHit, SessionSearchMatch, SessionSearchOptions,
  SessionSearchStatus, SessionThreadFailure, SessionThreadFindSection, SessionThreadHistorySection,
  SessionThreadInput, SessionThreadOlder, SessionThreadPane, SessionThreadSection, SessionThreadState,
  SessionWorkSearch, SessionWorkSummary, ShownSignIn as DeviceSignIn, SidebarLens, SidebarProject, SidebarSection,
  SidebarSections, SleepCause, SleepWait, SleepingSession, SshHost, SshHosts, StatusTone, StoreAdoptConfirmation,
  StoreAnswer, StoreAsk, StoreCell, StoreCellFailure, StoreCellState, StoreChange, StoreChangeOutcome, StoreColumn,
  StoreFile, StoreFoundCopy, StoreFoundSkill, StoreItem, StoreItemKind, StorePassRefusal, StorePreview,
  StoreRefusalCause, StoreReport, StoreSource, StoreSourceSpec, StoreTrash, StoreTrashCause, StoreUnmanaged,
  StoreUpdateDiff, StoreVersion, StrayHandOff, StripTab, SubagentRow, SuggestionApplyMode, SuggestionAttemptPhase,
  SuggestionAttemptPurpose, SuggestionBasis, SuggestionBranch, SuggestionEvidence, SuggestionGroup,
  SuggestionImprovementKind, SuggestionLocal, SuggestionLocalFailure, SuggestionOutcome,
  SuggestionPlan, SuggestionQuantity, SuggestionRow, SuggestionSettings, SuggestionSignal, SuggestionSignalSetting,
  SuggestionState, SuggestionsSection, SuggestionsStatus, Tab, TabAgent, Task, TaskOperation, TaskRef, TaskSource,
  TaskSubIssue, TaskSubIssues, TaskView, TodoColumn, TodoCriterion, TodoSnapshot, TodoWhy, TerminalPane, ThemePreference, ThreadCapability, ThreadChoice,
  ThreadChoiceValue, ThreadFindHit, ThreadLeftover, ThreadPage, ThreadPart, ThreadSession, ThreadSource,
  ThreadUpdate, ToolWork, TurnAnswer, TurnAnswerRead, TurnOutcome, UserTurnFact, ViewAreaSnapshot, ViewComment,
  ViewCommentAnchor, ViewDisplaySnapshot, ViewDisplayState, ViewFeedback, ViewFeedbackGroup, ViewFeedbackSend,
  ViewFeedbackSendReason, ViewFeedbackSendState, ViewLayoutSnapshot, ViewNode, ViewOpener, ViewRect, ViewReopen,
  ViewSplitSnapshot, WorkFlow, WorkOutput, WorkRequest, WorkSession, Workspace, WorkspaceRegistration, WorktreeDisk,
  WorktreeRemoval, WorktreeRow, WslDistribution,
} from "./generated/snapshot";

/** An agent's row, and the device's name `allAgents` puts beside it for the screens that list every machine's. */
export type AgentRow = WireAgentRow & { device_label?: string };

/** Every screen only a person ends, which the compiler holds complete. */
const ASKS_ON_SCREEN: Record<ScreenAsks, true> = { folder_trust: true, sign_in: true, another_account: true, refused_send: true, usage_limit: true };
export const SCREEN_ASKS = Object.keys(ASKS_ON_SCREEN) as readonly ScreenAsks[];

/** Where the pane menu's fork puts the fork: its own tab, or beside the source. */
export type ForkPlacement = "tab" | "side";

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
export const ATTENTION_REASONS: Record<MissionAttentionReason, true> = {
  merged_unproven: true, worker_ended: true, pr_closed: true, unplanned_pr: true, conductor_failed: true, wake_refused: true, close_refused: true, human_gate: true,
  not_started: true, warning_stood: true, wait_stood: true, ci_failed: true, mission_cancelled: true, node_dropped: true, wait_expired: true,
  work_unlinked: true, work_unread: true,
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
  /** The operator's stop, which the phone's frame does not carry yet: its steps come stopped (`PhoneNode::work`). */
  & Pick<Mission, "halt">
  & { conductor: Pick<Mission["conductor"], "present">; nodes: N[] };

/** The flow version this build draws; the core keeps the same number (`FIRST_RUN_VERSION`). */
export const FIRST_RUN_VERSION = 1;

/**
 * An agent Desk talks to over ACP, by its kind name (PRD Desk 1차, D-79): one of the catalog's or the id of a definition
 * file that names `[acp]`. Any other kind a store or a later build names arrives as written, and is an agent only while
 * `desk.agents` lists it.
 */
export type DeskAgentId = DeskAgent["id"];

/** Where a thread was opened (`거르기 › 어디서 연 스레드`), as a window asks for it: never the room's own conversation, which is no place outside. */
export type DeskThreadsOpened = NonNullable<DeskThreadsRead["opened"]>;

/** Bot invitations and joined connections on this computer. Older snapshots can also contain retired modes. */
export type { AccessConnection, AccessInvite, AccessMode, AccessSnapshot as AccessSection } from "./generated/hided-ws";

/** Dictation (`contracts/hided-ws.schema.json` `voice`): a window streams its microphone to its own machine's daemon and reads the text back phrase by phrase. Its frames go to the window that dictates, never into the snapshot. */
export type { VoiceAudioHeader, VoiceError, VoiceFinal, VoiceModel, VoicePhrase, VoiceSession, VoiceStart, VoiceUtteranceEnd } from "./generated/hided-ws";

/** A message as a thread's page heads it. */
export type DeskThreadMessage = Pick<DeskThreadPage["head"], "item" | "text" | "mentions" | "attachments" | "at_unix_ms">;

/**
 * What the core sent of everything beside the sections with revisions of their own. The first frame of a window holds
 * every field; a later one the fields that changed, each whole, which the store lays over what it held.
 */
export type SnapshotRest = Partial<Omit<RestSections, "navigator" | "terminal" | "status" | "ui_state">> & {
  navigator?: Partial<NavigatorSections>;
  terminal?: Partial<TerminalSections>;
  status?: Partial<StatusSections>;
  ui_state?: Partial<UiState>;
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

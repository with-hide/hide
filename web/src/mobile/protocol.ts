// The phone's side of `/ws` (PRD mobile-companion D-01, D-04, D-16, D-17,
// D-22): the frames hided sends a phone (hided/src/mobile/phone.rs), the
// ones a phone may send back, how the page address carries a pairing code,
// a credential or a deep link, and the words each refusal and pane state
// shows. Pure, so every rule is tested without a socket or a browser.
// Text is named by catalog key and translated where it renders, so a shown
// line follows a language change.

import { taskRowSince } from "../rowSince";
import type { TFunction } from "i18next";
import type { AgentLists } from "../agentPicker";
import type { MessageKey } from "../i18n/catalogs";
import type { PrGroupId, PrReason } from "../agentScope";
import type { StepTone, WorkerEscalation } from "../missions";
import type { DrawnSleep } from "../sleep";
import type { MissionAttentionReason, MissionHeldNode, MissionSafetyNet, Automation, AutomationDraftCard, AutomationNotify, AutomationOrigin, AutomationRecord, AutomationRun, AutomationSchedule, AutomationUntil, DeskAgent, DeskContextUsage, SubagentRow, InputQueue, InputQueueFailure, RowTurn, ThreadLeftover, ThreadPart, ThreadSession } from "../snapshot";
import type { QueueAction } from "../actions";
import type { Check } from "../checks";
import type { AcpSessionUpdate, DeskSelection, SessionEndKind } from "../desk";
import type { BotLook } from "../bots";
import type { DeskAskWords } from "../ownAsks";
import type { AskLine } from "../components/open-asks";
import type { Notice as ListNotice } from "../notices";
import type { AgentUsage, LimitCell, UsagePreferences, DeskOutsidePlace, DeskThreadHeadFlags, DeskThreadHit, DeskThreadOpener, DeskThreadSpot, DeskThreadStart } from "../generated/hided-ws";
import type { DeskStepKind, DeskAgentId, DeskAnswered, DeskCall, DeskApprovalState, DeskAskAnswer, DeskAutomationMention, DeskCardKind, DeskDeviceBot, DeskLostWork, DeskMention, DeskMissionMention, DeskLimit, DeskNotice, DeskOption, DeskOptionKind, DeskReplyEnd, DeskReplyState, DeskSessionChip, ChangedFileStatus, DeskThreadAsk, DeskThreadRow, ThreadChoice } from "../snapshot";
import type { AgentCopy, AgentStatusCode, AskSubject, AgentWait, ChangeRequestRef, DeskOutputKind, ViewReopen, GithubStatus, HumanTurnLead, LineMode, MemoryAsk, MemoryUnread, RunAsk, RunSeen, MissionAnswer, MissionAnswerFailure, MissionAnswerHold, MissionBrief, MissionCriterionState, MissionDelivery, MissionIssue, MissionNodeBrief, MissionNodeRepo, MissionVerdict, MissionWaitOutcome, MissionWaitTarget, PrCard, PrState, PrFeedback, PrMergeMethod, PullRequest, RowMark, SessionPull, SleepingSession } from "../snapshot";

export type PhoneAgent = {
  device_id: string;
  pane_id: string;
  root_pane_id: string;
  group: GroupId;
  /** An ask the operator read and has not answered: rests in its own group with a dimmed turn mark, never announced (docs/status-model.md, A question still waiting). */
  read?: true;
  /** The desktop row's mark (`RowMark`). */
  mark: RowMark;
  /** What an in-progress row waits on, which its line words when it has no sentence. */
  wait: AgentWait | null;
  /** How many of its descendants work, for a row waiting on them. */
  descendants_working: number;
  /** The background tasks a finished turn left running (status-marks D-19); absent when none. */
  background_left?: number;
  /** The descendants still working under a finished turn not read yet, which its line ends with; absent when none. */
  children_left?: number;
  /** The subagents still running under a finished turn not read yet, which its line ends with; absent when none. */
  subagents_left?: number;
  /** The open questions the operator read that wait behind the row's own news or ask, which its line ends with as `외 N건`; absent when none, and from a Mac that predates it. */
  asks_behind?: number;
  /** The questions its session put to the operator that still wait, oldest first, which the tray over its conversation's box lists as 확인할 것 (`open_asks`, the desktop row's); absent when none waits and from a Mac that predates it. */
  open_asks?: AskLine[];
  /** How many of its direct children have a turn that has not finished, which the tray's 도는 중 counts as sessions (`direct_child_counts.working`); absent at none and from a Mac that predates it. */
  children_working?: number;
  /** How many subagents its agent runs inside its own session, which its children toggle counts beside its children; absent for none, for a count Hide cannot read, and from a Mac that predates it. */
  subagents?: number;
  /** The first five of them, oldest first, with what its agent named of each, listed after its children (docs/UI_BEHAVIOR.md, Subagents); absent when it names none. */
  subagent_rows?: SubagentRow[];
  /** How many things its `wait` waits on, which its line counts; absent for running checks and when it waits for nothing. */
  wait_count?: number;
  /** How many of its own subagents its wait waits on too, which a children wait's line adds; absent when none. */
  wait_subagents?: number;
  /** The operator's ★ to revisit it, drawn where the desktop row draws it; absent without one, and from a Mac that predates it. */
  starred?: true;
  /** The external tool whose work the row is, by name, leading its second line as on the desktop's sidebar row (PRD hide-external-control B46); absent on the operator's own rows, and from a Mac that predates it. */
  tool?: string;
  /** What a press on the row opens instead of its detail, as a Mac before PRD bot-thread-conductor laid it: a Hide Bot thread, whose bot's face the row wears. Read through `rowOpens`; a newer Mac sends none, its thread Conductor having no row. */
  opens?: { bot?: string; thread: number };
  /** The same from a Mac before it (1.4.2): read only by `rowOpens`, which can drop it once the phone no longer speaks to a Mac that old. */
  bot_conductor?: { bot?: string; thread: number };
  agent_kind: string;
  title: string;
  place: string | null;
  /** The project alone, which the list row's second line names; absent where `place` is and from a Mac that predates it, where the row names `place`. */
  project?: string;
  device_label: string | null;
  /** When the Mac's core last saw this agent change state (epoch ms); the phone counts the elapsed time from it. */
  changed_at_unix_ms: number | null;
  /** When its ask began, which a 내 차례 row's time counts from as the desktop's does (`taskRowSince`); absent when it asks nothing and from a Mac that predates it. */
  request_since_unix_ms?: number;
  /** Since when it waits in 다시 볼 것 or its read ask rests, which a read ask's time counts from; absent when it has none and from a Mac that predates it. */
  revisit_since_unix_ms?: number;
  /** Where a top row's task stands in its group, one key the core writes so that keys compared as text stand rows as its 태스크 list does (`tasks::Standing::key`); the 모든 기기 list mixes two computers' rows by it. Absent on a child's row and from a Mac that predates it. */
  standing?: string;
  /** The agent's turn, the desktop row's own: whether it works and since when, which the working line reads; absent from a Mac that predates it. */
  turn?: RowTurn;
  /** The desktop row's second line (`RowLine`), worded the same way. */
  line: { text: string; mode: LineMode; tone: "warning" | "news" | "subtle"; pull_request?: number; pull_reference?: ChangeRequestRef; subject?: AskSubject } | null;
  status_code: AgentStatusCode;
  demand: string;
  /** The agent works and asks nothing: the value the desktop's conversation reads from the session's row; absent from a Mac that predates it. */
  working?: boolean;
  /** Present while the agent's process is ended and its pane holds a bare shell: nothing may be sent to it, and the detail says so (`AgentSleepSnapshot`). */
  sleep?: DrawnSleep;
  emphasized: boolean;
  holds_notification: boolean;
  /** Its live descendants by state, for a parent's pills; absent when it has none. */
  descendants?: Descendants;
  /** The person's turn the row leads with, its own or a descendant's, which the phone draws with Done (PRD ask-human B19); absent when none stands. */
  human_turn?: HumanTurnLead;
  /** The children listed under it in the sidebar's order (two levels, five to a parent), and the ones behind its "더 보기". */
  children?: PhoneAgent[];
  more_children?: PhoneAgent[];
  /** The core opens its children until this phone chooses otherwise: a descendant waits for the operator. */
  children_open?: true;
  /** Which conversation its pane runs, a short digest that names neither its id nor its file: the phone draws the copy it kept of one (`keptTalk.ts`) only where the row names the same. Absent until the agent reports one, on a device's row, and from a computer before it. */
  session?: string;
};

/** Whether the agent works, as the desktop's conversation decides it: its turn's phase; a Mac that predates the turn says it by its row's value, an older one by its status. */
export function agentWorking(agent: Pick<PhoneAgent, "turn" | "working" | "status_code">): boolean {
  if (agent.turn) return agent.turn.phase === "working";
  return agent.working ?? agent.status_code === "working";
}

/**
 * The time an agent's row and strip count from, the moment the desktop's 태스크 row counts the same row from (`taskRowSince`,
 * mission-131): an ask not read yet since it began, a read ask since it was asked, and every other row its latest prompt, the
 * turn's one start while it has one and at rest the last turn's start (the core's `row_time`). A Mac that predates the ask's
 * times counts from the prompt, and one that predates the rest start counts a resting row from when it last saw it change.
 */
export function agentSince(agent: Pick<PhoneAgent, "turn" | "changed_at_unix_ms" | "group" | "read" | "request_since_unix_ms" | "revisit_since_unix_ms">): number | null {
  const prompt = agent.turn?.started_at_unix_ms ?? agent.turn?.rested_start_unix_ms ?? agent.changed_at_unix_ms;
  return taskRowSince({ needsYou: agent.group === "needs_you", read: agent.read === true, request: agent.request_since_unix_ms, revisit: agent.revisit_since_unix_ms, prompt }) ?? null;
}

/** What a parent's descendants are doing: asking the operator, working, finished. */
export type Descendants = { asking: number; working: number; done: number };

/**
 * The groups of the list, the desktop 태스크 list's (`tasks::TaskGroup`): 내 차례, 읽을 것, 다시 볼 것, 작업 중 and 쉬는 중, whose id is
 * phone protocol 5's `seen`, kept so a bundle from before it reads a newer computer's list and a computer from before it, whose
 * quiet rows stood under that id, still draws its own. 정리할 것 and 보관됨 are the desktop's alone; a cleanup task rests in 쉬는 중.
 */
export type GroupId = "needs_you" | "done" | "revisit" | "working" | "seen";

/** A conversation intent has no pane address, lineage or filesystem path. */
export type PhoneSleepingSession = {
  sleep_id: string;
  device_id: string;
  agent_kind: string;
  title: string;
  group: GroupId;
  phase: SleepingSession["phase"];
  since_unix_ms: number;
  wake_available: boolean;
  checking: boolean;
  attention: boolean;
  /** Where it stands in 쉬는 중, as an agent row's `standing` says it; absent from a Mac that predates it. */
  standing?: string;
};

/** A top row of a group: an agent with its tree, or a sleeping conversation. */
export type GroupRow = ({ kind: "agent" } & PhoneAgent) | ({ kind: "sleeping" } & PhoneSleepingSession);

/**
 * `count` is every top row of the group, the folded ones too; `rows` are the rows shown, in the task order across the computer and its
 * devices (`tasks::Standing`), `more` the ones the core folds (쉬는 중's every row, from a computer that cuts by tasks; `rowsShown` says what the phone draws of them),
 * `more_asleep` how many of those sleep.
 */
export type AgentGroup = { group: GroupId; count: number; rows: GroupRow[]; more?: GroupRow[]; more_asleep?: number };

/** The paired Mac (`local`) and each device it reaches, with the counts of their top rows. */
/** Another machine the computer opens that runs work of its own, by its product device id and its name there (B56). */
export type OtherMachine = { machine: string; name: string };
export type PhoneDevice = {
  device_id: string; label: string | null; local?: true; connected: boolean; needs_you: number; working: number;
  /**
   * How the Mac's core reaches the device (`DeviceLink`, `hide-core/src/agent_state/tally.rs`): over SSH, a WSL distribution of that
   * PC, another computer that runs Hide and paired with it, or a node that dials it. Absent on the Mac itself and from a Mac before it;
   * that and a value a newer Mac adds draw no mark (`linkMark`).
   */
  link?: "ssh" | "wsl" | "peer" | "inbound";
};

/** The mark a reached device's row wears for how it is reached, as Settings › Devices' rows do (`WayBadge`): SSH and WSL only. */
export function linkMark(device: PhoneDevice): "SSH" | "WSL" | null {
  return device.link === "ssh" ? "SSH" : device.link === "wsl" ? "WSL" : null;
}

/**
 * What a press on the row opens instead of its detail, as the open computer laid it (`opens`, mission-150): the one reader, which
 * also takes a 1.4.2 Mac's `bot_conductor` (PHONE_PROTOCOL stays 6); none for every other row.
 */
export function rowOpens(agent: PhoneAgent): { bot?: string; thread: number } | null {
  return agent.opens ?? agent.bot_conductor ?? null;
}

/** Every agent the list holds and its folded sessions, a parent before its children, preserving each row. */
export function listedAgents(groups: readonly AgentGroup[], folded: readonly PhoneAgent[] = []): PhoneAgent[] {
  const all: PhoneAgent[] = [];
  const add = (agent: PhoneAgent) => {
    all.push(agent);
    for (const child of agent.children ?? []) add(child);
    for (const child of agent.more_children ?? []) add(child);
  };
  for (const group of groups) {
    for (const row of [...group.rows, ...(group.more ?? [])]) if (row.kind === "agent") add(row);
  }
  for (const agent of folded) add(agent);
  return all;
}

/**
 * One step of a mission as the phone receives it (`hided/src/mobile/missions.rs`): what the shared mission rules read (`MissionNodeBrief`), the
 * worker's kind and row, and the escalation the core raised for its worker. Nothing else of the core's node reaches the phone.
 */
export type PhoneMissionNode = MissionNodeBrief & {
  /**
   * A done step's kept pictures, oldest first so the last is the newest (`PhonePicture`, mission-136): the row's small picture
   * is the last and its count how many; absent for a step that kept none, and from a Mac before pictures, where the row is as before.
   */
  pictures?: PhonePicture[];
  /** The issues the step works on, as the map names them (`MissionIssue`); absent with none and from a Mac before them. */
  issues?: MissionIssue[];
  delivery: MissionDelivery | null;
  /** The keys of the repositories the step works in, its first first (`PhoneNode::repos`): `pr`, `base_pr` and `merge` are in the first. Absent from a Mac before them; the shared rules read a desktop node's as well (`nodeRepo`). */
  repos?: readonly (string | MissionNodeRepo)[];
  base_pr: number | null;
  /** `base_pr` as its host's unit names it (`!12` on gitlab.com); absent with none and from a Mac before it, which reads as `#n`. */
  base_reference?: ChangeRequestRef | null;
  /** The branch its current pull request merges into, as GitHub last answered; absent until it answered and from a Mac before it. */
  pr_base?: string;
  /** How many pull requests it holds besides its current one, the `+N` beside its pull request's number; absent at zero and from a Mac before it. */
  pr_more?: number;
  /** The pull request an outside step watches; absent for one that watches a branch and from a Mac before it. */
  external_pr?: number;
  /** That pull request as its host's unit names it (`↗!12` on gitlab.com); absent with none and from a Mac before it, which reads as `↗#n`. */
  external_reference?: ChangeRequestRef;
  /** The branch an outside step watches, which its line names; absent otherwise and from a Mac before it. */
  external_branch?: string;
  /** Where an outside step's work goes, its pull request's base or the default branch its branch is judged against; absent until read and from a Mac before it. */
  external_base?: string;
  /** An outside step's pull request state as GitHub last answered; absent for a branch, until read and from a Mac before it. */
  external_state?: PrState;
  /** What a waiting step waits on, when it is due, the progress of a mission it waits on and how it failed (PRD core-wait B22); absent from a Mac before waits. Its pull request is named by `external_reference`. */
  wait_target?: MissionWaitTarget;
  /** What a waiting step on free memory of the mission's machine asks (mission-151), `true` or its size, `"4GB"`, which `wait_target` leaves out so a bundle before it, which would fail on that shape, draws a wait with no line; absent otherwise and from a Mac before it. */
  wait_memory?: MemoryAsk;
  /** The value such a step's machine cannot give now, beside `unread`; absent otherwise. */
  wait_unread?: MemoryUnread;
  /** What a waiting step on a command line runs (mission-151), its command whole, which `wait_target` leaves out so a bundle before it draws a wait with no line; absent otherwise and from a Mac before it. */
  wait_run?: RunAsk;
  /** Such a step's last run, while it has one. */
  wait_last_run?: RunSeen;
  wait_until_unix_ms?: number;
  wait_progress?: { done: number; total: number };
  wait_outcome?: MissionWaitOutcome;
  /** The checks a failed CI wait named; absent for any other wait. */
  wait_checks?: string[];
  /** A waiting step Hide could not read this time; absent while it reads. */
  unread?: boolean;
  stage: number | null;
  /** When the step last went to work, its start or back from a finish; the step list's `작업 중 · N분` counts from it. Absent before it started and from a Mac that predates it, where the line has no time. */
  worked_at_unix_ms?: number | null;
  worker_agent: string | null;
  /** The worker's row in the phone's list; null when the list does not hold it, so there is nothing to open. */
  agent: AgentKey | null;
  escalation: WorkerEscalation | null;
  /**
   * The card's worker row, decided on the Mac by the desktop's rule (`useNodeRun`): the proven launch, else the plan's while the step
   * is not finished, its model by the name the Mac shows. Null when there is none to name; a Mac before it sends no `run` at all,
   * and only then the row names the worker's agent.
   */
  run?: { from: "launch" | "plan"; agent: string; model?: string } | null;
  /** The step's first start and last finish: the card's `n분째` or `n 걸림` (`nodeTook`); absent from a Mac before them, where it shows no time. */
  started_at_unix_ms?: number | null;
  finished_at_unix_ms?: number | null;
  /** The card's steps bar: each step's tone and the current step's title (`nodeSteps` on the desktop); absent with none and from a Mac before it. */
  step_bar?: { source: "worker" | "plan"; tones: Exclude<StepTone, "stopped">[]; now?: string };
  /** The agents checking it, as its satellites draw them; absent with none and from a Mac before them, where the card has no satellites. */
  checkers?: PhoneChecker[];
  /** A finished general step's verdict and checks, or with no verdict its result line; absent on any other step and from a Mac before them. */
  line?: string | null;
  verdict?: MissionVerdict | null;
  checks?: { passed: number; total: number } | null;
};

/** One checker of a step (`PhoneChecker`): the line it checks, its agent, its answer's state and whether an agent is bound; `row` opens its conversation. */
export type PhoneChecker = { kind: "review" | "verify"; agent: string; state: MissionCriterionState; bound?: boolean; row?: AgentKey };

/**
 * A step as the frame carries it (PRD node-presets D-11): a general step of the `research` or `verify` preset keeps that preset's
 * name as its kind, so a bundle from before general steps names it as before, and a Hide from before them sends only those names.
 */
export type PhoneMissionNodeOnWire = Omit<PhoneMissionNode, "kind" | "attention"> & { kind: PhoneMissionNode["kind"] | "research" | "verify" | "external"; attention: (NonNullable<PhoneMissionNode["attention"]> & RaisedAs) | null };
type NetOnWire = Omit<MissionSafetyNet, "nodes"> & { nodes: (MissionHeldNode & RaisedAs)[] };
export type PhoneMissionOnWire = Omit<PhoneMission, "nodes" | "safety_net" | "answer"> & { nodes: PhoneMissionNodeOnWire[]; safety_net?: NetOnWire | null; answer: (Omit<MissionAnswer, "hold"> & { /** Why it waits, for a hold the 1.5.2 app has no words for. */ held_as?: MissionAnswerHold }) | null };
/** A raise whose `reason` is the one the 1.5.2 app knows in place of a newer one, which `raised_as` names (`released_reason` in the core). */
type RaisedAs = { raised_as?: MissionAttentionReason };

/** A raise by its own reason, whatever older one it crossed under. */
function ownReason<T extends { reason: string }>(raise: T & RaisedAs): T {
  const { raised_as: own, ...rest } = raise;
  return (own ? { ...rest, reason: own } : rest) as T;
}

/** An answer with the hold it crossed under its own name. */
function ownHold({ held_as: hold, ...answer }: NonNullable<PhoneMissionOnWire["answer"]>): MissionAnswer {
  return hold ? { ...answer, hold } : answer;
}

/**
 * The frame's missions with every step read as this bundle names it: an old kind name is a general step of that preset, and a
 * waiting step, which the frame still names `external` for a bundle from before waits (PRD core-wait D-18), is `wait`; and a
 * raise by its own reason (`ownReason`).
 */
export function missionsOnWire(items: readonly PhoneMissionOnWire[]): PhoneMission[] {
  return items.map(({ safety_net: net, answer, ...mission }) => ({
    ...mission,
    answer: answer && ownHold(answer),
    ...(net !== undefined ? { safety_net: net && { ...net, nodes: net.nodes.map(ownReason) } } : {}),
    nodes: mission.nodes.map((sent) => {
      const node = { ...sent, attention: sent.attention && ownReason(sent.attention) };
      return node.kind === "research" || node.kind === "verify" ? { ...node, kind: "general", preset: node.kind } : { ...node, kind: node.kind === "external" ? "wait" : node.kind };
    }),
  }));
}

/** A done step's kept picture: the name the phone reads it by (`still_open`), which says no path, and its View's name. */
export type PhonePicture = { still: string; label: string };

/** A View linked to a mission's open decision (`PhoneDecisionView`). */
export type PhoneDecisionView = { device_id: string; display_id: string; view: string; kind: string; label: string; unseen?: boolean; closed?: boolean; by: "conductor" | "worker"; pane_id?: string; reopens?: ViewReopen[] };

/** A mission as the phone receives it: the shared rules' `MissionBrief`, with what the two screens draw. */
export type PhoneMission = MissionBrief<PhoneMissionNode> & {
  title: string;
  device_id: string;
  /** The branch the mission's results go to, as the Mac's map names it; absent when the Mac cannot read one, and from a Mac before destinations, so the phone names no branch. */
  destination?: string;
  /** The device a mission away from the paired Mac runs on; null on the Mac. */
  device_label: string | null;
  /** The mission's repositories, its home first (`PhoneMission::repos`): each step names its own by key; `destination` is where its results go, absent when the Mac reads none. Absent from a Mac before them. */
  repos?: { key: string; label: string; destination?: string }[];
  answer: MissionAnswer | null;
  answer_failed: MissionAnswerFailure | null;
  /** The Views linked to the open decision; absent when none. Each opens the 볼 것 of the agent that opened it. */
  decision_views?: PhoneDecisionView[];
  /** `thread`: the Hide Bot thread that conducts, where a press on the Conductor goes in place of a row (PRD bot-thread-conductor D-15, B4); absent for a pane Conductor and from a Mac before it. */
  conductor: { present: boolean; takes_answers: boolean; name: string; agent_kind: string; agent: AgentKey | null; thread?: { bot?: string; thread: number } };
  started_at_unix_ms: number | null;
  stale: boolean;
  /** A finished mission's steps hided left out to keep the frame within one relay message; `nodes` is empty then. */
  nodes_omitted?: number;
};

/** One run as the phone gets it (`hide-core` phone `PhoneRun`): no pane, branch, conversation or answer. */
export type PhoneAutomationRun = Pick<AutomationRun, "number" | "trigger" | "started_at_unix_ms" | "ended_at_unix_ms" | "state" | "attempt" | "reason" | "spend" | "thread" | "outcome"> & {
  /** It ended and no window opened it since, the dot its row draws: the core's (`automations::run_unseen`). */
  unseen: boolean;
};

export type PhoneAutomationRecord = ({ kind: "run" } & PhoneAutomationRun) | Exclude<AutomationRecord, { kind: "run" }>;

/**
 * One automation as the phone gets it (`hide-core` phone `PhoneAutomation`): no folder or agent, and a task only for a bot automation's card. `schedule` is the choice it
 * reads as, `records` the newest first with `records_omitted` older ones left on the desktop; a bot automation's thread, notify, end and
 * reports (round-3) are absent from a Mac before them.
 */
export type PhoneAutomation = Pick<Automation, "id" | "name" | "next_run_at_unix_ms" | "running" | "unseen" | "paused" | "look_run" | "thread" | "origin" | "method" | "notify" | "until" | "outcomes" | "ended_at_unix_ms" | "again_at_unix_ms" | "woke"> & {
  /** A bot automation's task, the card's 할 일, cut to 1,000 characters (`task_cut` when it was); absent for an agent automation and from a Mac before cards. */
  task?: string;
  task_cut?: boolean;
  /** The bot a bot automation writes to, by its id (PRD bot-automation B20); none for an agent's, and from a Mac before bots wrote. */
  bot?: string;
  /** A once automation whose time ran (mission-104); a Mac older than it sends none, which reads as not done. */
  done?: boolean;
  schedule: AutomationSchedule;
  records: PhoneAutomationRecord[];
  records_omitted?: number;
};

/** The phone's own presses on an automation (PRD automations B34); making, editing and removing stay with an agent. */
export type AutomationAction = "run" | "pause" | "resume";

/** One project the PR tab lists pull requests of, with how its GitHub reads stand (`hided/src/mobile/prs.rs`, `PhoneProject`). */
export type PhonePrProject = {
  id: string;
  label: string;
  device_id: string;
  /** The device's name for a project away from the paired Mac; null on the Mac. */
  device_label: string | null;
  github: GithubStatus[];
};

/** What a card read beyond the list, as the phone gets it: no body and no threads. */
export type PhonePrCard = Pick<PrCard, "host" | "reading" | "head" | "files" | "files_total" | "merge" | "failed" | "write">;

/**
 * One listed pull request: the desktop list's value (`PullRequest`) with the board's group and reason, the agents it names on rows
 * the phone lists, whether a checkout of its branch exists, and the card the core read. `key` is `<project id>#<number>`.
 */
export type PhonePr = PullRequest & {
  key: string;
  project: string;
  group: PrGroupId;
  reason: PrReason;
  agents: AgentKey[];
  checkout: boolean;
  card: PhonePrCard | null;
};

/** The one feedback read the core holds, which a hand-over's prompt is built from. */
export type PhonePrFeedback = Pick<PrFeedback, "request_id" | "pr_number" | "phase" | "failed_checks" | "change_requests" | "failure">;

export type Notifications = "on" | "off" | "unasked";

export type RowsState = "ok" | "gone" | "device_unreachable" | "unavailable";

/** Which half of a detail hided reads for the phone. */
export type DetailView = "conversation" | "terminal";

/**
 * What a detail shows: one of the two halves, or the agent's Views. 볼 것 is the phone's own choice: hided sends the Views with
 * the detail and is never told which tab is up (PRD mobile-companion-ui D-06).
 */
export type DetailTab = DetailView | "looks";

/** What a View is on the phone: hided names it by what the phone can show of it (hided/src/mobile/looks.rs `Shown`). */
/** `html` is an HTML file of a checkout, which the phone draws itself in a sandboxed frame. */
/** `pdf` only to a bundle whose first frame says `pdf` (`ASKS`); an older one is told `other` and reads none. */
export type LookKind = "changes" | "page" | "html" | "doc" | "image" | "pdf" | "other";

/** One row of the 볼 것 list: a View the agent opened that is open now. It carries no path; the phone asks for its content by `id` alone (D-16). */
export type LookRow = {
  id: string;
  kind: LookKind;
  name: string;
  unseen: boolean;
  /** When the agent opened it while unseen, else when it was last looked at (epoch ms). */
  at: number;
  /** A page's address; whole when `public`, else cut to what a list shows. */
  url?: string;
  /** The page is on the internet, so the phone may open `url` itself: the computer judged it, and an address of the computer or its network never has it. Absent otherwise and from an older computer. */
  public?: true;
  /** When an agent last opened it (epoch ms), seen or not, by which a bot's reply finds the Views of its turn; absent from an older computer. */
  opened?: number;
  /** The file is outside every project of the computer; absent otherwise and from an older computer. */
  outside?: true;
};

export type LookFileStatus = ChangedFileStatus;

/**
 * One changed file: its path under the checkout and its line counts. The counts are null for a file git cannot count
 * (`binary`) and for a file Git does not track yet, which the desktop's list shows no number for either.
 */
export type LookFile = { path: string; status: LookFileStatus; added: number | null; removed: number | null; binary: boolean };

/** The answer states of `look_result`: everything that is not content. */
/** `not_found` and `outside_roots` say why a file cannot be read (gone since its View opened, outside every checkout), and
 * `grant_expired`, `file_replaced` and `no_window` why a file outside every checkout cannot (the desktop app no longer holds its
 * opening, it became a link or a folder, no desktop app is open to read it); `budget_spent` is a View the computer's share of the
 * relay's day has no room for, `opens_at` being when it will; `binary` and `list_changed` answer a `look_code` alone: a file with no
 * lines, and a list that is not the one the computer sent last or a file no longer in it, so the list is to be read again. A
 * `read_pr_file` is answered `binary` too, `too_large` for a file whose lines its host left out or a read does not reach, `not_found` for one the pull request
 * no longer changes, and `head_moved` when its head is not the commit asked for any more. A bundle from before a state shows it as a
 * failed read. */
export type LookResultState =
  | "page" | "other" | "too_large" | "closed" | "failed" | "gone" | "refused" | "unavailable" | "device_unreachable"
  | "not_found" | "outside_roots" | "grant_expired" | "file_replaced" | "no_window" | "budget_spent" | "binary" | "list_changed" | "head_moved";

/** What a pull request's host says of a changed file beside its lines, on a `read_pr_file`'s head or on the result that has none. */
export type PrFileChange = { status: ChangedFileStatus; previous: string | null; generated: boolean };

/** Why a page's screen cannot be taken, when the operator can act on it (no desktop app, the window on another computer, a page
 * the app has not drawn); absent for any other reason, and a bundle from before it ignores it and says the screen cannot be taken now. */
export type LookPageReason = "no_window" | "window_elsewhere" | "not_drawn";

/**
 * What a text, an image or a page's screenshot sends first (hided/src/mobile/looks.rs `chunks`). A page's (`mode: "page"`,
 * an image of the desktop app's page now) also names the address, when it was taken (ms) and the device that took it.
 * An HTML file's (`mode: "html"`) is one document with the files of its checkout it names already folded in. A PDF's
 * (`mode: "pdf"`) is its bytes. A changed file's lines (`mode: "diff"`, answering `look_code`) are the hunks of its unified diff,
 * `truncated` when the diff was past the computer's cap for one.
 */
export type LookHead = {
  type: "look_head";
  request_id: string;
  view_id: string;
  mode: "text" | "markdown" | "image" | "page" | "html" | "pdf" | "diff";
  size: number;
  total: number;
  truncated: boolean;
  chunks: number;
  url?: string;
  taken_at?: number;
  taken_by?: string;
  change?: PrFileChange;
};

/** One message of an agent's conversation, as a computer that does not send the thread sends it (hided/src/mobile/conversation.rs). */
export type ConversationMessage = {
  /** Unique and in order: a record's place from a computer before the thread, the id of its first update since. */
  id: number;
  who: "you" | "agent" | "stopped";
  text: string;
  truncated: boolean;
  at_ms: number;
  /** The images an operator's message carries as the agent recorded them (a photo it took in from its path); absent at none. */
  images?: number;
  /** The files the agent recorded beside an operator's message by their paths, the last part of each; absent at none. */
  files?: string[];
};

/**
 * One update of an agent's session thread as the computer sends it to a phone that asked for the thread (`open` with `thread`):
 * the ACP update the desktop's conversation reads, with every tool call stripped to its kind, its state, when it ran, its
 * question and opaque tokens of its input, places and changed lines, so the phone folds and counts the work with the
 * desktop's rule (`conversationTurns`) while commands, paths, diffs and output stay on the computer. `id` is unique and in order.
 */
export type PhoneThreadUpdate = { id: number; update: AcpSessionUpdate };

/** The agent kinds a phone may start (hided/src/mobile/start.rs KINDS). */
export type StartKind = string;

/** One place a start can go; the folder it names never reaches the phone. */
export type StartTarget = {
  /** The checkout's id. */
  id: string;
  device_id: string;
  /** The place on the device: `project · branch`, or a folder's name; from a Mac that predates `project`, the sheet lists each target as a project of its own named by it. */
  place: string;
  /** The project's name alone, the sheet's project word; absent from a Mac that predates it. */
  project?: string;
  /** The project's id, which gathers its checkouts under one project; absent from a Mac that predates it. */
  project_id?: string;
  /** The checkout's branch, the sheet's branch word; null for a folder, and absent from a Mac that predates it. */
  branch?: string | null;
  /** The project's main checkout, where choosing the project starts; absent from a Mac that predates it. */
  main?: boolean;
  /** Whether a start here takes files (`stages`); absent from a computer whose starts take none, which shows no `+` in the sheet. */
  files?: boolean;
  /** The device's name; null is the core's own machine, named from the catalog's `core_platform`. */
  device_label: string | null;
  connected: boolean;
  /** While its connected machine lists a profile of any agent, the profile a start of each kind here runs with, by its name, a kind left out in the agent's default account; absent while it lists none and from an older computer. */
  profiles?: Partial<Record<StartKind, string>>;
};

export type StartKindEntry = {
  id: StartKind;
  models: string[];
  /** The efforts a start of it takes on this computer, none for an agent that takes no effort; absent from a computer that takes no effort from a phone. */
  efforts?: string[];
};

/** An agent's model lists on one machine, as the computer's own picker reads them (`agentPicker.ts`): `device_id` null is the computer itself, and a profile's list goes by the profile's name. */
export type StartAgentLists = Omit<AgentLists, "profile_models"> & { profile_models: (Omit<NonNullable<AgentLists["profile_models"]>[number], "version">)[] };

/** What the start sheet lists, as hided sends it while the sheet is open. */
export type StartCatalog = {
  targets: StartTarget[];
  /** The core's machine's system as its device row says it (`macos aarch64`), from which the phone says This Mac, This PC or This computer. */
  core_platform: string | null;
  kinds: StartKindEntry[];
  /** The model lists by machine and profile, with their names and defaults; absent from an older computer, whose models are `kinds`' alone. */
  agents?: StartAgentLists[];
  /** The kind and each kind's model and effort the last start chose, shared with the desktop. */
  remembered: { kind: StartKind | null; models: Partial<Record<StartKind, string>>; efforts?: Partial<Record<StartKind, string>> };
  /** How many places past hided's cap were left out, the ones used longest ago; absent from an older Mac. */
  omitted?: number;
};

/**
 * What this bundle draws beyond an older one's, said in the first frame of a socket: a computer sends what it names only to a
 * bundle that says it, and an older computer passes it by.
 */
export const ASKS = {
  /** The agents' usage (`usage` frames). */
  usage: true,
  /** A PDF, drawn from its bytes (`LookPdf.tsx`). */
  pdf: true,
} as const;

/** An agent's limits as the desktop's core reads them, and each of its profiles' under the name the operator gave it. */
export type PhoneAgentUsage = Pick<AgentUsage, "agent" | "limits"> & {
  /** Whose sign-in its built-in account is, beside its profiles; absent where the computer cannot say, and from an older one. */
  who?: string;
  profiles?: { label: string; /** It runs in the account of a row before it. */ shared?: true; /** Absent for a profile in the agent's default account. */ limits?: LimitCell }[];
};

/**
 * The agents' usage on a computer (hided `PhoneUsage`): the desktop's pins and hidden agents, and every agent whose limits it can
 * read, in the desktop's own values, so `usage.ts` reads both alike. No token, cost or account is in it.
 */
export type PhoneUsage = { preferences: UsagePreferences; agents: PhoneAgentUsage[] };

export type ServerFrame =
  | { type: "paired"; credential: string; phone_id: string; name: string }
  /** `device_connect`: the computer offers connections between two Hides, and with them the gathered view (`gather.ts`); absent from every computer before 1.2.12. */
  /** `machine`: the computer's product device id, which another computer's `machines` names it by; sent with `device_connect`. */
  /**
   * `answer`: the computer takes a reply of several lines up to one phone message (`replyFits`), sends the open detail's `ask` and the
   * conversation's `running`, and takes an `input` that picks a choice; absent from every computer before it, which keeps the one-line
   * reply of `MAX_REPLY_CHARS`.
   */
  /** `attachments`: the computer takes files attached to a reply (`uploads.ts`); absent from every computer before it, which shows no `+`. */
  | { type: "hello"; mac_name: string | null; phone_id: string; name: string | null; vapid_public_key: string; notifications: Notifications; device_connect?: boolean; /** The computer reads the thread `bot_viewing` names. */ thread_look?: boolean; machine?: string; answer?: boolean; attachments?: boolean; /** The computer takes a reply's files on a Hide Bot post or reply (`stages`) and reads a sent picture back by the name Hide gave it (`still_open` with `sent`). */ sent_files?: boolean; /** The computer takes another agent picked in a Hide Bot thread's bar (`bot_select` with `thread` and `agent`) and `새 주제로 시작` (`bot_thread` `topic`), mission-163. */ switch?: boolean; /** The computer holds a pane's waiting words and takes ■ (PRD desk-queue D-11): `queue` frames and requests, `input` with `interrupt`. */ queue?: boolean; /** The computer's memory of the requests this phone sent, by name: it changes once that memory began anew (Hide restarted) or may have let one of them go, so under the same name an unknown request never came. */ inputs?: string; /** The computer takes Tab, Shift+Tab, Left and Right from the keys over the terminal (`terminalKeys.ts`). */ terminal_keys?: boolean; /** The computer finds words in a session's whole conversation (`find`) and in a Hide Bot thread's (`bot_thread` `find`). */ find?: boolean; /** The computer takes a key with Ctrl, Alt or Shift, and Home, End and their like. */ terminal_chords?: boolean; /** The computer keeps a Hide Bot message's 🎤 (`bot_thread` `send.spoken`), mission-167. */ spoken?: boolean; /** The computer turns the phone's sound into text (`computerVoice.ts`). */ dictation?: boolean; /** The computer folds a Hide Bot thread's question card in its core (`bot_ask_fold`). */ ask_fold?: boolean; /** It folds several of them in one message (`bot_ask_fold` with `ids`). */ ask_fold_many?: boolean; /** The computer puts an agent's own question away from the phone (`session_ask_fold`). */ session_ask_fold?: boolean; /** The computer takes a person's `@` of bots on a send (`bot_thread` `send.to`) and `3번 더` (`bot_thread` `talk_more`), PRD bot-to-bot-talk. */ bot_talk?: boolean; /** How many bots one of its threads takes, its lead among them, and so how many a send's `to` may name; absent from one that takes two. */ thread_bots?: number; /** The computer is told that a thread's question was answered in its bot's main conversation (`bot_thread` `send.from_conversation`). */ from_conversation?: boolean; /** The computer takes the answer to a Hide Bot thread's approval card (`bot_thread` `approval`) and sends a waiting card's `options`; without it the phone shows the card alone. */ bot_approval?: boolean; /** The computer takes ■ on a Hide Bot turn (`bot_thread` `stop` and `stop_taken`) and says which rows it stands on (`PhoneThreadRow.answering`). */ bot_stop?: boolean; /** On a relay connection, how long the computer keeps one it hears nothing from; a phone back from the background replaces a socket silent that long at once. */ silent_limit_ms?: number; /** The computer's direct door on a tailnet both may share (mission-127): its tailnet name, absent while the door is not answering. */ direct?: { host?: unknown }; /** The computer sends the changed lines of a change list's file (`look_code`); from one before it a list is its names and counts alone. */ look_code?: boolean; /** The computer sends the changed lines of a pull request's file (`read_pr_file`); from one before it the page lists names and counts alone. */ pr_files?: boolean; /** The computer paces what it sends this phone by its `ack`, which the phone then sends to confirm every message, one for those that came together; absent from one that paces only a View's chunks, by `look_ack`. */ acks?: boolean }
  // Older computers still send off; new phone settings do not use this global mode.
  /** `machines`: the other machines this computer opens that run work of their own (PRD device-connect-iroh B56); absent when none. */
  | { type: "meta"; push_mode: "off" | "app_closed" | "always"; other_phones: number; machines?: OtherMachine[] }
  /**
   * `interface_language` is the core's explicit choice as stored (en, ko, zh-CN, ja), or null while the phone follows its own language.
   * `color_theme` is the operator's palette (`hide`, `neutral`); the phone keeps its own light or dark.
   * `agent_copies` are the operator's copies of built-in agents, drawn with their base's mark under their own name; absent from a computer before them.
   */
  /** `omitted` counts the agents hided left out to keep the frame within one relay message. */
  | { type: "agents"; groups: AgentGroup[]; omitted?: number; devices: PhoneDevice[]; interface_language: string | null; color_theme: string | null; agent_copies?: AgentCopy[]; /** The sessions of missions Hide Bot's threads started, which no group lists (mission-147); absent while none and from a Mac before it. */ folded?: PhoneAgent[] }
  /** The missions this Mac holds, newest first in each state; `failed` when the record could not be read; `omitted` counts the ones past the frame's caps. */
  | { type: "missions"; items: PhoneMissionOnWire[]; failed: boolean; omitted?: number }
  /** The core's one notice list as this computer's phone reads it (mission-135 phone, `PhoneNotices`): where each own line stands, and 내 차례's whole count. */
  | ({ type: "notices" } & PhoneNotices)
  /** hided's answer to `answer_mission`, `ask_mission_material`, `settle_mission_net` and `reopen_mission_view`; what the core does with it comes back on the mission itself. */
  | { type: "mission_result"; request_id?: string; mission?: string | null; ok: boolean; reason: string | null }
  /** The open pull requests this Mac lists, the cards it read and its one feedback read; `omitted` counts the ones past the frame's cap. */
  | { type: "prs"; projects: PhonePrProject[]; items: PhonePr[]; feedback: PhonePrFeedback | null; omitted?: number }
  /** The automations this computer's core runs, in its order; `omitted` counts the ones past the frame's caps; `zone` is the IANA zone their times are read in. */
  | { type: "automations"; items: PhoneAutomation[]; omitted?: number; zone?: string | null; unreadable?: boolean }
  /**
   * Hide Bot as this computer's core keeps it (PRD Hide Bot 2 B35-B37): its bots while Settings › 봇 is on (none while
   * it is off), the threads its section lists, oldest first, the threads that ask the operator and the questions the operator read
   * (`resting`): the words of the lines the notice list stands where it says.
   */
  | { type: "bots"; bots: PhoneBot[]; /** The agents a bot's box picks from, the desktop's own (`desk.agents`); absent from a computer that takes no pick from the phone. */ agents?: DeskAgent[]; /** The agents a definition file adds to those, after them in a box's list; under a key of their own, since a page before it stops at a kind it was not built with in `agents`. Absent with none, and from a computer before it. */ added_agents?: DeskAgent[]; rows: PhoneThreadRow[]; omitted?: number; asks?: PhoneBotAsk[]; resting?: PhoneBotAsk[]; unreadable?: boolean; /** The bots of the devices that computer opens, which the box's `@` lists after its own (`desk.device_bots`, PRD bot-other-device); absent while none and from an older computer. */ device_bots?: DeskDeviceBot[] }
  /** How many hits a find's search has in the open detail's whole conversation, `truncated` when its older part was not counted, and why it stopped short. */
  | { type: "found"; device_id: string; pane_id: string; term: string | null; total: number; truncated: boolean; unavailable?: "unavailable" | "record_changed" }
  /** Keys typed into the open detail's pane that were not sent or may not have arrived, by the kind of the desktop's input-lost notice (`KEYS_LOST` in `errorNotice.ts`); a computer before it tells none. */
  | { type: "input_lost"; device_id: string; pane_id: string; kind: string }
  /** What each running Hide Bot turn does now, by thread: the step the desktop's working line says, and when its message was sent, no word of it (issue 3697). A computer before it sends none, and a thread at work reads `생각 중`. */
  | { type: "bot_turns"; threads: Record<string, PhoneBotTurn> }
  /** This computer's notices to this app that still stand, on an authenticated reconnect and on each change (mission-126). */
  | { type: "notice_state"; tags: string[]; complete: boolean }
  /** The agents' usage, to a phone whose first frame says `usage` (`ASKS`), again when it changes; an older computer sends none. */
  | ({ type: "usage" } & PhoneUsage)
  /** hided's answer to a `bot_thread` call, to this phone alone: the core's value through the phone's whitelist, or its refusal code. */
  | { type: "bot_thread_result"; request_id: string; ok: boolean; value?: unknown; code?: string }
  /** hided's answer to an `automation` press: whether it sent the core's event; what the core did comes back on the automation. */
  | { type: "automation_result"; request_id?: string; action: AutomationAction | "look_seen" | "add" | "edit" | null; id?: string | null; ok: boolean; reason: string | null }
  /** hided's answer to a read or a merge: whether it sent the core's request; what GitHub did comes back on the card. */
  | { type: "pr_result"; request_id?: string; action: "read_pr" | "merge_pr" | "read_pr_feedback"; pr?: string | null; ok: boolean; reason: string | null }
  /** The holder watch's last screen mode; absent on older computers means false. */
  | { type: "rows"; device_id: string; pane_id: string; state: RowsState; text?: string; lines?: number; more?: boolean; alternate_screen?: boolean }
  | {
      type: "conversation";
      device_id: string;
      pane_id: string;
      /** `none`: the pane has no conversation to show, so its terminal stands alone. */
      state: "ok" | "none";
      mode?: "reset" | "append" | "older";
      messages?: ConversationMessage[];
      /** The thread's updates, from a computer that sends the thread to a phone that asked for it; absent from one before it, which sends `messages`. */
      updates?: PhoneThreadUpdate[];
      /** On an append, the first id of the updates the computer read again otherwise: those from it on are replaced by `updates`. */
      drop_from?: number | null;
      /** With the newest words, where they end: a name for what the agent last said (`Detail.said`), null where the computer cannot tell; absent on an older page and from a computer before it. */
      stand?: string | null;
      /**
       * The Hide parts of those updates' calls, by tool call id, and where the sessions they name run, as the desktop's thread page carries them.
       * An older Mac may leave out a letter's `letter_kind` and `reply_to` and a view's `view_id`, which this build always writes.
       */
      parts?: Record<string, ThreadPart>;
      sessions?: Record<string, ThreadSession>;
      /** The cursor for the page before the oldest message; null at the start. */
      before?: number | null;
      /** On a reset, which conversation it is, as the row of the pane that runs it names it (`PhoneAgent.session`); absent from a computer before it. */
      session?: string | null;
      /** On a reset a find asked for: which hit of the record it stands around, and that hit's update among `updates`. */
      found?: { index: number; id: number };
      /** What the agent runs now, on a reset or an append from a computer that answers (its hello says `answer`); null while nothing does. */
      running?: Running | null;
    }
  /** What the agent asks on its own screen, sent while its detail is open by a computer that answers; null once it asks nothing. */
  | { type: "ask"; device_id: string; pane_id: string; ask: PhoneAsk | null; /** What the agent asks now, in the computer's own words for it, "" for nothing (`Detail.asks`); absent from a computer before it. */ asks?: string }
  /** The agent's open Views, newest first; sent again only when they change. `omitted` counts the ones past hided's cap. */
  | { type: "looks"; device_id: string; pane_id: string; views: LookRow[]; omitted: number }
  /** A Hide Bot thread's 볼 것, answering `thread_looks` (mission-135); `refused` when hided reads none for it (Hide Bot off, a thread it does not hold). */
  | { type: "looks"; thread: number; views: LookRow[]; omitted: number; refused?: boolean }
  | { type: "look_result"; request_id: string; view_id: string; state: LookResultState; url?: string; reason?: LookPageReason; opens_at?: number; change?: PrFileChange }
  /** The changed files; `request_id` also names this list to a `look_code`, which asks for a file by its place in `files`. `opened` is
   * the place of the file the View was opened on, null once it is not in the change; an older computer does not say. */
  | { type: "look_changes"; request_id: string; view_id: string; files: LookFile[]; count: number; added: number; removed: number; opened?: number | null }
  | LookHead
  | { type: "look_chunk"; request_id: string; seq: number; data: string }
  | { type: "look_end"; request_id: string; view_id: string }
  /** `queued`: the reply waits in the pane's line for the agent's rest (PRD desk-queue D-01), which the `queue` frame shows. */
  | { type: "input_result"; request_id?: string; ok: boolean; reason: string | null; queued?: boolean; /** On `not_known`, whether the agent has said and asks what the question named. */ stands?: boolean }
  /** The open detail's waiting words, sent when they change; null once none wait (PRD desk-queue D-11). */
  | { type: "queue"; device_id: string; pane_id: string; queue: InputQueue | null }
  /** The words the open detail's terminal input holds, sent when they change; null once it holds none. A computer before the strip sends none. */
  | { type: "leftover"; device_id: string; pane_id: string; leftover: ThreadLeftover | null }
  /** A press on them was handed to the core, or why not; what it did comes back in the next `queue` frame. */
  | { type: "queue_result"; request_id?: string; ok: boolean; reason: string | null }
  /** An upload frame taken (hided/src/mobile/uploads.rs): a chunk on disk (`seq`), every byte in (`done`), or refused with why (`failed`). */
  /** The computer's half of the phone's dictation (`computerVoice.ts`): it took the session, it has a sound, a phrase, the whole text, or why it hears no more. */
  | { type: "voice_started"; session: string }
  | { type: "voice_taken"; session: string; seq: number }
  | { type: "voice_phrase"; session: string; index: number; text: string; start_ms: number; end_ms: number }
  | { type: "voice_final"; session: string; text: string; capped: boolean }
  | { type: "voice_error"; session: string | null; reason: string }
  | { type: "attach_ack"; stage: string; seq?: number; begun?: boolean; done?: boolean; cancelled?: boolean; failed?: string }
  | { type: "human_turn_result"; request_id?: string; ok: boolean; reason: string | null }
  /** Accepted for dispatch; progress and refusal remain on the core-owned row. A pane's wake answers with `sleepTarget` of its key as `sleep_id`. */
  | { type: "sleep_result"; request_id?: string; sleep_id: string; ok: boolean; reason: string | null }
  | ({ type: "start_catalog" } & StartCatalog)
  | { type: "start_result"; request_id?: string; ok: boolean; reason: string | null; device_id?: string; pane_id?: string }
  | { type: "push_state"; notifications: "on" | "refused" }
  /** The answer to `ping`: hided is there. */
  | { type: "pong"; id: number }
  | { type: "refused"; reason: string }
  | { type: "refused_request"; request: string; reason: string };

/** The only messages a phone sends after its first frame. */
export type PhoneMessage =
  /** `thread`: the bundle draws the thread with the desktop's rows, so the computer sends `updates`; a computer before it ignores it. */
  /**
   * `thread`: the bundle draws the session's thread with the desktop's rows; `background_end`: it also draws where
   * background work failed, which a computer sends only to a bundle that says so (an older one would count it as a call);
   * `turn_end`: it draws a turn's end line from its mark, where an older bundle is sent the stop as `interrupted` words.
   */
  | { type: "open"; device_id: string; pane_id: string; view: DetailView; thread?: boolean; background_end?: boolean; turn_end?: boolean }
  | { type: "view"; view: DetailView }
  | { type: "older"; before: number }
  | { type: "more" }
  | { type: "close" }
  /** Content of one View by its id, only while it is open; hided refuses anything else and logs it (D-16). */
  | { type: "look_open"; request_id: string; device_id: string; pane_id: string; view_id: string }
  | { type: "look_open"; request_id: string; thread: number; view_id: string }
  /** The changed lines of file `file` of the change list the View's read `list` answered, to a computer whose hello says `look_code`; it answers as a View's read does. */
  | ({ type: "look_code"; request_id: string; view_id: string; list: string; file: number } & ({ device_id: string; pane_id: string } | { thread: number }))
  /** The changed lines of the file the card of pull request `pr` lists as `file`, for the head commit the card shows, to a computer whose hello says `pr_files`; it answers as a View's read does. */
  | { type: "read_pr_file"; request_id: string; pr: string; head: string; file: string }
  /** The 볼 것 of a Hide Bot thread, once; asked again when its row says its Views moved (mission-135). */
  | { type: "thread_looks"; thread: number }
  /** The chunks up to `seq` arrived, to a computer whose hello does not say `acks`; it sends a few ahead of the last one confirmed. */
  | { type: "look_ack"; request_id: string; seq: number }
  /** The phone has read `received` of the session's messages, counted from the first, to a computer whose hello says `acks`: one `ack` for those that came together (`acks.ts`). */
  | { type: "ack"; received: number }
  /** The View's content was shown: it is seen, here and on the desktop (D-15). */
  | { type: "look_seen"; device_id: string; pane_id: string; view_id: string }
  | { type: "look_seen"; thread: number; view_id: string }
  /** A done step's kept picture by the name its mission frame lists (`stills.ts`), answered as a View's image read under that name. */
  | { type: "still_open"; request_id: string; still: string }
  /** A picture the operator sent, by the name the computer's Hide kept it under, to a computer whose hello says `sent_files`. */
  | { type: "still_open"; request_id: string; sent: string }
  /** The find in the open detail's conversation: a term to search, "" ending it; the hit of that search to bring, 1 for the newest; or the conversation's newest page again after one took it elsewhere. */
  | { type: "find"; term: string }
  | { type: "find"; show: number }
  | { type: "find"; latest: true }
  /** A picture of the operator's own that the open conversation's record alone holds, by the name its message was sent with (`_meta.hide.picture`), which only a computer that reads it back sends. */
  | { type: "still_open"; request_id: string; picture: string }
  | { type: "wake_sleeping_session" | "check_sleeping_session"; request_id: string; sleep_id: string }
  | { type: "wake_agent"; request_id: string; device_id: string; pane_id: string; fresh?: boolean }
  | { type: "human_turn_done"; request_id: string; device_id: string; pane_id: string; declaration: string }
  /** A reply's `stages` are the files uploaded for it (`uploads.ts`), typed as their paths before its words. */
  /** `interrupt`: ■, the keys the agent's definition stops its turn with, typed while it works (PRD desk-queue B33). */
  /** `leftover`: `그대로 보내기`, the words the strip shows, submitted with one Enter where the terminal's input still holds them. */
  | ({ type: "input"; request_id: string; device_id: string; pane_id: string } & ({ text: string; stages?: string[] } | { /** As `terminalKeys.ts` writes it. */ key: string } | { turn: string; kind: PhoneAsk["kind"]; choice: string } | { interrupt: true } | { leftover: string } | { /** Asks whether the input sent under this request was written, and types nothing: `ok`, `not_known`, or why nobody can say. `stand` and `asks` ask too whether the conversation still stands there (`Detail.said`, `Detail.asks`). To a computer whose hello says `inputs`. */ known: true; stand?: string; asks?: string }))
  /** ✕ or `보내기` on line `id` of the open detail's waiting words, or `▶ 이어 보내기`, `모두 지우기` and `되돌리기` on all of them; answered by a `queue_result`. */
  | { type: "queue"; request_id: string; device_id: string; pane_id: string; action: QueueAction; id?: number }
  /** A file attached to the reply being written, uploaded one phone message at a time; only to a computer whose hello says `attachments`. */
  | { type: "voice_model_warm" }
  | { type: "voice_start"; session: string }
  | { type: "voice_audio"; session: string; seq: number; data: string }
  | { type: "voice_stop"; session: string }
  | { type: "voice_cancel"; session: string }
  | { type: "attach_begin"; stage: string; name: string; size: number }
  | { type: "attach_chunk"; stage: string; seq: number; data: string }
  | { type: "attach_end"; stage: string }
  | { type: "attach_cancel"; stage: string }
  /** `option` counts from 1; one of `option`, `text` or `resend` (the desktop banner's own three). */
  | { type: "answer_mission"; request_id: string; mission: string; key: number; option?: number; text?: string; resend?: boolean; /** `지금 보내기` for the answer the mission holds (mission-149); a Mac before it refuses it. */ now?: boolean }
  /** The decision card's `자료 요청` for the question `key` names; the core asks the Conductor once per question. */
  | { type: "ask_mission_material"; request_id: string; mission: string; key: number }
  /** A one-press choice on the mission's safety net card (mission-144): the card's `hand_back` with no node, or a held row's `resume` or `drop` with its node, with the `since_unix_ms` the card or the row was drawn with. */
  | { type: "settle_mission_net"; request_id: string; mission: string; action: "hand_back" | "resume" | "drop"; since_unix_ms: number; node?: string }
  /** A closed View of the decision opened again on the Mac first; the row's `reopens` says what became of it. */
  | { type: "reopen_mission_view"; request_id: string; mission: string; key: number; view: string }
  /** The PR tab's own requests: `pr` is the list's key (`PhonePr.key`), `head` the card's head commit the merge was confirmed for. */
  | { type: "read_pr"; request_id: string; pr: string; look_again?: boolean }
  | { type: "merge_pr"; request_id: string; pr: string; head: string; method?: PrMergeMethod }
  | { type: "read_pr_feedback"; request_id: string; pr: string }
  /** [지금 실행], [멈춤] or [다시 켜기] on a listed automation, answered by an `automation_result`. */
  | { type: "automation"; request_id: string; action: AutomationAction; id: string }
  /** A once automation's line of 내 차례 was opened: its ended run `run` is looked at, and the core takes the line away (mission-104). */
  | { type: "automation"; request_id: string; action: "look_seen"; id: string; run: number }
  /** A reply's draft card registered from the phone (round-3): the Mac reads its name, task, bot and check from the card; the same card answers the same automation. An older Mac answers `invalid_request`. */
  | { type: "automation"; request_id: string; action: "add"; card: AutomationOrigin; schedule: AutomationSchedule; run_now?: boolean; notify?: AutomationNotify; until?: AutomationUntil | null }
  /** A bot automation's 알림 or 끝 changed from its card on the phone, those keys alone (`until: null` is 계속). */
  | { type: "automation"; request_id: string; action: "edit"; id: string; notify?: AutomationNotify; until?: AutomationUntil | null }
  /** One call on Hide Bot's threads, the desktop window's own (`desk_thread_call`), answered by a `bot_thread_result`. */
  | { type: "bot_thread"; request_id: string; call: BotThreadCall }
  /** A thread's replies shown up to item `through`: read here and on the desktop. */
  | { type: "bot_seen"; thread: number; through: number }
  /** `×` (`dismissed`) or `다시 보기` (`open`) on a thread's question card, `id` its `desk:<thread>:<item>`: the desktop's `desk_ask_fold`, to a computer whose hello says `ask_fold`. */
  | { type: "bot_ask_fold"; id: string; status: "open" | "dismissed" }
  /** One press on several (`모두 치우기` and its `되돌리기`), to a computer whose hello says `ask_fold_many`. */
  | { type: "bot_ask_fold"; ids: readonly string[]; status: "open" | "dismissed" }
  /** `×` (`dismissed`) or `되돌리기` (`open`) on a question an agent's session put to the operator (`open_asks`): the desktop's `session_missed_status`, to a computer whose hello says `session_ask_fold`. */
  | { type: "session_ask_fold"; device_id: string; pane_id: string; id: string; status: "open" | "dismissed" }
  /** The box's agent bar picked for a bot's next post or a thread: the desktop's own `desk_select` (mission-135). */
  | { type: "bot_select"; select: BotSelect }
  | { type: "bot_models"; models: { agent: DeskAgentId; profile: string | null; bot?: string } }
  /** The Hide Bot thread whose page the phone shows, or none: the computer reads it as it reads an open agent. */
  | { type: "bot_viewing"; thread: number | null }
  /** Answered by a `start_result`, like `start_agent`; the agent starts where the desktop would start it and the desktop's screen stays. */
  | { type: "delegate_pr"; request_id: string; pr: string; prompt: string; kind: StartKind; model?: string; effort?: string }
  | { type: "start_sheet"; open: boolean }
  | { type: "start_agent"; request_id: string; text: string; target: string; kind: StartKind; model?: string; effort?: string; /** The files attached, by their upload stages; only to a target that says `files`. */ stages?: string[] }
  /**
   * Each registration says which notices this phone opens beyond an agent's: `own`, a Hide Bot, mission or automation line of
   * 내 차례 (`ownTarget`). A computer sends those only to a phone that said so; an older phone opened them as an agent's.
   */
  | { type: "push_subscription"; subscription: { endpoint: string; keys: { p256dh: string; auth: string } }; opens: NoticeOpens }
  | { type: "push_permission"; state: "denied" | "default" }
  /** The iOS app's notifications: Apple's token for this install and the key this computer encrypts each notice with. */
  | { type: "apns_registration"; token: string; environment: "sandbox" | "production"; key: { p256dh: string; auth: string }; opens: NoticeOpens }
  /** The Android app's notifications: Google's FCM token for this install and the same per-computer key; FCM has one host, so no environment. */
  | { type: "fcm_registration"; token: string; key: { p256dh: string; auth: string }; opens: NoticeOpens }
  /** Asks whether hided still answers; the phone gives up the socket when nothing comes back. */
  | { type: "ping"; id: number };

export type AgentKey = { device_id: string; pane_id: string };

/**
 * The notices a phone opens beyond an agent's, as its registration says (`push_subscription`): a line of 내 차례 that is
 * no agent's (`own`), and several lines at once (`list`), which opens 내 차례. A computer sends a phone that does not say
 * `list` a batch's first line in its place.
 */
export type NoticeOpens = ("own" | "list" | "notice_state")[];

/**
 * What this page's worker (`public/m/sw.js`) and the apps' own notification code (`mobile/`) word and open; an app before
 * mission-126 said `own` alone, so its computer sends it each batch's first line.
 */
export const NOTICE_OPENS: NoticeOpens = ["own", "list"];

/**
 * What the apps read beyond the worker: the set of their computer's notices that still stand (`notice_state`), which every
 * push and the app's connection carry and by which the apps close the rest; the worker reads none, so its computer keeps
 * naming what closes (`clear`).
 */
export const APP_NOTICE_OPENS: NoticeOpens = [...NOTICE_OPENS, "notice_state"];

/**
 * What one computer says stands of its notices to this phone (`notice_state`): the tags that should still show, and whether
 * that is all of them; a set it could not send whole closes nothing.
 */
export type NoticeStanding = { tags: readonly string[]; complete: boolean };

/** Of `tags`, this computer's notices to close by its set of what stands: lines' notices not in a whole set; none from a part. */
export function standingStale(tags: readonly string[], standing: NoticeStanding): string[] {
  if (!standing.complete) return [];
  const stands = new Set(standing.tags);
  return tags.filter((tag) => openKey(tag) !== null && !stands.has(tag));
}

/** A bot as the bot tab draws it: its face, the agent and model its next post goes on, its dots and its room's counts. */
export type PhoneBot = {
  id: string;
  /** Includes changes to rows that do not fit in a frame. */
  rows_rev?: number;
  name: string;
  /** The default bot, Hide, which wears Hide's icon. */
  default: boolean;
  look: BotLook | null;
  agent: DeskAgentId | null;
  /** The agent's own names for the model and effort a post takes. */
  model: string | null;
  effort: string | null;
  /** What its room's box picked for the next post, by id, the desktop's `bots[].selection`; absent from a computer that takes no pick from the phone. */
  selection?: DeskSelection;
  unread: boolean;
  /** A thread of it is in 내 차례: its dot is the warning one. */
  turn: boolean;
  /** Its threads in 내 차례 and 작업 중, and from a Mac since 2026-12-10 in 읽을 것, each thread in one (`DeskThreadCounts`); a Mac before it counted a read question and a finished reply over work too. */
  counts: { asking: number; active: number; reads?: number };
  /** It has threads older than the frame's rows, which `list` reads. */
  more: boolean;
  /** Its source conversations by number (mission-156), which the room's top line opens whether or not the frame carries their rows; absent from a Mac before them. */
  sources?: number[];
  /**
   * Its lasting conversation: its number and revision, with its row, whose state moves without the revision, while the frame had
   * room for it; null before the first message, absent from a computer whose bots keep a list of posts.
   */
  conversation?: { number: number; rev: number; row?: PhoneThreadRow } | null;
  /** How many threads were started in Hide with it; a computer that says it takes `threads` (`DeskBotThreads::listed`), an older one only `list`. */
  listed?: number;
  /** Where its talk from outside came from (`desk_threads.bots[].outside`), and the places left out past it. */
  outside?: DeskOutsidePlace[];
  outside_more?: number;
  /** The first sentence of its words, which the box's `@` lists beside its name (PRD bot-to-bot-talk 3); absent for empty words and from an older computer. */
  role?: string;
  /** What waits on the operator over its main box, the oldest first (`desk_threads.bots[].checks`), no session's pane among it; absent from a computer before it, which the phone makes its list for (`checksOfOlder`). */
  checks?: Check[];
  /** How many more wait, the newest, left out of `checks` for the frame's size. */
  checks_more?: number;
};

/** A thread's row in its bot's room (the desktop's `DeskThreadRow`, its first post cut to its title and its files to their count). */
export type PhoneThreadRow = Pick<DeskThreadRow, "number" | "at_unix_ms" | "last_at_unix_ms" | "ended_at_unix_ms" | "last_reply_at_unix_ms" | "agent" | "title" | "working_line" | "files" | "replies" | "sessions" | "state" | "answering" | "wait" | "unread" | "mark" | "mark_read" | "blocked" | "limit" | "stop_settled" | "rev" | "stand"> &
  /** When it last moved between its groups; absent from an older Mac. */
  Partial<Pick<DeskThreadRow, "moved_at_unix_ms">> &
  /** Its lead when not its room's bot, the bots taking part and their talk, as the desktop's row (PRD bot-to-bot-talk); absent while one bot takes part and from an older Mac. */
  Pick<DeskThreadRow, "lead" | "participants" | "talk"> &
  /** The work its agent runs in the background, the desktop row's counts and names, which the tray's 도는 중 lists; absent while none and from a Mac that predates it. */
  Pick<DeskThreadRow, "subagents" | "subagent_rows" | "background" | "background_rows"> &
  /** Its lead answers in the room's conversation, as the desktop's row (`in_room`); absent otherwise and from an older computer, whose lines stand under the operator's message. */
  Pick<DeskThreadRow, "in_room"> &
  /** The bots of other devices it names and the device it waits for to connect again, as the desktop's row (PRD bot-other-device); absent otherwise and from an older computer. */
  Pick<DeskThreadRow, "device_bots" | "reconnecting"> & {
  bot: string;
  /** The automation that posted it, by its name then (PRD bot-automation B9, B20); none for the operator's post. */
  automation?: string;
  /** The outside connection that posted it, by its name then (PRD external-connections B11); absent for the operator's and an automation's post. */
  connection?: string;
  /** Optional program name on an operator post. */
  from?: string;
  /** The place it is its bot's source conversation of (`DeskThreadRow::source`, mission-156): the room's list leaves it out and its top line opens it; absent from an older computer. */
  source?: DeskThreadRow["source"];
  /** Older phones exclude every source from the post list. */
  outside?: "connection" | "program" | "terminal";
  origin?: DeskThreadRow["origin"];
  /**
   * Its first post's first line, the title it had before Hide AI named it, which the room's list shows as the post while
   * `title` is Hide AI's (PRD bot-thread-analysis B5, B22); absent from a Mac before it, whose title is that line.
   */
  text?: string;
  /** The last reply's line: Hide AI's one line, else its first line of words, else the letter it handed. */
  line: { kind: "text"; text: string } | { kind: "handed"; name: string; line: string } | null;
  /** What the sessions it started made (`DeskThreadMade`, mission-135), absent while they made nothing and from a computer before it. */
  made?: PhoneThreadMade;
  /** The missions its row stands for, each worn as its chip (`DeskThreadRow.row_missions`, mission-147); absent while none and from a computer before it. */
  missions?: string[];
};

/**
 * What a thread's sessions made, as the phone is sent it (`hide-core` phone `PhoneThreadMade`): its Views, no pull request among
 * them, with no file, page, checkout or device, which its 볼 것 reads by the thread and the View's id (`thread_looks`); each pull
 * request as every PR list draws it, which the phone's PR list finds by its address.
 */
export type PhoneThreadMade = {
  outputs?: { id: string; kind: Exclude<DeskOutputKind, "pr">; label: string; seen: boolean }[];
  more?: boolean;
  missions?: string[];
  pulls?: SessionPull[];
};

/** One running turn as the computer tells it (`PhoneBotTurn` in hide-core): `writing` once it has written words, `loading` while its agent's process opens. */
export type PhoneBotTurn = { step: DeskStepKind | null; writing?: boolean; loading?: boolean; since_unix_ms: number };

/** A thread's line of 내 차례 (`desk_threads.asks`); only a mission session carries its address to the phone. */
export type PhoneBotAsk = Omit<DeskThreadAsk, "ask" | "menu"> & { bot: string; ask: DeskAskWords; /** The pane of the mission's session it asks for, which the phone opens to answer it (mission-147); absent otherwise. */ pane_id?: string; /** That pane's device, as the core projection keys it. */ device_id?: string };

/** A call on Hide Bot's threads; `send` with `ask` answers that card, `way` saying how. */
/** What a `find` in a Hide Bot thread answers; `truncated` and `unavailable` as a session's (`found`). */
export type FoundItems = { hits: number[]; truncated: boolean; unavailable?: "unavailable" };

export type BotThreadCall =
  | { read: { thread: number; before?: number; after?: number } }
  | { list: { bot: string; before: number; since?: number } }
  /** The bot's threads by when each last moved, or those `find` names, the page after `from`, of what changed after `since` (contract B17, B20). */
  | { threads: { bot: string; outside: boolean; find: string; from: DeskThreadSpot | null; since?: number } }
  /** The items of a thread whose words hold `term`, newest first (`FoundItems`), to a computer whose hello says `find`. */
  | { find: { thread: number; term: string } }
  /** `새 주제로 시작` in bot `bot`'s room, to a computer whose hello says `switch` (mission-163). */
  | { topic: { bot: string } }
  /** `3번 더` on a talk's last question, to a computer whose hello says `bot_talk` (PRD bot-to-bot-talk). */
  | { talk_more: { thread: number } }
  /** `지금 전달` on waiting message `id`, one its page says is `deliverable` (with-hide/hide issue 4185). */
  | { deliver: { thread: number; id: number } }
  /** `다시 시도` on a thread that stopped, by its line of `확인할 것`, to a computer whose bots carry `checks`. */
  | { retry: { thread: number; since: number } }
  /** ■ on a thread's turn, to a computer whose hello says `bot_stop`; answered with what it gives back (`PhoneThreadStopped`). */
  | { stop: { thread: number } }
  /** The words ■ gave this phone stand in its box, so message `item` may leave the thread; said twice it changes nothing. */
  | { stop_taken: { thread: number; item: number } }
  /**
   * The answer to a waiting approval card, one of its own `options` by id, or none for `거절…` on a card with no refusing one;
   * `text` the line written with a refusal. To a computer whose hello says `bot_approval`; refused `approval_unknown` for a card
   * answered or closed already, `approval_option`, `approval_text`.
   */
  | { approval: { thread: number; id: number; option?: string; text?: string } }
  | { send: { thread?: number; bot?: string; text: string; source?: "conversation"; start?: DeskThreadStart; continue_with?: DeskAgentId; ask?: number; way?: "choice" | "direct"; intent?: string; /** Asks whether the message sent under `intent` was taken, and sends nothing: its thread, or `not_known`. To a computer whose hello says `inputs`. */ known?: true; /** The files uploaded for the box (`uploads.ts`), to a computer whose hello says `sent_files`. */ stages?: string[]; /** Talk mode's turn, to a computer whose hello says `spoken` (an older one refuses the field). */ spoken?: true; /** The bots the person picked with `@`, by id, to a computer whose hello says `bot_talk`. */ to?: string[]; /** Whether a thread was answered in its bot's main conversation, not in the thread, to a computer whose hello says `from_conversation`. */ from_conversation?: boolean } };

/**
 * A file the operator sent with a thread's message: its name, and the name Hide kept it under when it has one (`stored`, the
 * desktop's `SentAttachment.stored`), by which a picture is read back (`still_open` with `sent`); the folder stays on the computer.
 */
export type PhoneFile = { name: string; stored?: string };
/** A message's file as the computer sends it: a `PhoneFile`, or from a computer at this protocol before stored names, its name alone. */
export type PhoneFileWire = PhoneFile | string;

/**
 * What ■ gave back to this phone, as the desktop's `DeskThreadStopped`: a message's words, null for one that stays, with a file or a
 * chip the phone's box could not send again among them. It leaves the conversation once the phone says its box holds it (`stop_taken` with `item`);
 * `thread_leaves` when the thread holds nothing else and leaves with it.
 */
export type PhoneThreadStopped = { back: string | null; item?: number; thread_leaves?: boolean };

/** A chip in the operator's words, drawn as `@<name>`. */
export type PhoneMention = { kind: DeskMention["kind"]; name: string };
/** A session a line names: its name, its agent and its mark now. */
export type PhoneSession = DeskSessionChip;

/** One line of a thread as the phone draws it; a kind a later computer adds is passed by. */
export type PhoneItem =
  /** `truncated`: `text` was cut at the agent conversation's limit (20,000 characters) to fit one frame. */
  | { kind: "user"; id: number; author?: DeskThreadOpener; text: string; truncated?: boolean; at_ms: number; mentions: PhoneMention[]; files: PhoneFileWire[]; /** The outside connection that wrote it, by its name then (PRD external-connections B11); absent for the operator's. */ connection?: string; from?: string; /** Spoken in talk mode (🎤); absent when typed and from an older Mac. */ spoken?: boolean; /** A bot's call, to whom and its number in the thread's talk (PRD bot-to-bot-talk 3); absent otherwise and from an older Mac. */ call?: DeskCall }
  | { kind: "reply"; id: number; agent: DeskAgentId; /** The bot that wrote it when it is not the thread's lead: its guest (PRD bot-to-bot-talk 3); absent otherwise and from an older Mac. */ bot?: string; text: string; truncated?: boolean; at_ms: number; state: DeskReplyState; sessions: PhoneSession[]; missions: DeskMissionMention[]; progress?: { text: string; before?: number }[]; progress_cut?: boolean; command_finished?: boolean; automations?: DeskAutomationMention[]; /** Automation drafts on the reply (round-3 카드); absent from a Mac before them. */ automation_drafts?: AutomationDraftCard[]; /** The automation threads whose run results the reply tells (round-3 decision 13); absent from a Mac before them. */ automation_threads?: number[]; /** The automations its turn changed (round-3 정한 것 3); absent from a Mac before them. */ changed_automations?: string[]; end?: DeskReplyEnd }
  | { kind: "letter"; id: number; thread?: number; name: string; letter_kind: string; line: string; at_ms: number; agent_kind: string | null }
  | { kind: "handed"; id: number; thread?: number; name: string; letter_kind: string; line: string; agent_kind: string | null }
  /** `sent` the text and keys an older phone draws, `answer` what the send did and `words` the text it typed, as the desktop's line (`answeredLine`). */
  | { kind: "answered"; id: number; name: string; sent: string; answer?: DeskAnswered; words?: string; at_ms: number }
  /** Hide's line for a session the thread started that ended its turn without a word to it. */
  | { kind: "session_end"; id: number; name: string; end: SessionEndKind; at_ms: number }
  /** The operator's answer to a mission the thread records, where it was given (mission-149): its press opens the mission's page. */
  | { kind: "mission_answer"; id: number; mission: string; question: string; answer: string; option?: number; key: number; at_ms: number }
  | { kind: "ask"; id: number; question: string; choices: string[]; session: string | null; at_ms: number; answer: DeskAskAnswer | null; replaced: boolean; /** Hide asks it for a step in another app; absent otherwise and from an older computer. */ screen?: true; /** The bot that asks when it is not the thread's lead, or whose work Hide asks about: this machine's by its id, another device's by its `DeskDeviceBot.id`; absent for the lead's own, and from an older core for any of this machine's. */ bot?: string; /** Hide's own question about work that went when that bot's device stopped, answered as any card's; absent otherwise. */ lost?: DeskLostWork }
  | { kind: "approval"; id: number; card: DeskCardKind; /** Whole while the card waits, up to a message's 20,000 characters with the fields beside it; the first 200 once it is answered or closed, and from a computer before `bot_approval`. */ command: string; /** A waiting card's words were cut: the phone cannot show the whole of what would run. */ truncated?: true; state: DeskApprovalState; /** The agent's own options while it waits, which `approval` answers with; absent once settled and from a computer before `bot_approval`. */ options?: DeskOption[]; folder?: string; reason?: string; runs?: string[]; plan_runs?: string[]; /** The kind of the option pressed, the agent's own name for it and the line written with a refusal; absent while it waits. */ chosen?: DeskOptionKind; answer?: string; refusal?: string; /** The bot of another device whose agent asks, by its `DeskDeviceBot.id`; absent otherwise and from an older computer. */ bot?: string }
  | { kind: "notice"; id: number; notice: DeskNotice; agent: DeskAgentId | null; /** The guest bot's id on `guest_joined` and `guest_left` (PRD bot-to-bot-talk 3); the code on `bot_refused`; absent on any other notice and from an older computer. */ detail?: string; /** The bot of another device `bot_refused` is about (`DeskDeviceBot.id`, PRD bot-other-device); absent on every other. */ bot?: string; /** The usage limit a `turn_failed` ran into; absent on every other and from an older computer. */ limit?: DeskLimit }
  /** Another agent went on with a blocked conversation or thread (contract, Q-5): the one that did. */
  | { kind: "switched"; id: number; agent: DeskAgentId }
  /** The room's new topic began here (mission-163): its divider. */
  | { kind: "topic"; id: number; at_ms: number }
  | { kind: "job"; id: number; title: string | null; agent_kind: string | null; mark: RowMark | null };

/** A page of a bot's threads, the one that moved last first, or of those some words find (`bot_thread` `threads`); `next` is where to go on, `rev` how far the threads had changed (what `since` takes) and `unreadable` the threads whose record could not be read whole. */
export type PhoneThreadsPage = { rows: PhoneThreadRow[]; hits: DeskThreadHit[]; next: DeskThreadSpot | null; rev: number; unreadable: number[] };

/** A page of a thread (`bot_thread` `read`): its row, its first post, its items oldest first and the replies waiting their turn. */
export type PhoneThreadMessage = { item: number; text: string; truncated?: boolean; mentions: PhoneMention[]; files: PhoneFileWire[]; at_unix_ms: number };

export type PhoneThreadPage = {
  row: PhoneThreadRow;
  head: DeskThreadHeadFlags & PhoneThreadMessage;
  /** The message of the bot's conversation it started from, which it heads with as a quote (contract B5); absent for one that started from none, and from a computer whose bots keep a list of posts. */
  start?: PhoneThreadMessage & { author: DeskThreadOpener; agent: DeskAgentId | null };
  /** A conversation's page: the threads started from the messages it carries; `threads_more` when the frame left some out. */
  threads?: PhoneThreadRow[];
  threads_more?: true;
  items: PhoneItem[];
  /** Older items of the thread exist before `items`. */
  more: boolean;
  newer?: boolean;
  queued: { id: number; text: string; connection?: string; from?: string; /** Spoken in talk mode; absent when typed and from an older Mac. */ spoken?: boolean; /** The desktop page's own (`DeskQueuedMessage`): `지금 전달` gives it to the running turn, it is on its way there, or no one can say whether it went; each absent otherwise and from an older Mac. */ deliverable?: boolean; delivering?: boolean; failure?: InputQueueFailure }[];
  /** How many queued replies were cut to their start (`…`) to fit one frame; each is still listed. */
  queued_cut?: number;
  /** How full the thread's session context is, which the reply box draws as the desktop's does; absent while unknown or from an older computer. */
  context?: DeskContextUsage;
  /** The thread's agent, model, effort and profile, which its box's agent bar draws, its agent fixed; absent from a computer that takes no pick from the phone. */
  selection?: DeskSelection;
  /** The model and effort that bar shows, the desktop page's own (`DeskThreadPage.choice`); absent where nothing says and from an older computer. */
  choice?: ThreadChoice;
  /** Another agent picked for the thread, which its next turn opens (`DeskThreadPage.switch`, mission-163); absent while none waits and from an older computer. */
  switch?: DeskSelection;
  /** What the thread asks, read or not, until answered or folded, which the tray over its box lists (`DeskThreadPage.question`), the value its dot reads; absent while none and from a Mac that predates it. */
  question?: { id: string; since_unix_ms: number; ask: DeskAskWords; /** The pane of the mission's session it asks for (mission-147), which the phone opens to answer it. */ pane_id?: string; /** That pane's device, as the core projection keys it. */ device_id?: string };
  /** The question the thread holds while `question` is another ask before it, the tray's second line (`DeskThreadPage.held_question`); absent while none and from an older Mac. */
  held_question?: { id: string; since_unix_ms: number; ask: DeskAskWords };
  /** `×` folds `question` (`DeskThreadPage.question_folds`); `held_question` always folds. Absent from an older computer. */
  question_folds?: boolean;
  /** The question cards on this page the operator folded (`DeskThreadPage.folded_asks`), by item; absent while none. */
  folded_asks?: number[];
};

/** A pick in a bot box's agent bar: for bot `bot`'s next post, or for thread `thread`'s next turn, another agent only to a computer whose hello says `switch` (mission-163). */
export type BotSelect =
  | { bot: string; agent?: DeskAgentId; model?: string; effort?: string; profile?: string }
  | { thread: number; agent?: DeskAgentId; model?: string; effort?: string; profile?: string };

/** The target a pane's wake is answered under (`AgentKey::tag` in hided): one id per pane, as a SleepId is per conversation. */
export function sleepTarget(key: AgentKey): string {
  return `${key.device_id}|${key.pane_id}`;
}

export function sameKey(a: AgentKey | null, b: AgentKey | null): boolean {
  return !!a && !!b && a.device_id === b.device_id && a.pane_id === b.pane_id;
}

/** The sentences that carry a count limit, named by `{{limit}}`. */
type LimitKey = "mobile.input.tooLong" | "mobile.start.tooLong" | "mobile.refusal.phoneLimit";

/** The other input, refusal, row and start sentences carry no value. */
type PlainKey = Exclude<Extract<MessageKey, "mobile.kept.full" | `coreError.notice.input${string}` | `mobile.input.${string}` | `mobile.refusal.${string}` | `mobile.rows.${string}` | `mobile.start.${string}` | `mobile.mission.answer.${string}` | `mobile.mission.material.${string}` | `mobile.mission.net.${string}` | `mobile.mission.reopen.${string}` | `mobile.prs.refusal.${string}` | `mobile.automations.refusal.${string}` | QueueKey>, LimitKey>;

/** The waiting line's refusals and ■'s, and a reply held back for words left in the terminal's input, which the phone says in the desktop's words (PRD desk-queue B8, B9, B12). */
type QueueKey = "desk.queued.full" | "panes.attachment.deskFull" | "desk.thread.input.agent_asking" | "desk.thread.input.agent_not_working" | "desk.thread.input.interrupt_unsupported" | "desk.leftover.refused" | "desk.thread.input.composer_unreadable";

/** A sentence the phone shows, kept as its catalog key so it follows a language change. */
export type Notice = { key: PlainKey } | { key: LimitKey; limit: number };

/** `words` fills a notice about one pull request with what its host calls it (`noun`). */
export function noticeText(t: TFunction<"translation">, notice: Notice, words?: { noun: string }): string {
  return "limit" in notice ? t(notice.key, { limit: notice.limit }) : t(notice.key, words);
}

/** The core's one notice list as a computer's `notices` frame carries it (`PhoneNotices`): its items past the frame's budget left out and counted, and 내 차례's whole count, the 에이전트 tab's and the icon's number. */
export type PhoneNotices = { items: ListNotice[]; omitted: number; needs_you: number };

/**
 * The kinds of a computer's own lines, the items with no agent row, each drawn from its own frame's words: a Hide Bot thread's
 * question, an automation stopped for a person, a mission's item, an automation's result to read, a Hide Bot thread's unread reply,
 * a Hide Bot thread at work, and a question the operator read and left. Where each stands is the core's notice list's (operator decision 2026-12-03,
 * mission-135), never the phone's.
 */
export const OWN_LINE_KINDS = ["desk_asks", "automation_asks", "mission_asks", "automation_looks", "desk_reads", "desk_works", "desk_rests"] as const;
export type OwnLineKind = (typeof OWN_LINE_KINDS)[number];

/**
 * Which line draws an item of each kind of the notice table that a phone reads (`contracts/notice-surfaces.json`); a kind the table
 * shows a phone that is neither here nor an agent row's fails `protocol.test.ts`, so none falls silently into 내 차례's `N개 더`.
 */
export const OWN_LINE_OF: Record<string, OwnLineKind> = {
  bot_thread_asks: "desk_asks",
  bot_thread_screen_asks: "desk_asks",
  automation_paused: "automation_asks",
  bot_automation_paused: "automation_asks",
  mission_ask: "mission_asks",
  finished_mission_ask: "mission_asks",
  automation_look: "automation_looks",
  bot_automation_no_post: "automation_looks",
  bot_thread_unread_reply: "desk_reads",
  bot_thread_read_question: "desk_rests",
  bot_thread_working: "desk_works",
};

/** One kind of own lines in one group, as the notice list stands them, in its order. */
export type OwnList = { kind: OwnLineKind; group: GroupId; items: readonly ListNotice[] };

const ownListCache = new WeakMap<PhoneNotices, OwnList[]>();

/** A computer's own lines by kind and the group the core stands each in, in `OWN_LINE_KINDS`' order; none before its list came. Kept per list, so a store selector gets the same value back. */
export function ownListOf(notices: PhoneNotices | null): OwnList[] {
  if (!notices) return NO_OWN_LIST;
  const kept = ownListCache.get(notices);
  if (kept) return kept;
  const lists: OwnList[] = [];
  for (const kind of OWN_LINE_KINDS) {
    for (const item of notices.items) {
      if (OWN_LINE_OF[item.kind] !== kind) continue;
      const list = lists.find((one) => one.kind === kind && one.group === item.group);
      if (list) (list.items as ListNotice[]).push(item);
      else lists.push({ kind, group: item.group, items: [item] });
    }
  }
  ownListCache.set(notices, lists);
  return lists;
}
const NO_OWN_LIST: OwnList[] = [];

/** The ids of a list's missions or automations, in its order. */
export function listedIds(items: readonly ListNotice[]): string[] {
  return items.flatMap((item) => (item.place.kind === "mission" || item.place.kind === "automation" ? [item.place.id] : []));
}

/** The Hide Bot threads of a list, in its order. */
export function listedThreads(items: readonly ListNotice[]): number[] {
  return items.flatMap((item) => (item.place.kind === "bot" ? [item.place.thread] : []));
}

/** One kind of own lines: the group its core puts it in and how many of them its frames have the words of. */
export type OwnLines = { kind: OwnLineKind; group: GroupId; count: number };

/** How many own lines stand in `group`. */
export function ownCount(lines: readonly OwnLines[], group: GroupId): number {
  return lines.reduce((sum, line) => sum + (line.group === group ? line.count : 0), 0);
}

/**
 * What a computer's notifications of own lines close by (mission-126): the ids its notice list stands in 내 차례 or 읽을 것 now, a
 * Hide Bot question by its ask's id (`asks`, the bots frame's); null for every kind while the list left items out or has not come,
 * and for the bot kind before the bots frame came.
 */
export function ownListedOf(notices: PhoneNotices | null, asks: readonly PhoneBotAsk[] | null): OwnListed {
  if (!notices || notices.omitted > 0) return { bot: null, mission: null, automation: null };
  const of = (kind: OwnLineKind) => ownListOf(notices).filter((list) => list.kind === kind).flatMap((list) => list.items);
  const threads = listedThreads(of("desk_asks"));
  return {
    bot: asks ? asks.filter((ask) => threads.includes(ask.thread)).map((ask) => ask.id) : null,
    mission: listedIds(of("mission_asks")),
    automation: listedIds([...of("automation_asks"), ...of("automation_looks")]),
  };
}

/** The mark an own line wears in `group`: the operator's turn in 내 차례, a result to read anywhere else. */
export function ownMark(group: GroupId): "turn" | "done" {
  return group === "needs_you" ? "turn" : "done";
}

/** The groups in the order every list draws them, the core's (`tasks::TaskGroup`). */
export const GROUP_ORDER: readonly GroupId[] = ["needs_you", "done", "revisit", "working", "seen"];

/** The groups to draw: the core's, in its order, with a group only own lines fill put in its place among them (`lines`). */
export function ownGroups(ids: readonly GroupId[], lines: readonly OwnLines[]): GroupId[] {
  const out = [...ids];
  for (const group of GROUP_ORDER) {
    if (out.includes(group) || ownCount(lines, group) === 0) continue;
    const after = out.findIndex((id) => GROUP_ORDER.indexOf(id) > GROUP_ORDER.indexOf(group));
    out.splice(after === -1 ? out.length : after, 0, group);
  }
  return out;
}

/** Each group's name, the desktop 태스크 list's own words; `seen` is 쉬는 중, an older computer's quiet rows included. */
export const GROUP_TITLE: Record<GroupId, MessageKey> = {
  needs_you: "taskLens.group.needs_you",
  done: "taskLens.group.done",
  revisit: "taskLens.group.revisit",
  working: "taskLens.group.working",
  seen: "taskLens.group.resting",
};


/** The longest reply a computer before `answer` writes in one input, on one line. */
export const MAX_REPLY_CHARS = 2000;

/** The most bytes one message from the phone may hold; hided drops a longer one unread (hided/src/mobile/phone.rs MAX_FRAME). */
/**
 * What the agent asks on its own screen (hided/src/mobile/ask.rs, Doop 03, 04): its question with each choice's note, its plan
 * waiting for approval, or a tool call waiting for permission with the first of the command it runs. `turn` names the ask an
 * answer is written for; `answerable` says the computer types a picked choice as the keys the agent's screen takes, and when it is
 * false the choices are shown and answered in the terminal. A question's choice is its place (`1` for the first); a plan's is
 * `approve` or `keep_planning`; a permission's is `allow`, `allow_always` or `deny`.
 */
export type PhoneAsk = {
  kind: "question" | "plan_approval" | "permission";
  turn: string;
  since_ms: number | null;
  text?: string;
  truncated?: boolean;
  command?: string;
  command_truncated?: boolean;
  /** The call the computer tied the ask to, when it could: the same call under a new turn is the same ask. */
  call?: string;
  choices: { id: string; label?: string; note?: string }[];
  answerable: boolean;
};

/**
 * Which ask an answer belongs to: the agent's call when the computer names one, else the turn and what it asks, so a new
 * question or approval with the same words is a new ask and an answered one that stays open under a new turn is not.
 */
export function askIdentity(key: AgentKey, ask: PhoneAsk): string {
  const what = ask.call !== undefined ? `call ${ask.call}` : `turn ${ask.turn} ${JSON.stringify([ask.text ?? null, ask.command ?? null, ask.choices])}`;
  return `${key.device_id}|${key.pane_id}|${ask.kind}|${what}`;
}

/** What `identity` (`askIdentity`) was made on when it is one of `key`'s asks: its call, or its turn; null for another agent's. */
export function askOf(identity: string, key: AgentKey): { call: string } | { turn: number } | null {
  const agent = `${key.device_id}|${key.pane_id}|`;
  if (!identity.startsWith(agent)) return null;
  const rest = identity.slice(agent.length);
  const what = rest.slice(rest.indexOf("|") + 1);
  if (what.startsWith("call ")) return { call: what.slice("call ".length) };
  return { turn: Number(what.slice("turn ".length, what.indexOf(" ", "turn ".length))) };
}

/**
 * What runs now under the agent's turn, by kind and since when, never by what it runs (Doop 02); `unknown` when the computer
 * kept fewer of the agent's open calls than it made, so it cannot say.
 */
export type Running = { kind: string; since_ms: number | null };

/** The input that picks `choice` on the ask the phone showed: typed by the computer as keys, never as text. */
export function choiceMessage(key: AgentKey, ask: Pick<PhoneAsk, "turn" | "kind">, choice: string, requestId: string): Extract<PhoneMessage, { type: "input" }> {
  return { type: "input", request_id: requestId, device_id: key.device_id, pane_id: key.pane_id, turn: ask.turn, kind: ask.kind, choice };
}

export const MAX_FRAME_BYTES = 16 * 1024;

/**
 * More than the request id `newRequestId` makes for the next decades (`<time in base 36>-<counter>-<16 hex>`), so a reply measured
 * while it is written, before its id exists, is measured at least as large as the message that leaves.
 */
export const REQUEST_ID_BYTES = 40;

/** The `input` a reply leaves in, with the stages of the files it attaches, the one shape `sendReply` sends and `replyFits` measures. */
export function replyMessage(key: AgentKey, text: string, requestId: string, stages: readonly string[] = []): Extract<PhoneMessage, { type: "input" }> {
  return { type: "input", request_id: requestId, device_id: key.device_id, pane_id: key.pane_id, text, ...(stages.length > 0 ? { stages: [...stages] } : {}) };
}

/** A stage's length (a UUID), for measuring a reply whose files are still uploading. */
export const STAGE_CHARS = 36;

/** Whether a reply fits one phone message as JSON, its escapes and its files' stages counted (a new line, a quote and a tab take two bytes each). */
export function replyFits(key: AgentKey, text: string, requestId = "x".repeat(REQUEST_ID_BYTES), files = 0): boolean {
  const stages = Array.from({ length: files }, () => "x".repeat(STAGE_CHARS));
  return new TextEncoder().encode(JSON.stringify(replyMessage(key, text, requestId, stages))).length <= MAX_FRAME_BYTES;
}

/**
 * Why a reply cannot be sent yet, checked before it leaves the phone (B26, B27). A computer with `answer` (`lines`) takes new lines
 * and tabs and any length one message holds, the rule of the desktop conversation; one before it takes one line of 2,000 characters.
 */
export function replyProblem(text: string, lines: boolean, key?: AgentKey, files = 0): string | null {
  if (text.trim().length === 0 && files === 0) return "empty";
  if (lines) {
    // eslint-disable-next-line no-control-regex
    if (/[\u0000-\u0008\u000b-\u001f\u007f-\u009f]/.test(text)) return "control_characters";
    return key && !replyFits(key, text, undefined, files) ? "too_long" : null;
  }
  if ([...text].length > MAX_REPLY_CHARS) return "too_long";
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f-\u009f]/.test(text)) return "control_characters";
  return null;
}

/** The line under the reply bar for a refused or failed input; `lines` words a reply too long for one message, which has no count. */
export function inputFailure(reason: string | null, lines = false): Notice {
  switch (reason) {
    case "uncertain":
      return { key: "mobile.input.uncertain" };
    case "in_flight":
      return { key: "mobile.input.inFlight" };
    case "empty":
      return { key: "mobile.input.empty" };
    case "too_long":
      return lines ? { key: "mobile.input.tooLongMessage" } : { key: "mobile.input.tooLong", limit: MAX_REPLY_CHARS };
    case "control_characters":
      return lines ? { key: "mobile.input.controlCharacter" } : { key: "mobile.input.controlCharacters" };
    case "gone":
      return { key: "mobile.input.gone" };
    case "stale":
    case "unknown_choice":
      return { key: "mobile.input.stale" };
    case "screen_differs":
      return { key: "mobile.input.screenDiffers" };
    // Until the strip that names the words arrives, a moment later.
    case "terminal_holds":
      return { key: "desk.leftover.refused" };
    // `그대로 보내기` where the terminal's input cannot be read now.
    case "composer_unreadable":
    case "composer_unconfirmed":
      return { key: "desk.thread.input.composer_unreadable" };
    case "ask_not_shown":
      return { key: "mobile.input.askNotShown" };
    case "answers_full":
      return { key: "mobile.input.answersFull" };
    case "asleep":
      return { key: "mobile.input.asleep" };
    case "device_unreachable":
      return { key: "mobile.input.deviceUnreachable" };
    case "attachment_lost":
      return { key: "mobile.input.attachmentLost" };
    case "attachment_failed":
      return { key: "mobile.input.attachmentFailed" };
    case "offline":
      return { key: "mobile.input.offline" };
    // ■ that never left this phone.
    // Of words that were to wait for the link (`later.ts`): their files went with the page, or this phone could not keep them.
    case "files_gone":
      return { key: "mobile.input.filesGone" };
    case "not_kept":
      return { key: "mobile.input.notKept" };
    // As many messages wait as this phone keeps.
    case "kept_full":
      return { key: "mobile.kept.full" };
    case "stop_unsent":
      return { key: "mobile.input.stopUnsent" };
    // The pane's waiting line and ■, in the desktop's words (PRD desk-queue B8, B9, B12).
    case "queue_full":
      return { key: "desk.queued.full" };
    case "queue_files_full":
    case "input_full":
      return { key: "panes.attachment.deskFull" };
    case "agent_asking":
    case "agent_not_working":
    case "interrupt_unsupported":
      return { key: `desk.thread.input.${reason}` };
    // What the pane refused after it was taken (`input_lost`), in the desktop's words (`coreError.ts`).
    case "terminal.input_discarded":
      return { key: "coreError.notice.inputLost" };
    case "terminal.input_overflow":
      return { key: "coreError.notice.inputTooMuch" };
    case "terminal.input_unconfirmed":
      return { key: "coreError.notice.inputUnconfirmed" };
    default:
      return { key: "mobile.input.failed" };
  }
}

/** The line under a mission's answer for one hided refused or the connection lost (B35); a changed question, a missing Conductor and a lost device come back on the mission, in the desktop's words. */
/** Why a `자료 요청` did not reach the core, in the phone's words. */
export function missionMaterialFailure(reason: string | null): Notice {
  switch (reason) {
    case "gone":
      return { key: "mobile.mission.material.gone" };
    case "offline":
      return { key: "mobile.mission.material.offline" };
    default:
      return { key: "mobile.mission.material.failed" };
  }
}

/** Why a closed decision View did not open again, in the phone's words: the question moved on, the Mac was out of reach, or it opened nothing. */
export function missionReopenFailure(reason: string | null): Notice {
  switch (reason) {
    case "gone":
      return { key: "mobile.mission.reopen.gone" };
    case "offline":
      return { key: "mobile.mission.reopen.offline" };
    default:
      return { key: "mobile.mission.reopen.failed" };
  }
}

/** Why a choice on a mission's safety net card did not reach the core, in the phone's words: the card moved on, the Mac was out of reach, or it was refused. */
export function missionNetFailure(reason: string | null): Notice {
  switch (reason) {
    case "gone":
      return { key: "mobile.mission.net.gone" };
    case "offline":
      return { key: "mobile.mission.net.offline" };
    default:
      return { key: "mobile.mission.net.failed" };
  }
}

export function missionAnswerFailure(reason: string | null): Notice {
  switch (reason) {
    case "in_flight":
      return { key: "mobile.mission.answer.inFlight" };
    case "gone":
      return { key: "mobile.mission.answer.gone" };
    case "offline":
      return { key: "mobile.mission.answer.offline" };
    default:
      return { key: "mobile.mission.answer.failed" };
  }
}

/** The line under a pull request's buttons for a read or merge hided refused or the connection lost (B42, B43). */
export function prFailure(reason: string | null): Notice {
  switch (reason) {
    case "head_moved":
      return { key: "mobile.prs.refusal.headMoved" };
    case "gone":
    case "settled":
      return { key: "mobile.prs.refusal.gone" };
    case "unread":
      return { key: "mobile.prs.refusal.unread" };
    case "in_flight":
      return { key: "mobile.prs.refusal.inFlight" };
    case "offline":
      return { key: "mobile.prs.refusal.offline" };
    default:
      return { key: "mobile.prs.refusal.failed" };
  }
}

/** The line under an automation's buttons for a press hided refused or the connection lost. */
export function automationFailure(reason: string | null): Notice {
  switch (reason) {
    case "running":
      return { key: "mobile.automations.refusal.running" };
    case "gone":
      return { key: "mobile.automations.refusal.gone" };
    case "in_flight":
      return { key: "mobile.automations.refusal.inFlight" };
    case "offline":
      return { key: "mobile.automations.refusal.offline" };
    default:
      return { key: "mobile.automations.refusal.failed" };
  }
}

/** A refused connection's screen (B13, B14, B16). */
export type Refusal = "code_expired" | "phone_limit" | "revoked" | "mobile_off" | "no_credential";

export function refusalOf(reason: string): Refusal {
  switch (reason) {
    case "code_expired":
    case "phone_limit":
    case "revoked":
    case "mobile_off":
      return reason;
    default:
      return "revoked";
  }
}

/** The phones hided pairs at once (hided/src/mobile/phones.rs MAX_PHONES). */
export const MAX_PHONES = 4;

export const REFUSAL_NOTICE: Record<Refusal, Notice> = {
  code_expired: { key: "mobile.refusal.codeExpired" },
  phone_limit: { key: "mobile.refusal.phoneLimit", limit: MAX_PHONES },
  revoked: { key: "mobile.refusal.revoked" },
  mobile_off: { key: "mobile.refusal.offline" },
  no_credential: { key: "mobile.refusal.noCredential" },
};

/**
 * The detail's quiet line over the conversation, 볼 것 and a View once the agent left the list (B28): no longer listed, and no
 * reply goes. Not "ended": a row Hide AI's home or a tool keeps leaves the list when it stops calling the operator, while its
 * agent may still run.
 */
export const AGENT_UNLISTED: Notice = { key: "mobile.input.agentUnlisted" };

/** The detail's line for a pane hided could not read (B28). */
export function rowsProblem(state: RowsState): Notice | null {
  switch (state) {
    case "ok":
      return null;
    case "gone":
      return { key: "mobile.input.gone" };
    case "device_unreachable":
      return { key: "mobile.rows.deviceUnreachable" };
    default:
      return { key: "mobile.rows.unavailable" };
  }
}

/**
 * A row drawn only with box-drawing characters, such as the rule a TUI draws
 * across the desktop pane: wrapped at a phone's width it becomes a stack of
 * rules, so the detail clips it to one line instead.
 */
export function boxDrawingRow(text: string): boolean {
  return /^[\s\u2500-\u257f]*[\u2500-\u257f][\s\u2500-\u257f]*$/.test(text);
}

/** The characters one message keeps, on the Mac (hided's `MESSAGE_CHARS`) and on the phone alike; past it the rest is cut. */
export const MESSAGE_CHARS = 20_000;

/** The most messages a detail holds; at it, no older page is asked for. */
export const MAX_MESSAGES = 300;
/**
 * The most updates of the thread a detail holds, the calls and thoughts between its messages included: ten of the Mac's pages
 * of at most 600 (hided/src/mobile/conversation.rs `PAGE_UPDATES`) would overrun it, so a session of calls alone stops at it
 * too. At it, no older page is asked for, and an append drops the oldest.
 */
export const MAX_UPDATES = 3_000;

/**
 * What a detail holds of a conversation: the messages a computer before the thread sent, or the thread's updates with their
 * parts and sessions, and the cursor of the page before the oldest.
 */
export type Conversation = { messages: ConversationMessage[]; updates: PhoneThreadUpdate[]; parts: Record<string, ThreadPart>; sessions: Record<string, ThreadSession>; before: number | null; /** It stands around a message a find brought, not at the session's end, and follows nothing the agent says. */ apart?: true };

const isMessageUpdate = (item: PhoneThreadUpdate) => item.update.sessionUpdate === "user_message_chunk" || item.update.sessionUpdate === "agent_message_chunk";

/** How many messages a conversation holds: each message, or each piece of words of the thread. */
export function messageCount(conversation: Pick<Conversation, "messages" | "updates">): number {
  return conversation.messages.length + conversation.updates.filter(isMessageUpdate).length;
}

/** What a detail holds after one conversation frame: a fresh page, appended messages, or an older page. */
export function mergeConversation(
  current: Conversation | null,
  frame: { mode?: "reset" | "append" | "older"; messages?: ConversationMessage[]; updates?: PhoneThreadUpdate[]; drop_from?: number | null; parts?: Record<string, ThreadPart>; sessions?: Record<string, ThreadSession>; before?: number | null; found?: { index: number; id: number } },
): Conversation {
  const messages = frame.messages ?? [];
  const updates = frame.updates ?? [];
  const parts = frame.parts ?? {};
  const sessions = frame.sessions ?? {};
  if (!current || frame.mode === "reset" || !frame.mode) return { messages, updates, parts, sessions, before: frame.before ?? null, ...(frame.found ? { apart: true as const } : {}) };
  const apart = current.apart ? { apart: true as const } : {};
  if (frame.mode === "older") {
    const merged: Conversation = {
      ...apart,
      messages: [...messages.filter((item) => item.id < (current.messages[0]?.id ?? Number.POSITIVE_INFINITY)), ...current.messages],
      updates: [...updates.filter((item) => item.id < (current.updates[0]?.id ?? Number.POSITIVE_INFINITY)), ...current.updates],
      // A later page's reading of a call, and of where a session runs, wins.
      parts: { ...parts, ...current.parts },
      sessions: { ...sessions, ...current.sessions },
      before: frame.before ?? null,
    };
    // An older page past either cap keeps its newest part, and no page before it is asked for.
    return withinCaps(merged, true);
  }
  // The computer read its live page again and part of it came out otherwise: what it sent from there on goes first.
  const dropFrom = frame.drop_from;
  const held = typeof dropFrom === "number" ? current.updates.filter((item) => item.id < dropFrom) : current.updates;
  const next: Conversation = {
    ...apart,
    messages: [...current.messages, ...messages.filter((item) => item.id > (current.messages.at(-1)?.id ?? -1))],
    updates: [...held, ...updates.filter((item) => item.id > (held.at(-1)?.id ?? -1))],
    parts: { ...current.parts, ...parts },
    sessions: { ...current.sessions, ...sessions },
    before: current.before,
  };
  // Updates the live page replaced take the parts and places only they named with them.
  return withinCaps(held.length < current.updates.length ? { ...next, ...namedBy(next.updates, next) } : next, false);
}

type ConversationFrame = Parameters<typeof mergeConversation>[1];

/** `frame` with its updates numbered `shift` past the computer's own numbers, as the conversation the phone held already numbers them. */
export function renumbered<F extends ConversationFrame>(frame: F, shift: number): F {
  if (shift === 0) return frame;
  return {
    ...frame,
    ...(frame.updates ? { updates: frame.updates.map((item) => ({ ...item, id: item.id + shift })) } : {}),
    ...(typeof frame.drop_from === "number" ? { drop_from: frame.drop_from + shift } : {}),
    ...(typeof frame.before === "number" ? { before: frame.before + shift } : {}),
  };
}

/**
 * Where `page`, a conversation's updates as the computer numbers them now, stands among `held` ones numbered before: how far its
 * numbers are from theirs; null when they share nothing. The two are matched by what they say.
 */
function shiftOf(held: readonly PhoneThreadUpdate[], page: readonly PhoneThreadUpdate[]): number | null {
  const said = (item: PhoneThreadUpdate | undefined) => (item ? JSON.stringify(item.update) : null);
  const places = new Map(held.map((item, at) => [said(item), at]));
  for (const [at, item] of page.entries()) {
    const place = places.get(said(item));
    if (place === undefined) continue;
    // Two in a row are the same place; one alone may be a word said twice.
    const [heldNext, pageNext] = [said(held[place + 1]), said(page[at + 1])];
    if (heldNext !== null && pageNext !== null && heldNext !== pageNext) continue;
    return held[place]!.id - item.id;
  }
  return null;
}

/** The number in `conversation` of the last of `seen`, updates it held once; null while it holds none of them. */
export function endOf(seen: readonly PhoneThreadUpdate[], conversation: Pick<Conversation, "updates">): number | null {
  const last = seen.at(-1);
  const shift = last ? shiftOf(seen, conversation.updates) : null;
  return last && shift !== null ? last.id - shift : null;
}

/** The newest `messages` messages of a conversation with the work between them, as a page of it the computer sends. */
export const newestMessages = (conversation: Conversation, messages: number): Conversation => withinCaps(conversation, false, messages);

/**
 * The newest page of a conversation read anew, joined to what the phone held of it: the computer numbers a conversation from the page
 * it opens, so the same words come under other numbers, and the place read in them would be lost. The two are matched by what they
 * say; `shift` is how far the computer's numbers now stand from the phone's. Null when they share nothing (more was said meanwhile
 * than one page holds, or another session), or for a computer that sends words alone.
 */
export function rejoined(held: Conversation | null, frame: ConversationFrame): { conversation: Conversation; shift: number } | null {
  const page = frame.updates ?? [];
  if (!held || held.apart || frame.found || page.length === 0) return null;
  const shift = shiftOf(held.updates, page);
  if (shift === null) return null;
  const next = renumbered(frame, shift);
  const first = next.updates![0]!.id;
  const over = held.updates.filter((one) => one.id < first);
  return {
    shift,
    conversation: withinCaps({
      messages: [],
      updates: [...over, ...next.updates!],
      parts: { ...held.parts, ...frame.parts },
      sessions: { ...held.sessions, ...frame.sessions },
      // Read back to its start already, there is nothing before it; else the computer's pages go on from its own newest one.
      before: over.length > 0 && held.before === null ? null : (next.before ?? null),
    }, false),
  };
}

/**
 * A conversation within `MAX_MESSAGES` and `MAX_UPDATES`: past either the oldest go, with the parts and sessions only they
 * named. After an append the page before the new oldest is still there to read; after an older page (`older`) none is. `most`
 * messages stand for `MAX_MESSAGES` where fewer are kept (`newestMessages`).
 */
function withinCaps(next: Conversation, older: boolean, most = MAX_MESSAGES): Conversation {
  let over = messageCount(next) - most;
  if (over <= 0 && next.updates.length <= MAX_UPDATES) return next;
  const keptMessages = next.messages.slice(Math.max(0, Math.min(over, next.messages.length)));
  over -= next.messages.length - keptMessages.length;
  let cut = Math.max(0, next.updates.length - MAX_UPDATES);
  for (let at = 0; at < cut; at += 1) if (isMessageUpdate(next.updates[at]!)) over -= 1;
  while (over > 0 && cut < next.updates.length) {
    if (isMessageUpdate(next.updates[cut]!)) over -= 1;
    cut += 1;
  }
  const keptUpdates = next.updates.slice(cut);
  return { ...(next.apart ? { apart: true as const } : {}), ...namedBy(keptUpdates, next), messages: keptMessages, updates: keptUpdates, before: older ? null : (keptMessages[0]?.id ?? keptUpdates[0]?.id ?? null) };
}

/** The parts the kept updates' calls made and the sessions those parts and the updates' letters name, and no others. */
function namedBy(updates: readonly PhoneThreadUpdate[], held: Conversation): Pick<Conversation, "parts" | "sessions"> {
  const parts: Record<string, ThreadPart> = {};
  const names = new Set<string>();
  for (const { update } of updates) {
    const from = (update as { _meta?: { hide?: { from?: unknown } } })._meta?.hide?.from;
    if (typeof from === "string") names.add(from);
    const id = (update as { toolCallId?: unknown }).toolCallId;
    const part = typeof id === "string" ? held.parts[id] : undefined;
    if (!part || typeof id !== "string") continue;
    parts[id] = part;
    const name = part.kind === "letter" ? part.to : part.kind === "spawn" ? part.name : null;
    if (name) names.add(name);
  }
  const sessions = Object.fromEntries(Object.entries(held.sessions).filter(([name]) => names.has(name)));
  return { parts, sessions };
}

/**
 * A computer before the thread sends words alone: its messages as the thread's updates, so the phone draws them with the same
 * rule and parts, an interruption as the turn's end, an operator's images and named files as their pieces.
 */
export function messageUpdates(messages: readonly ConversationMessage[]): PhoneThreadUpdate[] {
  return messages.flatMap((message): PhoneThreadUpdate[] => {
    if (message.who === "stopped") {
      return [{ id: message.id, update: { sessionUpdate: "tool_call_update", toolCallId: `turn_end:m${message.id}`, _meta: { hide: { at_ms: message.at_ms, turn_end: { reason: "interrupted" } } } } }];
    }
    const meta = { hide: { at_ms: message.at_ms } };
    const text = message.truncated ? `${message.text}…` : message.text;
    const kind = message.who === "agent" ? "agent_message_chunk" : "user_message_chunk";
    const messageId = `m${message.id}`;
    const pieces: AcpSessionUpdate[] = [{ sessionUpdate: kind, content: { type: "text", text }, messageId, _meta: meta }];
    if (message.who === "you") {
      for (let image = 0; image < (message.images ?? 0); image += 1) pieces.push({ sessionUpdate: kind, content: { type: "image", mimeType: "image/*", data: "" }, messageId, _meta: meta });
      for (const name of message.files ?? []) pieces.push({ sessionUpdate: kind, content: { type: "resource_link", name, uri: "" }, messageId, _meta: meta });
    }
    return pieces.map((update, at) => ({ id: message.id + at / 64, update }));
  });
}

/** A message's time: the hour and minute today, with the day before today. */
export function messageTime(atMs: number, now: Date = new Date()): string {
  const at = new Date(atMs);
  const time = `${String(at.getHours()).padStart(2, "0")}:${String(at.getMinutes()).padStart(2, "0")}`;
  const sameDay = at.getFullYear() === now.getFullYear() && at.getMonth() === now.getMonth() && at.getDate() === now.getDate();
  return sameDay ? time : `${at.getMonth() + 1}/${at.getDate()} ${time}`;
}

/** What a start-page address's `#open=` carries: a deep link to one agent (D-22). */
export type Fragment = { open: AgentKey | null };

export function parseFragment(hash: string): Fragment {
  const open = new URLSearchParams(hash.replace(/^#/, "")).get("open");
  return { open: open ? openKey(open) : null };
}

/** A deep link names one agent as `device|pane`, the notification tag's form (D-17). */
export function openKey(value: string): AgentKey | null {
  const bar = value.indexOf("|");
  if (bar <= 0 || bar === value.length - 1) return null;
  return { device_id: value.slice(0, bar), pane_id: value.slice(bar + 1) };
}

export function keyTag(key: AgentKey): string {
  return `${key.device_id}|${key.pane_id}`;
}

/** The Mac's name with the names of the devices it reaches that are connected: `MacBook Pro + Mac mini` (PRD mobile-companion-ui B8). */
/** The name the phone shows for the device `id`: the paired Mac's own name for this Mac, the label of a connected device otherwise. */
export function deviceNameOf(devices: readonly PhoneDevice[], id: string, macName: string): string {
  const device = devices.find((candidate) => candidate.device_id === id);
  return device && !device.local && device.label ? device.label : macName;
}

export function machinesName(macName: string, devices: readonly PhoneDevice[]): string {
  const names = shownThrough(devices).map((device) => device.label);
  return names.length > 0 ? `${macName} + ${names.join(", ")}` : macName;
}

/** The devices whose agents the Mac's list shows now: the connected ones it reaches. The home head counts them (`+N`). */
export function shownThrough(devices: readonly PhoneDevice[]): PhoneDevice[] {
  return devices.filter((device) => !device.local && device.connected && device.label);
}

/** A computer's name as the home head says it: without the `.local` macOS's network name ends with. */
export function headName(name: string): string {
  return name.replace(/\.local$/i, "");
}

/**
 * Tags whose notifications the open app closes (D-21): agents no longer waiting or done, and own lines their frame no longer lists.
 * Only a line's tag closes here, never another notice of the computer's (the new phone's `|`, the app's own); an agent's closes only
 * when the list carried every agent (`agentsWhole`), an own line's only when its kind is listed whole (`OwnListed`).
 */
export function staleTags(tags: readonly string[], groups: readonly AgentGroup[], own: OwnListed = NO_OWN, agentsWhole = true): string[] {
  const live = new Set<string>();
  for (const agent of listedAgents(groups)) {
    if (agent.holds_notification) live.add(keyTag({ device_id: agent.device_id, pane_id: agent.root_pane_id }));
  }
  const nothingWaits = live.size === 0 && !groups.some((group) => group.group === "needs_you" && group.count > 0)
    && [own.bot, own.mission, own.automation].every((listed) => listed !== null && listed.length === 0);
  return tags.filter((tag) => {
    if (live.has(tag)) return false;
    const key = openKey(tag);
    if (!key) return false;
    const target = ownTarget(key);
    if (!target) return agentsWhole;
    // Several lines at once stand while any line of this computer's 내 차례 stands, which the computer's next notice also
    // closes; once its list and every own frame came and nothing waits, none of them stands (mission-126).
    if (target.kind === "list") return nothingWaits;
    // A line that is no agent's is stale once its own frame no longer lists it; before that frame came, it stands.
    const listed = own[target.kind];
    return listed !== null && !listed.includes(target.id);
  });
}

/**
 * A notice of a line of 내 차례 that is no agent's names what it opens as its `device|pane` pair: its kind as the device
 * and its id as the pane (`hide_core::agent_state::push`); several lines at once are `hide:list`, which opens 내 차례. No
 * device id has a `:`, so none is read as an agent.
 */
const OWN_KINDS = { "hide:bot": "bot", "hide:mission": "mission", "hide:automation": "automation", "hide:list": "list" } as const;
export type OwnTarget = { kind: (typeof OWN_KINDS)[keyof typeof OWN_KINDS]; id: string };

/** The tag a Hide Bot question's notice and link carry (`hostLink`'s `open`): its ask's id under `hide:bot`. */
export function botAskTag(id: string): string {
  return `hide:bot|${id}`;
}

export function ownTarget(key: AgentKey): OwnTarget | null {
  const kind = (OWN_KINDS as Record<string, OwnTarget["kind"]>)[key.device_id];
  return kind ? { kind, id: key.pane_id } : null;
}

/** The ids each kind's frame lists in 내 차례 now (a bot line by its ask's id); null before that frame came. */
export type OwnListed = Record<Exclude<OwnTarget["kind"], "list">, readonly string[] | null>;
const NO_OWN: OwnListed = { bot: null, mission: null, automation: null };

/** The thread a Hide Bot ask's id names (`desk:<thread>:<item>`), or null for an id of another shape. */
export function askThread(id: string): number | null {
  const match = /^desk:(\d+):/.exec(id);
  return match ? Number(match[1]) : null;
}

/** The unseen Views first and then the seen ones, each in hided's order (newest first): what the 볼 것 list draws (B12). */
export function splitLooks(rows: readonly LookRow[]): { unseen: LookRow[]; seen: LookRow[] } {
  return { unseen: rows.filter((row) => row.unseen), seen: rows.filter((row) => !row.unseen) };
}

/** The most characters of a View's name a reply carries in front of it. */
const ABOUT_CHARS = 60;

/**
 * A reply sent while looking at a View begins with its name in brackets, so the agent knows which result the words are about (B30).
 * A control character in a name would make the reply refused, so it becomes a space.
 */
export function replyAbout(name: string, text: string): string {
  // eslint-disable-next-line no-control-regex
  const clean = name.replace(/[\u0000-\u001f\u007f-\u009f]+/g, " ").replace(/[[\]]/g, "").trim();
  const shown = [...clean].slice(0, ABOUT_CHARS).join("");
  return shown ? `[${shown}] ${text}` : text;
}

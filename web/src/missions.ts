// What the mission map and the Conductor row read from a mission (PRD
// software-factory-conductor): the core decides every state and number
// (`MissionView`), so this module only finds a mission, words its parts
// and counts what the record holds. Pure, so the rules test on their own;
// `MissionMap.tsx` draws them.

import type { TFunction } from "i18next";
import type { MessageKey } from "./i18n/catalogs";
import { catalogFor, modelLabel, PROVIDER_KINDS, startKinds, takesModel, type ProviderKind } from "./agentPicker";
import { agentAdapter, builtinAgentAdapter, startKind } from "./agentAdapters";
import { BUILT_IN_PROFILE } from "./accountName";
import { builtInWho, defaultProfile, listedProfiles } from "./agentProfiles";
import { agentsByPane } from "./paneAgents";
import { planCells, planChecklist, stepOf } from "./plans";
import { orderByDependencies } from "./projectBoard";
import { humanTurnText } from "./humanTurn";
import { resumeProvider } from "./linkPanel";
import { lineNode, nodeKindWord, nodeRepo, resultLine, waitCard, waitCardWords } from "./missionLine";
import type { BriefPull, AgentRow, AgentStartChoice, BackgroundAi, ChangeRequestRef, Device, HumanKind, Mission, MissionAttention, MissionBrief, MissionSafetyNet, MissionHeldNode, MissionSkip, MissionNodeBrief, MissionTurnAsk, MissionAttentionReason, MissionHeldCellReason, OlderHeldCellReason, MissionChecker, MissionCriterion, MissionCriterionState, MissionHeldLetters, MissionNodeWait, MissionTurn, MissionNodeWork, MissionStopCause, MissionWorker, MissionEvent, MissionEventsSnapshot, MissionGate, MissionHalt, MissionHaltPlan, MissionHideAction, MissionLandingAction, MissionNode, MissionNodePr, MissionNodeWarning, MissionVerdict, PrState, PullRequest, RowMark, SnapshotRest, MissionOutside, MissionWaitTarget, BriefAttention, BriefGate } from "./snapshot";
import { ATTENTION_REASONS } from "./snapshot";
import { pullLabel, pullName } from "./codeHost";

export function missionOf(rest: SnapshotRest | null | undefined, id: string): Mission | null {
  return rest?.missions?.items.find((mission) => mission.id === id) ?? null;
}

/** Whether a mission is still the Conductor's to carry: planned, running or waiting on a merge. */
export function missionOpen(mission: Pick<Mission, "status">): boolean {
  return mission.status === "planning" || mission.status === "running" || mission.status === "merge_wait";
}

/** The pane or the session a mission's Conductor is known by: a live row's pane, an archived row's session. */
export type ConductorOwner = { pane_id?: string; device_id?: string; session?: { device_id: string; session_id: string } | null };

/**
 * The mission a row conducts (B14, B46): its open one, else the last it
 * closed, so a done mission's map stays reachable from its Conductor, a
 * live row by its pane and an archived one by its session.
 */
export function conductedBy(rest: SnapshotRest | null | undefined, owner: ConductorOwner): Mission | null {
  const mine = (rest?.missions?.items ?? []).filter((mission) => {
    const session = mission.conductor.session;
    if (owner.session && session) return session.device_id === owner.session.device_id && session.session_id === owner.session.session_id;
    return owner.pane_id !== undefined && mission.conductor.pane_id === owner.pane_id && (!owner.device_id || mission.device_id === owner.device_id);
  });
  return mine.find(missionOpen) ?? mine.filter((mission) => mission.status !== "planning").sort((a, b) => (b.closed_at_unix_ms ?? 0) - (a.closed_at_unix_ms ?? 0))[0] ?? null;
}

/**
 * The mission a pane's session conducts, found through the pane's agent row as
 * its sidebar row finds it (PRD mission-pane-chip B1, B10): none while the
 * record cannot be read, so no count is invented.
 */
export function missionOfPane(rest: SnapshotRest | null | undefined, agents: AgentRow[], paneId: string): Mission | null {
  if (rest?.missions?.failed) return null;
  const agent = agentsByPane(agents).get(paneId);
  return agent ? conductedBy(rest, agent) : null;
}

/**
 * The open mission a pane's session works a node of, with that node: the
 * node whose worker runs in this pane on this machine (`MissionNode.pane_id`,
 * `machine`, read as the core reads it: no machine is the mission's own)
 * and, when both name one, is this agent (`MissionNode.agent_id`, the card's
 * `DeskJob.agent_id`), so a later session in the same pane is no worker of
 * it; none while the record cannot be read.
 */
export function missionWorkedIn(rest: SnapshotRest | null | undefined, row: Pick<AgentRow, "pane_id" | "device_id">, agentId: string | null): { mission: Mission; node: MissionNode } | null {
  if (rest?.missions?.failed) return null;
  for (const mission of rest?.missions?.items ?? []) {
    if (!missionOpen(mission)) continue;
    const node = mission.nodes.find((one) => one.pane_id === row.pane_id && (one.machine ?? mission.device_id) === row.device_id && (one.agent_id === null || agentId === null || one.agent_id === agentId));
    if (node) return { mission, node };
  }
  return null;
}

/** What the record counts (B21): done nodes of those still in the plan, and the ones dropped. */
export function missionCounts(mission: { nodes: readonly Pick<MissionNode, "status">[] }): { done: number; total: number; dropped: number } {
  const dropped = mission.nodes.filter((node) => node.status === "dropped").length;
  return { done: mission.nodes.filter((node) => node.status === "done").length, total: mission.nodes.length - dropped, dropped };
}

/** The pull requests of a stack still waiting on a lower one, as the core counts them. */
export function stackWaiting(mission: Mission): number {
  return mission.stack_waiting;
}


/** A node's own criteria in the Conductor's words, one after another; null when it names none. */
export function ownCriteria(node: MissionNode): string | null {
  const own = node.criteria.flatMap((line) => (line.kind === "own" && line.text ? [line.text] : []));
  return own.length > 0 ? own.join(" · ") : null;
}


/**
 * A node's line (B15, B51, B53): why it waits on a dropped node, else what
 * its worker last said, else its kind. A node that waits on a node not done
 * yet says nothing of it: the edge above it does.
 */
export function nodeLine(node: MissionNode, t: TFunction<"translation">): string {
  if (node.blocked === "upstream_dropped") return t("mission.blocked.dropped");
  if (node.line) return node.line;
  return t(nodeKindWord(node));
}

/** The launch Hide recorded for a pane (`overview_graph.sessions`), on its machine or the mission's; the store's own row, so a selector can return it. */
export function launchSession(rest: SnapshotRest | null | undefined, mission: Mission, paneId: string | null | undefined, machine: string | null | undefined): LaunchSession | null {
  if (!paneId) return null;
  const device = machine ?? mission.device_id;
  return rest?.overview_graph?.sessions.find((one) => one.device_id === device && one.pane_id === paneId) ?? null;
}

type LaunchSession = NonNullable<SnapshotRest["overview_graph"]>["sessions"][number];

/** What runs in a pane or what the plan asked, which of the two it is, and the profile's name of the one that speaks (null for the built-in default). */
export type RunWords = { words: string; planned: boolean; profile: string | null };

/**
 * A worker or a checker as the panel and a checker strip name it (B29),
 * never by its agent, whose logo stands beside the words. Once Hide proved
 * the pane's launch choice, only that launch speaks: its model and its effort,
 * each when it set one, since what the CLI ran by itself is recorded nowhere; the plan is not
 * mixed in. The core sends a session it proved no choice for with neither
 * value, so neither value is no proof of a launch. Without one the plan's
 * model and effort are shown marked as planned (`자동` for an effort the
 * Conductor will choose), or nothing.
 */
export function runWords(launch: (Pick<LaunchSession, "launch_model" | "launch_effort"> & { profile?: string | null }) | null, plan: (Pick<MissionWorker, "model" | "effort" | "effort_auto"> & { profileName?: string | null }) | null | undefined, words: { auto: string }): RunWords | null {
  if (launch && (launch.profile || launch.launch_model || launch.launch_effort)) {
    // A profile's name leads, so the item reads before its model (PRD agent-profiles-phase2 B12); the built-in default names none.
    const choice = [launch.launch_model, launch.launch_effort].filter(Boolean).join("·");
    return { words: [launch.profile, choice].filter(Boolean).join(" · "), planned: false, profile: launch.profile ?? null };
  }
  if (!plan) return null;
  const effort = plan.effort ?? (plan.effort_auto ? words.auto : null);
  const planned = [plan.model, effort].filter(Boolean).join("·");
  // The planned item reads as a launched one does, its profile's name first (PRD agent-profiles-phase2 B12).
  const shown = plan.profileName ? [plan.profileName, planned].filter(Boolean).join(" · ") : planned;
  return shown ? { words: shown, planned: true, profile: plan.profileName ?? null } : null;
}

/** A run's profile as its record names it: by id (a node's plan or launch, with the name it started with), or by name alone (a pane's row). */
export type RunProfile = { id?: string | null; name?: string | null };

/** The account a row's agent runs in, as a run names it: the core names one on a row only when it is not the default there (`AgentRow.profile`). */
export function rowProfile(device: Device | undefined, agent: string | null | undefined, name: string | null): RunProfile | null {
  const listed = listedProfiles(device);
  const adapter = agent ? agentAdapter(agent) : undefined;
  if (!adapter) return null;
  if (name === null) return { id: defaultProfile(listed, adapter.id) };
  return { id: listed?.profiles.find((row) => row.kind === adapter.id && row.name === name)?.id ?? BUILT_IN_PROFILE };
}

/** How a run's item reads: its account's name, null for the one a start uses there by itself, and each model by the name its agent shows. */
export type ItemNames = { profile: string | null; model: (model: string) => string };

/**
 * How a run's item reads on `machine` (PRD agent-profiles-phase2 B12, B23):
 * its profile by the name the machine lists for it now, so a rename shows,
 * else the name it started with, else `words.gone` (a planned profile the
 * machine no longer lists); the built-in one by whose it is, else
 * `words.builtIn`; and neither for the one a start uses there when nothing
 * names another, as no row of it is marked (`AgentRow.profile`). Each model reads by the
 * name the item's own list shows (`catalogFor`, the list Settings and the
 * start panel show), and as passed while that list is not read, where it
 * does not name the model, for a profile the machine no longer lists, and on
 * another machine than this one, whose lists Hide AI does not read.
 */
export function itemNames(devices: readonly Device[] | undefined, ai: BackgroundAi | undefined, machine: string | null | undefined, agent: string | null | undefined, profile: RunProfile | null, words: { gone: string; builtIn: string }): ItemNames {
  const adapter = agent ? agentAdapter(agent) : undefined;
  const device = devices?.find((row) => row.id === machine);
  const list = listedProfiles(device);
  const named = (profile?.id && profile.id !== BUILT_IN_PROFILE) || (!profile?.id && profile?.name) ? profile : null;
  const listed = named ? list?.profiles.find((row) => (named.id ? row.id === named.id : row.kind === adapter?.id && row.name === named.name)) ?? null : null;
  const kind = agent ? startKind(agent) : null;
  const local = device !== undefined && device.kind !== "remote";
  const catalog = local && kind && takesModel(kind) && (!named || listed) ? catalogFor(ai, kind, listed ? { id: listed.id, version: listed.version } : null) : null;
  // A copy's one profile is the copy, which the agent's own name says.
  const copied = agent != null && adapter !== undefined && !builtinAgentAdapter(agent);
  const used = !copied && (named ? (listed?.id ?? null) : BUILT_IN_PROFILE) === (adapter ? defaultProfile(list, adapter.id) : BUILT_IN_PROFILE);
  const name = named ? (listed?.name ?? named.name ?? words.gone) : ((adapter && builtInWho(list, adapter.id)) ?? words.builtIn);
  return { profile: used || copied ? null : name, model: (model) => modelLabel(catalog, model) };
}

/** A change node's steps: work, PR or branch, review, merge or main (D-42 B, D-48). */
export const STAGE_STEPS = 4;

/** The fewest Views linked to a decision its card lists before `+N` folds the rest, on the desktop and the phone alike. */
export const DECISION_VIEWS_SHOWN = 3;

/**
 * The popover row's status mark (B15): its worker's own mark while its row is
 * listed, so a node reads as its agent does everywhere; else the node's
 * state, a node that waits on another dashed.
 */
export function nodeMark(node: Pick<MissionNodeBrief, "status" | "blocked" | "agent_runtime">, worker: RowMark | null): RowMark {
  // A working node whose worker Hide put to sleep is not at work, row or none.
  if (workerAsleep(node)) return "asleep";
  if (worker && node.status === "working") return worker;
  if (node.blocked) return "waiting";
  switch (node.status) {
    case "working":
      return "going";
    case "done":
      return "done";
    case "planned":
    case "dropped":
      return "quiet";
  }
}

/** The Conductor row's mark (B14): `미션 n/m` while it runs, its plan or its wait otherwise. */
export function chipWords(mission: MissionBrief): { key: MessageKey; counts: string | null } {
  const { done, total } = missionCounts(mission);
  switch (mission.status) {
    case "planning":
      return { key: "mission.chip.plan", counts: null };
    case "merge_wait":
      return { key: "mission.chip.mergeWait", counts: null };
    case "done":
      return { key: "mission.chip.done", counts: null };
    case "cancelled":
      return { key: "mission.chip.cancelled", counts: null };
    case "running":
      return { key: "mission.chip", counts: `${done}/${total}` };
  }
}

/** The Conductor pane's chip (PRD mission-pane-chip B2): the state it reads as, its word and its count. */
export type PaneChipState = "planning" | "running" | "turn" | "merge_wait" | "done" | "cancelled";

/**
 * A chip's `!`: while the notice list puts the mission in 내 차례 (`listed`, `missionListed`; a finished mission that
 * still asks too, a put-away one not), what it asks first, in the same reasons as the map and both lists; a decision
 * the operator answered asks nothing more (`awaitsOperator`).
 */
export function missionTurn(mission: MissionBrief, listed: boolean): MissionTurn | null {
  if (!listed) return null;
  const [first] = turnItems(mission, () => null).filter(awaitsOperator);
  return first ? (first.kind === "decision" ? "decision" : "attention") : null;
}

/** The words a chip's name says for its `!`. */
export const TURN_WORDS: Record<MissionTurn, MessageKey> = { decision: "mission.askDecision", attention: "mission.attention" };

/** The delay an open mission is held by, which its chips and its list row mark with a grey pause; none while it runs or once it ended. */
export function missionDelay(mission: Pick<Mission, "status"> & Partial<Pick<Mission, "delay">>): string | null {
  return missionOpen(mission) ? (mission.delay ?? null) : null;
}

/** Whether the operator stopped the whole mission and has not gone on: its pill, its row, its chips and its bot thread say stopped, from the core's one state (`MissionView::halt`). Once the Conductor has the words that change the plan, it is running again. */
export function missionHalted(mission: { halt?: Pick<MissionHalt, "stage"> | null }): boolean {
  return mission.halt != null && mission.halt.stage.at !== "planning";
}

/** Whether a node rests under the operator's stop, in each of its stages: while everyone rests, and while the Conductor changes the plan and the others still do. */
export function nodeHalted(mission: Pick<MissionBrief, "status" | "halt">, node: Parameters<typeof nodePace>[1]): boolean {
  return mission.halt != null && nodePace(mission, node) !== "working";
}

const HALT_PLAN_LINE: Record<MissionHaltPlan, MessageKey> = {
  conductor: "mission.halt.line.conductor",
  question: "mission.halt.line.question",
  error: "mission.halt.line.stuck",
  limit: "mission.halt.line.stuck",
  interrupted: "mission.halt.line.stuck",
  gone: "mission.halt.plan.gone",
  end: "mission.end.askedNote",
};

/** What a mission under the operator's stop says in one line, in place of the step at work: who stopped it, or, once it goes on with words, what the others wait on. */
export function haltLine(mission: { halt?: Pick<MissionHalt, "stage"> | null }): MessageKey | null {
  if (!mission.halt) return null;
  const { stage } = mission.halt;
  return stage.at === "planning" ? HALT_PLAN_LINE[stage.waits_on] : "mission.halt.byYou";
}

/** Whether an open mission waits on the operator's decision: its chips keep their progress and add `!` in the decision colour (needs-you-cleanup D-02). */
/** Whether a question is about node `key`: the node it stopped or one of the others it names (`Question::names`). */
export function questionNames(question: { node: string | null; nodes?: string[] } | null | undefined, key: string): boolean {
  return question != null && (question.node === key || (question.nodes ?? []).includes(key));
}

export function missionDeciding(mission: Mission): boolean {
  return Boolean(mission.decision) && missionOpen(mission);
}

/** The pane chip's words, its progress kept while the operator's turn waits; the turn only colours it (`turn`) and marks it `!` (needs-you-cleanup B6). */
export function paneChipWords(mission: Mission, listed: boolean): { state: PaneChipState; key: MessageKey; counts: string | null; turn: MissionTurn | null } {
  const words = paneStateWords(mission);
  const turn = missionTurn(mission, listed);
  return turn ? { ...words, state: "turn", turn } : { ...words, turn };
}

function paneStateWords(mission: Mission): { state: PaneChipState; key: MessageKey; counts: string | null } {
  const { done, total } = missionCounts(mission);
  const counts = `${done}/${total}`;
  switch (mission.status) {
    case "planning":
      // A plan put up and not started yet counts from none done (approved board 4).
      return mission.nodes.length === 0 ? { state: "planning", key: "mission.pane.planning", counts: null } : { state: "running", key: "mission.chip", counts };
    case "running":
      return { state: "running", key: "mission.chip", counts };
    case "merge_wait":
      return { state: "merge_wait", key: "mission.pane.mergeWait", counts: null };
    case "done":
      return { state: "done", key: "mission.chip", counts };
    case "cancelled":
      return { state: "cancelled", key: "mission.pane.cancelled", counts: null };
  }
}

/**
 * The two-line mission chip's second line (Doop N2 가), the one rule Desk's
 * answers and the session beside Desk read: a planning mission and a
 * cancelled one say their word with no cells; a running one has its cells and
 * `k/n`; a merge wait and a finished one keep both and add their word. The
 * operator's turn, when it waits, says `내 차례` in place of the word.
 */
export function chipLine(status: Mission["status"], { done, total }: { done: number; total: number }, turn: boolean): { cells: boolean; counts: string | null; word: MessageKey | null } {
  const word = turn ? "agents.mark.turn" : null;
  switch (status) {
    case "planning":
      return { cells: false, counts: null, word: word ?? "mission.pane.planning" };
    case "running":
      return { cells: true, counts: `${done}/${total}`, word };
    case "merge_wait":
      return { cells: true, counts: `${done}/${total}`, word: word ?? "mission.pane.mergeWait" };
    case "done":
      return { cells: true, counts: `${done}/${total}`, word: "mission.pill.done" };
    case "cancelled":
      return { cells: false, counts: null, word: "mission.pane.cancelled" };
  }
}

/** The cells of a mission known by its counts alone, as a Desk card carries it: the done ones, then those still ahead. */
export function cellsFromCounts({ done, total }: { done: number; total: number }): CellTone[] {
  return Array.from({ length: total }, (_, index) => (index < done ? "done" : "waiting"));
}

/**
 * A node's state as the head's and the chip's cells colour it (PRD
 * mission-node-simple D-01, D-02, B5): waiting, in progress, stopped (in
 * progress with no one moving it, `nodePace`), done, a node raised to the
 * operator in the decision colour (`hold`), and a node raised to the Conductor
 * in grey (`conductor`), since orange is only for what the operator does. A
 * node that cannot start yet waits, and so does a wait node until it is met; once the mission is cancelled, a node it
 * never finished is cancelled, and a dropped node left the plan, so it has no
 * cell.
 */
export type NodeTone = "done" | "working" | "stopped" | "hold" | "conductor" | "waiting" | "cancelled" | "dropped";

export function nodeTone(mission: Pick<Mission, "status">, node: MissionNodeBrief): NodeTone {
  if (node.status === "dropped") return "dropped";
  if (mission.status === "cancelled" && node.status !== "done") return "cancelled";
  const attention = openAttention(mission, node);
  if (attention) return attention.to === "operator" ? "hold" : "conductor";
  if (node.blocked) return "waiting";
  // A wait node still waiting is worked by no one, so it is grey as a planned node and as its head cell (`nodeLook`'s `external`), never the working colour (operator decision 2026-12-04, option 가); a met one is done.
  if (node.kind === "wait" && node.status !== "done") return "waiting";
  switch (node.status) {
    case "done":
      return "done";
    case "working":
      return nodePace(mission, node) === "stopped" ? "stopped" : "working";
    case "planned":
      return "waiting";
  }
}

/**
 * A cell's state on a bar (B8, B24): a node's tone, and `review` for a
 * mission whose merges wait on the operator, as its chip wears it.
 */
export type CellTone = Exclude<NodeTone, "dropped"> | "review";

/** One `depends_on` entry as the plan wrote it (`missions::Dependency`): another node, or one finish line of it, `<node>:<line>`; a node key has no `:`. */
export function missionDependency(entry: string): { node: string; line: string | null } {
  const at = entry.indexOf(":");
  return at < 0 ? { node: entry, line: null } : { node: entry.slice(0, at), line: entry.slice(at + 1) };
}

/** The keys of the nodes a node waits on, once each, whether on the node or on one of its lines. */
export function dependencyNodes(node: Pick<MissionNodeBrief, "depends_on">): string[] {
  return [...new Set(node.depends_on.map((entry) => missionDependency(entry).node))];
}

/** The nodes top down by what they wait on, a dropped node where it stood (B17). */
export function orderedNodes<N extends MissionNodeBrief>(mission: { nodes: readonly N[] }): N[] {
  return orderByDependencies(mission.nodes, (node) => node.key, dependencyNodes).map(({ item }) => item);
}

/** The chip's and the head's bar (B8, B24): one cell per node in the plan, in order. */
export function missionCells(mission: MissionBrief): CellTone[] {
  return orderedNodes(mission).flatMap((node) => {
    const tone = nodeTone(mission, node);
    return tone === "dropped" ? [] : [tone];
  });
}

/**
 * A head cell per node in the plan order, drawn as its card is (B26): a node
 * raised to the operator in the decision colour (PRD mission-node-simple B5),
 * one raised to the Conductor in grey, as its card's `Conductor 차례` tag is;
 * dropped nodes have none.
 */
export type HeadCell = Exclude<NodeLook, "dropped"> | "attention" | "conductor" | "stopped";
export function missionHeadCells(mission: Mission): HeadCell[] {
  return orderedNodes(mission).flatMap((node): HeadCell[] => {
    const look = nodeLook(mission, node);
    if (look === "dropped") return [];
    const attention = openAttention(mission, node);
    if (attention) return [attention.to === "operator" ? "attention" : "conductor"];
    return [nodePace(mission, node) === "stopped" ? "stopped" : look];
  });
}

/** The colour a mission's own chip wears on the sidebar row, the Overview and its Conductor's pane (B35): the operator's turn while it is `listed` in 내 차례, else its state. */
export function missionTone(mission: MissionBrief, listed: boolean): CellTone {
  return missionToneOf(mission.status, missionTurn(mission, listed) !== null, missionStalled(mission));
}

/**
 * Whether no one moves a mission's work: a node stopped (`nodePace`) and none
 * at work, so its chips turn from the working colour to the stopped one
 * (operator decision 2026-11-20). A node waiting on CI or a review still
 * counts as at work, and a mission between steps with nothing stopped is not
 * stalled.
 */
export function missionStalled(mission: MissionBrief): boolean {
  if (missionHalted(mission)) return true;
  const cells = missionCells(mission);
  return cells.includes("stopped") && !cells.includes("working");
}

/** A mission chip's colour from its status, whether the operator's turn waits and whether it stalled: the one rule every mission chip follows. */
export function missionToneOf(status: Mission["status"], turn: boolean, stalled: boolean): CellTone {
  if (turn) return "hold";
  switch (status) {
    case "planning":
      return "waiting";
    case "running":
      return stalled ? "stopped" : "working";
    case "merge_wait":
      return "review";
    case "done":
      return "done";
    case "cancelled":
      return "cancelled";
  }
}

/** The nodes under way, in order (B9, B10), a stopped mission's resting ones among them; one whose worker sleeps is not. */
export function startedNodes<N extends MissionNodeBrief>(mission: { nodes: readonly N[] }): N[] {
  return orderedNodes(mission).filter((node) => node.status === "working" && !workerAsleep(node));
}

/** The nodes a worker is at now: those under way, but none that rests under the operator's stop. */
export function liveNodes<N extends MissionNodeBrief>(mission: Pick<MissionBrief, "status" | "halt"> & { nodes: readonly N[] }): N[] {
  return startedNodes(mission).filter((node) => !nodeHalted(mission, node));
}

/**
 * Why a step waits on someone, in the order a step is read: a node raised
 * to the operator or the Conductor (`! 나`, `! Conductor`), a working step
 * whose worker the core raised past its parent (one of the escalation
 * causes; a person's turn says what and where, PRD ask-human B25), or the working step the open
 * decision stopped. Null for a step nobody has to look at.
 */
export type HoldReason = { kind: "attention"; attention: BriefAttention } | { kind: "worker"; escalation: WorkerEscalation } | { kind: "decision" };

/** What `holdReason` reads of a mission: its state, and the decision with the node it stopped. */
export type HoldMission = Pick<Mission, "status" | "decision"> & { question?: Pick<NonNullable<Mission["question"]>, "node" | "nodes"> | null; conductor_letters?: MissionHeldLetters | null };

export function holdReason<N extends MissionNodeBrief>(mission: HoldMission, node: N, escalationOf: (node: N) => WorkerEscalation | null): HoldReason | null {
  const attention = openAttention(mission, node);
  if (attention) return { kind: "attention", attention };
  if (node.status !== "working") return null;
  const escalation = shownEscalation(mission, escalationOf(node));
  if (escalation) return { kind: "worker", escalation };
  return mission.decision && questionNames(mission.question, node.key) ? { kind: "decision" } : null;
}

/**
 * The summary's groups in the map's order (PRD mission-node-simple B5; PRD
 * mobile-companion-ui B33, B36): the steps that wait on someone
 * (`holdReason`), raised nodes first and then the working steps a raised
 * worker or the decision holds, those in progress, and those done; a step
 * that waits is in the first group only, so none reads as working on the
 * desktop's summary or the phone's 지금, and a node not started or dropped
 * is in none. `escalationOf` answers for a node's worker: the desktop reads
 * its row, the phone the escalation its core sent with the node.
 */
export function summaryGroups<N extends MissionNodeBrief>(mission: HoldMission & { nodes: readonly N[] }, escalationOf: (node: N) => WorkerEscalation | null): { attention: N[]; working: N[]; done: N[] } {
  const nodes = orderedNodes(mission).filter((node) => node.status !== "dropped");
  const raised = (node: N) => openAttention(mission, node) !== null;
  const held = (node: N) => holdReason(mission, node, escalationOf) !== null;
  return {
    attention: [...nodes.filter(raised), ...nodes.filter((node) => !raised(node) && held(node))],
    working: nodes.filter((node) => !held(node) && node.status === "working"),
    done: nodes.filter((node) => !held(node) && node.status === "done"),
  };
}

/** The running popover's last line (B10): the nodes done, and those still ahead of any worker. */
export function missionTally(mission: Mission): { done: number; next: number } {
  return { done: mission.nodes.filter((node) => node.status === "done").length, next: mission.nodes.filter((node) => node.status === "planned").length };
}

/**
 * What a mission does now, in a few words, for a row or a line that lists it (Doop ⑬, a bot thread's reply bar): what
 * it asks the operator (the Conductor's decision, or the node raised to them), else the node at work.
 */
export function missionNow(mission: MissionBrief): string | null {
  const [first] = turnItems(mission, () => null);
  if (first?.kind === "decision") return mission.decision;
  if (first && "node" in first) return first.node.title;
  return orderedNodes(mission).find((node) => node.status === "working")?.title ?? null;
}

/**
 * The Conductor pane's second line (B9, D-21): the decision waiting on the
 * operator first, else `<first> 외 k`; nothing with no worker at it. The count
 * is left to the children button's marks beside it.
 */
export function missionWorkLine(mission: MissionBrief, t: TFunction<"translation">): { decision: boolean; text: string } | null {
  // An answered decision on its way to the Conductor stays the line, without the operator's `!` and colour (B3).
  if (mission.decision && missionOpen(mission)) return decisionAnswered(mission) ? { decision: false, text: mission.decision } : { decision: true, text: `! ${mission.decision}` };
  if (!missionOpen(mission)) return null;
  const stopped = haltLine(mission);
  if (stopped) return { decision: false, text: t(stopped) };
  const live = liveNodes(mission);
  const [first] = live;
  if (!first) return null;
  const text = live.length > 1 ? t("mission.line.others", { title: first.title, count: live.length - 1 }) : first.title;
  return { decision: false, text };
}

const PR_STAGES: readonly MessageKey[] = ["mission.stage.code", "mission.stage.pr", "mission.stage.review", "mission.stage.merge"];
const DIRECT_STAGES: readonly MessageKey[] = ["mission.stage.code", "mission.stage.check", "mission.stage.review", "mission.stage.main"];

/** Where a node's work is, named (B10): a change node's step of four, else its kind's one word, a general node's being its preset's name (PRD node-presets D-10). */
export function stageWord(node: Pick<MissionNode, "kind" | "preset" | "delivery" | "stage">): MessageKey {
  if (node.kind !== "change") return nodeKindWord(node);
  const stages = node.delivery === "direct" ? DIRECT_STAGES : PR_STAGES;
  return stages[Math.min(Math.max(node.stage ?? 1, 1), STAGE_STEPS) - 1]!;
}

/**
 * What a node left behind, by its kind (B22, D-14): its pull request, a
 * direct change's commit on main or else its branch, and for a general node
 * what its card's result line shows once it is done, its verdict, whatever
 * its preset, or else its line (PRD node-presets D-04, D-08); while it runs
 * the line is its progress. Null when the record holds none, so
 * nothing is drawn for it.
 */
export type NodeResult =
  | { kind: "pr"; number: number; reference: ChangeRequestRef | null; state: MissionNode["pr_state"] }
  | { kind: "commit"; commit: string }
  | { kind: "branch"; branch: string }
  | { kind: "verdict"; verdict: MissionVerdict; checks: { passed: number; total: number } | null }
  | { kind: "line"; line: string };

export function nodeResult(node: MissionNode): NodeResult | null {
  if (node.pr != null) return { kind: "pr", number: node.pr, reference: node.pr_reference ?? null, state: node.pr_state };
  if (node.kind === "change") {
    const commit = mainCommit(node);
    return commit ? { kind: "commit", commit } : node.branch ? { kind: "branch", branch: node.branch } : null;
  }
  // A general node's result is its card's result line, the one computation the card, the panel and the phone read.
  const result = resultLine(lineNode(node));
  if (result?.shows === "verdict") return { kind: "verdict", verdict: result.verdict, checks: result.checks };
  return result?.shows === "line" ? { kind: "line", line: result.line } : null;
}

/**
 * The commit a change has in main (B17): the one Hide read there for the
 * node's branch, else one the Conductor recorded for a direct change by hand.
 */
export function mainCommit(node: MissionNode): string | null {
  const proof = node.landing?.state === "landed" ? node.landing.proof : null;
  return proof?.by === "in_main" ? proof.commit : node.commit;
}

/** A commit as the results show it: its first seven digits. */
export function shortCommit(commit: string): string {
  return commit.slice(0, 7);
}

/** A finished or cancelled mission's results (B11, B23, B24): each done node that left something, in order. */
export function missionResults(mission: Mission): { node: MissionNode; result: NodeResult }[] {
  return orderedNodes(mission).flatMap((node) => {
    const result = node.status === "done" ? nodeResult(node) : null;
    return result ? [{ node, result }] : [];
  });
}

/**
 * How a card is drawn (PRD mission-node-simple D-01, B1): one of three
 * shapes, waiting, in progress and done, each readable without its colour;
 * a working node whose worker sleeps is still in progress, its sleep said by
 * the mark's hover and the panel, and what someone has to look at is the card's `!` tag (`node.attention`), not a
 * shape. Finished work has one look whether or not it reached main. An
 * outside node watches until its pull request merges or its branch reaches
 * main. Being outside is a node's kind, not a state: its card keeps the
 * dotted border and `↗` in every look (B19).
 */
export type NodeLook = "waiting" | "working" | "done" | "external" | "cancelled" | "dropped";

/**
 * A node at work whose worker Hide put to sleep, read from the core's one
 * answer of an agent's life (`agent_runtime`, as `hide agent show` gives
 * it): nothing works it until a letter wakes it.
 */
export function workerAsleep(node: Pick<MissionNodeBrief, "status" | "agent_runtime">): boolean {
  return node.status === "working" && node.agent_runtime === "asleep";
}

export function nodeLook<N extends Pick<MissionNode, "status" | "kind" | "blocked">>(mission: Pick<Mission, "status">, node: N): NodeLook {
  if (node.status === "dropped") return "dropped";
  if (node.status === "done") return "done";
  if (mission.status === "cancelled") return "cancelled";
  if (node.kind === "wait") return "external";
  if (node.blocked || node.status === "planned") return "waiting";
  // A worker Hide put to sleep leaves its node in progress (PRD mission-node-simple D-01, B1): its sleep is the panel's and the mark's hover words.
  return "working";
}

/**
 * How a node in progress moves now, which its ring, its card's frame, its
 * current step's cell, its head cell and its edges draw alike, on the desktop
 * and the phone (operator decision 2026-11-13): `working` while its worker
 * works or Hide cannot read its row, `waiting` while its worker rests on
 * someone or sleeps, `stopped` while its worker stopped with nothing to wait
 * on or no worker stands for it. Null for a node not in progress.
 */
export type NodePace = "working" | "waiting" | "stopped";
export function nodePace(mission: Pick<Mission, "status">, node: Pick<MissionNodeBrief, "status" | "kind" | "blocked" | "agent_runtime" | "work">): NodePace | null {
  if (nodeLook(mission, node) !== "working") return null;
  const state = node.work?.state;
  if (state === "stopped" || state === "no_worker") return "stopped";
  if (state === "waiting" || state === "asleep" || workerAsleep(node)) return "waiting";
  return "working";
}

/** When a stopped node stopped: its worker's stop, or when no worker stood for it; null while the core has not timed it. */
export function stoppedSince(work: MissionNodeWork | null | undefined): number | null {
  if (work?.state === "stopped") return work.since_unix_ms;
  if (work?.state === "no_worker") return work.since_unix_ms ?? null;
  return null;
}

/** Whether the core found a node's work in main (B17, B19). */
export function nodeLanded(node: MissionNode): boolean {
  return node.landing?.state === "landed";
}

/**
 * What a finished change still waits on before main (B27), as the core
 * decides it: `merge` for a pull request it read open, `join` for a done
 * direct change's branch it reads and has not found in main. Nothing for
 * work it could not read, which carries no tag.
 */
export function landingLeft(node: MissionNode): MissionLandingAction | null {
  return node.landing?.state === "left" ? node.landing.action : null;
}

/** A card's `기준 n/m` and `⤳k` (B28): none for a mission from before criteria (B23) or a node with no lines, as an outside one. */
export function criteriaTally(mission: Mission, node: MissionNode): { passed: number; total: number; skipped: number } | null {
  if (mission.exempt || node.criteria.length === 0) return null;
  // The core's `criteria_met` holds the skipped lines too; `n` is the ✓ lines alone, the skips standing beside it as `⤳k`.
  return { passed: node.criteria_met - node.criteria_skipped, total: node.criteria.length, skipped: node.criteria_skipped };
}

/** The lines a node still has to meet, open or failed, in its order (B22, B28). */
export function linesLeft(node: MissionNode): MissionCriterion[] {
  return node.criteria.filter((line) => line.state === "open" || line.state === "fail");
}

/** Who checks a review or verify line, by agent, as its words name them (`codex 리뷰`, B32). */
function checkerNames(line: MissionCriterion): string {
  return [...new Set((line.checkers ?? []).map((checker) => checker.worker.agent))].join(" · ");
}

/**
 * A line in words (B32): the Conductor's own words for the node's criteria
 * and a defect, and for the lines Hide adds the check command, the CI and the
 * review or verification with its checkers' names; no origin and no column
 * of who checks.
 */
export function criterionName(line: MissionCriterion, t: TFunction<"translation">): string {
  switch (line.kind) {
    case "own":
    case "defect":
    case "human":
      return line.text ?? line.key;
    case "check":
      return t("mission.line.check");
    case "ci":
      return t("mission.line.ci");
    case "review":
    case "verify": {
      const who = checkerNames(line);
      return who ? t(`mission.line.${line.kind}.by`, { who }) : t(`mission.line.${line.kind}`);
    }
  }
}

/** A line the Conductor skipped on its own as `Conductor가 정한 것` names it (`<line> 넘김`): a line the plan wrote by its words, the rest by its kind's short name (`검사 넘김`). */
export function skipWords(skip: MissionSkip, t: TFunction<"translation">): string {
  const line = skip.kind === "own" || skip.kind === "defect" || skip.kind === "human" ? (skip.text ?? skip.line) : t(`mission.line.short.${skip.kind}`);
  return t("mission.decided.skip", { line });
}

/** A line in one word for `남음: 리뷰, CI` (B28): a criterion by its number, the rest by kind. */
export function criterionShort(line: MissionCriterion, t: TFunction<"translation">): string {
  if (line.kind === "own") return t("mission.line.short.own", { number: line.key.replace(/^\D+/, "") || line.key });
  return t(`mission.line.short.${line.kind}`);
}

/** A checker's words for its state, the same on the satellite, the chip, the popover and the phone's card. */
export function checkerWords(kind: "review" | "verify", state: ReturnType<typeof checkerState>, t: TFunction<"translation">): string {
  return state === "pass" || state === "fail" ? t(`mission.checker.${state}`) : t(`mission.checker.${state}.${kind}`);
}

/** One checker on its strip (B29): its answer, else at work once the Conductor bound an agent to it, else still to start. */
export function checkerState(state: MissionCriterionState, bound: boolean): "pass" | "fail" | "running" | "waiting" {
  if (state === "pass" || state === "fail") return state;
  return bound ? "running" : "waiting";
}

/**
 * What a line adds after its words (B12, B21, B32): why it was skipped, the
 * operator's decision for a check or CI line, a rerun that passed, a rerun
 * running, the checkers' count while several decide, or the node that found
 * a defect.
 */
export function criterionNote(line: MissionCriterion, mission: Mission, t: TFunction<"translation">): string | null {
  if (line.state === "skipped" && line.skip) return line.skip.decision != null ? t("mission.line.operator", { reason: line.skip.reason }) : line.skip.reason;
  if (line.rerunning) return t("mission.line.rerunning");
  if (line.state === "pass" && line.reruns) return t("mission.line.reruns", { count: line.reruns });
  if (line.tally && line.state === "open") return t("mission.line.passedOf", { passed: String(line.tally.passed), total: String(line.tally.total) });
  if (line.kind === "defect" && line.found_by) {
    const finder = mission.nodes.find((node) => node.key === line.found_by);
    return t("mission.line.foundBy", { node: finder?.title ?? line.found_by });
  }
  return null;
}

/**
 * How long a node took (B28), the card's `n분째` or `n 걸림` on the desktop
 * and the phone alike: from the first time it went to work
 * (`started_at_unix_ms`, which a return to work keeps) to its last finish
 * (`finished_at_unix_ms`, which a return to work clears), or to `end` while it
 * has not finished. Null before it started, and for a node of a book from
 * before the stamps, so no number is drawn for it.
 */
export function nodeTook(node: { started_at_unix_ms?: number | null; finished_at_unix_ms?: number | null }, end: number): { took: number; running: boolean } | null {
  const start = node.started_at_unix_ms ?? null;
  if (start == null) return null;
  const finished = node.finished_at_unix_ms ?? null;
  return { took: Math.max(0, (finished ?? end) - start), running: finished == null };
}

/**
 * Where a node's time went (mission-82), as `hide mission show` splits it:
 * `work` from when it last went to work (its start, or back from a finish)
 * until its worker's lines stood met, `review` from then until it finished,
 * and `wait` from when it could have started until it did; a span still
 * running counts to `end`. A part the record cannot say (no start yet, a
 * book from before the stamps) is null, and so is a wait under a minute.
 * Null when neither work nor review can be said of a node that started, so
 * a wait alone never stands in for its total.
 */
export function nodeSpans(node: MissionNode, end: number): { work: number | null; review: number | null; wait: number | null } | null {
  const started = node.started_at_unix_ms;
  const from = node.worked_at_unix_ms ?? started;
  const finished = node.finished_at_unix_ms;
  const met = node.own_met_at_unix_ms ?? null;
  const span = (since: number, to: number) => Math.max(0, to - since);
  const work = from == null ? null : met != null ? span(from, met) : finished == null ? span(from, end) : null;
  const review = met == null ? null : span(met, finished ?? end);
  const ready = node.ready_at_unix_ms ?? null;
  const waited = ready == null ? null : started != null ? span(ready, started) : node.status === "planned" ? span(ready, end) : null;
  const wait = waited != null && waited >= 60_000 ? waited : null;
  if (work == null && review == null && (started != null || wait == null)) return null;
  return { work, review, wait };
}

/**
 * Where a defect a later node found points (B21): from the node that found it
 * to the node it opened again, while that line is still open or failing.
 */
export function defectEdges(mission: Mission): { from: string; to: string }[] {
  const keys = new Set(mission.nodes.map((node) => node.key));
  const edges = new Map<string, { from: string; to: string }>();
  for (const node of mission.nodes) {
    for (const line of node.criteria) {
      if (line.kind !== "defect" || !line.found_by || !keys.has(line.found_by) || (line.state !== "open" && line.state !== "fail")) continue;
      edges.set(`${line.found_by}>${node.key}`, { from: line.found_by, to: node.key });
    }
  }
  return [...edges.values()];
}

/** The card a selection keeps lit (B30): itself and every card one edge away, either way. */
export function neighbours(edges: readonly { from: string; to: string }[], key: string): Set<string> {
  const near = new Set([key]);
  for (const edge of edges) {
    if (edge.from === key) near.add(edge.to);
    if (edge.to === key) near.add(edge.from);
  }
  return near;
}

/**
 * A node's one line where it is now (B4): where a working node is (its
 * worker's plan, the Conductor's line, else what is left), what a blocked
 * node waits on, what a planned node waits for, and what an outside node
 * watches; nothing for finished work, whose result speaks.
 */
export function cardLine(mission: Mission, node: MissionNode, planLine: string | null, t: TFunction<"translation">): { text: string; attention: boolean } | null {
  const look = nodeLook(mission, node);
  if (look === "cancelled" || look === "dropped") return null;
  // A waiting node reads as its card does, the condition then its foot, finished too (B19); one that failed says how and whose turn it is (option A, PRD core-wait D-17).
  if (node.kind === "wait") {
    const card = waitCard(lineNode(node), look, Date.now());
    return card ? { text: waitCardWords(card, t), attention: card.state === "failed" } : null;
  }
  if (look === "done") return null;
  if (look === "working") {
    const left = linesLeft(node);
    const text = planLine ?? node.line ?? (left.length > 0 ? t("mission.line.left", { lines: left.map((line) => criterionShort(line, t)).join(", ") }) : null);
    return text ? { text, attention: false } : null;
  }
  if (node.blocked) return { text: nodeLine(node, t), attention: true };
  const wait = plannedWait(mission, node, t);
  if (wait) return { text: wait, attention: false };
  return node.line ? { text: node.line, attention: false } : null;
}

/**
 * What a planned node waits on before its start, in the words its card and
 * line say it: the nodes before it by pull request or title, a finish line
 * after its node (`#11 c1`), or, free to start on a line of another, where it
 * stacks (`출발 가능 · Core 위에 쌓기`); null when it waits on nothing named.
 */
export function plannedWait(mission: Mission, node: MissionNode, t: TFunction<"translation">): string | null {
  const before = waitingFor(mission, node).map(({ node: dep, line }) => [dep.pr != null ? pullLabel({ number: dep.pr, reference: dep.pr_reference }) : dep.title, line].filter(Boolean).join(" "));
  if (before.length > 0) return t("mission.line.waitsFor", { names: before.join(" ") });
  const below = node.stack && node.waiting_on?.kind === "start" ? mission.nodes.find((other) => other.key === node.stack!.on) : undefined;
  return below ? t("mission.line.stackOn", { name: below.title }) : null;
}

/** The changes left to merge or join, in the order the core gives them (B18, B25). */
export function landingOrder<N extends MissionNodeBrief>(mission: { nodes: readonly N[]; landing_order: readonly string[] }): N[] {
  const byKey = new Map(mission.nodes.map((node) => [node.key, node]));
  return mission.landing_order.flatMap((key) => {
    const node = byKey.get(key);
    return node ? [node] : [];
  });
}

/** Why a worker's row was raised to the operator (`AgentRow.escalation`, with-hide/hide-private docs/task-identity.md, Delegated escalation). */
export type EscalationCause = NonNullable<AgentRow["escalation"]>["cause"];

/**
 * What only the operator can do now (B25; PRD mission-node-simple B14; the
 * principle of 2026-11-11 in hide-private docs/missions.md): answer the
 * decision, take over a mission no Conductor holds (naming the nodes its
 * safety net holds), go to a Conductor that left its raises unsettled 20
 * minutes (`safety_net`, one item however many nodes), settle a raise only
 * the operator settles (the Conductor's failure, or a gate reached with no
 * Conductor that no decision asks yet), clear a worker the core raised past its
 * parent (one of the escalation causes), take a step only a person can take
 * that a worker declared (`human_turn`, what and where, settled with Done
 * here as in Needs You; operator decision 2026-11-13), merge or join what a waiting
 * mission left, and, while the mission runs, merge a ready pull request its
 * plan gave the operator (`due`, PRD mission-destination D-11; a scope `pr`
 * mission's ready pull request is never one, D-35). A node raised to the
 * Conductor is never here; a finished mission has here only a raise it
 * still holds (the core's asks), and a cancelled one nothing.
 */
export type TurnItem<N extends MissionNodeBrief = MissionNode> =
  | { kind: "decision"; answered: boolean }
  | { kind: "takeover"; net: MissionSafetyNet | null }
  | { kind: "safety_net"; net: MissionSafetyNet }
  | { kind: "letters"; letters: MissionHeldLetters }
  | { kind: "attention"; node: N; attention: NonNullable<N["attention"]> }
  | { kind: "worker_blocked"; node: N; cause: EscalationCause; line: string | null }
  | { kind: "human_turn"; node: N; human: WorkerHuman }
  | { kind: "landing"; nodes: N[]; git: boolean; due: boolean; state?: true };

/** A worker row the core raised past its parent: the cause, the line its blocked turn left, and for a person's turn what and where (PRD ask-human B25). */
export type WorkerEscalation = { cause: EscalationCause; line: string | null; human?: WorkerHuman | null };

/** A worker's person's turn as the mission says it: what kind of step and where it is taken. */
export type WorkerHuman = { kind: HumanKind; place: string };

/** The escalation of a node's worker row, as the `내 차례` rule reads it; none for a row that was not raised. */
export function workerEscalation(row: Pick<AgentRow, "escalation" | "request" | "human_turn"> | null | undefined): WorkerEscalation | null {
  if (!row?.escalation) return null;
  const request = row.request;
  const human = row.escalation.cause === "human_turn" && row.human_turn ? { kind: row.human_turn.kind, place: row.human_turn.place } : null;
  return { cause: row.escalation.cause, line: request?.end === "blocked" && request.line ? request.line : null, human };
}

/** Why a raised worker waits, as a step says it: a person's turn's kind and place, else its blocked turn's line, else its cause. */
export function escalationWhy(escalation: WorkerEscalation, t: TFunction<"translation">): string {
  if (escalation.human) return humanTurnText(t, escalation.human);
  return escalation.line ?? t(`mission.turn.cause.${escalation.cause}`);
}

/** The escalations a held letter to the parent raises. */
const LETTER_CAUSES: ReadonlySet<EscalationCause> = new Set<EscalationCause>(["draft", "parent_blocked"]);

/**
 * A node worker's escalation as the mission shows it, the one rule 내 차례
 * (`turnItems`) and the summary's 확인 필요 (`holdReason`) read: none for a
 * worker raised only because its own letter to the Conductor is held while
 * the mission shows the Conductor's held letters (a count of at least one),
 * since that line already says the cause and what to do; a line of Hide's
 * notices alone says nothing of the worker's letter, and any other cause stays.
 */
export function shownEscalation(mission: { conductor_letters?: MissionHeldLetters | null }, escalation: WorkerEscalation | null): WorkerEscalation | null {
  return escalation && (mission.conductor_letters?.count ?? 0) > 0 && LETTER_CAUSES.has(escalation.cause) ? null : escalation;
}

/**
 * The safety net in one line, as a mission's row and a Needs You row say it: the held count with what is missing, no Conductor at
 * all, or why its Conductor has not settled them in the card's own words (`safetyNetUnsettledText`, the core's `notice_held`).
 */
export function safetyNetLine(net: MissionSafetyNet, t: TFunction<"translation">): string {
  const count = net.nodes.length;
  return net.conductor_present ? t("mission.net.line", { count, why: safetyNetUnsettledText(net, t) }) : t("mission.net.noConductor", { count });
}

/**
 * Whether the operator answered the open decision and the answer is on its way
 * to the Conductor: the core keeps it for the question asked now, not read as
 * unconfirmed, and no delivery failed. The decision stays a turn item, so the
 * map's banner keeps showing the answer, while the lists, the chip's `!` and
 * the phone's count stop asking (`awaitsOperator`) and say `보냄 · 전달 대기`;
 * a failed or unconfirmed delivery asks again. The decision goes once the
 * Conductor takes the answer.
 */
export function decisionAnswered(mission: Pick<Mission, "question" | "answer" | "answer_failed">): boolean {
  const answer = mission.answer;
  return answer != null && answer.key === (mission.question?.key ?? 0) && answer.state !== "unconfirmed" && mission.answer_failed == null;
}

/**
 * Whether a turn item still waits on the operator: all but a decision they answered (`decisionAnswered`) and a merge wait's landing the
 * core did not ask of them (`state`), which the map draws as where the mission stands.
 */
export function awaitsOperator(item: TurnItem<MissionNodeBrief>): boolean {
  if (item.kind === "landing") return item.state !== true;
  return item.kind !== "decision" || !item.answered;
}

/**
 * What the mission asks of the operator and its answered decision, in the core's order, the first asked first (`MissionBrief.asks`,
 * mission-126 A1): the one rule the sidebar's 내 차례 row, the Missions list, the map's 내 차례 and the phone read, never worked out
 * again here. A mission waiting on its merges also lists what is left to merge or join, which is its state rather than an ask. A core
 * before the list is read by its older rule (`legacyTurnItems`), where `escalationOf` answers for a node's worker: the desktop reads its
 * row, the phone the escalation its core sent with the node.
 */
export function turnItems<N extends MissionNodeBrief>(mission: MissionBrief<N>, escalationOf: (node: N) => WorkerEscalation | null): TurnItem<N>[] {
  // The core's asks hold what a finished mission still asks too (a raise it kept after the close), which the map draws
  // as it draws an open one's (notice map hole 2, operator decision 2026-12-05); an older core's rule kept open ones only.
  if (!mission.asks) return missionOpen(mission) ? legacyTurnItems(mission, escalationOf) : [];
  const answered: TurnItem<N>[] = mission.decision && decisionAnswered(mission) ? [{ kind: "decision", answered: true }] : [];
  const items = [...answered, ...askItems(mission, mission.asks)];
  const waiting = mission.status === "merge_wait" ? landingOrder(mission) : [];
  // What a merge wait has left to merge or join that the core did not ask is the mission's state: drawn, never counted as the operator's turn.
  if (waiting.length > 0 && !items.some((item) => item.kind === "landing")) items.push({ kind: "landing", nodes: waiting, git: waiting.every((node) => node.pr == null), due: false, state: true });
  return items;
}

/**
 * The core's asks of a mission (`MissionBrief.asks`) as the items the screens draw, in its order. A merge of a mission waiting on its
 * merges lists everything left to merge or join; an ask whose node or card the view no longer holds is left out.
 */
function askItems<N extends MissionNodeBrief>(mission: MissionBrief<N>, asks: readonly MissionTurnAsk[]): TurnItem<N>[] {
  const byKey = new Map(mission.nodes.map((node) => [node.key, node]));
  const waiting = mission.status === "merge_wait" ? landingOrder(mission) : [];
  return asks.flatMap((ask): TurnItem<N>[] => {
    const node = ask.node ? byKey.get(ask.node) : undefined;
    switch (ask.kind) {
      case "decision":
        return [{ kind: "decision", answered: false }];
      case "takeover":
        return [{ kind: "takeover", net: mission.safety_net ?? null }];
      case "safety_net":
        return mission.safety_net ? [{ kind: "safety_net", net: mission.safety_net }] : [];
      case "letters":
        return mission.conductor_letters ? [{ kind: "letters", letters: mission.conductor_letters }] : [];
      case "attention":
        return node?.attention ? [{ kind: "attention", node, attention: node.attention as NonNullable<N["attention"]> }] : [];
      case "worker_blocked":
        return node && ask.cause ? [{ kind: "worker_blocked", node, cause: ask.cause, line: ask.line ?? null }] : [];
      case "human_turn":
        return node && ask.human ? [{ kind: "human_turn", node, human: ask.human }] : [];
      case "merge": {
        const nodes = waiting.length > 0 ? waiting : (ask.nodes ?? []).flatMap((key) => byKey.get(key) ?? []);
        return nodes.length > 0 ? [{ kind: "landing", nodes, git: waiting.length > 0 && nodes.every((each) => each.pr == null), due: waiting.length === 0 }] : [];
      }
    }
  });
}

/** `turnItems` for a core before `MissionBrief.asks`, which the phone may still be paired with: the rule as that core's screens drew it. */
function legacyTurnItems<N extends MissionNodeBrief>(mission: MissionBrief<N>, escalationOf: (node: N) => WorkerEscalation | null): TurnItem<N>[] {
  const items: TurnItem<N>[] = [];
  const net = mission.safety_net ?? null;
  const answered = Boolean(mission.decision) && decisionAnswered(mission);
  if (mission.decision) items.push({ kind: "decision", answered });
  // An answered decision asks nothing more, so a mission no Conductor holds or the raises it left unsettled stand beside its banner (B3).
  if (!mission.decision || answered) {
    if (!mission.conductor.present) items.push({ kind: "takeover", net });
    else if (net) items.push({ kind: "safety_net", net });
  }
  // Letters the Conductor has not got stop the mission as surely as a decision (hide-private issue 678); the core counts only what the operator can lift.
  if (mission.conductor_letters) items.push({ kind: "letters", letters: mission.conductor_letters });
  // A gate the decision asks now is answered on its card, never as an item of its own too (PRD mission-human-gate D-25); one no decision asks says what to look at here (D-23).
  const asked = mission.question?.key ?? null;
  for (const node of orderedNodes(mission)) {
    const attention = openAttention(mission, node);
    const gateOnCard = attention?.reason === "human_gate" && asked !== null && node.gate?.state === "open" && node.gate.ask === asked;
    if (attention?.to === "operator" && !gateOnCard) items.push({ kind: "attention", node, attention });
  }
  for (const node of orderedNodes(mission)) {
    const escalation = node.status === "working" ? shownEscalation(mission, escalationOf(node)) : null;
    if (!escalation) continue;
    // A worker's person's turn stands here too, as it does on the Conductor's row in Needs You, so the mission says what the operator does (operator decision 2026-11-13, replacing PRD ask-human D-18).
    if (escalation.cause !== "human_turn") items.push({ kind: "worker_blocked", node, cause: escalation.cause, line: escalation.line });
    else if (escalation.human) items.push({ kind: "human_turn", node, human: escalation.human });
  }
  if (mission.status === "merge_wait") {
    const nodes = landingOrder(mission);
    if (nodes.length > 0) items.push({ kind: "landing", nodes, git: nodes.every((node) => node.pr == null), due: false });
  } else if (mission.nodes.some((node) => node.merge?.state === "due")) {
    // A node whose own plan gives the operator its merge is theirs once its pull request is ready, while the rest still runs; a scope `pr` mission's ready pull request is never due (PRD mission-destination D-11, D-35).
    const nodes = landingOrder(mission).filter((node) => node.merge?.state === "due");
    if (nodes.length > 0) items.push({ kind: "landing", nodes, git: false, due: true });
  }
  return items;
}

/**
 * A mission's short number, `M39` for `mission-39`, the one name the Mission
 * tool's rows, the map's head and a Conductor pane's chip call it by: read
 * from the core's id only, never made up, and null for an id of another shape.
 * The `M` keeps it apart from a pull request's `#`.
 */
export function missionNumber(id: string): string | null {
  const found = /^mission-(\d+)$/.exec(id);
  return found ? `M${found[1]}` : null;
}

/** `Conductor에게 편지 N통 대기 · <what to do>`, `알림 M개` for Hide's notices alone and `편지 N통 · 알림 M개` for both: the Conductor's held letters and notices as 내 차례 and the Mission tool's row say them. */
export function heldLettersText(letters: MissionHeldLetters, t: TFunction<"translation">): string {
  const notices = letters.notices ?? 0;
  const waiting = notices === 0 ? t("mission.letters.waiting", { count: letters.count }) : letters.count === 0 ? t("mission.letters.noticesWaiting", { count: notices }) : t("mission.letters.bothWaiting", { letters: letters.count, notices });
  return `${waiting} · ${t(`mission.letters.reason.${letters.reason}`)}`;
}

/**
 * The safety net card's second line: that the Conductor has not got Hide's notice and why, while the core says it is held on the
 * operator (`notice_held`); else, once the Conductor's parent was told first (`parent_told`, mission-144 E1), that it got it first
 * and it is still stuck; else that the Conductor has not settled what is held.
 */
export function safetyNetUnsettledText(net: MissionSafetyNet, t: TFunction<"translation">): string {
  if (net.notice_held) return t("mission.net.untold", { why: t(`mission.net.heldFor.${net.notice_held}`) });
  const parent = net.parent_told;
  if (!parent) return t("mission.net.unsettled");
  // A Hide Bot thread is named by its number (`#86`), an agent by its name: both are inserted values, so the words after them take no
  // particle that depends on their last sound (docs/LOCALIZATION.md, Writing the copy).
  if (parent.thread != null) return t("mission.net.parentThread", { thread: parent.thread });
  return t("mission.net.parentAgent", { name: parent.name });
}

/**
 * The safety net card's way out, which every surface draws in the same place (mission-144 E1, E6): with no Conductor, 지휘 다시
 * 열기 (`takeover`); with one, `Conductor에게 다시 맡기기` (`hand_back`) when the core lists it, else the Conductor's terminal, as an
 * older core that lists no choice had it.
 */
export type SafetyNetWayOut = "takeover" | "hand_back" | "terminal";

export function safetyNetWayOut(net: MissionSafetyNet): SafetyNetWayOut {
  if (!net.conductor_present) return "takeover";
  return net.choices?.includes("hand_back") ? "hand_back" : "terminal";
}

/** What a safety net card is drawn for: a press leaves the card's choices off until the core's next card, whose `since` or rows differ. */
export function safetyNetKey(net: MissionSafetyNet): string {
  return [net.since_unix_ms, ...net.nodes.map((held) => `${held.key}@${held.since_unix_ms}`)].join(" ");
}

/** A held row's one-press choices behind its `⋯` (mission-144 E2): only those the core lists, `다시 진행` before `이 단계 빼기`; none from an older core. */
export type HeldRowChoice = "resume" | "drop";

export function heldRowChoices(held: MissionHeldNode): HeldRowChoice[] {
  const listed = held.choices ?? [];
  return (["resume", "drop"] as const).filter((choice) => listed.includes(choice));
}

/**
 * Whether a node in progress is worked now, as its card and mark say it
 * (hide-private issue 680): the core's `work`, only while the card reads in
 * progress; null leaves the card as it was, the ring turning.
 */
export function nodeWork(mission: Mission, node: MissionNode): MissionNodeWork | null {
  return nodeLook(mission, node) === "working" ? (node.work ?? null) : null;
}

/** A node's work in words: `작업 중`, `기다리는 중 · 리뷰`, `일꾼 잠듦`, `멈춤 · API 오류`, `멈춤 · 일꾼 없음`; a stop's age is the card's worker row's (`멈춘 지 n분`). */
export function nodeWorkWords(work: MissionNodeWork, t: TFunction<"translation">): string {
  switch (work.state) {
    case "working":
      return t("mission.work.working");
    case "no_worker":
      return t("mission.work.stopped", { why: t("mission.work.stop.noWorker") });
    case "waiting":
      return t("mission.work.waiting", { on: waitingOnWord(work.on, t) });
    case "asleep":
      return t("mission.worker.asleep");
    case "stopped":
      return t("mission.work.stopped", { why: stopCauseWords(work.cause, t) });
  }
}

/**
 * Why a node's worker stopped, in the words its card and warning say it:
 * a usage limit with the agent's own line (its reset time when it gave
 * one), an API error, or no report. The line is the agent's as it wrote it;
 * an API error's line is in `full` only, since its first words say the same.
 */
export function stopCauseWords(cause: MissionStopCause | null | undefined, t: TFunction<"translation">, full = false): string {
  if (!cause) return t("mission.work.stop.none");
  if (cause.kind === "limit") return cause.line ? t("mission.work.stop.limit", { line: cause.line }) : t("agents.screen.usage_limit");
  return full ? t("mission.work.stop.errorLine", { line: cause.line }) : t("mission.work.stop.error");
}

/** What a resting worker's node waits on, in one or two words. */
function waitingOnWord(on: Extract<MissionNodeWork, { state: "waiting" }>["on"], t: TFunction<"translation">): string {
  switch (on.kind) {
    case "attention":
      return t(`mission.attention.to.${on.to}`);
    case "nodes":
      return on.keys.join(", ");
    case "below":
      return t("mission.work.on.below", { node: on.node });
    // The core names a wait's target only on a waiting node, which has no worker to rest (`node_work`).
    case "target":
      return t("mission.kind.external");
    default:
      return t(`mission.work.on.${on.kind}`);
  }
}

/** A step's state on the map: finished, being worked, stopped at (its node's pace is `stopped`), or only planned (the worker has not reached it). */
export type StepTone = "done" | "working" | "stopped" | "plan";

/** A node's step cells as its pace draws them: the step being worked turns the stopped colour while no one moves the node. */
export function pacedSteps(tones: readonly StepTone[], pace: NodePace | null): StepTone[] {
  return tones.map((tone) => (pace === "stopped" && tone === "working" ? "stopped" : tone));
}

/** A step of a node as the card's bar draws it. */
export type NodeStep = { title: string; tone: StepTone };

/**
 * How a node's work goes, from the one source that is true now: the worker's
 * own plan once it exists (`worker`), else the steps the Conductor planned
 * (`plan`), never both as two lists. `now` is the worker's current step.
 * Null when the node has neither. Which worker step differs from the
 * Conductor's is the checklist's to mark (`PlanChecklist`'s `planned`).
 */
export function nodeSteps(node: MissionNode): { source: "worker" | "plan"; steps: NodeStep[]; now: string | null } | null {
  const plan = node.plan;
  if (plan) {
    // `planCells` lists the plan's steps in this order, a dropped step left out.
    const rows = planChecklist(plan).filter(({ step }) => step.status !== "dropped");
    const cells = planCells(plan);
    const steps = rows.map(({ step }, index): NodeStep => ({
      title: step.title,
      tone: cells[index] === "done" ? "done" : cells[index] === "working" || cells[index] === "hold" ? "working" : "plan",
    }));
    if (steps.length > 0) return { source: "worker", steps, now: plan.progress.finished ? null : (stepOf(plan, plan.progress.current)?.title ?? null) };
  }
  if (node.steps.length === 0) return null;
  return { source: "plan", steps: node.steps.map((title) => ({ title, tone: "plan" })), now: null };
}

/** The events the core sends for `missionId`, which it does only for the mission open as a card tab on a desk (D-22). */
export function missionEventsOf(rest: SnapshotRest | null | undefined, missionId: string): MissionEventsSnapshot | null {
  const events = rest?.mission_events;
  return events && events.mission === missionId ? events : null;
}

/** An event in words (B20, B31): what happened, and the one line it carried. */
/** What Hide did, in words, with the pull request it was about. */
function hideAction(action: MissionHideAction, pr: number | null, t: TFunction<"translation">, pulls?: MissionPulls, repo = ""): string {
  return t(`mission.hide.${action}`, { pr: prWords(pr, t, pulls, repo) });
}

export function eventWords(event: MissionEvent, t: TFunction<"translation">, pulls?: MissionPulls): { what: string; line: string | null } {
  const line = event.line ?? null;
  const repo = eventRepo(event, pulls);
  switch (event.kind) {
    case "planned":
      return { what: t("mission.event.planned", { count: event.count ?? 0 }), line: null };
    case "replanned":
      return { what: t("mission.event.replanned", { count: event.count ?? 0 }), line };
    case "node":
      return { what: event.status ? t(`mission.status.${event.status}`) : t("mission.event.node"), line };
    case "retried":
      return { what: t("mission.event.retried", { count: event.count ?? 0 }), line: null };
    case "pr_opened":
      return { what: t("mission.event.prOpened", { pull: event.pr == null ? "" : pullWords(event.pr, pulls, repo) }), line: null };
    case "pr_merged":
      return { what: t("mission.event.prMerged", { pull: event.pr == null ? "" : pullWords(event.pr, pulls, repo) }), line: null };
    case "landed":
      return { what: t("mission.event.landed"), line: line ? shortCommit(line) : null };
    case "asked":
      return { what: t("mission.event.asked"), line: [line, ...(event.options ?? [])].filter(Boolean).join(" / ") || null };
    case "answered":
      // Every answer names its source; a thread Conductor's clear has none, since it took the question back (PRD bot-thread-conductor D-09).
      if (!event.source) return { what: t("mission.event.withdrawn"), line: null };
      return { what: t(event.source === "banner" ? "mission.event.answered.banner" : "mission.event.answered.conversation"), line };
    case "answer_undelivered":
      return { what: t("mission.event.undelivered"), line };
    case "answer_unconfirmed":
      return { what: t("mission.event.unconfirmed"), line };
    case "reported":
      return { what: t("mission.event.reported"), line: null };
    case "cancelled":
      return { what: t("mission.event.cancelled"), line: null };
    case "skipped":
      return { what: t("mission.event.skipped"), line };
    case "reopened":
      return { what: t("mission.event.reopened"), line };
    case "strength":
      return { what: t("mission.event.strength", { strength: event.strength ? t(`mission.strength.${event.strength}`) : "" }), line };
    case "hide":
      return { what: event.hide ? t("mission.hide.mark", { what: hideAction(event.hide, event.pr ?? null, t, pulls, repo) }) : t("mission.hide.title"), line: event.why ? `${prWords(event.pr ?? null, t, pulls, repo)} ${t(`mission.fix.${event.why}`)}` : line };
    case "hide_closed":
      return { what: t("mission.hide.mark", { what: t("mission.hide.closed") }), line };
    case "raised":
    case "raised_to_operator":
      // Only a raise to the operator carries its `!`; one to the Conductor is the Conductor's work (B1).
      return { what: event.kind === "raised" ? t("mission.attention.to.conductor") : `! ${t("mission.attention.to.operator")}`, line: event.reason ? attentionReasonText(event.reason, event.pr ?? null, t, 0, pulls, repo) : line };
    case "resolved":
      return { what: event.action ? `${t("mission.operator")} · ${t(`mission.operator.${event.action}`)}` : t("mission.operator"), line };
  }
}

/**
 * The nodes whose gate the plan still has the operator look at later (PRD
 * mission-human-gate D-18, B9): `ahead` on an open mission, a dropped node
 * left out. They are never the operator's turn: only the eye strip, the plan's
 * `내가 볼 곳 N` and the list row's grey eye count show them.
 */
export function gatesAhead<N extends { status: MissionNode["status"]; gate?: BriefGate | null }>(mission: { status: Mission["status"]; nodes: readonly N[] }): N[] {
  if (!missionOpen(mission)) return [];
  return mission.nodes.filter((node) => node.gate?.state === "ahead" && node.status !== "dropped");
}

/** The gate a card draws (PRD node-presets D-09): a start gate once passed has done its work before the node began, so only the panel keeps it; any other gate as it stands. */
export function cardGate<G extends Pick<BriefGate, "state" | "when">>(gate: G | null | undefined): G | null {
  return gate && !(gate.state === "passed" && gate.when === "start") ? gate : null;
}

/** Whether a general node ended on a failed verdict (PRD node-presets D-08), which its card's mark says in red. */
export function failedVerdict(node: Pick<MissionNode, "kind" | "status"> & { verdict?: MissionVerdict | null }): boolean {
  return node.kind === "general" && node.status === "done" && node.verdict === "fail";
}

/** Whether a reached gate has waited long (`오래 기다림`, D-22, B22): the core gives the moment, the screen compares it with its own clock. */
export function gateWaitedLong(gate: Pick<MissionGate, "state" | "long_wait_at_unix_ms"> | null | undefined, now: number): boolean {
  return gate?.state === "open" && gate.long_wait_at_unix_ms != null && now >= gate.long_wait_at_unix_ms;
}

/** The node whose gate the open decision asks now (D-04), or none. */
export function gateAsked(mission: Pick<Mission, "nodes" | "question">): MissionNode | null {
  const key = mission.question?.key;
  if (key == null) return null;
  return mission.nodes.find((node) => node.gate?.state === "open" && node.gate.ask === key) ?? null;
}

/**
 * The question the decision asks of a node (B16, B25): the mission's open
 * decision on the node it names; a decision naming no node holds none.
 */
export function nodeQuestion(mission: Mission, node: MissionNode): string | null {
  if (!missionDeciding(mission) || mission.question?.node !== node.key) return null;
  return mission.decision;
}

/**
 * A mission's pull requests by repository and number, each with the reference its node carries, and the repository each node
 * works in: events and marks name a number, and their node or their own repository says which repository's (PRD
 * mission-multi-repo D-7). Two repositories' `#12` are two entries.
 */
/** `named`: the mission's texts name each pull request's repository (`namesRepositories`). */
export type MissionPulls = { readonly refs: ReadonlyMap<string, ChangeRequestRef>; readonly repos: ReadonlyMap<string, string>; readonly named: boolean };

/** A pull request's key among a mission's: its repository's key and its number. An older core names no repository: its one repository is `""`. */
export function pullKey(repo: string | null | undefined, number: number): string {
  return `${repo ?? ""}#${number}`;
}

/**
 * The project row a mission's repository `repo` opens its pull request cards in (`MissionRepoView.workspace_id`): the home's
 * for an older core, which names no repository, and none for a repository no project row holds, whose card is found by its
 * reference wherever it is listed (PRD mission-multi-repo D-18).
 */
export function repoWorkspace(mission: Pick<Mission, "repos" | "workspace_id">, repo: string): string | null {
  if (!mission.repos) return mission.workspace_id || null;
  return mission.repos.find((one) => one.key === repo)?.workspace_id ?? null;
}

export { nodeRepo };

/** The references a mission's nodes carry, by repository and number: each node's current pull request and the ones it holds, the one it is stacked on, the one a waiting node watches or whose CI it watches, and the one a raise or a held cell is about. */
export function pullRefs(nodes: readonly PulledNode[], named = namesRepositories(nodes)): MissionPulls {
  const refs = new Map<string, ChangeRequestRef>();
  const repos = new Map<string, string>();
  for (const node of nodes) {
    const repo = nodeRepo(node);
    if (node.key != null) repos.set(node.key, repo);
    const set = (number: number, reference: ChangeRequestRef, own = repo) => refs.set(pullKey(own, number), reference);
    if (node.attention?.pr != null && node.attention.reference) set(node.attention.pr, node.attention.reference, node.attention.repo ?? repo);
    if (node.base_pr != null && node.base_reference) set(node.base_pr, node.base_reference);
    if (node.external && "pr" in node.external && node.outside?.reference) set(node.external.pr, node.outside.reference);
    if (node.wait_target && "ci" in node.wait_target && node.outside?.reference) set(node.wait_target.ci, node.outside.reference);
    for (const pr of node.prs ?? []) if (pr.reference) set(pr.number, pr.reference, pr.repo ?? repo);
    if (node.pr != null && node.pr_reference) set(node.pr, node.pr_reference);
  }
  return { refs, repos, named };
}

/**
 * Whether a mission's texts name each pull request's repository (`be-a #12`): once its nodes work in two or more, the
 * core's `Mission::names_repositories` rule (PRD mission-multi-repo D-18, B-7). A mission in one repository, and an older
 * core's, which names none, read as before.
 */
export function namesRepositories(nodes: readonly { repos?: readonly ({ key: string } | string)[] }[]): boolean {
  return new Set(nodes.map(nodeRepo)).size > 1;
}

/**
 * A node the safety net holds, its reason in words (the held rows of the desktop and the phone): its pull request in its
 * node's repository, named by the rule the mission's nodes give, so the held cell never counts as a repository of its
 * own and a one-repository mission's reason reads as before (PRD mission-multi-repo B-7).
 */
export function heldReasonText(held: Pick<MissionHeldNode, "key" | "reason" | "pr" | "reference">, nodes: readonly PulledNode[], t: TFunction<"translation">): string {
  const repo = nodeRepo(nodes.find((node) => node.key === held.key) ?? {});
  const pulls = pullRefs([...nodes, { attention: { pr: held.pr, reference: held.reference ?? null, repo } }], namesRepositories(nodes));
  return attentionReasonText(held.reason, held.pr, t, 0, pulls, repo);
}

/** Pull request `number` of repository `repo` in words: `PR #12`, or `be-a #12` where the mission names repositories. */
function pullWords(number: number, pulls: MissionPulls | undefined, repo: string): string {
  const pull = missionPull(number, pulls, repo);
  return pulls?.named && repo ? `${repo} ${pullLabel(pull)}` : pullName(pull);
}

/** What `pullRefs` reads of a node: the desktop's node, or the phone's as `phoneLineNode` reads it. */
type PulledNode = { key?: string; repos?: readonly ({ key: string } | string)[]; pr?: number | null; pr_reference?: ChangeRequestRef | null; prs?: readonly MissionNodePr[]; base_pr?: number | null; base_reference?: ChangeRequestRef | null; external?: MissionWaitTarget | null; wait_target?: MissionWaitTarget | null; outside?: MissionOutside | null; attention?: { pr?: number | null; repo?: string | null; reference?: ChangeRequestRef | null } | null };

/**
 * Where one of a mission's pull requests opens, the one rule every screen that presses one shares (review S2, B-27): by
 * its own address, else its reference's, in its repository's project row, so two repositories' `#12` open two cards; with
 * no address, by its number only in its own repository's project row (an older core's numbers are the home's), and
 * nowhere for a repository no project row holds: never another repository's `#12` in its place.
 */
export function missionPullCard(mission: Pick<Mission, "repos" | "workspace_id">, node: { repos?: readonly ({ key: string } | string)[] }, pr: Omit<BriefPull, "state">): { url: { workspace_id: string | null; url: string; number: number; reference: ChangeRequestRef | null } } | { number: { workspace_id: string; number: number } } | null {
  const repo = pr.repo ?? nodeRepo(node);
  const workspace = repoWorkspace(mission, repo);
  const url = pr.url ?? pr.reference?.url ?? null;
  if (url) return { url: { workspace_id: workspace, url, number: pr.number, reference: pr.reference ?? null } };
  return workspace ? { number: { workspace_id: workspace, number: pr.number } } : null;
}

/** Pull request `number` of a mission's repository `repo`, named by the reference a node carries for it (`!12` on gitlab.com). */
export function missionPull(number: number, pulls: MissionPulls | undefined, repo = ""): { number: number; reference: ChangeRequestRef | null } {
  return { number, reference: pulls?.refs.get(pullKey(repo, number)) ?? null };
}

/** The repository of the pull request an event names: its own, else its node's first. */
function eventRepo(event: Pick<MissionEvent, "node" | "repo">, pulls: MissionPulls | undefined): string {
  return event.repo ?? (event.node != null ? pulls?.repos.get(event.node) : undefined) ?? "";
}

/** A pull request in words: `PR #n`, or `PR` when the record names none. */
function prWords(pr: number | null, t: TFunction<"translation">, pulls?: MissionPulls, repo = ""): string {
  return pr != null ? t("mission.attention.pr", { pull: pullWords(pr, pulls, repo) }) : t("mission.attention.prNone");
}

/** Every reason this build has a sentence for (`mission.attention.reason.*`), which the compiler holds complete. */
const REASON_WORDS: Record<MissionAttentionReason | MissionHeldCellReason | OlderHeldCellReason, true> = {
  ...ATTENTION_REASONS, warning_review_fails: true, warning_stopped: true, ci_cancelled: true, changes_requested: true, outside_failed: true,
};

/** Why a node waits on someone to look, in one line (PRD mission-node-simple B2): its hover, its panel and its 내 차례 item say the same. `repo` is the key of the repository `pr` is in. */
export function attentionReasonText(reason: MissionAttentionReason | MissionHeldCellReason | OlderHeldCellReason, pr: number | null, t: TFunction<"translation">, unmet = 0, pulls?: MissionPulls, repo = ""): string {
  // A reason a newer core added, which this build has no words for: someone has to look, and the rest of the screen draws.
  if (!Object.hasOwn(REASON_WORDS, reason)) return t("mission.attention");
  // A refused close says how many finished nodes have a line empty when the core counted them.
  if (reason === "close_refused" && unmet > 0) return t("mission.attention.reason.close_refused_unmet", { count: unmet });
  return t(`mission.attention.reason.${reason}`, { pr: prWords(pr, t, pulls, repo) });
}

/**
 * What a node waits on someone to look at, while that can still be acted on:
 * none for a dropped node or in a cancelled mission, whose work stays as it
 * was left.
 */
export function openAttention<A extends BriefAttention>(mission: Pick<Mission, "status">, node: Pick<MissionNode, "status"> & { attention: A | null }): A | null {
  return mission.status === "cancelled" || node.status === "dropped" ? null : node.attention;
}

/**
 * A mission waiting on the operator that no Needs You row carries (PRD
 * mission-node-simple D-19, B14): no Conductor holds it and no worker of the
 * node stands, so the mission itself is the item, its oldest such node first
 * and `more` for the rest.
 */
/**
 * A mission that is its own 내 차례 row (mission-126 A1): the ask it leads with, the first asked (`lead`), how many more it asks and
 * the next of them (`next`, named after `외 N건`), and since when the first was asked. Everything the mission asks is on this one row;
 * the Conductor's own row says none of it.
 */
export type MissionAsk = MissionAskOf<Mission>;
/** `MissionAsk` of any mission the shared rules read, such as another machine's as its phones receive it. */
export type MissionAskOf<M extends MissionBrief> = { mission: M; since_unix_ms: number; more: number; lead: TurnItem<M["nodes"][number]>; next: TurnItem<M["nodes"][number]> | null };

/** The last still-open held PR and the other open PRs, from the core's
 * merge reading. Older cores omit `prs` and keep their previous PR display. */
export function mergePull(node: Pick<MissionNodeBrief, "merge" | "pr" | "pr_state" | "pr_reference"> & { prs?: readonly MissionNodePr[]; repos?: readonly ({ key: string } | string)[] }): { number: number | null; repo: string; state: PrState | null; reference: ChangeRequestRef | null; more: number } {
  // The pull requests with their repositories are the authority; the numbers alone are an older core's (PRD mission-multi-repo D-7).
  const home = nodeRepo(node);
  const open = node.merge?.pulls ?? node.merge?.prs?.map((number) => ({ repo: home, number }));
  const last = open === undefined ? (node.pr == null ? null : { repo: home, number: node.pr }) : (open.at(-1) ?? null);
  const number = last?.number ?? null;
  const repo = last?.repo ?? home;
  const current = number === node.pr && repo === home;
  const held = node.prs?.find((pr) => pr.number === number && (pr.repo ?? home) === repo);
  const state = current ? node.pr_state : (held?.state ?? null);
  const reference = (current ? node.pr_reference : null) ?? held?.reference ?? null;
  return { number, repo, state, reference, more: Math.max(0, (open?.length ?? 1) - 1) };
}

/** When a mission began to ask, which its own Needs You row stands by: its first ask's time, else its start. */
export function missionAskSince(mission: Pick<MissionBrief, "asks" | "created_at_unix_ms">): number {
  return mission.asks?.[0]?.since_unix_ms ?? mission.created_at_unix_ms;
}

/** The missions `ids` names as their own Needs You rows, in its order, each as `MissionAsk` reads the core's asks of it. */
export function missionAsks<M extends MissionBrief>(missions: readonly M[], ids: readonly string[]): MissionAskOf<M>[] {
  const byId = new Map(missions.map((mission) => [mission.id, mission]));
  return ids.flatMap((id): MissionAskOf<M>[] => {
    const mission = byId.get(id);
    const asks = mission?.asks;
    if (!mission || !asks) return [];
    const items = askItems(mission, asks);
    const [lead, next] = items;
    if (!lead) return [];
    return [{ mission, since_unix_ms: missionAskSince(mission), more: items.length - 1, lead, next: next ?? null }];
  });
}

/** The asks of the missions of project `projectId` (a workspace id), or every ask when no project is chosen. */
export function projectAsks(asks: readonly MissionAsk[], projectId: string | null): MissionAsk[] {
  return projectId === null ? [...asks] : asks.filter((ask) => ask.mission.workspace_id === projectId);
}

/** A node's `!` with who looks and why: `! 나 · <reason>`, as the card's hover and accessible name say it. */
export function attentionWords(node: MissionNode, t: TFunction<"translation">, pulls: MissionPulls = pullRefs([node])): { who: string; why: string } | null {
  const attention = node.attention;
  if (!attention) return null;
  return { who: t(`mission.attention.to.${attention.to}`), why: attentionReasonText(attention.reason, attention.pr, t, attention.unmet_nodes, pulls, attention.repo ?? nodeRepo(node)) };
}

/**
 * What a node waits on that its Conductor set, as the core decides it
 * (`Mission::wait_of`): its own hold or the mission's delay, the card's grey
 * pause line `기다리는 중 · <why> · <time>`. None while nothing holds it; the
 * core lifts an expired wait within a minute.
 */
export function nodeWait(node: MissionNode): MissionNodeWait | null {
  return node.wait ?? null;
}

/** How many of a mission's nodes its Conductor holds back on their own now (the list's `보류 N`); a mission's delay is its pill's to say. */
export function heldNodes(mission: Mission): number {
  return mission.nodes.filter((node) => node.wait != null && !node.wait.mission).length;
}

/**
 * A node's warnings as its card says them (hide-private issue 552): the
 * short word the card shows, the first warning's with `+n` for the rest,
 * and each warning in full for its hover and accessible name, said as told
 * to the Conductor once its letter was queued and as the Conductor's turn to
 * be told before. Null with no
 * warning, and for a dropped node or a cancelled mission, which warn of
 * nothing.
 */
export function warningWords(mission: Mission, node: MissionNode, t: TFunction<"translation">): { short: string; full: string[] } | null {
  // An older core's review warning carries no rounds (a connected device of an earlier build): it says nothing rather than `0/0`.
  const rounds = node.review_rounds;
  const warnings = mission.status === "cancelled" || node.status === "dropped" ? [] : (node.warnings ?? []).filter((warning) => warning.kind !== "review_fails" || rounds != null);
  const first = warnings[0];
  if (!first) return null;
  const minutes = (warning: MissionNodeWarning) => String(Math.floor((warning.since_unix_ms - warning.from_unix_ms) / 60_000));
  const words = (warning: MissionNodeWarning, form: "short" | "full") => {
    switch (warning.kind) {
      case "review_fails":
        return t(`mission.warning.review_fails.${form}`, { rounds: rounds!.rounds, limit: rounds!.limit });
      case "stopped":
        return form === "short" ? t("mission.warning.stopped.short") : t("mission.warning.stopped.full", { minutes: minutes(warning), why: stopCauseWords(warning.cause, t, true) });
    }
  };
  const more = warnings.length - 1;
  return {
    short: more > 0 ? `${words(first, "short")} +${more}` : words(first, "short"),
    full: warnings.map((warning) => t(warning.told_unix_ms != null ? "mission.warning" : "mission.warning.untold", { what: words(warning, "full") })),
  };
}

/**
 * What Hide last did to a node and why (B3): `끝 처리함 · 머지 + 기준 3/3`,
 * `깨움 · PR #12 CI 실패`, `PR #13 붙임`. The card's mark
 * says it on hover and the panel reads it; null when Hide did nothing.
 */
export function hideWords(mission: Mission, node: MissionNode, t: TFunction<"translation">): string | null {
  const mark = node.hide;
  if (!mark) return null;
  const pulls = pullRefs(mission.nodes);
  const repo = nodeRepo(node);
  const what = hideAction(mark.action, mark.pr ?? null, t, pulls, repo);
  if (mark.action === "woke") return mark.why ? `${what} · ${prWords(mark.pr ?? null, t, pulls, repo)} ${t(`mission.fix.${mark.why}`)}` : what;
  if (mark.action !== "done") return what;
  const tally = criteriaTally(mission, node);
  const prs = node.prs.length > 0 ? t(node.prs.every((pr) => pr.state === "merged") ? "mission.hide.because.merged" : "mission.hide.because.ready") : null;
  const lines = tally ? t("mission.criteria.count", { passed: String(tally.passed + tally.skipped), total: String(tally.total) }) : null;
  const why = [prs, lines].filter(Boolean).join(" + ");
  return why ? `${what} · ${why}` : what;
}

/**
 * Whether the Conductor's line is behind the node's facts (B4): Hide acted
 * on the node or raised it after the line was last written, as the node's
 * events date them, or the line was written before the events kept. The
 * panel dims such a line rather than repeat it as the node's state.
 */
export function lineOutrun(node: MissionNode, events: readonly MissionEvent[] | null): boolean {
  if (!node.line) return false;
  const facts = Math.max(node.hide?.at_unix_ms ?? 0, node.attention?.since_unix_ms ?? 0, node.status === "done" && node.finished_at_unix_ms != null ? node.finished_at_unix_ms : 0);
  if (facts === 0) return false;
  const written = events?.filter((event) => event.node === node.key && event.line === node.line).at(-1)?.at_unix_ms ?? null;
  return written === null || facts > written;
}

/**
 * The pull request a raise is about, for the words beside its choices: the
 * raise's own, else the node's current one or the outside one it follows,
 * with its state as the project's list reads it, else as the node keeps it.
 */
export function attentionPr(node: MissionNode, attention: MissionAttention, pulls: readonly PullRequest[] | null | undefined): { number: number; repo: string; state: PrState | null; reference: ChangeRequestRef | null } | null {
  const number = attention.pr ?? node.pr ?? (node.external && "pr" in node.external ? node.external.pr : null);
  if (number == null) return null;
  const pull = pulls?.find((row) => row.number === number) ?? null;
  const repo = attentionRepo(node, attention);
  return { number, repo, state: pull?.state ?? (number === node.pr ? (node.pr_state ?? null) : null), reference: pull?.reference ?? missionPull(number, pullRefs([node]), repo).reference };
}

/** The repository of the pull request a raise is about (`attentionPr`): its own when it names one, else its node's; read once for the project its pull request list is asked of, its reference and its mark. */
export function attentionRepo(node: Pick<MissionNode, "repos">, attention: Pick<MissionAttention, "pr" | "repo">): string {
  return attention.pr != null ? (attention.repo ?? nodeRepo(node)) : nodeRepo(node);
}

/** Whether the operator can set a done or dropped node to work again (B16): not in a cancelled mission, which does not reopen. */
export function nodeResumable(mission: Mission, node: MissionNode): boolean {
  return mission.status !== "cancelled" && (node.status === "done" || node.status === "dropped") && node.kind !== "wait";
}

/**
 * The missions whose first plan landed between two snapshots this page
 * received (PRD mission-pane-chip D-06, B12-B14): one that went from no
 * nodes to some, or first appeared with nodes. With no snapshot before, as
 * after a load or a reconnect, nothing landed.
 */
export function firstPlans(before: SnapshotRest | null | undefined, after: SnapshotRest | null | undefined): Mission[] {
  const previous = before?.missions;
  // A frame that left the missions alone keeps their section as it was.
  if (!previous || previous.failed || previous === after?.missions) return [];
  const known = new Map(previous.items.map((mission) => [mission.id, mission]));
  return (after?.missions?.items ?? []).filter((mission) => mission.nodes.length > 0 && (known.get(mission.id)?.nodes.length ?? 0) === 0);
}

/**
 * The agent a takeover starts (D-40, B44): the gone Conductor's own kind when
 * Hide can start it, else the start panel's remembered one, else the first
 * kind Hide starts.
 */
export function takeOverProvider(mission: Mission, remembered: AgentStartChoice | undefined): ProviderKind {
  const kinds: readonly string[] = startKinds();
  if (kinds.includes(mission.conductor.agent_kind)) return mission.conductor.agent_kind as ProviderKind;
  if (remembered?.kind && kinds.includes(remembered.kind)) return remembered.kind as ProviderKind;
  const first = PROVIDER_KINDS[0];
  if (!first) throw new Error("No agent kind Hide can start");
  return first;
}

/**
 * What 이어받기 resumes first (PRD mission-tool D-11, B14): the gone
 * Conductor's own conversation, when its agent can resume one; null when it
 * has none to resume, and 이어받기 starts a new agent instead (B15). A
 * Conductor still there that left a raise unanswered keeps its conversation
 * in its own pane, so a takeover of it starts a new agent (PRD
 * mission-node-simple B15).
 */
export function conductorResume(mission: Mission): { provider: ProviderKind; sessionId: string } | null {
  if (mission.conductor.present) return null;
  const session = mission.conductor.session;
  const provider = session ? resumeProvider(session.agent) : null;
  return session && provider ? { provider, sessionId: session.session_id } : null;
}

/**
 * The first prompt of a takeover: the guide and the command that make the new
 * pane the mission's Conductor. It names the mission by id only: the title can
 * come from an issue someone else wrote, and the new agent reads it with
 * `hide mission show` as the record's data rather than as its instructions.
 */
export function takeOverPrompt(mission: Mission): string {
  return `Read \`hide mission help\` and follow it as this mission's Conductor: take over mission ${mission.id}. Run \`hide mission take ${mission.id}\`, then \`hide mission show\` and \`hide inbox\`, read each worker's state, and go on from there.`;
}

/**
 * The Conductor row's state (PRD mission-tool B12, B13): `gone` for an open
 * mission no Conductor holds, the decision it waits on, else what its pane's
 * row shows (asleep, at work, resting), at work also under the mark of a
 * question it asked beside its work. `unknown` while the core holds the
 * Conductor but its row is not listed, so no state word is made up; null for
 * a closed mission with no Conductor row to bring forward.
 */
export type ConductorState = "working" | "deciding" | "resting" | "asleep" | "gone" | "unknown";

export function conductorState(mission: Mission, row: AgentRow | null): ConductorState | null {
  const open = missionOpen(mission);
  if (open && !mission.conductor.present) return "gone";
  if (!row) return open ? (missionDeciding(mission) ? "deciding" : "unknown") : null;
  if (missionDeciding(mission)) return "deciding";
  if (row.mark === "asleep") return "asleep";
  // A question it asked beside its work takes the mark, not the work.
  if (row.mark === "going" || row.activity === "working") return "working";
  return "resting";
}

/** The mission's own pull requests with the node that holds each, in order, a node's several in the order it got them (B18, B20): an outside node's pull request is not the mission's. */
export function missionPulls(mission: Mission): { node: MissionNode; pr: MissionNodePr }[] {
  return orderedNodes(mission).flatMap((node) => (node.kind !== "wait" && node.status !== "dropped" ? node.prs.map((pr) => ({ node, pr })) : []));
}

/**
 * A finished mission's result tiles (B20), each counted from the record and
 * null when the record holds nothing for it: merged pull requests of those
 * it made (none while no state was read), finish lines met of all of them
 * with the skipped ones, the agents bound to its work and its checks, and
 * its changes in main of those it planned.
 */
export type MissionResultCounts = {
  merged: { merged: number; total: number } | null;
  criteria: { passed: number; total: number; skipped: number } | null;
  agents: { workers: number; checkers: number } | null;
  landed: { landed: number; total: number } | null;
};

export function missionResultCounts(mission: Mission): MissionResultCounts {
  const kept = mission.nodes.filter((node) => node.status !== "dropped");
  const pulls = missionPulls(mission);
  const read = pulls.filter(({ pr }) => pr.state != null);
  const lines = mission.exempt ? [] : kept;
  const total = lines.reduce((sum, node) => sum + node.criteria.length, 0);
  const skipped = lines.reduce((sum, node) => sum + node.criteria_skipped, 0);
  const passed = lines.reduce((sum, node) => sum + node.criteria_met, 0) - skipped;
  const workers = kept.filter((node) => node.kind !== "wait" && node.agent_id != null).length;
  const checkers = kept.reduce((sum, node) => sum + missionCheckers(node).filter((checker) => checker.agent_id != null).length, 0);
  const changes = kept.filter((node) => node.kind === "change");
  return {
    merged: read.length > 0 ? { merged: read.filter(({ pr }) => pr.state === "merged").length, total: pulls.length } : null,
    criteria: total > 0 ? { passed, total, skipped } : null,
    agents: workers + checkers > 0 ? { workers, checkers } : null,
    landed: changes.length > 0 ? { landed: changes.filter(nodeLanded).length, total: changes.length } : null,
  };
}

/** A node's other agents checking it, review and verify lines in order (B17). */
export function missionCheckers(node: MissionNode): MissionChecker[] {
  return node.criteria.flatMap((line) => (line.kind === "review" || line.kind === "verify" ? (line.checkers ?? []) : []));
}

/**
 * The report's folded line (B21): its first line of words without Markdown
 * marks, the next one when the first only repeats the mission's title; null
 * for a report with no words.
 */
export function reportLine(plain: string, title: string): string | null {
  const lines = plain.split("\n").map((one) => one.trim()).filter(Boolean);
  const [first, second] = lines;
  if (first === undefined) return null;
  return first === title.trim() && second !== undefined ? second : first;
}

/** What the core says a planned node still waits for (`waiting_on`, B28): each node, with the finish line of it the node waits on when it waits on one. */
export function waitingFor(mission: Mission, node: MissionNode): { node: MissionNode; line: string | null }[] {
  if (node.waiting_on?.kind !== "nodes") return [];
  return node.waiting_on.keys.flatMap((key) => {
    const { node: wanted, line } = missionDependency(key);
    const found = mission.nodes.find((other) => other.key === wanted);
    return found ? [{ node: found, line }] : [];
  });
}

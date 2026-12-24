// The mission screen (PRD mission-screen D-06, B1, B3-B5, B10; PRD
// mission-tool B5-B7): which missions a device lists, the group each stands
// in, the project chips and the sidebar row's number. Every state is the
// core's mission record and whether a mission stands in 내 차례 is the core's
// notice list (`missionListed`), the list the sidebar's 내 차례 draws; what it
// asks is `turnItems`, the rule the map's `내 차례` draws, so the table, the
// number and the map never disagree.

import type { TFunction } from "i18next";
import type { MessageKey } from "./i18n/catalogs";
import { humanTurnText } from "./humanTurn";
import { attentionReasonText, awaitsOperator, type EscalationCause, haltLine, heldLettersText, liveNodes, mergePull, missionCounts, missionOpen, namesRepositories, nodeRepo, pullRefs, safetyNetLine, type TurnItem, turnItems, type WorkerEscalation, type WorkerHuman } from "./missions";
import type { Mission, MissionHeldLetters, MissionBrief, MissionNodeBrief, MissionSafetyNet, MissionStatus, RowMark, Workspace } from "./snapshot";
import { pullLabel } from "./codeHost";
import { repoName } from "./missionRepos";
import { missionListed, type Notices } from "./notices";

/** The list's groups, top down (B5); a group with no mission is not drawn. */
export const MISSION_GROUPS = ["turn", "running", "merge_wait", "closed"] as const;
export type MissionGroup = (typeof MISSION_GROUPS)[number];

/** How many closed missions the list shows before `모두 ›` (B7). */
export const CLOSED_SHOWN = 3;

/** The missions a device works on (D-06), every project of it. */
export function deviceMissions<M extends Pick<Mission, "device_id">>(missions: readonly M[], deviceId: string, home: (deviceId: string) => string): M[] {
  return missions.filter((mission) => home(mission.device_id) === deviceId);
}

/** A project chip (B3): the catalog project a mission belongs to, by its id, and the name it shows. */
export type MissionProject = { id: string; label: string };

/** The name a mission's project shows: the catalog's, else its path's last folder for a project the catalog does not hold. */
export function missionProjectLabel(mission: Pick<Mission, "workspace_id" | "project" | "bot_folder_name">, catalog: readonly Pick<Workspace, "id" | "label">[]): string {
  return mission.bot_folder_name ?? catalog.find((row) => row.id === mission.workspace_id)?.label ?? mission.project.split(/[\\/]/).filter(Boolean).at(-1) ?? mission.project;
}

/**
 * The chips over the table (B3): each project one of `missions` belongs to,
 * once, by name (`missionProjectLabel`), so a project the catalog does not
 * hold still has a chip that narrows to it.
 */
export function missionProjects(missions: readonly Pick<Mission, "workspace_id" | "project" | "bot_folder_name">[], catalog: readonly Pick<Workspace, "id" | "label">[]): MissionProject[] {
  const seen = new Map<string, MissionProject>();
  for (const mission of missions) {
    if (mission.bot_folder_name || seen.has(mission.workspace_id)) continue;
    seen.set(mission.workspace_id, { id: mission.workspace_id, label: missionProjectLabel(mission, catalog) });
  }
  return [...seen.values()].sort((a, b) => a.label.localeCompare(b.label));
}

/**
 * The missions the list shows in its order (B10, B11): the groups top down,
 * 끝남 cut to its newest three until `모두 ›`, so ↑ and ↓ walk what is drawn.
 */
export function listedMissions<M extends MissionBrief>(groups: readonly { group: MissionGroup; entries: MissionEntry<M>[] }[], closedAll: boolean): MissionEntry<M>[] {
  return groups.flatMap(({ group, entries }) => (group === "closed" && !closedAll ? entries.slice(0, CLOSED_SHOWN) : entries));
}

/**
 * One mission as the list draws it: its group, what waits on the operator
 * (`turn`, a decision they answered left out), and the item its row leads with
 * (`lead`): the first of `turn`, else an answered decision, in grey with
 * a delivery hint only for answers that have a delivery state (B3). The phone's
 * trimmed mission is one too (`MissionBrief`).
 */
export type MissionEntry<M extends MissionBrief = Mission> = { mission: M; group: MissionGroup; turn: TurnItem<M["nodes"][number]>[]; lead: TurnItem<M["nodes"][number]> | null };

/**
 * A mission's group (B5): a mission the core's notice list puts in 내 차례 (`notices`) stands there, a finished one
 * that still asks too, so the group's count is the sidebar row's number (B1); one the operator put away does not, and
 * its row leads with no ask; else a plan or a running mission is 진행 중, a merge wait with nothing for the operator is
 * 머지 기다림, and a finished or cancelled one is 끝남. A decision the operator answered is no longer theirs, so it puts
 * no mission there and its row says it was answered. The phone's Missions list passes its computer's list as its `notices` frame
 * carries it (mission-135 phone).
 */
export function missionEntry<M extends MissionBrief>(mission: M, escalationOf: (node: M["nodes"][number]) => WorkerEscalation | null, notices: Pick<Notices, "items">): MissionEntry<M> {
  const items = turnItems(mission, escalationOf);
  if (missionListed(notices, mission.id)) {
    const turn = items.filter(awaitsOperator);
    return { mission, group: "turn", turn, lead: turn[0] ?? items[0] ?? null };
  }
  const lead = items.find((item) => !awaitsOperator(item)) ?? null;
  if (!missionOpen(mission)) return { mission, group: "closed", turn: [], lead };
  return { mission, group: mission.status === "merge_wait" ? "merge_wait" : "running", turn: [], lead };
}

/**
 * The list in its groups (B5-B7): open missions newest first in each group,
 * closed ones by when they closed, newest first. Groups with none are absent.
 */
export function groupMissions<M extends MissionBrief>(entries: readonly MissionEntry<M>[]): { group: MissionGroup; entries: MissionEntry<M>[] }[] {
  const closedAt = (mission: MissionBrief) => mission.closed_at_unix_ms ?? mission.created_at_unix_ms;
  return MISSION_GROUPS.flatMap((group) => {
    const rows = entries.filter((entry) => entry.group === group);
    if (rows.length === 0) return [];
    const sorted = [...rows].sort((a, b) => (group === "closed" ? closedAt(b.mission) - closedAt(a.mission) : b.mission.created_at_unix_ms - a.mission.created_at_unix_ms));
    return [{ group, entries: sorted }];
  });
}

/**
 * The state pill's word (B6): what the operator does on a turn (`답하기`, `머지하기`), else the mission's own state.
 * A takeover turn says `이어받기`; the table's row draws that as a button beside its line and leaves the pill out, the phone, which has no button, draws it as the pill.
 */
export function missionPillKey(mission: Pick<Mission, "status">, turn: Pick<TurnItem<MissionNodeBrief>, "kind"> & { git?: boolean; letters?: MissionHeldLetters; answered?: boolean } | null): MessageKey {
  if (!turn) return STATE_PILL[mission.status];
  if (turn.kind === "letters" && turn.letters?.count === 0) return "missionScreen.pill.notices";
  return turn.kind === "landing" && turn.git ? "missionScreen.pill.join" : TURN_PILL[turn.kind];
}

/**
 * A row's status mark (operator decision 2026-12-04, list-tidy option 가), the
 * sidebar's marks reused: the operator's turn, a working mission's breathing
 * grey dot, and a still grey dot for one that waits on someone else (an answer
 * on its way, a merge wait, no node at work); none for a closed one, which
 * draws its ✓ or ✕.
 */
export function rowMark<M extends MissionBrief>(entry: Pick<MissionEntry<M>, "mission" | "group">): Extract<RowMark, "turn" | "going" | "waiting"> | null {
  switch (entry.group) {
    case "turn":
      return "turn";
    case "closed":
      return null;
    case "merge_wait":
      return "waiting";
    case "running":
      if (entry.mission.halt) return entry.mission.halt.stage.at === "planning" && entry.mission.halt.stage.waits_on === "conductor" ? "going" : "waiting";
      return entry.mission.status === "planning" || liveNodes(entry.mission).length > 0 ? "going" : "waiting";
  }
}

/** The action a row offers at the end of its line, worded as the pill was: only for an item that waits on the operator. */
export function rowActionKey(mission: Pick<Mission, "status">, lead: TurnItem<MissionNodeBrief> | null): MessageKey | null {
  return lead && awaitsOperator(lead) ? missionPillKey(mission, lead) : null;
}

const TURN_PILL: Record<TurnItem["kind"], MessageKey> = {
  decision: "missionScreen.pill.answer",
  takeover: "mission.takeOver",
  safety_net: "missionScreen.pill.attention",
  letters: "missionScreen.pill.letters",
  attention: "missionScreen.pill.attention",
  worker_blocked: "missionScreen.pill.blocked",
  human_turn: "missionScreen.pill.attention",
  landing: "missionScreen.pill.merge",
};

/** A mission state's pill word, the same on the map's head and in both lists. */
export const STATE_PILL: Record<MissionStatus, MessageKey> = {
  planning: "mission.pill.planning",
  running: "mission.pill.running",
  merge_wait: "mission.pill.mergeWait",
  done: "mission.pill.done",
  cancelled: "mission.pill.cancelled",
};

/**
 * The row's one line (B6): what waits on the operator, else a decision they
 * answered (`답함` or `답 보냄 · 전달 대기`), else the node
 * at work, else the plan being made. The desktop's mission screen and the
 * phone's list word and draw the same decision, so a mission never reads one
 * way on one screen and another on the other.
 */
export type RowLine<N extends MissionNodeBrief = MissionNodeBrief> =
  | { kind: "decision"; text: string }
  | { kind: "answered" }
  | { kind: "sent" }
  | { kind: "takeover"; left: number }
  | { kind: "safety_net"; net: MissionSafetyNet }
  | { kind: "letters"; letters: MissionHeldLetters }
  | { kind: "worker_blocked"; node: N; cause: EscalationCause; line: string | null }
  | { kind: "human_turn"; node: N; human: WorkerHuman }
  | { kind: "attention"; node: N; attention: NonNullable<N["attention"]>; named: boolean }
  /** `repos`: the repository name before each node's pull request, null while the mission names no repositories (PRD mission-multi-repo D-18). */
  | { kind: "landing"; nodes: N[]; join: boolean; repos: (string | null)[] }
  | { kind: "planning" }
  /** The operator stopped it: who stopped it, or what its agents wait on once it goes on with words (`haltLine`). */
  | { kind: "halted"; line: MessageKey }
  | { kind: "now"; first: N; others: number };

export function rowLine<M extends MissionBrief>(mission: M, turn: TurnItem<M["nodes"][number]> | null): RowLine<M["nodes"][number]> | null {
  if (turn) {
    switch (turn.kind) {
      case "decision":
        if (!turn.answered) return { kind: "decision", text: mission.decision ?? "" };
        return mission.answer?.state ? { kind: "sent" } : { kind: "answered" };
      case "takeover": {
        // With raises held, the line names them; else what is left for the one who takes it.
        if (turn.net) return { kind: "safety_net", net: turn.net };
        const { done, total } = missionCounts(mission);
        return { kind: "takeover", left: total - done };
      }
      case "safety_net":
        return { kind: "safety_net", net: turn.net };
      case "letters":
        return { kind: "letters", letters: turn.letters };
      case "worker_blocked":
        return { kind: "worker_blocked", node: turn.node, cause: turn.cause, line: turn.line };
      case "human_turn":
        return { kind: "human_turn", node: turn.node, human: turn.human };
      case "attention":
        return { kind: "attention", node: turn.node, attention: turn.attention, named: namesRepositories(mission.nodes) };
      case "landing":
        return { kind: "landing", nodes: turn.nodes, join: turn.git, repos: turn.nodes.map((node) => repoName(mission as Parameters<typeof repoName>[0], turn.git ? nodeRepo(node) : mergePull(node).repo)) };
    }
  }
  const stopped = haltLine(mission);
  if (stopped) return { kind: "halted", line: stopped };
  if (mission.status === "planning" && mission.nodes.length === 0) return { kind: "planning" };
  const live = liveNodes(mission);
  const [first] = live;
  return first ? { kind: "now", first, others: live.length - 1 } : null;
}

/**
 * The row's one line in words (B6; PRD mobile-companion-ui B31), the same
 * plain words on both lists, with no mark inside it (operator decision
 * 2026-12-04, list-tidy option 가).
 */
export function rowLineText<N extends MissionNodeBrief>(line: RowLine<N>, t: TFunction<"translation">): string {
  switch (line.kind) {
    case "decision":
      return line.text;
    case "answered":
      return t("missionScreen.answered");
    case "sent":
      return t("missionScreen.sent");
    // The row has no pill, so the line says no Conductor holds it, then what is left for the one who takes it.
    case "takeover":
      return `${t("mission.noConductor")} · ${line.left > 0 ? t("missionScreen.takeoverLeft", { count: line.left }) : t("missionScreen.takeoverReport")}`;
    case "safety_net":
      return safetyNetLine(line.net, t);
    case "letters":
      return heldLettersText(line.letters, t);
    case "worker_blocked":
      return `${line.node.title} · ${line.line ?? t(`mission.turn.cause.${line.cause}`)}`;
    case "human_turn":
      return `${line.node.title} · ${humanTurnText(t, line.human)}`;
    case "attention": {
      // A reached gate names what to look at after its node (PRD mission-human-gate D-23).
      const look = line.attention.reason === "human_gate" ? line.node.gate?.look : undefined;
      return `${look ? `${line.node.title} · ${look}` : line.node.title} · ${attentionReasonText(line.attention.reason, line.attention.pr, t, line.attention.unmet_nodes, pullRefs([line.node], line.named), line.attention.repo ?? "")}`;
    }
    case "landing":
      return `${t(line.join ? "mission.turn.join" : "mission.turn.mergeDue")} · ${line.nodes.map((node, at) => {
        const pr = line.join ? { number: node.pr, reference: node.pr_reference, more: 0 } : mergePull(node);
        if (pr.number == null) return node.title;
        const label = [line.repos[at], pullLabel({ number: pr.number, reference: pr.reference }, node.pr_reference?.repository.host)].filter(Boolean).join(" ");
        return pr.more > 0 ? `${label} +${pr.more}` : label;
      }).join(" → ")}`;
    case "planning":
      return t("mission.planning");
    case "halted":
      return t(line.line);
    case "now":
      return t("missionScreen.now", { title: line.others > 0 ? t("mission.line.others", { title: line.first.title, count: line.others }) : line.first.title });
  }
}

/** A mission's 내 차례 row in words (mission-126 A1): what it asks first, as the Missions list's row says it. */
export function missionAskText<M extends MissionBrief>(ask: { mission: M; lead: TurnItem<M["nodes"][number]> }, t: TFunction<"translation">): string {
  const line = rowLine(ask.mission, ask.lead);
  return line ? rowLineText(line, t) : "";
}

/** What follows it on the row: `외 N건 (<the next ask>)`, the rest counted with the next named; null when it asks one thing. */
export function missionAskMore<M extends MissionBrief>(ask: { mission: M; more: number; next: TurnItem<M["nodes"][number]> | null }, t: TFunction<"translation">): string | null {
  if (ask.more <= 0 || !ask.next) return null;
  return t("mission.askMore", { count: ask.more, next: missionAskText({ mission: ask.mission, lead: ask.next }, t) });
}

/**
 * A Missions list row's one line in 내 차례: its lead in the list's words, then the rest it asks counted with the next named, as the
 * sidebar's row says it (mission-126 A1); any other row says its lead alone. Null when the lead has no line.
 */
export function entryLineText<M extends MissionBrief>(entry: MissionEntry<M>, t: TFunction<"translation">): string | null {
  const line = rowLine(entry.mission, entry.lead);
  if (!line) return null;
  const more = entry.group === "turn" ? missionAskMore({ mission: entry.mission, more: entry.turn.length - 1, next: entry.turn[1] ?? null }, t) : null;
  return [rowLineText(line, t), more].filter(Boolean).join(" · ");
}

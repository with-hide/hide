// What the phone's mission screens read of the record (PRD mobile-companion-ui
// B28, B31-B36): the groups are the desktop Mission tool's own rules
// (`missionList.ts`) run over the missions hided sent and the computer's
// notice list, which says which stand in 내 차례 (mission-135), and a mission
// page's steps read the desktop's own rules of a node (`stepState`), so a
// mission reads the same on both screens. Pure, so every rule is tested
// without a socket.

import type { TFunction } from "i18next";
import { useMemo } from "react";
import { missionEntry, type MissionEntry } from "../missionList";
import {
  nodeRepo,
  attentionReasonText, cardGate, type CellTone, checkerState, checkerWords, decisionAnswered, dependencyNodes, escalationWhy, failedVerdict, holdReason, missionCounts, missionOpen, nodeLook, nodePace, nodeTone, openAttention, pullRefs, workerAsleep, type MissionPulls,
  type NodeLook, type NodePace, type WorkerEscalation,
} from "../missions";
import { branchLine, type BranchLine, type LineNode } from "../missionLine";
import { flowOrder } from "./missionFlow";
import { nodeRepoName, repoDestination, sameRepoNodes } from "../missionRepos";
import type { Notices } from "../notices";
import type { AgentKey, PhoneMission, PhoneMissionNode, PhonePr } from "./protocol";
import { usePhone } from "./store";

/** No list yet: nothing stands in 내 차례 until the computer's `notices` frame says so. */
const NO_NOTICES: Pick<Notices, "items"> = { items: [] };

/**
 * Each mission with its group and what waits on the operator, as the computer's notice list (`notices`) stands it; the worker's
 * escalation is the one hided read from its row.
 */
export function missionEntries(missions: readonly PhoneMission[], notices: Pick<Notices, "items"> | null): MissionEntry<PhoneMission>[] {
  return missions.map((mission) => missionEntry(mission, workerOf, notices ?? NO_NOTICES));
}

/** The entries of the current record; null until the Mac has sent it. */
export function useMissionEntries(): MissionEntry<PhoneMission>[] | null {
  const missions = usePhone((s) => s.missions);
  const notices = usePhone((s) => s.notices);
  return useMemo(() => (missions ? missionEntries(missions, notices) : null), [missions, notices]);
}

/** The escalation hided read from a step's worker row and sent with the node. */
export function workerOf(node: PhoneMissionNode): WorkerEscalation | null {
  return node.escalation;
}

/**
 * A step as its line reads it (`branchLine`, `resultLine`, PRD
 * mission-destination D-52, B59): the flat fields the Mac sends the phone put
 * back in the desktop node's shape, so both screens run one computation. The
 * frame carries no branch, so the line names none, and a finished general
 * step's result line or verdict only from a Mac that sends them. A
 * field a Mac before destinations does not send stays absent and the line
 * names nothing for it (B60); an outside step from such a Mac still names the
 * pull request it watches, the one the frame carries as its own. The pull
 * request a stacked step goes into takes its state from the step whose current
 * pull request it is; the frame carries no older ones, so another stays grey
 * (D-57).
 */
export function phoneLineNode(node: PhoneMissionNode, nodes: readonly Pick<PhoneMissionNode, "pr" | "pr_state" | "repos">[] = []): LineNode {
  const external = node.external_pr != null ? { pr: node.external_pr }
    : node.external_branch != null ? { branch: node.external_branch }
      : node.kind === "wait" && node.pr != null ? { pr: node.pr } : null;
  const outside = node.external_base != null || node.external_state != null || node.external_reference != null ? { base: node.external_base, state: node.external_state, reference: node.external_reference } : null;
  // The step it is stacked on, in its own repository: two repositories' #12 are two pull requests.
  const base = node.base_pr == null ? null : nodes.find((one) => one.pr === node.base_pr && nodeRepo(one) === nodeRepo(node));
  const wait_target = node.wait_memory != null ? { memory: node.wait_memory } : node.wait_run != null ? { run: node.wait_run } : node.wait_target;
  return { ...node, wait_target, external, outside, pr_base: node.pr_base ?? null, pr_more: node.pr_more ?? 0, base_state: base?.pr_state ?? null };
}

/**
 * A step's line as its card and its list row read it: the step put in the desktop node's shape (`phoneLineNode`), the pull
 * request it is stacked on found among the steps of its own repository, and its branch line to its repository's destination,
 * led by the repository's name once the mission works in several (PRD mission-multi-repo D-18). A Mac that sends no
 * other repository's destination names none for it, so that line stops before `→` (B60).
 */
export function usePhoneBranchLine(mission: PhoneMission, node: PhoneMissionNode): { line: LineNode; branch: BranchLine | null; repo: string | null } {
  return useMemo(() => {
    const line = phoneLineNode(node, sameRepoNodes(mission.nodes, node));
    const repo = nodeRepoName(mission, node);
    return { line, branch: branchLine(line, repoDestination(mission, nodeRepo(node)), repo), repo };
  }, [mission, node]);
}

/** The references a phone mission's steps carry, by repository and number, so a reason names a gitlab.com merge request `!12`. */
export function phonePulls(mission: PhoneMission): MissionPulls {
  return pullRefs(phoneSteps(mission));
}

/** A phone mission's steps as the desktop's rules read them (`phoneLineNode`). */
export function phoneSteps(mission: PhoneMission): LineNode[] {
  return mission.nodes.map((node) => phoneLineNode(node));
}

/** The progress words and counts of the head: `n / m` of the steps in the plan. */
export function progress(mission: PhoneMission): { done: number; total: number } {
  const { done, total } = missionCounts(mission);
  return { done, total };
}

/** What an agent's detail links to: an open mission it conducts (no step) or works a step of, with whether its 내 차례 waits, and each listed pull request that names it. */
export type AgentLinks = { missions: { mission: PhoneMission; node: PhoneMissionNode | null; turn: boolean }[]; prs: PhonePr[] };

const sameAgent = (a: AgentKey | null, b: AgentKey) => a !== null && a.device_id === b.device_id && a.pane_id === b.pane_id;

/**
 * The links of one agent, by its exact row only (the Conductor's or a step worker's row, a pull request's named agents): a mission
 * or a pull request that merely shares its checkout is not one. A finished mission links nothing; a pull request links while the
 * PR tab lists it.
 */
export function agentLinks(key: AgentKey, missions: readonly PhoneMission[] | null, prs: readonly PhonePr[] | null, notices: Pick<Notices, "items"> | null): AgentLinks {
  const linked: AgentLinks["missions"] = [];
  for (const mission of missions ?? []) {
    if (!missionOpen(mission)) continue;
    const node = sameAgent(mission.conductor.agent, key) ? null : mission.nodes.find((each) => sameAgent(each.agent, key));
    if (node === undefined) continue;
    linked.push({ mission, node, turn: missionEntry(mission, workerOf, notices ?? NO_NOTICES).turn.length > 0 });
  }
  return { missions: linked, prs: (prs ?? []).filter((pr) => pr.agents.some((agent) => sameAgent(agent, key))) };
}

/** The steps as the phone stands them, each with the ones it waits on. */
export function flowSteps(nodes: readonly PhoneMissionNode[]) {
  return flowOrder(nodes.map((node) => ({ key: node.key, node, after: dependencyNodes(node), done: node.status === "done" || node.status === "dropped" })));
}

/** A mission's bar, on its row of the list and at its page's head: a cell per step in the steps' own order, the operator's turn in its colour as the step's dot. */
export function phoneCells(mission: PhoneMission, t: TFunction<"translation">): CellTone[] {
  return flowSteps(mission.nodes).flatMap(({ node }): CellTone[] => {
    const tone = stepState(mission, node, t).tone === "turn" ? "hold" : nodeTone(mission, node);
    return tone === "dropped" ? [] : [tone];
  });
}

/** Where a step stands as the phone says it, read once for its row and the lines beside it (`MissionSteps.tsx`). */
export type StepState = {
  look: NodeLook;
  pace: NodePace | null;
  gate: ReturnType<typeof cardGate<NonNullable<PhoneMissionNode["gate"]>>>;
  /** The step waits on the operator for something beyond its merge: a gate reached, a raised reason, a decision not answered yet or the worker's turn. */
  turn: boolean;
  /** The core says merging it is the operator's now (D-53); the row counts it as the operator's turn. */
  mergeDue: boolean;
  /** Stopped, in its words, without the cause or the time, which stay on the Mac (operator decision 2026-11-13). */
  stopped: string | null;
  /** A worker Hide put to sleep, said asleep and never a wait on it (letters-missions-simplify B23). */
  asleep: string | null;
  /** Why it waits on someone, in the desktop's words; a decision's reason is the question's card's to say. */
  why: string | null;
  /** The step's state word: stopped, else its look. */
  word: string;
  /** Its worker is at work now, so its time since it went to work means something. */
  working: boolean;
  /** The reviewer or verifier at work on it now, in its words, while the step is neither stopped nor asleep. */
  checking: string | null;
  /** What the step's dot and the lines that leave it say, by their colour. */
  tone: StepTone;
};

/** Where a step stands as its dot draws it: the operator's turn first, then a failure, done, worked now, and all that is still. */
export type StepTone = "turn" | "failed" | "done" | "working" | "still";

export function stepState(mission: PhoneMission, node: PhoneMissionNode, t: TFunction<"translation">): StepState {
  const look = nodeLook(mission, node);
  const pace = nodePace(mission, node);
  const reason = holdReason(mission, node, workerOf);
  const attention = openAttention(mission, node);
  const gate = cardGate(node.gate);
  const stopped = pace === "stopped" ? (node.work?.state === "no_worker" ? t("mission.work.stopped", { why: t("mission.work.stop.noWorker") }) : t("mission.work.stoppedPlain")) : null;
  const asleep = pace === "waiting" && (node.work?.state === "asleep" || workerAsleep(node)) ? t("mission.worker.asleep") : null;
  const why = reason?.kind === "attention"
    ? `${reason.attention.to === "conductor" ? `${t("mission.attention.to.conductor")} · ` : ""}${attentionReasonText(reason.attention.reason, reason.attention.pr, t, 0, phonePulls(mission), reason.attention.repo ?? "")}`
    : reason?.kind === "worker" ? escalationWhy(reason.escalation, t) : null;
  const turn = gate?.state === "open" || attention?.to === "operator" || (reason?.kind === "decision" && !decisionAnswered(mission)) || reason?.kind === "worker";
  const mergeDue = node.merge?.state === "due";
  const working = look === "working" && pace === "working";
  const checker = look === "working" && !stopped && !asleep ? (node.checkers ?? []).find((one) => checkerState(one.state, one.bound === true) === "running") : undefined;
  return {
    look, pace, gate, turn, mergeDue, stopped, asleep, why, working,
    word: stopped ?? t(`mission.look.${look}`),
    checking: checker ? checkerWords(checker.kind, "running", t) : null,
    tone: turn || mergeDue ? "turn" : failedVerdict(node) || (look === "external" && node.wait_outcome) ? "failed" : look === "done" ? "done" : working ? "working" : "still",
  };
}


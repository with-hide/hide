// What a Hide Bot thread shows of the missions its sessions conduct
// (with-hide/hide issue 3802): everything one of them asks of the operator, above
// the thread's box, answered there as the operator's own answer through the
// mission's own paths (`answerView` and `actions.answerMission` for its
// decision, the map's 내 차례 rows for the rest), never through the bot; the
// answer, a line of the thread's own conversation the core writes where it was
// given (`DeskItem` `mission_answer`, mission-149); and the mission's end. The thread holds one mission in
// that place at a time. Words written in the thread's box always go to its
// bot (operator 2026-12-09).

import type { AnswerView } from "./missionAnswer";
import { awaitsOperator, landingOrder, missionCounts, missionOpen, missionPulls, type TurnItem } from "./missions";
import type { BriefPull, Mission, MissionBrief, MissionNodeBrief, PrState } from "./snapshot";

/** A mission's pull request still open, which the completion card says waits to merge. */
const OPEN_PR: ReadonlySet<PrState> = new Set<PrState>(["pending", "mergeable", "draft", "failed"]);

/** Keep the core's landing order and the remaining pulls on each step, including an explicitly empty set. */
export function remainingPulls<N extends MissionNodeBrief & { prs?: readonly BriefPull[] }>(mission: MissionBrief<N>): { node: N; pr: BriefPull & { host?: string } }[] {
  return landingOrder(mission).flatMap((node) => {
    const pulls: readonly BriefPull[] = node.prs?.length || node.pr == null ? node.prs ?? [] : [{ number: node.pr, state: node.pr_state, reference: node.pr_reference, url: null }];
    // The held pulls with their repositories (PRD mission-multi-repo D-7); an older core names only their numbers.
    const held: { number: number; repo?: string }[] | undefined = node.merge?.pulls ?? node.merge?.prs?.map((number) => ({ number }));
    if (!held) return pulls.filter((pr) => pr.state !== "merged" && pr.state !== "closed").map((pr) => ({ node, pr }));
    // A phone node can carry only the latest reference. Its host also labels the older numbers, without inventing links.
    const host = node.pr_reference?.repository.host;
    return held.map(({ number, repo }) => ({
      node,
      pr: { host, ...(pulls.find((pr) => pr.number === number && (repo === undefined || pr.repo === undefined || pr.repo === repo)) ?? { number, repo, state: null, url: null }) },
    }));
  });
}

/**
 * What a thread holds of its missions, as the window's store holds them: `slot`, the one that stands over its box, the
 * first the core says asks (`asking`, the row's `asking_missions`, the choice its 내 차례 line reads too), else its newest
 * open one; and `ended`, every finished one its line records
 * (`recorded`, the row's `missions`, oldest first, at most 64, not the head's cut chips), each leaving its completion
 * card whatever the slot holds. None the store does not hold is drawn, so nothing is drawn that the core's record does
 * not say.
 */
export function threadMissions(thread: number, asking: readonly string[], recorded: readonly string[], kept: readonly Mission[] | null | undefined): { slot: Mission | null; ended: Mission[] } {
  if (!kept) return { slot: null, ended: [] };
  const of = (id: string) => kept.find((one) => one.id === id) ?? [];
  const named = recorded.flatMap(of);
  // The index also records old missions the thread handed off or another session has since taken over.
  const conducts = (one: Mission) => one.conductor.thread?.thread === thread && missionOpen(one);
  // History is capped, so even a mission missing from it may be this thread's current work.
  const slot = asking.flatMap(of).find(conducts) ?? kept.reduce<Mission | null>((latest, one) =>
    conducts(one) && (!latest || one.created_at_unix_ms >= latest.created_at_unix_ms) ? one : latest, null);
  return { slot, ended: named.filter((one) => !missionOpen(one) || one.status === "merge_wait") };
}

/** What the thread draws of its mission: what it asks, and the end. */
export type ThreadMissionView = {
  /** Its decision while asked and not answered: the question card's choices and its written answer. */
  decision: AnswerView | null;
  /**
   * Everything else it asks of the operator now (a gate, a merge, a raise, held letters, a person's step, no Conductor),
   * each drawn as the map's 내 차례 draws it inside the same card; a takeover with no raise held is the Conductor row's
   * on the map, which the thread does not have, so the card draws it.
   */
  others: TurnItem[];
  /** The finished or cancelled mission's card, with its count and its open pull requests. */
  ended: { status: "done" | "cancelled"; done: number; total: number; waiting: number } | { status: "merge_wait" } | null;
};

/** What the thread draws of `mission`, from its decision's answer as `answerView` reads it (with a press not yet kept) and its turn items (`turnItems`). */
export function threadMissionView(mission: Mission, view: AnswerView, items: readonly TurnItem[]): ThreadMissionView {
  const over: ThreadMissionView["ended"] = mission.status === "merge_wait"
    ? { status: mission.status }
    : mission.status === "done" || mission.status === "cancelled"
    ? { status: mission.status, ...counted(mission), waiting: missionPulls(mission).filter(({ pr }) => pr.state !== null && OPEN_PR.has(pr.state)).length }
    : null;
  return {
    decision: mission.decision !== null && view.sent === null ? view : null,
    others: items.filter((item) => item.kind !== "decision" && awaitsOperator(item)),
    ended: over,
  };
}

/**
 * Where the answer a thread's conversation keeps under question `key` stands now: the mission's own answer while the
 * mission still asks that question and holds it (or the operator's press not yet kept), as `answerView` reads it;
 * none once it settled or a newer question took its place, when the line says the answer alone.
 */
export function answerLineSent(key: number, view: AnswerView): AnswerView["sent"] {
  return view.key === key ? view.sent : null;
}

/**
 * The answer the conversation does not hold yet: the operator's press, or the mission's own answer, to the question it
 * asks now, before the core's item for it reached the thread's page. It is drawn as the conversation's newest line
 * until that item comes, so a press shows as sending at once; an answer the conversation holds draws only there.
 */
export function pendingAnswer(view: AnswerView, kept: readonly { kind: string; mission?: string; key?: number }[], mission: string): AnswerView["sent"] {
  if (!view.sent) return null;
  return kept.some((item) => item.kind === "mission_answer" && item.mission === mission && item.key === view.key) ? null : view.sent;
}

function counted(mission: Mission): { done: number; total: number } {
  const { done, total } = missionCounts(mission);
  return { done, total };
}

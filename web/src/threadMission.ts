// What a Hide Bot thread shows of the missions its sessions conduct
// (with-hide/hide issue 3802): everything one of them asks of the operator, above
// the thread's box, answered there as the operator's own answer through the
// mission's own paths (`answerView` and `actions.answerMission` for its
// decision, the map's 내 차례 rows for the rest), never through the bot; the
// answer once sent; and the mission's end. The thread holds one mission in
// that place at a time. Words written in the thread's box always go to its
// bot (operator 2026-12-09).

import type { AnswerView } from "./missionAnswer";
import { awaitsOperator, missionCounts, missionPulls, type TurnItem } from "./missions";
import type { Mission, PrState } from "./snapshot";

/** A mission's pull request still open, which the completion card says waits to merge. */
const OPEN_PR: ReadonlySet<PrState> = new Set<PrState>(["pending", "mergeable", "draft", "failed"]);

/** Whether a mission is over: done or cancelled. */
function ended(mission: Mission): boolean {
  return mission.status === "done" || mission.status === "cancelled";
}

/**
 * What a thread holds of its missions, as the window's store holds them: `slot`, the one that stands over its box, the
 * first the core says asks (`asking`, the row's `asking_missions`, the choice its 내 차례 line reads too), else its newest
 * open one, whose answer sent stands at the conversation's foot; and `ended`, every finished one its line records
 * (`recorded`, the row's `missions`, oldest first, at most 64, not the head's cut chips), each leaving its completion
 * card whatever the slot holds. None the store does not hold is drawn, so nothing is drawn that the core's record does
 * not say.
 */
export function threadMissions(asking: readonly string[], recorded: readonly string[], kept: readonly Mission[] | null | undefined): { slot: Mission | null; ended: Mission[] } {
  if (!kept) return { slot: null, ended: [] };
  const of = (id: string) => kept.find((one) => one.id === id) ?? [];
  const named = recorded.flatMap(of);
  const slot = asking.flatMap(of)[0] ?? [...named].reverse().find((one) => !ended(one)) ?? null;
  return { slot, ended: named.filter(ended) };
}

/** What the thread draws of its mission: what it asks, the answer sent, and the end. */
export type ThreadMissionView = {
  /** Its decision while asked and not answered: the question card's choices and its written answer. */
  decision: AnswerView | null;
  /**
   * Everything else it asks of the operator now (a gate, a merge, a raise, held letters, a person's step, no Conductor),
   * each drawn as the map's 내 차례 draws it inside the same card; a takeover with no raise held is the Conductor row's
   * on the map, which the thread does not have, so the card draws it.
   */
  others: TurnItem[];
  /**
   * The answer the operator sent (or just pressed), drawn as `나 · 미션에 답함`: with where it stands (`sent`) while the
   * mission holds it, and alone from the thread's record (`recorded`, the row's `mission_answers`) once the mission
   * delivered it and forgot it; none while a newer question waits on the operator, and none before any answer.
   */
  answered: { text: string; sent: AnswerView["sent"] } | null;
  /** The finished or cancelled mission's card, with its count and its open pull requests. */
  ended: { status: "done" | "cancelled"; done: number; total: number; waiting: number } | null;
};

/**
 * What the thread draws of `mission`, from its decision's answer as `answerView` reads it (with a press not yet kept),
 * its turn items (`turnItems`) and the operator's last answer the thread keeps for it (`recorded`).
 */
export function threadMissionView(mission: Mission, view: AnswerView, items: readonly TurnItem[], recorded: { text: string } | null = null): ThreadMissionView {
  const over = mission.status === "done" || mission.status === "cancelled"
    ? { status: mission.status, ...counted(mission), waiting: missionPulls(mission).filter(({ pr }) => pr.state !== null && OPEN_PR.has(pr.state)).length }
    : null;
  const decision = mission.decision !== null && view.sent === null ? view : null;
  return {
    decision,
    others: items.filter((item) => item.kind !== "decision" && awaitsOperator(item)),
    answered: view.sent ? { text: view.sent.text, sent: view.sent } : recorded && !decision ? { text: recorded.text, sent: null } : null,
    ended: over,
  };
}

function counted(mission: Mission): { done: number; total: number } {
  const { done, total } = missionCounts(mission);
  return { done, total };
}

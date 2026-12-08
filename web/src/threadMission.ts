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

/** Whether the mission asks the operator anything now: its decision, or what the core lists it asks (`asks`). */
export function asksOperator(mission: Mission): boolean {
  return mission.decision !== null || (mission.asks?.length ?? 0) > 0;
}

/**
 * The mission the thread shows, of those its row names (`made.missions`, the
 * core's order: open first, then newest), as the window's store holds them:
 * the first that asks, else the first. Null while the thread names none the
 * store holds, so nothing is drawn that the core's record does not say.
 */
export function threadMission(ids: readonly string[], kept: readonly Mission[] | null | undefined): Mission | null {
  if (!kept) return null;
  const missions = ids.flatMap((id) => kept.find((one) => one.id === id) ?? []);
  return missions.find(asksOperator) ?? missions[0] ?? null;
}

/** What the thread draws of its mission: what it asks, the answer sent, and the end. */
export type ThreadMissionView = {
  /** Its decision while asked and not answered: the question card's choices and its written answer. */
  decision: AnswerView | null;
  /**
   * Everything else it asks of the operator now (a gate, a merge, a raise, held letters, a person's step), each a
   * row of the map's 내 차례 inside the same card. A takeover with no raises stands on the Conductor row, not here.
   */
  others: TurnItem[];
  /**
   * The answer the operator sent (or just pressed), drawn as `나 · 미션에 답함`: with where it stands (`sent`) while
   * its question is still asked, and alone once the Conductor took the question down; null before any answer.
   */
  answered: { text: string; sent: AnswerView["sent"] } | null;
  /** The finished or cancelled mission's card, with its count and its open pull requests. */
  ended: { status: "done" | "cancelled"; done: number; total: number; waiting: number } | null;
};

/** What the thread draws of `mission`, from its decision's answer as `answerView` reads it (with a press not yet kept) and its turn items (`turnItems`). */
export function threadMissionView(mission: Mission, view: AnswerView, items: readonly TurnItem[]): ThreadMissionView {
  const ended = mission.status === "done" || mission.status === "cancelled"
    ? { status: mission.status, ...counted(mission), waiting: missionPulls(mission).filter(({ pr }) => pr.state !== null && OPEN_PR.has(pr.state)).length }
    : null;
  return {
    decision: mission.decision !== null && view.sent === null ? view : null,
    others: items.filter((item) => item.kind !== "decision" && awaitsOperator(item) && (item.kind !== "takeover" || item.net !== null)),
    answered: view.sent ? { text: view.sent.text, sent: view.sent } : settled(mission),
    ended,
  };
}

/** The mission's last answer once its question is no longer asked: the core keeps it with the mission. */
function settled(mission: Mission): ThreadMissionView["answered"] {
  return mission.decision === null && mission.answer ? { text: mission.answer.text, sent: null } : null;
}

function counted(mission: Mission): { done: number; total: number } {
  const { done, total } = missionCounts(mission);
  return { done, total };
}

// The lines under a Hide Bot thread's reply bar (operator decision 2026-12-10, mockup child-working-9 B): while its
// missions or the sessions it started work or wait on the operator, one line for its missions and one for its sessions,
// the mission's first. The core says which missions and sessions they are and in what order (`child_work`); this
// module says what each line reads from them, once, for the line and its test.

import type { TFunction } from "i18next";
import type { MessageKey } from "./i18n/catalogs";
import { haltLine, liveNodes, missionCounts, missionNow, missionTurn, missionWorkLine } from "./missions";
import type { DeskThreadChildSession, MissionBrief } from "./snapshot";

/** What a mission's line says after its progress: what state it reads in, the words, and how many more steps work. */
export type ChildMissionLine = {
  /**
   * `work` its steps at work, moving while one is; `turn` it waits on the operator, its bar and to-do in the warning
   * colour, still; `merge` only its merges are left, its bar full, still; `plan` before its first plan, still.
   */
  state: "work" | "turn" | "merge" | "plan";
  /** Its working part breathes: it runs, a step is at work and it asks nothing. */
  moving: boolean;
  /** The step at work, the operator's to-do, `머지 대기` or `계획 중`; null when it names none. */
  words: string | null;
  /** The other steps at work, `외 n개` after the first. */
  more: number;
};

/**
 * A mission's line (`asks`: the thread's row names it among the missions that ask the operator now, `asking_missions`;
 * a bot thread's mission calls as the thread's own 내 차례 line, never as a line of its own, so the row and not the
 * notice list says it): while it waits on the operator, what it asks of them; waiting on its merges, `머지 대기`; before
 * its first plan, `계획 중`; under the operator's stop, what the stop says (`haltLine`); else the first step at work and how many more, as the Conductor pane's second line counts
 * them, or what that line says while none works.
 */
export function childMissionLine(mission: MissionBrief, asks: boolean, t: TFunction<"translation">): ChildMissionLine {
  if (missionTurn(mission, asks) !== null) return { state: "turn", moving: false, words: missionNow(mission), more: 0 };
  if (mission.status === "merge_wait") return { state: "merge", moving: false, words: t("mission.pane.mergeWait"), more: 0 };
  if (mission.status === "planning" && mission.nodes.length === 0) return { state: "plan", moving: false, words: t("mission.pane.planning"), more: 0 };
  const stopped = haltLine(mission);
  if (stopped) return { state: "work", moving: false, words: t(stopped), more: 0 };
  const [first, ...rest] = liveNodes(mission);
  if (first) return { state: "work", moving: mission.status === "running", words: first.title, more: rest.length };
  return { state: "work", moving: false, words: missionWorkLine(mission, t)?.text ?? null, more: 0 };
}

/**
 * A mission's thin progress bar: the part done, then the part at work, of every step still in its plan (`missionCounts`);
 * full once only its merges are left.
 */
export function childProgress(mission: MissionBrief, state: ChildMissionLine["state"]): { done: number; working: number; total: number } {
  const { done, total } = missionCounts(mission);
  if (state === "merge") return { done: total, working: 0, total };
  return { done, working: Math.min(liveNodes(mission).length, total - done), total };
}

/** What a session waits on the operator for, in words (`승인 기다림`): its line on a thread's row, and a thread's 내 차례 line whose session left no words. */
export const HOLD: Record<NonNullable<DeskThreadChildSession["ask"]>, MessageKey> = {
  question: "desk.list.child.hold.question",
  approval: "desk.list.child.hold.approval",
  decision: "desk.list.child.hold.decision",
  plan_review: "desk.list.child.hold.plan_review",
  blocked: "desk.list.child.hold.blocked",
};

/**
 * What a session waits on the operator for, in the words after its name (`· 승인 기다림`), or null while it works: the
 * core sets `ask` only on the session its thread's 내 차례 line calls the operator about, so the line and the row's dot
 * say the same turn.
 */
export function childHold(session: Pick<DeskThreadChildSession, "ask">): MessageKey | null {
  return session.ask ? HOLD[session.ask] : null;
}

/** How many agent logos the sessions line stacks before the name, the named session's first. */
export const CHILD_LOGOS = 3;

/**
 * The sessions line, from the core's order (those that wait first, then the newest): the one it names, the logos it
 * stacks (one per session, the named one's first, at most `CHILD_LOGOS`), and the rest, which `외 n개` lists.
 */
export function childSessionsLine(sessions: readonly DeskThreadChildSession[]): { named: DeskThreadChildSession; logos: string[]; rest: DeskThreadChildSession[] } | null {
  const [named, ...rest] = sessions;
  if (!named) return null;
  return { named, logos: sessions.slice(0, CHILD_LOGOS).map((session) => session.agent_kind), rest };
}

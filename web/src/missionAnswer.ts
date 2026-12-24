// What a decision's answer reads as, wherever it is asked (PRD
// mission-plan-visibility B26-B30, B39; PRD mobile-companion-ui B34, B35): the
// desktop's banner and the phone's mission page draw this one value, so the
// same mission is never answerable on one screen and refused on the other,
// and a refusal carries the same reason in both.

import { useEffect, useRef, useState } from "react";
import type { Actions } from "./actions";
import type { MessageKey } from "./i18n/catalogs";
import type { Mission, MissionAnswerFailure, MissionAnswerHold, MissionAnswerState } from "./snapshot";

/** The longest written answer the core takes (`missions::ANSWER_LIMIT`), counted in UTF-16 units so the field's own cap never lets past what the core refuses. */
export const ANSWER_LIMIT = 500;

/** How long a pressed answer reads as sent before the core's own answer arrives; past it the screen draws the core's state again. */
export const PRESSED_MS = 5_000;

/** What a screen needs of a mission to ask its decision. */
export type AnswerSource = Pick<Mission, "decision" | "question" | "answer" | "answer_failed" | "stale"> & { conductor: Pick<Mission["conductor"], "present" | "takes_answers" | "thread"> };

/** What `usePressedAnswer` reads where no mission is pressed: nothing asked, nothing answered. */
export const NO_ANSWER_SOURCE: AnswerSource = { decision: null, question: null, answer: null, answer_failed: null, stale: false, conductor: { present: false, takes_answers: false } };

/** An answer this screen sent and has not yet seen the core keep, refuse or replace. `failed` is the failure shown when it was pressed, so only a new one ends it. */
export type PressedAnswer = { key: number; text: string; failed: MissionAnswerFailure | null; resend: boolean };

/** Why the operator cannot answer now, or why the last answer did not arrive (B28, B39). */
export type AnswerReason = { kind: "offline" } | { kind: "failed"; failure: MissionAnswerFailure } | { kind: "no_conductor" } | { kind: "unsupported" };

/**
 * Which line says where a sent answer is (B26, B39): typed without the
 * terminal confirming it (`전달 확인 안 됨` with 다시 보내기), waiting on a
 * Conductor session Hide cannot read, or on its way (`보냄 · 차례 기다림`,
 * `Conductor가 읽는 중`). `word` is the line's catalog key.
 */
export type SentLine = "unconfirmed" | "unreadable" | "delivered";

export type AnswerView = {
  /** A decision from before questions is answered under key 0, as the core keeps it. */
  key: number;
  options: string[];
  recommend: number | null;
  /** The answer as it stands: the core's, or the one just pressed; null while the question is open. */
  sent: { text: string; state: null; line: null; word: null; canNow: false } | { text: string; state: MissionAnswerState; line: SentLine; word: MessageKey; /** `지금 보내기` can lift what it waits for. */ canNow: boolean } | null;
  /** Sending an unconfirmed answer again shows it sending until the core moves it on. */
  resending: boolean;
  /** Nothing can be pressed: it cannot be taken, or it was already sent. */
  closed: boolean;
  /** No Conductor, a device that does not answer, or an agent that takes no banner answer. */
  unreachable: boolean;
  reason: AnswerReason | null;
  /** The reason is a refusal of the last answer, drawn in the failure colour; the others are quiet. */
  refused: boolean;
};

export function answerView(mission: AnswerSource, device: string | null, pressed: PressedAnswer | null): AnswerView {
  const question = mission.question;
  const key = question?.key ?? 0;
  const answer = mission.answer?.key === key ? mission.answer : null;
  const thread = !!mission.conductor.thread;
  const resending = !thread && pressed?.resend === true && answer?.state === "unconfirmed";
  const shown = answer && !resending ? answer : pressed ? { text: pressed.text, state: "sending" as const, hold: undefined } : null;
  // A thread takes the answer on its own next turn. Neither a local press nor a saved answer has a delivery step.
  const sent: AnswerView["sent"] = !shown ? null : thread || !shown.state
    ? { text: shown.text, state: null, line: null, word: null, canNow: false }
    : { text: shown.text, state: shown.state, ...sentLine(shown.state, mission.answer_failed, shown.hold), canNow: canSendNow(shown.state, shown.hold) };
  const gone = !mission.conductor.present;
  const offline = mission.stale;
  const unsupported = !mission.conductor.takes_answers;
  const unreachable = gone || offline || unsupported || mission.answer_failed === "answers_pending";
  const reason: AnswerReason | null = offline
    ? device ? { kind: "offline" } : { kind: "failed", failure: "device_disconnected" }
    : !sent && mission.answer_failed
      ? { kind: "failed", failure: mission.answer_failed }
      : gone
        ? { kind: "no_conductor" }
        : unsupported
          ? { kind: "unsupported" }
          : null;
  return { key, options: question?.options ?? [], recommend: question?.recommend ?? null, sent, resending, closed: unreachable || sent !== null, unreachable, reason, refused: reason?.kind === "failed" };
}

/** Whether `지금 보내기` can lift what words on their way to a Conductor wait for. */
export function canSendNow(state: MissionAnswerState | undefined, hold: MissionAnswerHold | undefined): boolean {
  return state === "waiting" && (hold === "working" || hold === "typing" || hold === "recent");
}

/** What a waiting answer says it waits for; a wait that ends on its own, and an older core's, keep the plain `차례 기다림`. */
export const HOLD_WORD: Record<MissionAnswerHold, MessageKey> = {
  working: "mission.banner.hold.working",
  typing: "mission.banner.hold.typing",
  recent: "mission.banner.hold.recent",
  approval: "mission.banner.hold.approval",
  halted: "mission.banner.hold.halted",
  forced: "mission.banner.hold.forced",
  other: "mission.banner.waitingTurn",
};

function sentLine(state: MissionAnswerState, failed: MissionAnswerFailure | null, hold: MissionAnswerHold | undefined): { line: SentLine; word: MessageKey } {
  if (state === "unconfirmed") return { line: "unconfirmed", word: "mission.banner.unconfirmed" };
  if (state === "waiting" && failed === "session_unreadable") return { line: "unreadable", word: "mission.banner.failed.session_unreadable" };
  return { line: "delivered", word: state === "waiting" ? HOLD_WORD[hold ?? "other"] : "mission.banner.reading" };
}

/** Whether the pressed answer still shows: not once the core answers for it, refuses it differently, or asks something else (B26). */
function pressedShown(mission: AnswerSource, pressed: PressedAnswer, view: AnswerView): boolean {
  const answered = mission.answer?.key === view.key && !view.resending;
  return !mission.stale && !answered && pressed.key === view.key && pressed.failed === mission.answer_failed;
}

/**
 * Keeps a pressed answer drawn as sent until the core's own state stands
 * for it (B26): cleared at once when `pressedShown` says the core answered,
 * refused or asked again, else after `PRESSED_MS`. Both screens run this one
 * cleanup; the desktop keeps the press in its banner, the phone in its store.
 */
export function usePressedAnswer(mission: AnswerSource, pressed: PressedAnswer | null, view: AnswerView, clear: () => void): void {
  const shown = pressed === null || pressedShown(mission, pressed, view);
  const clearer = useRef(clear);
  useEffect(() => {
    clearer.current = clear;
  });
  useEffect(() => {
    if (!pressed) return;
    if (!shown) return clearer.current();
    const timer = window.setTimeout(() => clearer.current(), PRESSED_MS);
    return () => window.clearTimeout(timer);
  }, [pressed, shown]);
}

/** The reason's catalog key; `offline` also takes `{ device }`. */
export function reasonKey(reason: AnswerReason): MessageKey {
  switch (reason.kind) {
    case "offline":
      return "mission.banner.offline";
    case "failed":
      return `mission.banner.failed.${reason.failure}`;
    case "no_conductor":
      return "mission.noConductor";
    case "unsupported":
      return "mission.banner.unsupported";
  }
}

/** A written answer as the core takes it: one line, so a tab or another control character becomes a space. */
export function writtenAnswer(draft: string): string {
  return draft.replace(/\p{Cc}/gu, " ").trim();
}

/** Keep feedback where the desktop answer was pressed. A refused dispatch never becomes an optimistic answer. */
export function useMissionAnswer(mission: Mission | null, device: string | null, actions: Actions) {
  type Press = { mission: string; key: number } & (
    | { answer: PressedAnswer }
    | { answer: null; refused: "answer" | "resend" | "now" }
  );
  const [press, setPress] = useState<Press | null>(null);
  const key = mission?.question?.key ?? 0;
  const current = press && press.mission === mission?.id && press.key === key ? press : null;
  const source = mission ?? NO_ANSWER_SOURCE;
  const view = answerView(source, device, current?.answer ?? null);
  usePressedAnswer(source, current?.answer ?? null, view, () => setPress(null));
  // A retry acts on an existing answer. Keep its refusal only while the same action is available.
  const refused = current?.answer === null ? current.refused : null;
  const stillApplies = refused === "resend" ? view.sent?.line === "unconfirmed" : refused === "now" ? view.sent?.canNow : !view.sent;
  useEffect(() => {
    if (press && (!current || (refused && !stillApplies))) setPress(null);
  }, [press, current, refused, stillApplies]);
  if (refused && stillApplies && !source.stale) {
    view.reason = { kind: "failed", failure: "send_failed" };
    view.refused = true;
  }
  function send(answer: Parameters<Actions["answerMission"]>[2], text: string, target = mission) {
    if (!target) return;
    const key = target.question?.key ?? 0;
    const sent = actions.answerMission(target.id, key, answer);
    const subject = { mission: target.id, key };
    if (!sent) setPress({ ...subject, answer: null, refused: "now" in answer ? "now" : "resend" in answer ? "resend" : "answer" });
    else if ("now" in answer) setPress(null);
    else setPress({ ...subject, answer: { key, text, failed: target.answer_failed, resend: "resend" in answer } });
  }
  return { view, send };
}

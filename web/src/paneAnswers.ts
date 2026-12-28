// What the operator answered on a pane's sheet and has not sent (docs/ui-behavior/pane-asks.md), kept per pane while
// the sheet is folded, the pane turns to its conversation or the agent works on. The window's memory alone, for the
// app's life, as a session's draft is (`sessionDrafts.ts`). A question's answer stays under the question's id whether
// or not the question is on screen, so one put away brings its answer back with it; only what stands open is sent.

import { splitSessionAnswers, sessionAnswers } from "./deskQuote";
import { sessionPaneLeft } from "./sessionDrafts";
import type { AgentRow, RemoteStatus } from "./snapshot";

/** The words written for one question; `done` once Enter, `알아서 해 줘` or a press on another question took them as its answer. */
export type AnswerDraft = { id: string; words: string; done: boolean };

export type PaneAnswers = {
  pane: string;
  /** The device the pane is on, null for this machine's: only that machine says the pane is gone. */
  device: string | null;
  /** The session that asked: another session in the same pane starts with none of these. */
  session: string;
  drafts: readonly AnswerDraft[];
  /** The question that stands open, null when none does. */
  current: string | null;
  /** The send the pane has not answered yet, and the questions it carried. */
  sending?: { request: string; ids: readonly string[] };
  /** Why the last send typed nothing; an edit or the next send takes it away. */
  refused?: string;
  /** The answers may have reached the terminal: nothing is sent again until the operator has looked there. */
  uncertain?: true;
};

export type PaneAnswerBook = readonly PaneAnswers[];
/** Whose answers these are. */
export type AnswersOwner = Pick<PaneAnswers, "pane" | "device" | "session">;

export const NO_PANE_ANSWERS: PaneAnswerBook = [];

/** At most this many panes keep answers; a new one past it lets the one written in longest ago go. */
export const PANE_ANSWERS_KEPT = 32;

/** At most this many questions of one pane keep their words, the ones written last. */
export const ANSWERS_KEPT_IN_PANE = 64;

export function answersOf(book: PaneAnswerBook, pane: string, session: string | null): PaneAnswers | null {
  return book.find((one) => one.pane === pane && one.session === session) ?? null;
}

function changed(book: PaneAnswerBook, owner: AnswersOwner, change: (held: PaneAnswers) => PaneAnswers): PaneAnswerBook {
  const held = answersOf(book, owner.pane, owner.session) ?? { ...owner, drafts: [], current: null };
  return [...book.filter((one) => one.pane !== owner.pane), change(held)].slice(-PANE_ANSWERS_KEPT);
}

function withDraft(drafts: readonly AnswerDraft[], draft: AnswerDraft): AnswerDraft[] {
  const others = drafts.filter((one) => one.id !== draft.id);
  return (draft.words === "" ? others : [...others, draft]).slice(-ANSWERS_KEPT_IN_PANE);
}

/** Question `id` now holds `words`; an answer sent and not settled yet is not touched. */
export function writeAnswer(book: PaneAnswerBook, owner: AnswersOwner, id: string, words: string, done = false): PaneAnswerBook {
  return changed(book, owner, (held) => ({ ...held, refused: undefined, drafts: withDraft(held.drafts, { id, words, done }) }));
}

/** Question `id` opens, or none: words left in the one that stood open are its answer, and the one opened is written again. */
export function openQuestion(book: PaneAnswerBook, owner: AnswersOwner, id: string | null): PaneAnswerBook {
  return changed(book, owner, (held) => ({
    ...held,
    current: id,
    drafts: held.drafts.map((draft) => (draft.id === id ? { ...draft, done: false } : draft.id === held.current && draft.words.trim() !== "" ? { ...draft, done: true } : draft)),
  }));
}

export function sendAnswers(book: PaneAnswerBook, owner: AnswersOwner, request: string, ids: readonly string[]): PaneAnswerBook {
  return changed(book, owner, (held) => ({ ...held, refused: undefined, sending: { request, ids } }));
}

/** The last press sent nothing, for a reason the page itself knows. */
export function refuseAnswers(book: PaneAnswerBook, owner: AnswersOwner, reason: string): PaneAnswerBook {
  return changed(book, owner, (held) => ({ ...held, refused: reason }));
}

/** The pane answered `request`: taken, the answers it carried go; refused, they stay with why, and one it cannot be sure of holds the next. */
export function settleAnswers(book: PaneAnswerBook, request: string, refused: string | null): PaneAnswerBook {
  if (!book.some((one) => one.sending?.request === request)) return book;
  return book.flatMap((one) => {
    if (one.sending?.request !== request) return [one];
    const { sending, ...held } = one;
    if (refused === "uncertain") return [{ ...held, uncertain: true as const }];
    if (refused !== null) return [{ ...held, refused }];
    const drafts = held.drafts.filter((draft) => !sending.ids.includes(draft.id));
    return drafts.length > 0 ? [{ ...held, drafts, current: null }] : [];
  });
}

/** The connection went with sends on it: whether they were typed is not known. */
export function loseAnswers(book: PaneAnswerBook): PaneAnswerBook {
  return book.some((one) => one.sending) ? book.map(({ sending, ...held }) => (sending ? { ...held, uncertain: true as const } : held)) : book;
}

/** The operator went to `pane`'s terminal, where what became of a send is on screen. */
export function visitAnswersTerminal(book: PaneAnswerBook, pane: string): PaneAnswerBook {
  if (!book.some((one) => one.pane === pane && (one.uncertain || one.refused))) return book;
  return book.map((one) => (one.pane === pane ? { ...one, uncertain: undefined, refused: undefined } : one));
}

/** The answers whose pane its own machine still lists. */
export function answersLeft(book: PaneAnswerBook, local: readonly { pane_id: string }[], remote: readonly RemoteStatus[] | undefined): PaneAnswerBook {
  const left = book.filter((one) => !sessionPaneLeft(one, local, remote));
  return left.length === book.length ? book : left;
}

type Asks = NonNullable<AgentRow["open_asks"]>;
/** Answers sent while the agent works, waiting for its rest: the waiting line they stand in and the questions they answer. */
export type WaitingAnswers = { line: number; paused: boolean; answers: { id: string; words: string }[] };

/** One question as its message names it, which is how a waiting message's questions are found again. */
const nameOf = (question: string) => splitSessionAnswers(sessionAnswers([{ question, words: "" }], "·"))[0]?.line;

export function waitingAnswers(asks: Asks | null | undefined): WaitingAnswers[] {
  return (asks?.waiting ?? []).map(({ line, paused, text }) => ({
    line,
    paused,
    answers: splitSessionAnswers(text).flatMap((answer) => asks!.items.filter((ask) => nameOf(ask.text) === answer.line).map((ask) => ({ id: ask.id, words: answer.words }))),
  }));
}

/** The answers of a waiting message are the sheet's again, to be mended or sent anew. */
export function takeBackAnswers(book: PaneAnswerBook, owner: AnswersOwner, waiting: WaitingAnswers): PaneAnswerBook {
  return waiting.answers.reduce((next, { id, words }) => writeAnswer(next, owner, id, words, true), book);
}

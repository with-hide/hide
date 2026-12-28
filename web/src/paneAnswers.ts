// What the operator answered on a pane's sheet and has not sent (docs/ui-behavior/pane-asks.md), kept per session while
// the sheet is folded, the pane turns to its conversation, the agent works on or the session is closed and opened again.
// The window's memory alone, for the app's life, as a session's draft is (`sessionDrafts.ts`). An answer stays under its
// question's words, the name its message gives the question too: a question put away or settled brings its answer back
// when it stands again, the one Hide lists anew under another id included. Only what stands open is sent.

import { splitSessionAnswers, sessionAnswers } from "./deskQuote";
import type { AgentRow } from "./snapshot";

/** A question as the message that answers it names it, which is what the core knows it by there. */
export const questionName = (text: string): string => splitSessionAnswers(sessionAnswers([{ question: text, words: "" }], "·"))[0]?.line ?? text;

/** The words written for one question; `done` once Enter, `알아서 해 줘` or a press on another question took them as its answer. */
export type AnswerDraft = { question: string; words: string; done: boolean; /** What was written before `알아서 해 줘` took its place, which `고치기` brings back. */ typed?: string };

export type PaneAnswers = {
  /** The pane they were written in last, whose terminal they go to. */
  pane: string;
  /** The session that asked: another session in the same pane starts with none of these. */
  session: string;
  drafts: readonly AnswerDraft[];
  /** The question that stands open, null when none does. */
  current: string | null;
  /** The send the pane has not answered yet, and the questions it carried. */
  sending?: { request: string; questions: readonly string[] };
  /** Why the last send typed nothing; an edit or the next send takes it away. */
  refused?: string;
  /** The answers may have reached the terminal: nothing is sent again until the operator has looked there. */
  uncertain?: true;
};

export type PaneAnswerBook = readonly PaneAnswers[];
/** Whose answers these are. */
export type AnswersOwner = Pick<PaneAnswers, "pane" | "session">;

export const NO_PANE_ANSWERS: PaneAnswerBook = [];

/** At most this many sessions keep answers; a new one past it lets the one written in longest ago go. */
export const SESSION_ANSWERS_KEPT = 32;

/** At most this many questions of one session keep their words, the ones written last. */
export const ANSWERS_KEPT_IN_SESSION = 64;

export function answersOf(book: PaneAnswerBook, session: string | null): PaneAnswers | null {
  return book.find((one) => one.session === session) ?? null;
}

function changed(book: PaneAnswerBook, owner: AnswersOwner, change: (held: PaneAnswers) => PaneAnswers): PaneAnswerBook {
  const held = { drafts: [], current: null, ...answersOf(book, owner.session), ...owner };
  return [...book.filter((one) => one.session !== owner.session), change(held)].slice(-SESSION_ANSWERS_KEPT);
}

function withDraft(drafts: readonly AnswerDraft[], draft: AnswerDraft): AnswerDraft[] {
  const others = drafts.filter((one) => one.question !== draft.question);
  return (draft.words === "" ? others : [...others, draft]).slice(-ANSWERS_KEPT_IN_SESSION);
}

/** `question` now holds `words`, in the place of `typed` when `알아서 해 줘` put them there. */
export function writeAnswer(book: PaneAnswerBook, owner: AnswersOwner, question: string, words: string, done = false, typed?: string): PaneAnswerBook {
  // Words written while a send is on its way would be lost with its answer: the fields take none until it is known.
  return answersOf(book, owner.session)?.sending ? book : changed(book, owner, (held) => ({ ...held, refused: undefined, drafts: withDraft(held.drafts, { question, words, done, ...(typed ? { typed } : {}) }) }));
}

/** `question` opens, or none: words left in the one that stood open are its answer, and the one opened is written again. */
export function openQuestion(book: PaneAnswerBook, owner: AnswersOwner, question: string | null): PaneAnswerBook {
  return changed(book, owner, (held) => ({
    ...held,
    current: question,
    drafts: held.drafts.map((draft) => (draft.question === question ? { question, words: draft.typed ?? draft.words, done: false } : draft.question === held.current && draft.words.trim() !== "" ? { ...draft, done: true } : draft)),
  }));
}

export function sendAnswers(book: PaneAnswerBook, owner: AnswersOwner, request: string, questions: readonly string[]): PaneAnswerBook {
  return changed(book, owner, (held) => ({ ...held, refused: undefined, sending: { request, questions } }));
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
    const drafts = held.drafts.filter((draft) => !sending.questions.includes(draft.question));
    return drafts.length > 0 ? [{ ...held, drafts, current: null }] : [];
  });
}

/** The connection went with sends on it: whether they were typed is not known. */
export function loseAnswers(book: PaneAnswerBook): PaneAnswerBook {
  return book.some((one) => one.sending) ? book.map(({ sending, ...held }) => (sending ? { ...held, uncertain: true as const } : held)) : book;
}

/** What asked in `owner`'s terminal asks no longer: a send refused for it can go now, so the note goes. */
export function terminalAnswered(book: PaneAnswerBook, owner: AnswersOwner): PaneAnswerBook {
  return book.map((one) => (one.session === owner.session && one.refused === "agent_asking" ? { ...one, refused: undefined } : one));
}

/** The operator went to `pane`'s terminal, where what became of a send is on screen. */
export function visitAnswersTerminal(book: PaneAnswerBook, pane: string): PaneAnswerBook {
  if (!book.some((one) => one.pane === pane && (one.uncertain || one.refused))) return book;
  return book.map((one) => (one.pane === pane ? { ...one, uncertain: undefined, refused: undefined } : one));
}

type Asks = NonNullable<AgentRow["open_asks"]>;
type Waiting = NonNullable<Asks["waiting"]>[number];
/** Answers sent while the agent works, waiting for its rest: the waiting line they stand in, how it stands and the questions they answer. */
export type WaitingAnswers = Pick<Waiting, "line" | "paused" | "typing" | "over_words" | "failure"> & { /** A pane's sheet sent it: one written in the conversation is the conversation's to take back, with its files. */ own: boolean; session: string; answers: { question: string; words: string }[] };

export function waitingAnswers(asks: Asks | null | undefined): WaitingAnswers[] {
  return (asks?.waiting ?? []).map(({ line, paused, typing, over_words, failure, session_id, text }) => ({
    line,
    paused,
    typing,
    over_words,
    failure,
    own: session_id !== undefined,
    session: session_id ?? asks!.session.session_id,
    answers: splitSessionAnswers(text).map((answer) => ({ question: answer.line, words: answer.words })),
  }));
}

/** The answers of a waiting message are the sheet's again, to be mended or sent anew; ones that may have landed go nowhere before the terminal was looked at. */
export function takeBackAnswers(book: PaneAnswerBook, pane: string, waiting: WaitingAnswers): PaneAnswerBook {
  const owner = { pane, session: waiting.session };
  return changed(book, owner, (held) => ({
    ...held,
    drafts: waiting.answers.reduce((drafts, { question, words }) => withDraft(drafts, { question, words, done: true }), [...held.drafts]),
    ...(waiting.failure === "uncertain" ? { uncertain: true as const } : {}),
  }));
}

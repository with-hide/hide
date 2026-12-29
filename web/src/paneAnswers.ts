// What the operator answered on a pane's sheet and has not sent (docs/ui-behavior/pane-asks.md), kept per session while
// the sheet is folded, the pane turns to its conversation, the agent works on or the session is closed and opened again.
// The window's memory alone, for the app's life, as a session's draft is (`sessionDrafts.ts`). An answer stays under the
// id its question was first asked under, so one Hide lists again keeps it, and one answered elsewhere and asked anew in
// the same words, a new question, does not start with an old answer. Only what stands open is sent.

import { splitSessionAnswers, sessionAnswers } from "./deskQuote";
import type { AgentRow } from "./snapshot";

/** A question as the message that answers it names it, which is what the core knows it by there. */
export const questionName = (text: string): string => splitSessionAnswers(sessionAnswers([{ question: text, words: "" }], "·"))[0]?.line ?? text;

/** The id a question goes by while it is asked again and again (`first_id`), which its answer is kept under. */
export const questionKey = (ask: { id: string; first_id?: string }): string => ask.first_id ?? ask.id;

/** The words written for one question; `done` once Enter, `알아서 해 줘` or a press on another question took them as its answer. */
export type AnswerDraft = { /** `questionKey`. */ id: string; question: string; words: string; done: boolean; /** What was written before `알아서 해 줘` took its place, which `고치기` brings back. */ typed?: string };

export type PaneAnswers = {
  /** The pane they were written in last, whose terminal they go to. */
  pane: string;
  /** The session that asked: another session in the same pane starts with none of these. */
  session: string;
  drafts: readonly AnswerDraft[];
  /** The question that stands open, null when none does. */
  current: string | null;
  /** The send the pane has not answered yet, and the ids of the questions it carried. */
  sending?: { request: string; ids: readonly string[] };
  /** Why the last send typed nothing; an edit or the next send takes it away. */
  refused?: string;
  /** The answers may have reached the terminal: nothing is sent again until the operator has looked there. */
  uncertain?: true;
  /** Answers taken back out of the waiting line whose question waits no more: they answer nothing, and stay to be read. */
  returned?: readonly { question: string; words: string }[];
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
  const others = drafts.filter((one) => one.id !== draft.id);
  return (draft.words === "" ? others : [...others, draft]).slice(-ANSWERS_KEPT_IN_SESSION);
}

/** `ask` now holds `words`, in the place of `typed` when `알아서 해 줘` put them there. */
export function writeAnswer(book: PaneAnswerBook, owner: AnswersOwner, ask: Pick<AnswerDraft, "id" | "question">, words: string, done = false, typed?: string): PaneAnswerBook {
  // Words written while a send is on its way would be lost with its answer: the fields take none until it is known.
  return answersOf(book, owner.session)?.sending ? book : changed(book, owner, (held) => ({ ...held, refused: undefined, drafts: withDraft(held.drafts, { id: ask.id, question: ask.question, words, done, ...(typed ? { typed } : {}) }) }));
}

/** Question `id` opens, or none: words left in the one that stood open are its answer, and the one opened is written again. */
export function openQuestion(book: PaneAnswerBook, owner: AnswersOwner, id: string | null): PaneAnswerBook {
  return changed(book, owner, (held) => ({
    ...held,
    current: id,
    drafts: held.drafts.map((draft) => (draft.id === id ? { id, question: draft.question, words: draft.typed ?? draft.words, done: false } : draft.id === held.current && draft.words.trim() !== "" ? { ...draft, done: true } : draft)),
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
    return drafts.length > 0 || held.returned ? [{ ...held, drafts, current: null }] : [];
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

/** The sheet that said a question of the send was answered already went: the next one it opens for asks something else. */
export function settledRead(book: PaneAnswerBook, owner: AnswersOwner): PaneAnswerBook {
  return book.map((one) => (one.session === owner.session && one.refused === "asks_settled" ? { ...one, refused: undefined } : one));
}

/** The operator went to `pane`'s terminal, where what became of a send is on screen. */
export function visitAnswersTerminal(book: PaneAnswerBook, pane: string): PaneAnswerBook {
  if (!book.some((one) => one.pane === pane && (one.uncertain || one.refused))) return book;
  return book.map((one) => (one.pane === pane ? { ...one, uncertain: undefined, refused: undefined } : one));
}

type Asks = NonNullable<AgentRow["open_asks"]>;
type Waiting = NonNullable<Asks["waiting"]>[number];
/** Answers sent while the agent works, waiting for its rest: the waiting line they stand in, how it stands and the questions they answer. */
export type WaitingAnswers = Pick<Waiting, "line" | "paused" | "resumes" | "typing" | "over_words" | "failure"> & { /** A pane's sheet sent it: one written in the conversation is the conversation's to take back, with its files. */ own: boolean; session: string; answers: { question: string; words: string }[] };

export function waitingAnswers(asks: Asks | null | undefined): WaitingAnswers[] {
  return (asks?.waiting ?? []).map(({ line, paused, resumes, typing, over_words, failure, session_id, text }) => ({
    line,
    paused,
    resumes,
    typing,
    over_words,
    failure,
    own: session_id !== undefined,
    session: session_id ?? asks!.session.session_id,
    answers: splitSessionAnswers(text).map((answer) => ({ question: answer.line, words: answer.words })),
  }));
}

/** A `취소` the core has not answered: the lines it asked for, whose words come back only once they left the line. */
export type TakeBack = { request: string; pane: string; waiting: readonly WaitingAnswers[] };

/** Lines `취소` named may or may not have left the pane's line: the connection went first, so their words are held as a send's are. */
export const uncertainTakeBack = (back: TakeBack): TakeBack => ({ ...back, waiting: back.waiting.map((line) => ({ ...line, failure: "uncertain" as const })) });

/**
 * The answers of the lines `취소` took out of `back.pane`'s waiting line are the sheet's again, to be mended or sent
 * anew; ones that may have landed go nowhere before the terminal was looked at, and one whose question is no longer
 * among `asks` stays to be read.
 */
export function takeBackAnswers(book: PaneAnswerBook, back: TakeBack, asks: Asks | null | undefined): PaneAnswerBook {
  return back.waiting.reduce((next, line) => changed(next, { pane: back.pane, session: line.session }, (held) => {
    const open = asks?.session.session_id === line.session ? asks.items : [];
    let drafts = [...held.drafts];
    const returned = [...(held.returned ?? [])];
    for (const { question, words } of line.answers) {
      const ask = open.find((one) => questionName(one.text) === question);
      if (ask) drafts = withDraft(drafts, { id: questionKey(ask), question: ask.text, words, done: true });
      else returned.push({ question, words });
    }
    return { ...held, drafts, ...(returned.length > 0 ? { returned: returned.slice(-ANSWERS_KEPT_IN_SESSION) } : {}), ...(line.failure === "uncertain" ? { uncertain: true as const } : {}) };
  }), book);
}

/** An answer taken back with no question left was read and is let go. */
export function dropReturned(book: PaneAnswerBook, session: string, at: number): PaneAnswerBook {
  return book.map((one) => {
    if (one.session !== session) return one;
    const returned = one.returned?.filter((_, index) => index !== at) ?? [];
    return { ...one, returned: returned.length > 0 ? returned : undefined };
  });
}

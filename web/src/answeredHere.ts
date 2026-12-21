// An answer sent from a bot's conversation to a question another thread asked (`답하기` on a card at the conversation's
// foot). It is that thread's message, which the thread keeps; where it was written it stands only until the conversation
// goes on, so the press is seen to have gone. The desktop's store and the phone's hold it alike.

import type { DeskMention } from "./snapshot";

/** `box` it was written in, the `thread` it went to, its words as sent, and the newest item the conversation held then. */
export type AnsweredHere = { box: string; thread: number; text: string; mentions: readonly DeskMention[]; after: number | null };

/** At most this many stand; past it the oldest goes. */
const ANSWERED_KEPT = 8;

export const keepAnswered = (kept: readonly AnsweredHere[], answer: AnsweredHere): readonly AnsweredHere[] => [...kept, answer].slice(-ANSWERED_KEPT);

/** The answers of `box` that still stand: the ones after which its conversation, whose newest item is `last`, got nothing new. */
export const answeredIn = (kept: readonly AnsweredHere[], box: string, last: number | null): readonly AnsweredHere[] => kept.filter((one) => one.box === box && one.after === last);

// What each Hide Bot box holds while the operator is elsewhere (contract B22): a bot's conversation box, each thread's
// box and each new thread not sent yet have words, a quote and kept files of their own, so one never takes another's.
// The window's memory alone, for as long as the page lives; the files picked into a box are its tray's
// (`deskComposer.ts`), kept under the same key.

import type { DeskThreadCall } from "./deskThreadCall";
import type { SentParts } from "./sentParts";
import type { DeskQuote } from "./deskQuote";
import type { DeskAgentId, DeskAttachment, DeskMention, DeskThreadAsk, DeskThreadRow, DeskThreadsSection } from "./snapshot";

/** What the operator is writing to Desk, kept while they go elsewhere: the words and the sessions and projects picked from the `@` menu. */
export type DeskDraft = { text: string; mentions: DeskMention[] };

/** One press, including the ids the tray gave the uploads. No bytes live here beyond the tray's own lifetime. */
export type DeskSend = SentParts<DeskDraft> & {
  readonly quote: DeskQuote | null;
  readonly call: Extract<DeskThreadCall, { send: unknown }>["send"] & { intent: string };
};

export type DeskBox = {
  draft: DeskDraft;
  /** The post the box's next message quotes (`인용해 답글`, `인용해 말하기`). */
  quote: DeskQuote | null;
  /** Files Hide holds for the box: a message taken back, or a send refused after hided took them, sent again as `kept` paths. */
  kept: readonly DeskAttachment[];
  /** Where the caret stood when the box was left, so a folded box pressed again goes on there; null at the words' end. */
  caret: number | null;
  /** Owned by the box across remounts. After a dropped answer only the same send may go under its key. */
  pending: { sent: DeskSend; waiting: boolean } | null;
  /** A refusal belongs to the sending box even when the operator is in another room. */
  refusal: string | null;
  /** The agent picked to go on with while the box's own is blocked and there was nothing to send (contract, Q-5): the next message goes with it. */
  next: DeskAgentId | null;
};

const NO_DRAFT: DeskDraft = { text: "", mentions: [] };
export const EMPTY_BOX: DeskBox = { draft: NO_DRAFT, quote: null, kept: [], caret: null, pending: null, refusal: null, next: null };

/** One pending card item per thread on this computer. The phone resets these with its drafts on a host switch. */
export type QuestionFolds = { foldedQuestions: Readonly<Record<number, number>> };

/**
 * Count folded threads, up to the core's usual thread budget (MAX_THREADS). Each list update releases all finished
 * entries. If even that many are still waiting, leave the next card open with a reason. Never evict a waiting card.
 * Reopening and replacing an item in the same thread always work.
 */
export const MAX_FOLDED_QUESTIONS = 1000;

export function questionFoldsFull(folds: QuestionFolds["foldedQuestions"], thread: number): boolean {
  return !(thread in folds) && Object.keys(folds).length >= MAX_FOLDED_QUESTIONS;
}

export function foldQuestion(thread: number, item: number | null) {
  return (state: QuestionFolds): QuestionFolds => {
    if (item !== null && questionFoldsFull(state.foldedQuestions, thread)) return state;
    const foldedQuestions = { ...state.foldedQuestions };
    if (item === null) delete foldedQuestions[thread];
    else foldedQuestions[thread] = item;
    return { foldedQuestions };
  };
}

type AskLine = Pick<DeskThreadAsk, "thread" | "id" | "since_unix_ms"> & { ask: Pick<DeskThreadAsk["ask"], "kind"> };

type AskRow = Pick<DeskThreadRow, "number" | "blocked" | "at_unix_ms">;
type AskLists = {
  asks?: AskLine[];
  resting?: AskLine[];
  unreadable?: boolean;
  rows?: AskRow[];
  live_rows?: AskRow[];
  sources?: AskRow[];
  bots?: { conversation?: { number: number; row?: AskRow } | AskRow | null }[];
};

/** A blocked queue also uses kind bot, keyed by the first queued message and dated to the thread's start. */
function blockedCall(section: AskLists, thread: number, since: number): boolean {
  const matches = (row?: AskRow) => row?.number === thread && row.blocked && row.at_unix_ms === since;
  return !!(section.rows?.some(matches) || section.live_rows?.some(matches) || section.sources?.some(matches)
    || section.bots?.some(({ conversation }) => conversation && matches("blocked" in conversation ? conversation : conversation.row)));
}

/** The complete ask lists decide which threads remain. A read card can be behind another call until it ends. */
export function standingFolds(folds: QuestionFolds["foldedQuestions"], section: AskLists) {
  const keys = Object.keys(folds);
  if (!keys.length || section.unreadable) return folds;
  const keep: Record<number, number> = {};
  for (const lines of [section.asks, section.resting]) {
    for (const { thread, id, ask, since_unix_ms } of lines ?? []) {
      const item = folds[thread];
      if (item === undefined || ask.kind === "question") continue;
      // Approvals, mission and session calls may cover the card. Only another bot item supersedes it.
      if (ask.kind !== "bot" || id === `desk:${thread}:${item}` || blockedCall(section, thread, since_unix_ms)) keep[thread] = item;
    }
  }
  return keys.length === Object.keys(keep).length ? folds : keep;
}

/** The message a thread starts from: its item in a bot's conversation. */
export type ThreadStart = { conversation: number; item: number };

const START_BOXES = "start:";

/** The key of a bot's conversation box, of a thread's, and of the new thread written from a message. */
export const botBox = (bot: string) => `bot:${bot}`;
export const threadBox = (thread: number) => `thread:${thread}`;
export const startBox = ({ conversation, item }: ThreadStart) => `${START_BOXES}${conversation}:${item}`;

/** Whether `key` is a new thread's box, whose dashed line stands under its message while it holds anything. */
export const isStartBox = (key: string) => key.startsWith(START_BOXES);

/** The message the new thread's box `key` starts from; null for any other box. */
export function boxStart(key: string): ThreadStart | null {
  const found = /^start:(\d+):(\d+)$/.exec(key);
  return found ? { conversation: Number(found[1]), item: Number(found[2]) } : null;
}

/** The bot whose lasting conversation thread number `thread` is; null for an ordinary thread. */
export function conversationBot(section: Pick<DeskThreadsSection, "bots"> | null | undefined, thread: number): string | null {
  return section?.bots?.find((one) => one.conversation?.number === thread)?.bot ?? null;
}

/** The box a message to thread number `thread` is written in: its bot's, for a bot's lasting conversation. */
export function boxOf(section: Pick<DeskThreadsSection, "bots"> | null | undefined, thread: number): string {
  const bot = conversationBot(section, thread);
  return bot === null ? threadBox(thread) : botBox(bot);
}

/**
 * Whether a box holds nothing worth keeping: its caret is nothing without words, but a new thread's key is kept while it
 * is held, so files alone (kept in their tray, not here) sent once and sent again still make one thread (contract B6).
 */
function boxEmpty(box: DeskBox): boolean {
  return box.draft.text === "" && box.draft.mentions.length === 0 && box.quote === null && box.kept.length === 0 && box.pending === null && box.refusal === null && box.next === null;
}

/**
 * `boxes` with `change` made to the box `key`, an emptied box let go at once. A refusal is about the words it kept, so it
 * goes with them once the operator clears them.
 */
export function changeBox(boxes: Readonly<Record<string, DeskBox>>, key: string, change: Partial<DeskBox>): Readonly<Record<string, DeskBox>> {
  const before = boxes[key] ?? EMPTY_BOX;
  const cleared = change.draft?.text.trim() === "" && before.draft.text.trim() !== "";
  const next = { ...before, ...(cleared ? { refusal: null } : {}), ...change };
  if (boxEmpty(next)) {
    if (!(key in boxes)) return boxes;
    return Object.fromEntries(Object.entries(boxes).filter(([one]) => one !== key));
  }
  return { ...boxes, [key]: next };
}

/** Words given back to a box (a message taken back, ■ before the answer began): before what it holds now, with their chips. */
export function givenBack(now: DeskDraft, back: DeskDraft, where: "before" | "after"): DeskDraft {
  if (now.text.trim() === "") return { text: back.text, mentions: [...back.mentions] };
  return where === "before"
    ? { text: `${back.text}\n${now.text}`, mentions: [...back.mentions, ...now.mentions] }
    : { text: `${now.text}\n${back.text}`, mentions: [...now.mentions, ...back.mentions] };
}

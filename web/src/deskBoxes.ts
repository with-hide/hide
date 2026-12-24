// What each Hide Bot box holds while the operator is elsewhere (contract B22): a bot's conversation box, each thread's
// box and each new thread not sent yet have words, a quote and kept files of their own, so one never takes another's.
// The window's memory alone, for as long as the page lives; the files picked into a box are its tray's
// (`deskComposer.ts`), kept under the same key.

import type { DeskThreadCall } from "./deskThreadCall";
import type { SentParts } from "./sentParts";
import type { DeskQuote } from "./deskQuote";
import type { DeskMention as ChipMention } from "./desk";
import type { DeskAgentId, DeskAttachment, DeskThreadRow, DeskThreadsSection } from "./snapshot";

/**
 * A bot picked from a box's `@` menu (PRD bot-to-bot-talk 3): its words hold it as `@<name>`, which is only drawn, and a
 * send carries its id as `to`, never as a mention the core reads.
 */
export type BotPick = { kind: "bot"; id: string; name: string };

/** What the `@` menu puts into a box: a session, a project or a thread the core reads in the words, or a bot. */
export type DraftMention = ChipMention | BotPick;

/** What the operator is writing to Desk, kept while they go elsewhere: the words and the sessions, projects and bots picked from the `@` menu. */
export type DeskDraft = { text: string; mentions: DraftMention[] };

/** One press, including the ids the tray gave the uploads. No bytes live here beyond the tray's own lifetime. */
export type DeskSend = SentParts<DeskDraft> & {
  readonly quote: DeskQuote | null;
  readonly call: Extract<DeskThreadCall, { send: unknown }>["send"] & { intent: string };
};

export type DeskBox = {
  draft: DeskDraft;
  /** The post the box's next message quotes (`답하기`, `인용해 말하기`). */
  quote: DeskQuote | null;
  /** Files Hide holds for the box: a message taken back, or a send refused after hided took them, sent again as `kept` paths. */
  kept: readonly DeskAttachment[];
  /** Where the caret stood when the box was left, so a folded box pressed again goes on there; null at the words' end. */
  caret: number | null;
  /**
   * Owned by the box across remounts. After a dropped answer only the same send may go under its key. `took`: the press
   * took the box's words with it, so what stands there since is another message's; a refusal gives them back.
   */
  pending: { sent: DeskSend; waiting: boolean; took?: boolean } | null;
  /** A refusal belongs to the sending box even when the operator is in another room. */
  refusal: string | null;
  /** The agent picked to go on with while the box's own is blocked and there was nothing to send (contract, Q-5): the next message goes with it. */
  next: DeskAgentId | null;
};

const NO_DRAFT: DeskDraft = { text: "", mentions: [] };
export const EMPTY_BOX: DeskBox = { draft: NO_DRAFT, quote: null, kept: [], caret: null, pending: null, refusal: null, next: null };

/** The words not taken yet: the box's, or while it is empty those a press on its way took out of it. A new thread's line stands for them. */
export const unsentDraft = (box: DeskBox): DeskDraft => (box.pending?.took && box.draft.text === "" ? box.pending.sent.draft : box.draft);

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

/**
 * Where a message ■ gave back stands, on the desktop and the phone alike: in its thread's box `own`, or, when the thread `leaves` with
 * it, in the box it was written in: the new thread's under the message it started from (`start`), else `bot`'s.
 */
export function stoppedBox(own: string, leaves: boolean, origin: DeskThreadRow["origin"], bot: string): { key: string; start: ThreadStart | null } {
  if (!leaves) return { key: own, start: null };
  const start = origin?.asked_in === "thread" ? { conversation: origin.conversation, item: origin.item } : null;
  return { key: start ? startBox(start) : botBox(bot), start };
}

/** What that box holds then: the message, what the leaving thread's own box held (`own`, empty for one that stays), and what stood `there`. */
export const withStopped = (there: DeskDraft, own: DeskDraft, back: DeskDraft): DeskDraft => givenBack(givenBack(there, own, "before"), back, "before");

/** Words given back to a box (a message taken back, ■ before the answer began): before what it holds now, with their chips. */
export function givenBack(now: DeskDraft, back: DeskDraft, where: "before" | "after"): DeskDraft {
  if (now.text.trim() === "") return { text: back.text, mentions: [...back.mentions] };
  if (back.text.trim() === "") return now;
  return where === "before"
    ? { text: `${back.text}\n${now.text}`, mentions: [...back.mentions, ...now.mentions] }
    : { text: `${now.text}\n${back.text}`, mentions: [...now.mentions, ...back.mentions] };
}

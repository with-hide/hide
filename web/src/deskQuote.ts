// `답하기` (PRD Hide Bot 2 D-29, B14): a post of a thread quoted over its reply box, sent as a Markdown quote ahead
// of the reply's words, and read back from a sent reply's words as the quote block over it. `인용해 말하기` (mission-135)
// quotes a thread the same way over its bot room's new-post box: the new post starts a thread that carries the quote.

import { chipMention, markedMention, namedMention, type DeskMention } from "./desk";
import { markdownPlainText } from "./markdownPlain";
import { deskAskItem } from "./ownAsks";
import type { DeskThreadPage } from "./snapshot";

/**
 * A post quoted over a box: the conversation item it is, who wrote it (null for the operator), when, and its first line;
 * `thread` is the thread it stands in when the box is another's, a room's new post quoting a thread, since an item's
 * number counts within its own thread.
 */
export type DeskQuote = {
  item: number; who: string | null; at_ms: number; line: string; thread?: number;
  /**
   * `답하기` on a question put it there: the question's id. The next message answers it, and one that names a `thread`
   * goes to that thread rather than to the box's own conversation.
   */
  asks?: string;
  /** The question's card, which the message names so that of several standing it answers this one; absent for a question that has none. */
  card?: number;
};

/** A quote read back from a sent post: its head as the sender wrote it, the thread it names (null for its own), the item and its line. */
export type SentQuote = { head: string; thread: number | null; item: number; line: string };

/** The most of a post's first line a quote carries; longer, it ends in `…`. */
export const QUOTE_LINE_MAX = 200;

/** A post's words as a person reads them: each mention token as its name (`@fixer`). */
export function namedText(text: string, mentions: readonly DeskMention[]): string {
  return mentions.reduce((words, mention) => words.split(markedMention(mention)).join(namedMention(mention)), text);
}

/**
 * The quote of item `item`'s words: their first line with words, mention tokens as their names and Markdown marks
 * dropped; a post that itself starts with a quote is quoted by its own words.
 */
export function quoteOf(item: number, who: string | null, at_ms: number, text: string, mentions: readonly DeskMention[] = []): DeskQuote {
  const named = namedText(splitQuote(text).words, mentions);
  const first = markdownPlainText(named).split("\n").map((one) => one.trim()).find((one) => one !== "") ?? "";
  const line = [...first].length > QUOTE_LINE_MAX ? `${[...first].slice(0, QUOTE_LINE_MAX - 1).join("")}…` : first;
  return { item, who, at_ms, line };
}

/**
 * `인용해 말하기`'s quote of thread `thread` from its newest page: its last reply with words, written by `bot`, else its
 * first post (the operator's, as the thread draws it).
 */
export function threadQuote(thread: number, page: Pick<DeskThreadPage, "head" | "items">, bot: string): DeskQuote {
  for (const item of [...page.items].reverse()) {
    if (item.kind !== "reply") continue;
    const quote = quoteOf(item.id, bot, item.at_ms, item.text, item.mentions.map(chipMention));
    if (quote.line !== "") return { ...quote, thread };
  }
  const { head } = page;
  return { ...quoteOf(head.item, null, head.at_unix_ms, head.text, head.mentions), thread };
}

/** Brackets and line breaks would end the head's link early, so a head holds neither. */
const plainHead = (head: string) => head.replace(/[[\]\n]/gu, "").trim();

/**
 * The words a post sends with its quote: a Markdown quote whose head links the quoted item (`#item-<id>`, or
 * `#thread-<n>-item-<id>` for another thread's), so the agent reads what the post answers and a window drawing it
 * finds the post, then the post's own words. `quoteWords` in `hide-core/src/desk/thread_store.rs` reads the same shape.
 */
export function quotedText(quote: DeskQuote, head: string, words: string): string {
  const place = quote.thread === undefined ? "" : `thread-${quote.thread}-`;
  return `> [${plainHead(head)}](#${place}item-${quote.item})\n> ${quote.line}\n\n${words}`;
}

/** A question's words on one line, no longer than a quote's. */
function questionLine(question: string): string {
  const line = question.replace(/\s+/gu, " ").trim();
  return [...line].length > QUOTE_LINE_MAX ? `${[...line].slice(0, QUOTE_LINE_MAX - 1).join("")}…` : line;
}

/** `답하기` on question `id` (`desk:<thread>:<item>`): its quote over a box; `thread` names the thread it stands in when the box is another's. */
export function questionQuote(question: { id: string; text: string; at_unix_ms: number }, thread?: number): DeskQuote | null {
  const item = deskAskItem(question.id);
  return item === null ? null : { item, who: null, at_ms: question.at_unix_ms, line: questionLine(question.text), asks: question.id, ...(thread === undefined ? {} : { thread }) };
}

/** The thread a box's message goes to because it answers a question asked there; null while it goes to the box's own place. */
export function answeredThread(quote: DeskQuote | null | undefined): number | null {
  return quote?.asks !== undefined && quote.thread !== undefined ? quote.thread : null;
}

/** A question of a session a message answers: its head as the sender wrote it, the question on one line and the words that answer it. */
export type SessionAnswer = { head: string; line: string; words: string };

const ANSWER_HEAD = /^> \[([^\]]*)\] (.+)$/su;

/**
 * The answers to a session's questions as one message typed into it: each question on a line of its own, a blank line,
 * then the operator's words, one after another, so the agent reads which of its questions each answers and the core
 * closes those alone (`named_questions` in `hide-core/src/session_answer.rs`; `contracts/fixtures/session-answer.json`
 * holds the two equal). A line of the words that opens as a question's does gets one `\` before it, so it is never read as one.
 */
export function sessionAnswers(answers: readonly { question: string; words: string }[], head: string): string {
  return answers.map(({ question, words }) => `> [${plainHead(head)}] ${questionLine(question)}\n\n${words.replace(/^\\*> \[/gmu, "\\$&")}`).join("\n\n");
}

/** The questions a session message answers, each with its words; none for a message that does not begin with one. */
export function splitSessionAnswers(text: string): SessionAnswer[] {
  const lines = text.split("\n");
  const heads = lines.flatMap((line, at) => {
    const found = (at === 0 || lines[at - 1] === "") && !lines[at + 1] ? ANSWER_HEAD.exec(line) : null;
    return found ? [{ at, head: found[1]!, line: found[2]! }] : [];
  });
  if (heads[0]?.at !== 0) return [];
  return heads.map(({ at, head, line }, index) => ({
    head, line, words: lines.slice(at + 2, index + 1 < heads.length ? heads[index + 1]!.at - 1 : undefined).join("\n").replace(/^\\(?=\\*> \[)/gmu, ""),
  }));
}

/** A session message's own words, the questions it answers left out: what is copied and called back with ↑. */
export function answeringWords(text: string): string {
  const answers = splitSessionAnswers(text);
  return answers.length > 0 ? answers.map(({ words }) => words).filter((words) => words !== "").join("\n\n") : text;
}

const SENT_QUOTE = /^> \[([^\]\n]*)\]\(#(?:thread-(\d+)-)?item-(\d+)\)\n> ([^\n]*)\n\n/u;

/** A sent post's quote and the words after it; a post that starts with no quote of this shape has none. */
export function splitQuote(text: string): { quote: SentQuote | null; words: string } {
  const found = SENT_QUOTE.exec(text);
  if (!found) return { quote: null, words: text };
  const thread = found[2] === undefined ? null : Number(found[2]);
  return { quote: { head: found[1]!, thread, item: Number(found[3]), line: found[4]! }, words: text.slice(found[0].length) };
}

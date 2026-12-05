// `인용해 답글` (PRD Hide Bot 2 D-29, B14): a post of a thread quoted over its reply box, sent as a Markdown quote ahead
// of the reply's words, and read back from a sent reply's words as the quote block over it.

import { markedMention, namedMention, type DeskMention } from "./desk";
import { markdownPlainText } from "./markdownPlain";

/** A post quoted over a thread's reply box: the conversation item it is, who wrote it (null for the operator), when, and its first line. */
export type DeskQuote = { item: number; who: string | null; at_ms: number; line: string };

/** A quote read back from a sent reply: its head as the sender wrote it, the item it names, and its line. */
export type SentQuote = { head: string; item: number; line: string };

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

/** Brackets and line breaks would end the head's link early, so a head holds neither. */
const plainHead = (head: string) => head.replace(/[[\]\n]/gu, "").trim();

/**
 * The words a reply sends with its quote: a Markdown quote whose head links the quoted item (`#item-<id>`), so the
 * agent reads what the reply answers and a window drawing the reply finds the post, then the reply's own words.
 */
export function quotedText(quote: DeskQuote, head: string, words: string): string {
  return `> [${plainHead(head)}](#item-${quote.item})\n> ${quote.line}\n\n${words}`;
}

const SENT_QUOTE = /^> \[([^\]\n]*)\]\(#item-(\d+)\)\n> ([^\n]*)\n\n/u;

/** A sent reply's quote and the words after it; a reply that starts with no quote of this shape has none. */
export function splitQuote(text: string): { quote: SentQuote | null; words: string } {
  const found = SENT_QUOTE.exec(text);
  if (!found) return { quote: null, words: text };
  return { quote: { head: found[1]!, item: Number(found[2]), line: found[3]! }, words: text.slice(found[0].length) };
}

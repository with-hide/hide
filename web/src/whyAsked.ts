// Why a question was asked, out of the message that asked it (docs/ui-behavior/pane-asks.md): the paragraph that holds
// its sentence, in the agent's own words, with the sentence to light, and what stands before and after it.

import { markdownPlainText, sentenceIn } from "./markdownPlain";

export type WhyAsked = {
  /** The paragraph before the question's own, when that one is nothing but the question: it is what says why. */
  lead: string | null;
  /** The question's paragraph, its Markdown marks dropped, and where the question stands in it. */
  words: string;
  asks: { from: number; to: number } | null;
  /** The rest of the message, as the Markdown it is; null where cutting it there would break it. */
  before: string | null;
  after: string | null;
};

/** A block whose lines mean nothing out of it. */
const NOT_PROSE = /^\s*(?:```|~~~|\||#{1,6}\s)/u;

/** Whether `text` says anything, a list's or a rule's marks apart. */
const says = (text: string) => /[\p{L}\p{N}]/u.test(text);

export function whyAsked(message: string, question: { text: string; quote?: string }): WhyAsked | null {
  const parts = [...message.matchAll(/(?:(?!\n[ \t]*\n)[\s\S])+/gu)].map((found) => ({ text: found[0], from: found.index, to: found.index + found[0].length })).filter((part) => says(part.text));
  const sentences = [question.quote, question.text].filter((one): one is string => Boolean(one)).flatMap((one) => [one, markdownPlainText(one)]);
  const holding = (text: string) => sentences.map((sentence) => sentenceIn(text, sentence)).find((found) => found !== null) ?? null;
  const at = parts.findIndex((part) => holding(part.text) ?? holding(markdownPlainText(part.text)));
  const part = parts[at];
  // A message without the sentence says nothing of this question: its other paragraphs are about others.
  if (!part) return null;
  const words = markdownPlainText(part.text);
  const asks = holding(words);
  const alone = asks !== null && !says(words.slice(0, asks.from) + words.slice(asks.to));
  const previous = alone ? parts[parts.indexOf(part) - 1] : undefined;
  const before = message.slice(0, part.from);
  const inFence = (before.match(/^\s*(?:```|~~~)/gmu) ?? []).length % 2 === 1;
  return {
    lead: previous && !NOT_PROSE.test(previous.text) ? markdownPlainText(previous.text) : null,
    words,
    asks,
    before: inFence ? null : before,
    after: inFence ? null : message.slice(part.to),
  };
}

/** Whether the message says more than the short form shows. */
export function saysMore({ lead, before, after }: WhyAsked): boolean {
  if (before === null || after === null) return true;
  return says(after) || (lead === null ? says(before) : says(markdownPlainText(before).slice(0, -lead.length)));
}

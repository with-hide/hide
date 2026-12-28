// A stretch of words lit for a moment: the sentence a question line pressed (Doop N3 가), or a find's hit. One look and one
// rule wherever words are lit, plain (`LitStretch`) or in the editor's Markdown (`LIT_CLASS`, `MarkdownText`).

import { cn } from "../lib/utils";

/** The lit stretch, by offsets into the text it is in. */
export type MarkdownMark = { from: number; to: number };

/** The question colour at a quarter (operator 2026-12-07, 30% strained the eyes). */
export const LIT_CLASS = "rounded-xs bg-open-ask/25";

/** Whether `mark` lights any of the letters from `from` to `to`. */
export const lights = (mark: MarkdownMark | null, from: number, to: number): mark is MarkdownMark => mark !== null && mark.to > from && mark.from < to;

/** Plain words with the stretch `mark` covers lit, as a find lights its term (`MarkedWords`); a stretch outside them lights nothing. */
export function LitStretch({ text, mark }: { text: string; mark: MarkdownMark | null }) {
  if (!lights(mark, 0, text.length)) return <>{text}</>;
  const [start, end] = [Math.max(mark.from, 0), Math.min(mark.to, text.length)];
  return (
    <>
      {text.slice(0, start)}
      <mark className={cn(LIT_CLASS, "text-inherit")} data-markdown-lit="true">{text.slice(start, end)}</mark>
      {text.slice(end)}
    </>
  );
}

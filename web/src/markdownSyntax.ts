// The one Markdown grammar every surface reads an agent's words with: the
// phone's renderer, the editor's Markdown view (Desk's answers, a file
// document, an issue's body) and the plain-words preview. GFM, and emphasis
// read by the CJK-friendly amendment to CommonMark
// (https://github.com/tats-u/markdown-cjk-friendly/blob/main/specification.md):
// CommonMark leaves `**원칙 지도(18번)**도` as stars, because a closing run
// after punctuation must be followed by a space or punctuation, and Korean,
// Chinese and Japanese put a particle or the next word right there.
//
// The amendment's packages exist for micromark, markdown-it and Marked, not
// for Lezer, so the delimiter test of `micromark-extension-cjk-friendly` is
// read here over Lezer's inline context, with that project's own character
// classes (`micromark-extension-cjk-friendly-util`); Lezer still pairs the
// runs (its rule of three, `***`, nesting) as it pairs its own.

import { GFM, parser, type DelimiterType, type InlineContext, type MarkdownConfig } from "@lezer/markdown";
import { classifyCharacter, classifyPrecedingCharacter, isCjk, isCjkOrIvs, isNonCjkPunctuation, isSpaceOrPunctuation, isUnicodeWhitespace } from "micromark-extension-cjk-friendly-util";

const ASTERISK = 42;
const UNDERSCORE = 95;

/**
 * Lezer's own delimiter types for `*` and `_`, which its pairing step knows as emphasis by identity. They are not
 * exported, so a probe parse reads them back through the public `getDelimiterAt`: in `*_x` the built-in emphasis
 * parser has made delimiter 0 of `*` and delimiter 1 of `_` by the time the probe sees `x`.
 */
function lezerEmphasisTypes(): Record<number, DelimiterType> {
  let found: Record<number, DelimiterType> | null = null;
  parser
    .configure({
      parseInline: [
        {
          name: "EmphasisTypeProbe",
          after: "Emphasis",
          parse(cx, next) {
            if (next === "x".charCodeAt(0) && !found) {
              const asterisk = cx.getDelimiterAt(0);
              const underscore = cx.getDelimiterAt(1);
              if (asterisk && underscore) found = { [ASTERISK]: asterisk.type, [UNDERSCORE]: underscore.type };
            }
            return -1;
          },
        },
      ],
    })
    .parse("*_x");
  if (!found) throw new Error("markdown: Lezer's emphasis delimiter types could not be read; its inline parser changed");
  return found;
}

const EMPHASIS_TYPES = lezerEmphasisTypes();

function isHighSurrogate(code: number): boolean {
  return code >= 0xd800 && code <= 0xdbff;
}

function isLowSurrogate(code: number): boolean {
  return code >= 0xdc00 && code <= 0xdfff;
}

/** The code point that ends at `pos`, a surrogate pair read as one; `null` at the start of the inline text. */
function codePointBefore(cx: InlineContext, pos: number): number | null {
  if (pos <= cx.offset) return null;
  const last = cx.char(pos - 1);
  if (isLowSurrogate(last) && pos - 2 >= cx.offset) {
    const high = cx.char(pos - 2);
    if (isHighSurrogate(high)) return (high - 0xd800) * 0x400 + (last - 0xdc00) + 0x10000;
  }
  return last;
}

/** The code point that starts at `pos`; `null` at the end of the inline text. */
function codePointAt(cx: InlineContext, pos: number): number | null {
  if (pos >= cx.end) return null;
  return cx.slice(pos, Math.min(pos + 2, cx.end)).codePointAt(0) ?? null;
}

/**
 * A run of `*` or `_`, its opening and closing decided as `micromark-extension-cjk-friendly`'s attention tokenizer
 * decides them (its `tokenizeAttention`, version 2.0.2), less its clause for other attention markers, which Lezer's
 * strikethrough reads on its own.
 */
function cjkFriendlyEmphasis(cx: InlineContext, next: number, start: number): number {
  if (next !== ASTERISK && next !== UNDERSCORE) return -1;
  let end = start + 1;
  while (cx.char(end) === next) end++;
  const previous = codePointBefore(cx, start);
  const beforePrimary = classifyPrecedingCharacter(classifyCharacter(previous), () => (previous === null ? null : codePointBefore(cx, start - (previous > 0xffff ? 2 : 1))), previous);
  const following = codePointAt(cx, end);
  const after = classifyCharacter(following);

  const beforeNonCjkPunctuation = isNonCjkPunctuation(beforePrimary);
  const beforeMarker = previous === ASTERISK || previous === UNDERSCORE;
  const beforeSpaceOrNonCjkPunctuation = beforeNonCjkPunctuation || isUnicodeWhitespace(beforePrimary) || beforeMarker;
  const afterNonCjkPunctuation = isNonCjkPunctuation(after);
  const afterMarker = following === ASTERISK || following === UNDERSCORE;
  const afterSpaceOrNonCjkPunctuation = afterNonCjkPunctuation || isUnicodeWhitespace(after) || afterMarker;

  const open = !afterSpaceOrNonCjkPunctuation || (afterNonCjkPunctuation && (beforeSpaceOrNonCjkPunctuation || isCjkOrIvs(beforePrimary)));
  const close = !beforeSpaceOrNonCjkPunctuation || (beforeNonCjkPunctuation && (afterSpaceOrNonCjkPunctuation || isCjk(after)));
  const canOpen = next === ASTERISK ? open : open && (isSpaceOrPunctuation(beforePrimary) || !close);
  const canClose = next === ASTERISK ? close : close && (isSpaceOrPunctuation(after) || !open);
  return cx.addDelimiter(EMPHASIS_TYPES[next]!, start, end, canOpen, canClose);
}

/** Lezer's `Emphasis` inline parser, replaced by name. */
const CjkFriendlyEmphasis: MarkdownConfig = { parseInline: [{ name: "Emphasis", parse: cjkFriendlyEmphasis }] };

/** The extensions every Markdown surface configures Lezer with, the editor's language pack included. */
export const markdownExtensions = [GFM, CjkFriendlyEmphasis];

export const markdownSyntax = parser.configure(markdownExtensions);

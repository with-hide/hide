// Talk mode's self-hearing (docs/ui-behavior/voice-input.md, Talk mode): on a laptop's speakers the microphone hears the
// answer being read, the engine writes it down, and that phrase must not stop the reading as if the person spoke. The
// system voice plays outside the page's audio graph, so echo cancellation cannot be counted on: a phrase heard while
// reading, or just after, is compared with the sentences being read, and one made mostly of their letters is the echo.
//
// The comparison is by pairs of letters after spacing, punctuation and case are dropped, so Korean spacing, Whisper's
// punctuation and a split between two phrases do not matter; a few words it spelt another way (a number as digits or as
// words, an English name in Hangul) leave most pairs in place.

/** The share of a phrase's letter pairs found in the sentences being read at which it counts as their echo. */
export const ECHO_SHARE = 0.5;

/** The letters and digits of `text`, lower case, nothing else. */
function letters(text: string): string {
  return text.normalize("NFKC").toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
}

/** Each pair of neighbouring letters; a single letter stands for itself. */
function pairs(text: string): string[] {
  const chars = [...letters(text)];
  if (chars.length === 1) return chars;
  return chars.slice(1).map((char, index) => chars[index] + char);
}

/** Whether `phrase` is the reading heard back: most of its letter pairs are in `reading` (the sentences read just now). */
export function isEcho(phrase: string, reading: readonly string[]): boolean {
  const heard = pairs(phrase);
  // A phrase with no letters (a cough the engine wrote as `...`) is nothing the person said.
  if (heard.length === 0) return true;
  const read = reading.map(letters).join("");
  const source = new Set([...pairs(read), ...[...read]]);
  const found = heard.filter((pair) => source.has(pair)).length;
  return found / heard.length >= ECHO_SHARE;
}

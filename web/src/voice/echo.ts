// Talk mode's self-hearing (docs/ui-behavior/voice-input.md, Talk mode): on a laptop's speakers the microphone hears the
// answer being read, the engine writes it down, and that phrase must not stop the reading as if the person spoke. The
// system voice plays outside the page's audio graph, so echo cancellation cannot be counted on: a phrase heard while
// reading, or just after, is compared with the sentences being read, and one made mostly of their words is the echo.
//
// Words in Latin letters and numbers are compared whole, case and punctuation dropped. Hangul, kanji, kana and hanzi are
// compared by pairs of neighbouring letters with the spaces taken out, since the engine spaces Korean its own way and
// Chinese and Japanese have none; a few words spelt another way (a number as digits or as words, an English name in
// Hangul) leave most of a phrase in place.

/** The share of a phrase's units found in the sentences being read at which it counts as their echo. */
export const ECHO_SHARE = 0.5;
/**
 * A phrase of fewer units than this is judged whole: while the voice reads, it is the echo only when its letters stand,
 * in order, in what is read, since a short question can share half its units with the answer (`설치 됐어?` after
 * `설치까지 됐어요`, `첫 번째 걸로` after `첫 번째 방법과 두 번째 방법 중`); once the reading has ended it is the person's,
 * who most often answers by quoting the choice (`B안`).
 */
export const SHORT_UNITS = 6;

/** English words every sentence shares, left out of the comparison so they never make a person's question the echo. */
const COMMON = new Set("a an the is are was were be been am it its this that these those to of in on at by for from with as and or but if so not no yes do does did i you he she we they me us my your our what which who how when where why there here can will would should could about then than one ones".split(" "));

const WORD = /[\p{Script=Latin}\p{N}]+/gu;
const DENSE = /[\p{Script=Hangul}\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/gu;

/** What a text is compared by: its Latin words and numbers but the common ones, and the pairs of its Hangul and CJK letters. */
function units(text: string): string[] {
  const plain = text.normalize("NFKC").toLowerCase();
  const words = (plain.match(WORD) ?? []).filter((word) => !COMMON.has(word));
  const dense = plain.match(DENSE) ?? [];
  const pairs = dense.length === 1 ? dense : dense.slice(1).map((char, index) => dense[index]! + char);
  return [...words, ...pairs];
}

/** The letters and digits of `text`, lower case, nothing else. */
function letters(text: string): string {
  return text.normalize("NFKC").toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
}

/**
 * Whether `phrase` is the reading heard back: most of its units are in `reading`, the sentences of the answers read
 * lately; a short one only while the voice still reads (`reads`) and only standing whole in them.
 */
export function isEcho(phrase: string, reading: readonly string[], reads: boolean): boolean {
  // A phrase with no letters (a cough the engine wrote as `...`) is nothing the person said.
  if (letters(phrase) === "") return true;
  const heard = units(phrase);
  if (heard.length < SHORT_UNITS) return reads && reading.map(letters).join("").includes(letters(phrase));
  const source = new Set(units(reading.join(" ")));
  const found = heard.filter((unit) => source.has(unit)).length;
  return found / heard.length >= ECHO_SHARE;
}

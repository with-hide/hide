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
 * A phrase of fewer units than this, counting every word, or of fewer than `CONTENT_UNITS` once the common words are
 * left out, is short: a share of so few units says little, so it is judged by what it is. While the voice reads it is
 * the echo when it stands whole in what is read, or when more than half of its units are there (the engine may spell
 * one word of it another way, `세 개예요` for `3개예요`). Once the reading has ended it is the echo only when it ends one
 * of the sentences just read, which the engine may write down after the voice stopped, on a processor without a GPU
 * several seconds late (`네, 맞아요.`, `완료했어요.`, `Done`); a short reply quoting from the middle of a sentence
 * (`B안`) or reusing the answer's words is the person's.
 */
export const SHORT_UNITS = 6;
export const CONTENT_UNITS = 3;

/** English words every sentence shares, left out of the share so they never make a person's question the echo. */
const COMMON = new Set("a an the is are was were be been am it its this that these those to of in on at by for from with as and or but if so not no yes do does did i you he she we they me us my your our what which who how when where why there here can will would should could about then than one ones".split(" "));

const WORD = /[\p{Script=Latin}\p{N}]+/gu;
const DENSE = /[\p{Script=Hangul}\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/gu;

/** What a text is compared by: its Latin words and numbers, and the pairs of its Hangul and CJK letters; `content` leaves the common words out. */
function units(text: string, content: boolean): string[] {
  const plain = text.normalize("NFKC").toLowerCase();
  const words = (plain.match(WORD) ?? []).filter((word) => !content || !COMMON.has(word));
  const dense = plain.match(DENSE) ?? [];
  const pairs = dense.length === 1 ? dense : dense.slice(1).map((char, index) => dense[index]! + char);
  return [...words, ...pairs];
}

/** The letters and digits of `text`, lower case, nothing else. */
function letters(text: string): string {
  return text.normalize("NFKC").toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
}

/** The share of `heard` found in `source`. */
function share(heard: readonly string[], source: ReadonlySet<string>): number {
  return heard.length === 0 ? 0 : heard.filter((unit) => source.has(unit)).length / heard.length;
}

/**
 * Whether `phrase` is the reading heard back. `reading` is the sentences of the answers read lately, the one just read
 * last; `reads` says the voice still reads (see `SHORT_UNITS` for a short phrase); a longer one is the echo when half or
 * more of its units, the common words left out, are in what was read.
 */
export function isEcho(phrase: string, reading: readonly string[], reads: boolean): boolean {
  const said = letters(phrase);
  // A phrase with no letters (a cough the engine wrote as `...`) is nothing the person said.
  if (said === "") return true;
  const read = reading.map(letters).join("");
  const all = units(phrase, false);
  const content = units(phrase, true);
  if (all.length < SHORT_UNITS || content.length < CONTENT_UNITS) {
    // After the end: the close of any sentence read, where the voice paused and the engine cut its phrase.
    if (!reads) return reading.some((_, at) => reading.slice(0, at + 1).map(letters).join("").endsWith(said));
    return read.includes(said) || share(content, new Set(units(reading.join(" "), true))) > ECHO_SHARE;
  }
  return share(content, new Set(units(reading.join(" "), true))) >= ECHO_SHARE;
}

// Reading an answer aloud in talk mode (docs/ui-behavior/voice-input.md, Talk mode), with the system's own voice through
// the page's Web Speech `speechSynthesis`: macOS's and Windows's voices, and on Linux one the system has installed. What
// is read is the answer's plain words, sentence by sentence (`speechParts`): a code block or a table is said as one short
// word, a long path or inline code as its last part, a link as its words or its host. The answer is read once it is
// whole: its post lands only finished, and reading from the first word would mean reading a draft the agent may change.

/** The sentences of one answer read at most, so a long report does not hold the person for minutes; the rest is said to be on the screen. */
export const SPEECH_MAX_CHARS = 3000;
/** How long a page waits for its voices to load before it reads none (Chromium lists them after `voiceschanged`). */
export const VOICES_WAIT_MS = 1500;
/** How long a reading may take to start its first sentence before it counts as failed: a speech engine that never answers must not hold talk in 읽는 중. */
export const READ_START_MS = 5000;
/** Inline code or a path read whole up to this many characters; a longer one says its last part. */
const SHORT_CODE = 24;

/** The words said in a skipped thing's place, in the interface's language. */
export type SpeechWords = { code: string; table: string; rest: string };

/** A path's last part (`web/src/voice/talk.ts` → `talk.ts`), or the words as they are. */
function lastPart(words: string): string {
  const parts = words.split(/[\\/]/u).filter(Boolean);
  return parts.length > 1 ? parts[parts.length - 1]! : words;
}

/**
 * A word with slashes as it is said: a path (two or more separators, a drive, `~` or `.` before it, or a file name at
 * its end) says its file; a date or a fraction (`2026/12/19`, `1/2/3`), capitals joined (`TCP/IP/UDP`) and two words
 * joined (`and/or`) are read as they are.
 */
function pathWord(word: string): string {
  const [, core = word, tail = ""] = /^(.*?)([.,;:!?)]*)$/u.exec(word) ?? [];
  // A date or a fraction may carry a particle after it (`2026/12/19에`): digits and separators, then no separator.
  if (!/[\\/]/u.test(core) || /^\d[\d\\/.:-]*[^\\/]*$/u.test(core) || /^[A-Z0-9]+(?:[\\/][A-Z0-9]+)+$/u.test(core)) return word;
  const separators = core.match(/[\\/]/gu)?.length ?? 0;
  const anchored = /^(?:~|\.{1,2}|[A-Za-z]:)?[\\/]/u.test(core) || /^[A-Za-z]:\\/u.test(core);
  const file = /\.[A-Za-z0-9]{1,8}$/u.test(core);
  return separators >= 2 || anchored || file ? lastPart(core) + tail : word;
}

/** Inline code as it is said: short words whole, a path or a long one its last part. */
function codeWords(code: string): string {
  const trimmed = code.trim();
  if (/[\\/]/u.test(trimmed) && !/\s/u.test(trimmed)) {
    const said = pathWord(trimmed);
    if (said !== trimmed) return said;
  }
  return trimmed.length <= SHORT_CODE ? trimmed : "";
}

/** A link's host (`https://github.com/a/b` → `github.com`). */
function hostOf(url: string): string {
  try {
    return new URL(url).host.replace(/^www\./u, "");
  } catch {
    return "";
  }
}

/** One line's words without markdown's marks. */
function plainLine(line: string): string {
  return (
    line
      // Hide's chips in an answer: `@session(<pane> <name>)`, `@mission(<id> <title>)`, `@project(<path> <name>)` say their name.
      .replace(/@(?:session|mission|thread|automation|project)\(\S+ ([^)]*)\)/gu, "$1")
      .replace(/!\[([^\]]*)\]\([^)]*\)/gu, "$1")
      .replace(/\[([^\]]+)\]\([^)]*\)/gu, "$1")
      .replace(/`([^`]+)`/gu, (_, code: string) => codeWords(code))
      .replace(/<?(https?:\/\/[^\s>)]+)>?/gu, (_, url: string) => hostOf(url))
      // Inline HTML says only its text.
      .replace(/<\/?[A-Za-z][^>]*>/gu, "")
      .replace(/\S*[\\/]\S*/gu, (word) => pathWord(word))
      .replace(/^\s{0,3}(?:#{1,6}\s+|>\s?|[-*+]\s+(?:\[[ xX]\]\s+)?|\d+[.)]\s+)/u, "")
      .replace(/(\*\*|__|~~|\*|_)(\S(?:.*?\S)?)\1/gu, "$2")
      .replace(/\s+/gu, " ")
      .trim()
  );
}

/** A line's sentences: split after `.`, `!`, `?` and their full-width forms. */
function sentences(line: string): string[] {
  return line
    .split(/(?<=[.!?。！？])\s+|(?<=[。！？])/u)
    .map((one) => one.trim())
    .filter((one) => /[\p{L}\p{N}]/u.test(one));
}

/** An answer's plain words as the sentences read one after another (see the head of this file). */
export function speechParts(markdown: string, words: SpeechWords): string[] {
  const parts: string[] = [];
  let fence: string | null = null;
  let table = false;
  const lines = markdown.split(/\r?\n/u);
  // A table's divider row (`---|:---:`), with or without the pipes at its ends, marks the header above it as a table too.
  const divider = (line: string | undefined) => line !== undefined && /\|/u.test(line) && /^\s*\|?\s*:?-{3,}:?\s*(?:\|\s*:?-{3,}:?\s*)+\|?\s*$/u.test(line);
  for (const [index, raw] of lines.entries()) {
    const line = raw.trimEnd();
    const opens = /^\s{0,3}(`{3,}|~{3,})/u.exec(line);
    if (fence !== null) {
      if (opens && opens[1]!.startsWith(fence)) fence = null;
      continue;
    }
    if (opens) {
      fence = opens[1]!;
      parts.push(words.code);
      continue;
    }
    if (/^\s*\|/u.test(line) || divider(line) || divider(lines[index + 1]) || (table && /\|/u.test(line))) {
      if (!table) parts.push(words.table);
      table = true;
      continue;
    }
    table = false;
    if (/^\s*(?:-{3,}|\*{3,}|_{3,})\s*$/u.test(line)) continue;
    parts.push(...sentences(plainLine(line)));
  }
  let total = 0;
  const kept: string[] = [];
  for (const part of parts) {
    total += part.length;
    if (total > SPEECH_MAX_CHARS) {
      kept.push(words.rest);
      break;
    }
    kept.push(part);
  }
  return kept;
}

/** The language a sentence is read in, by the script most of its letters are in; Latin letters read as English. */
export function speechLanguage(text: string): string {
  const count = (pattern: RegExp) => text.match(pattern)?.length ?? 0;
  const scripts: [string, number][] = [
    ["ko-KR", count(/\p{Script=Hangul}/gu)],
    ["ja-JP", count(/[\p{Script=Hiragana}\p{Script=Katakana}]/gu) * 3],
    ["zh-CN", count(/\p{Script=Han}/gu)],
    ["en-US", count(/\p{Script=Latin}/gu) / 4],
  ];
  // Japanese writes kanji with its kana: any kana outweighs the Han letters around it.
  const [language] = scripts.reduce((best, one) => (one[1] > best[1] ? one : best));
  return language;
}

/** The page's speech, or a test's stand-in. */
export type SpeechHost = {
  speak(utterance: SpeechSynthesisUtterance): void;
  cancel(): void;
  getVoices(): SpeechSynthesisVoice[];
  addEventListener(type: "voiceschanged", listener: () => void): void;
  removeEventListener(type: "voiceschanged", listener: () => void): void;
};
/** Makes an utterance of `text`; a test's stand-in when the page has none. */
export type UtteranceMaker = (text: string) => SpeechSynthesisUtterance;

let host: SpeechHost | null = typeof window !== "undefined" && "speechSynthesis" in window ? window.speechSynthesis : null;
let utterance: UtteranceMaker = (text) => new SpeechSynthesisUtterance(text);

/** Puts a stand-in for the page's speech, or none (a test); answers what it replaced. */
export function configureSpeech(next: { host: SpeechHost | null; utterance?: UtteranceMaker }): SpeechHost | null {
  const before = host;
  host = next.host;
  if (next.utterance) utterance = next.utterance;
  return before;
}

/**
 * Whether this page can read aloud: a speech interface with at least one voice, waited for up to `VOICES_WAIT_MS` since
 * a page lists its voices only after it loads them. Linux without a speech service lists none.
 */
export function voicesReady(): Promise<boolean> {
  const speech = host;
  if (!speech) return Promise.resolve(false);
  if (speech.getVoices().length > 0) return Promise.resolve(true);
  return new Promise((resolve) => {
    const done = () => {
      window.clearTimeout(timer);
      speech.removeEventListener("voiceschanged", done);
      resolve(speech.getVoices().length > 0);
    };
    const timer = window.setTimeout(done, VOICES_WAIT_MS);
    speech.addEventListener("voiceschanged", done);
  });
}

/** How a reading ended: every sentence read, stopped (the person spoke, the talk ended), or the voice failed. */
export type ReadEnd = "done" | "stopped" | "failed";

/** Each reading's number: a stopped one's late events change nothing. */
let reading = 0;
/** This page has a reading under way, so a stop has something of its own to cancel. */
let speaking = false;

/**
 * Reads `parts` one after another, each in the language of its own letters (`speechLanguage`) with a voice of that
 * language where the system has one, else its default voice, which `onNoVoice` is told of once per language. `onEnd` is
 * told once as the reading ends by itself (read through, or the voice failed, or it did not start within
 * `READ_START_MS`); one `stopReading` ends says nothing more. A reading already under way is stopped first.
 */
export function readAloud(parts: readonly string[], onEnd: (end: ReadEnd, why?: string) => void, onNoVoice?: (language: string) => void): void {
  const speech = host;
  stopReading();
  const number = ++reading;
  if (!speech || parts.length === 0) {
    onEnd(speech ? "done" : "failed", speech ? undefined : "no speech");
    return;
  }
  speaking = true;
  const voices = speech.getVoices();
  const missing = new Set<string>();
  const voiceOf = (language: string) => {
    const prefix = language.split("-")[0]!;
    const voice = voices.find((one) => one.lang.replace("_", "-").toLowerCase().startsWith(prefix)) ?? null;
    if (!voice && !missing.has(language)) {
      missing.add(language);
      onNoVoice?.(language);
    }
    return voice;
  };
  let left = parts.length;
  const over = () => {
    reading += 1;
    speaking = false;
    window.clearTimeout(starting);
  };
  const fail = (why: string) => {
    if (number !== reading) return;
    over();
    speech.cancel();
    onEnd("failed", why);
  };
  const starting = window.setTimeout(() => fail("no start"), READ_START_MS);
  for (const part of parts) {
    const said = utterance(part);
    const language = speechLanguage(part);
    said.lang = language;
    const voice = voiceOf(language);
    if (voice) said.voice = voice;
    said.onstart = () => {
      if (number === reading) window.clearTimeout(starting);
    };
    said.onend = () => {
      left -= 1;
      if (number === reading && left === 0) {
        over();
        onEnd("done");
      }
    };
    said.onerror = (event) => {
      if (number !== reading) return;
      // `interrupted` and `canceled` are a stop this page asked for.
      if (event.error === "interrupted" || event.error === "canceled") {
        over();
        speech.cancel();
        onEnd("stopped", event.error);
        return;
      }
      fail(event.error);
    };
    speech.speak(said);
  }
}

/** Stops what this page reads; its late events change nothing. Another page's reading, in another window, is left alone. */
export function stopReading(): void {
  reading += 1;
  if (!speaking) return;
  speaking = false;
  host?.cancel();
}

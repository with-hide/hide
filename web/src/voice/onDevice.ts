// Dictation and talk mode with the device's own speech recognition (docs/ui-behavior/voice-input.md, On the phone): the
// phone app has no daemon of its own, so its recognizer takes the engine's place in `dictation.ts` (`OwnVoice`), on the
// same store, with the same talk hooks and the same lines under the box. No sound reaches the page or the computer: the
// recognizer answers words, which fill the box or go as an ordinary message.
//
// The recognizer differs from the engine in three ways this controller absorbs. It sends the session's whole transcript
// each time it revises it, word by word, rather than final phrases: the words stand as one phrase whose last word may
// still change (`tentative`). It says nothing at a pause: a talk turn ends after `PAUSE_MS` with no new word, the
// engine's end of utterance. And it keeps listening while the phone reads aloud: what it heard of the reading is cut from
// the front of the turn (`echoWords`) by talk's own echo test, and the person's first words stop the reading.
//
// A dictation is heard twice where it can be: the phone's recognizer writes the words while the person speaks, and the
// open computer's engine (`Computer`), which hears the same sound, writes the ones that go in the box. ✓ waits
// `COMPUTER_WAIT_MS` for the computer's while the phone has words of its own; a computer that is off, busy, without its
// model or late leaves the phone's. A phone that cannot do both at once, or whose recognizer cannot run, gives the
// microphone to the computer alone, and the words then come phrase by phrase.

import { useShellStore } from "../store";
import { LEVELS, setOwnVoice, talkHooksNow, useVoiceStore, type VoiceLineKind, type VoiceMode, type VoiceSession, type VoiceState } from "./dictation";

/** What the device's recognizer tells while a session listens; `text` is the session's whole transcript so far. */
export type RecognizerEvent =
  | { kind: "heard"; session: string; text: string }
  | { kind: "level"; session: string; level: number }
  /** The microphone's sound for the computer, 16 kHz mono 16-bit samples; `last` once, as the microphone closed on a stop. */
  | { kind: "sound"; session: string; bytes: Uint8Array; last: boolean }
  /** The recognizer gave up beside a computer that hears: the sound goes on without its words. */
  | { kind: "wordless"; session: string; reason: string }
  | { kind: "ended"; session: string; reason: string; text: string };

/**
 * Who hears a session's microphone: the phone's recognizer (`phone`), the computer too (`both`), or the computer alone
 * (`computer`).
 */
export type Hears = "phone" | "both" | "computer";

/** The device's recognizer (`HideSpeech` in the phone app, `appBridge.ts`); a test's stand-in. Rejections carry a code. */
export type Recognizer = {
  /** Which phone's: its settings are named in the lines under the box. */
  system: "ios" | "android";
  /** Whether one microphone feeds this phone's recognizer for `language` and the computer at once. */
  both(language: string): Promise<boolean>;
  start(session: string, language: string, talk: boolean, hears: Hears): Promise<{ onDevice: boolean }>;
  stop(session: string): Promise<string>;
  cancel(session: string): Promise<void>;
  listen(callback: (event: RecognizerEvent) => void): () => void;
};

/** What the computer's engine tells of a session: it took it, a phrase, its last words, or why it hears no more. */
export type ComputerEvent = { kind: "started" } | { kind: "phrase"; index: number; text: string } | { kind: "final"; text: string } | { kind: "failed"; reason: string };

/** The open computer's engine (`computerVoice.ts` in the phone app). Each session ends with one `final` or `failed`, or a cancel. */
export type Computer = {
  /** Whether the computer is connected and turns a phone's sound into text. */
  ready(): boolean;
  /** Has it load its model ahead of a press. */
  warm(): void;
  begin(session: string, tell: (event: ComputerEvent) => void): void;
  sound(session: string, bytes: Uint8Array): void;
  /** Every sound was given: its last words are wanted. */
  stop(session: string): void;
  cancel(session: string): void;
};

/** Which phone's recognizer listens here, for the lines that name its settings; null without one. */
export function ownVoiceSystem(): Recognizer["system"] | null {
  return recognizer?.system ?? null;
}

/** A talk turn ends after this long with no new word heard: the engine's end of utterance. */
export const PAUSE_MS = 1200;
/** One recording at most, as the engine's. */
export const CAP_MS = 120_000;
/** How long ✓ waits for the computer's words while the phone has its own: over an LTE link they came 0.6 to 1.3 s after it. */
export const COMPUTER_WAIT_MS = 1500;
/** How long it waits where the phone has none: a processor without a GPU is slower than that, and its words are the only ones. */
export const COMPUTER_ALONE_WAIT_MS = 15_000;
/** How long a press waits for the computer to take the session before a phone that cannot do both keeps the microphone. */
export const COMPUTER_TAKES_MS = 1000;
/** The codes of a phone's recognizer that cannot run, where the computer can hear alone. */
const WORDLESS = new Set(["recognition_denied", "unavailable", "offline"]);

/** The line each of the recognizer's codes leaves under the box; none for one the person cannot act on (said in the log). */
const LINES: Record<string, VoiceLineKind | null> = {
  microphone_denied: "mic_denied",
  recognition_denied: "speech_denied",
  unavailable: "recognizer_missing",
  offline: "offline",
  // The phone's own recognizer failed before a first word: the next press goes to the system's service, which this says.
  left_device: "off_device",
  microphone_missing: "mic_missing",
};

const QUIET: number[] = Array.from({ length: LEVELS }, () => 0);

const state = () => useVoiceStore.getState();
const set = (next: Partial<VoiceState>) => useVoiceStore.setState(next);
const log = (message: string) => useShellStore.getState().noteDiagnostic(`voice: phone ${message}`);
const words = (text: string) => text.split(/\s+/u).filter(Boolean);

let recognizer: Recognizer | null = null;
let computer: Computer | null = null;
/**
 * The dictation's two hearers: the phone's own words so far, and the computer's place in it, `asked` until it takes the
 * session, with its phrases and, last, its whole text. A recognizer that gave up on the way (`wordless`) left the start of
 * what was said, which stands only if the computer has nothing. `settle` wakes a ✓ or a start that waits on the computer.
 */
type Hearing = { id: string; phone: string; wordless: boolean; alone: boolean; computer: "asked" | "hears" | "done" | "gone"; why: string; phrases: string[]; final: string; settle: () => void };
let hearing: Hearing | null = null;
let language: () => string = () => "en-US";
/** This talk turn: how many words at the front of its transcript were the reading heard back, and whether the person spoke. */
let turn = { echoWords: 0, person: false };
let pauseTimer: number | undefined;
let capTimer: number | undefined;
let filledCount = 0;

/**
 * Puts recognizer `next` in the engine's place, recognizing in the language `speaks` names now (`ko-KR`), with the computer
 * `beside` hearing its dictations too; answers the way to take it back.
 */
export function installOwnVoice(next: Recognizer, speaks: () => string, beside: Computer | null = null): () => void {
  recognizer = next;
  computer = beside;
  language = speaks;
  const unlisten = next.listen(heardEvent);
  setOwnVoice({ press, stop, stopTurn, cancel, closeTalk, hide, warm: () => computer?.warm() });
  return () => {
    unlisten();
    setOwnVoice(null);
    if (recognizer === next) recognizer = computer = null;
  };
}

export { recognitionLanguage } from "./dictation";

/** 🎤 or the waveform in `box`, as `pressVoice` reads them for the engine. */
function press(box: string, mode: VoiceMode): void {
  const current = state().session;
  if (current) {
    if (current.mode === "talk" && current.box !== box) return refuse(box, mode, "talking");
    if (mode === "talk") return refuse(box, mode, current.box === box ? null : "busy");
    if (current.mode === "talk" || current.phase === "finishing") return;
    stop();
    return;
  }
  void start(box, mode);
}

function refuse(box: string, mode: VoiceMode, line: VoiceLineKind | null): void {
  if (line) set({ line: { box, kind: line } });
  if (mode === "talk") talkHooksNow()?.ended(box);
}

/** Listens in `box`; `next`, talk's next turn, keeps the line under the bar a turn before it left. */
async function start(box: string, mode: VoiceMode, next = false): Promise<void> {
  const own = recognizer;
  if (!own) return refuse(box, mode, null);
  const id = crypto.randomUUID();
  turn = { echoWords: 0, person: false };
  set({ session: { id, box, mode, phase: "opening", phrases: [], startedAt: Date.now() }, ...(next ? {} : { line: null, filled: null, levels: QUIET }) });
  let onDevice: boolean;
  try {
    const hears = mode === "dictate" ? await hearersOf(id, own) : "phone";
    // Ended while the computer was asked.
    if (state().session?.id !== id) return;
    // The microphone and recognition are asked here, on the first press, by the system's own prompts.
    ({ onDevice } = await own.start(id, language(), mode === "talk", hears).catch((error: unknown) => {
      // The phone's own recognition cannot run, but the computer hears: it takes the microphone alone.
      const now = hearing;
      if (hears !== "both" || !WORDLESS.has(codeOf(error)) || now?.id !== id || now.computer === "gone") throw error;
      log(`recognizer did not start, the computer hears alone: ${codeOf(error)}`);
      now.alone = true;
      return own.start(id, language(), false, "computer");
    }));
  } catch (error) {
    if (state().session?.id !== id) return;
    const code = codeOf(error);
    log(`recognizer did not start: ${code}`);
    end();
    const line = LINES[code] ?? null;
    if (line) set({ line: { box, kind: line } });
    return;
  }
  const current = state().session;
  // Ended while the recognizer started.
  if (current?.id !== id) {
    void own.cancel(id).catch(() => undefined);
    return;
  }
  set({ session: { ...current, phase: "listening", startedAt: Date.now() }, ...(onDevice ? {} : { line: { box, kind: "off_device" as const } }) });
  window.clearTimeout(capTimer);
  capTimer = window.setTimeout(() => capped(id), CAP_MS);
  const now = hearing;
  if (!now) return;
  // The system's own questions stood longer than the computer waits for a first sound: where it is the only one hearing it is
  // asked again, once. Beside the phone's recognizer it is not, since it would miss what was said before it took the sound.
  if (now.alone && now.computer === "gone" && now.why === "audio_stalled" && computer?.ready()) {
    now.computer = "asked";
    computer.begin(id, (event) => computerTold(now, event));
  }
  // The computer that was to hear alone went while the microphone opened.
  unheard(now, null);
}

/**
 * Who hears dictation `id`: the computer is asked at once, so the sound finds it taken, beside the phone's recognizer where
 * one microphone feeds both, else alone once it took the session, since the phone would then write nothing.
 */
async function hearersOf(id: string, own: Recognizer): Promise<Hears> {
  if (!computer?.ready()) return "phone";
  const now: Hearing = { id, phone: "", wordless: false, alone: false, computer: "asked", why: "", phrases: [], final: "", settle: () => undefined };
  hearing = now;
  computer.begin(id, (event) => computerTold(now, event));
  if (await own.both(language())) return "both";
  await settled(now, COMPUTER_TAKES_MS, () => now.computer !== "asked");
  // A dictation begun since is another's: `start` sees this one ended.
  if (hearing !== now) return "phone";
  if (now.computer === "hears") {
    now.alone = true;
    return "computer";
  }
  letComputerGo();
  return "phone";
}

/** Whether the phone's own words are the whole of what was said, so they can stand in for the computer's. */
const hasOwnWords = (now: Hearing) => now.phone !== "" && !now.wordless;

function computerTold(now: Hearing, event: ComputerEvent): void {
  if (hearing !== now) return;
  switch (event.kind) {
    case "started":
      now.computer = "hears";
      break;
    case "phrase": {
      now.phrases[event.index] = event.text;
      const current = state().session;
      // The phone's own words are ahead of these: the computer's phrases show only where it has none.
      if (current?.id === now.id && !hasOwnWords(now)) set({ session: { ...current, phrases: now.phrases.filter(Boolean), tentative: false } });
      break;
    }
    case "final":
      now.computer = "done";
      now.final = event.text.trim();
      break;
    case "failed":
      log(`computer stopped hearing: ${event.reason}`);
      now.computer = "gone";
      now.why = event.reason;
      unheard(now, null);
      break;
  }
  now.settle();
}

/** Nobody hears any more, the computer gone and the phone writing nothing: what was heard fills the box, and the line says why. */
function unheard(now: Hearing, reason: string | null): void {
  const current = state().session;
  if (current?.id !== now.id || current.phase !== "listening" || now.computer !== "gone" || !(now.alone || now.wordless)) return;
  void recognizer?.cancel(now.id).catch(() => undefined);
  fill(current.box, heardSoFar(now), (reason && LINES[reason]) || "unfinished");
}

/** Resolves once `is` holds, asked again at each thing a hearer tells, or after `ms`; whether it held. */
function settled(now: Hearing, ms: number, is: () => boolean): Promise<boolean> {
  return new Promise((resolve) => {
    const finish = () => {
      window.clearTimeout(timer);
      now.settle = () => undefined;
      resolve(is());
    };
    const timer = window.setTimeout(finish, ms);
    now.settle = () => void (is() && finish());
    now.settle();
  });
}

/** The computer hears this dictation no more, and what it still answers changes nothing. */
function letComputerGo(): void {
  const now = hearing;
  hearing = null;
  if (now && (now.computer === "asked" || now.computer === "hears")) computer?.cancel(now.id);
  now?.settle();
}

function codeOf(error: unknown): string {
  const code = (error as { code?: unknown } | null)?.code;
  if (typeof code === "string") return code;
  return error instanceof Error ? error.message : "failed";
}

function heardEvent(event: RecognizerEvent): void {
  const current = state().session;
  if (current?.id !== event.session) return;
  switch (event.kind) {
    case "level":
      set({ levels: [...state().levels.slice(1), event.level] });
      return;
    case "heard":
      return heard(current, event.text);
    case "sound":
      if (event.bytes.length > 0) computer?.sound(event.session, event.bytes);
      if (event.last) computer?.stop(event.session);
      return;
    case "wordless":
      log(`recognizer gave up, the computer hears on: ${event.reason}`);
      if (!hearing) return;
      hearing.wordless = true;
      unheard(hearing, event.reason);
      return;
    case "ended":
      return endedByItself(current, event.reason, event.text);
  }
}

function heard(current: VoiceSession, text: string): void {
  if (current.phase !== "listening") return;
  if (current.mode === "dictate") {
    if (!text.trim()) return;
    if (hearing) hearing.phone = text.trim();
    set({ session: { ...current, phrases: [text.trim()], tentative: true } });
    return;
  }
  const all = words(text);
  const kept = all.slice(turn.echoWords).join(" ");
  if (!kept) return;
  // Until the person speaks, what is heard may be the reading heard back: talk judges it, and the person's first words
  // stop the reading (`talk.ts`). After that the turn is theirs.
  if (!turn.person) {
    const hooks = talkHooksNow();
    // The recognizer writes words as they are said: they were said now.
    const now = Date.now();
    if (hooks && !hooks.heard(kept, { from: now, to: now })) {
      turn.echoWords = all.length;
      return;
    }
    turn.person = true;
  }
  set({ session: { ...current, phrases: [kept], tentative: true } });
  window.clearTimeout(pauseTimer);
  pauseTimer = window.setTimeout(() => {
    const now = state().session;
    if (now?.id === current.id && now.phase === "listening") talkHooksNow()?.paused();
  }, PAUSE_MS);
}

/** The recognizer ended the session by itself: dictation keeps what it heard in the box, talk ends; the line says why. */
function endedByItself(current: VoiceSession, reason: string, text: string): void {
  log(`recognizer ended: ${reason}`);
  const line = LINES[reason] ?? null;
  if (current.mode === "dictate") fill(current.box, text.trim() || current.phrases.join(" "), null);
  else end();
  if (line) set({ line: { box: current.box, kind: line } });
}

/** ✓: the last words are written, and the session's words go into its box, unsent. */
function stop(): void {
  const current = state().session;
  if (!current || current.mode === "talk" || current.phase === "finishing") return;
  if (current.phase === "opening") return cancel();
  void finishDictation(current, null);
}

async function finishDictation(current: VoiceSession, line: VoiceLineKind | null): Promise<void> {
  set({ session: { ...current, phase: "finishing" } });
  clearTimers();
  const now = hearing;
  const from = Date.now();
  const phone = recognizer!.stop(current.id).then(
    (text) => {
      if (now && text.trim()) now.phone = text.trim();
      return text.trim();
    },
    (error: unknown) => {
      log(`no last words: ${codeOf(error)}`);
      return "";
    },
  );
  let text = "";
  if (now) {
    const over = () => now.computer === "done" || now.computer === "gone";
    // While the phone has words of its own the wait is short; without them the computer's are the only ones.
    let came = await settled(now, COMPUTER_WAIT_MS, over);
    if (!came && !hasOwnWords(now)) came = await settled(now, COMPUTER_ALONE_WAIT_MS - COMPUTER_WAIT_MS, over);
    if (state().session?.id !== current.id) return;
    if (now.final) log(`computer's words ${Date.now() - from} ms after the stop`);
    else if (!came) log("the computer was late");
    // The phone's last words are waited for only where they were not given the computer's time already.
    text = now.final || (came || !hasOwnWords(now) ? "" : now.phone);
    if (text) {
      // Its last words are wanted no more: the microphone's session is over for the next press.
      void recognizer?.cancel(current.id).catch(() => undefined);
      return fill(current.box, text, line);
    }
  }
  text = await phone;
  if (state().session?.id !== current.id) return;
  if (!now) return fill(current.box, text || current.phrases.join(" "), line);
  if (hasOwnWords(now)) return fill(current.box, now.phone, line);
  // The computer was the one hearing and its whole text never came: its phrases are what there is, and the line says so. One
  // that ended with no words heard none.
  fill(current.box, heardSoFar(now), line ?? (now.computer === "done" ? null : "unfinished"));
}

/** What was heard where the phone's own words are not the whole of it: the computer's phrases, else the start the phone wrote. */
const heardSoFar = (now: Hearing) => now.phrases.filter(Boolean).join(" ") || now.phone;

/** The words go into box `box` once (`filled`), unsent, and the session ends. */
function fill(box: string, text: string, line: VoiceLineKind | null): void {
  filledCount += 1;
  end();
  set({ filled: text ? { box, text, id: filledCount } : null, line: line ? { box, kind: line } : null });
}

/** The person paused in talk mode: the turn's last words are written, sent by talk, and the next turn listens. */
function stopTurn(): void {
  const current = state().session;
  if (!current || current.mode !== "talk" || current.phase !== "listening") return;
  void finishTurn(current, false);
}

async function finishTurn(current: VoiceSession, cap: boolean): Promise<void> {
  set({ session: { ...current, phase: "finishing" } });
  clearTimers();
  let text: string;
  try {
    text = await recognizer!.stop(current.id);
  } catch (error) {
    log(`no last words of a turn: ${codeOf(error)}`);
    text = current.phrases.join(" ");
  }
  if (state().session?.id !== current.id) return;
  // What the recognizer heard of the reading is not the person's; a turn that was only that sends nothing.
  const kept = turn.person ? words(text).slice(turn.echoWords).join(" ") : "";
  talkHooksNow()?.finished(kept, cap);
  // Talk ended while it took the words: nothing more listens.
  if (state().session?.id !== current.id) return;
  await start(current.box, "talk", true);
}

function capped(id: string): void {
  const current = state().session;
  if (current?.id !== id || current.phase !== "listening") return;
  log("a recording reached the two-minute cap");
  if (current.mode === "talk") void finishTurn(current, true);
  else void finishDictation(current, "capped");
}

/** esc's way: the session ends with nothing filled. */
function cancel(): void {
  const current = state().session;
  if (!current) return;
  void recognizer?.cancel(current.id).catch(() => undefined);
  end();
}

/** Talk ended by its own controls: the session ends silently. */
function closeTalk(): void {
  const current = state().session;
  if (current?.mode !== "talk") return;
  void recognizer?.cancel(current.id).catch(() => undefined);
  end(false);
}

/**
 * The app left the screen: a dictation keeps what was heard in its box at once (the app is being put away, so its last
 * words are not waited for), a talk ends with nothing sent.
 */
function hide(): void {
  const current = state().session;
  if (!current) return;
  void recognizer?.cancel(current.id).catch(() => undefined);
  if (current.mode === "talk") end();
  else fill(current.box, current.phrases.join(" "), null);
}

function clearTimers(): void {
  window.clearTimeout(pauseTimer);
  window.clearTimeout(capTimer);
  pauseTimer = undefined;
  capTimer = undefined;
}

/** Lets go of the session; a talk session ended here, but by talk's own controls (`tell` false), ends the talk. */
function end(tell = true): void {
  const ended = state().session;
  clearTimers();
  letComputerGo();
  if (ended !== null) set({ session: null, levels: QUIET });
  if (tell && ended?.mode === "talk") talkHooksNow()?.ended(ended.box);
}

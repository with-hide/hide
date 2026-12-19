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

import { useShellStore } from "../store";
import { LEVELS, setOwnVoice, talkHooksNow, useVoiceStore, type VoiceLineKind, type VoiceMode, type VoiceSession, type VoiceState } from "./dictation";

/** What the device's recognizer tells while a session listens; `text` is the session's whole transcript so far. */
export type RecognizerEvent =
  | { kind: "heard"; session: string; text: string }
  | { kind: "level"; session: string; level: number }
  | { kind: "ended"; session: string; reason: string; text: string };

/** The device's recognizer (`HideSpeech` in the phone app, `appBridge.ts`); a test's stand-in. Rejections carry a code. */
export type Recognizer = {
  /** Which phone's: its settings are named in the lines under the box. */
  system: "ios" | "android";
  start(session: string, language: string, talk: boolean): Promise<{ onDevice: boolean }>;
  stop(session: string): Promise<string>;
  cancel(session: string): Promise<void>;
  listen(callback: (event: RecognizerEvent) => void): () => void;
};

/** Which phone's recognizer listens here, for the lines that name its settings; null without one. */
export function ownVoiceSystem(): Recognizer["system"] | null {
  return recognizer?.system ?? null;
}

/** A talk turn ends after this long with no new word heard: the engine's end of utterance. */
export const PAUSE_MS = 1200;
/** One recording at most, as the engine's. */
export const CAP_MS = 120_000;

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
let language: () => string = () => "en-US";
/** This talk turn: how many words at the front of its transcript were the reading heard back, and whether the person spoke. */
let turn = { echoWords: 0, person: false };
let pauseTimer: number | undefined;
let capTimer: number | undefined;
let filledCount = 0;

/**
 * Puts recognizer `next` in the engine's place, recognizing in the language `speaks` names now (`ko-KR`); answers the way to
 * take it back.
 */
export function installOwnVoice(next: Recognizer, speaks: () => string): () => void {
  recognizer = next;
  language = speaks;
  const unlisten = next.listen(heardEvent);
  setOwnVoice({ press, stop, stopTurn, cancel, closeTalk, hide });
  return () => {
    unlisten();
    setOwnVoice(null);
    if (recognizer === next) recognizer = null;
  };
}

/**
 * The recognizer's language for the interface's: the phone's own preferred language of the same tongue where it has one
 * (`en-GB` for an English interface on a British phone), else the language's usual region.
 */
export function recognitionLanguage(interfaceLanguage: string, preferred: readonly string[]): string {
  const base = interfaceLanguage.split("-")[0]!.toLowerCase();
  const own = base === "zh" ? null : preferred.find((one) => one.toLowerCase().split("-")[0] === base && one.includes("-"));
  if (own) return own;
  return { en: "en-US", ko: "ko-KR", ja: "ja-JP", zh: "zh-CN" }[base] ?? "en-US";
}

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
    // The microphone and recognition are asked here, on the first press, by the system's own prompts.
    ({ onDevice } = await own.start(id, language(), mode === "talk"));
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
    case "ended":
      return endedByItself(current, event.reason, event.text);
  }
}

function heard(current: VoiceSession, text: string): void {
  if (current.phase !== "listening") return;
  if (current.mode === "dictate") {
    if (text.trim()) set({ session: { ...current, phrases: [text.trim()], tentative: true } });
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
  let text: string;
  try {
    text = (await recognizer!.stop(current.id)).trim();
  } catch (error) {
    log(`no last words: ${codeOf(error)}`);
    text = "";
  }
  if (state().session?.id !== current.id) return;
  fill(current.box, text || current.phrases.join(" "), line);
}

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
  if (ended !== null) set({ session: null, levels: QUIET });
  if (tell && ended?.mode === "talk") talkHooksNow()?.ended(ended.box);
}

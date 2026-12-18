// Talk mode in a message box (docs/ui-behavior/voice-input.md, Talk mode): the person speaks, each pause sends what they
// said, the bot's answer is read aloud with the system's voice, and speaking while it reads stops the reading and
// listens. One talk runs in the window at a time, in the box that started it, on dictation's one session (`dictation.ts`
// carries the sound and the engine's words; this module decides what is sent, what is read and what is echo).
//
// Its state moves 듣는 중 → 글자로 바꾸는 중 → 답하는 중 → 읽는 중 → 듣는 중 (`talkPhase`). A turn spoken while an answer is still
// being written is sent all the same and waits in the room's line as a typed message would; every answer that lands
// while talk is on is read, in order, unless the person is speaking right then. Talk ends by `대화 끝`, esc, the chord, the
// box going, the window hidden or closed, or anything that ends its session (`TalkHooks.ended`); each way ends the
// microphone, the engine's session and the reading.

import { create } from "zustand";
import { useEffect, useRef } from "react";
import { useInterfaceTranslation } from "../i18n/client";
import { useShellStore } from "../store";
import type { DeskItem } from "../snapshot";
import { closeTalkVoice, hookTalk, pressVoice, stopTalkTurn, useVoiceStore, type VoiceSession } from "./dictation";
import { isEcho } from "./echo";
import { readAloud, speechParts, stopReading, voicesReady, type SpeechWords } from "./speech";

/**
 * How long after a reading ends a phrase is still compared with it: about twice what this machine's engine took to write
 * a phrase down in this talk (from a turn's stop to its final) plus a second, at least `ECHO_GRACE_MIN_MS` (a Mac's GPU
 * writes one in under a second) and at most `ECHO_GRACE_MAX_MS` (a processor without a GPU takes several), and the least
 * until a turn was measured. It is short where it can be, since it is when the person answers.
 */
export const ECHO_GRACE_MIN_MS = 3000;
export const ECHO_GRACE_MAX_MS = 10_000;

/** The grace after a reading for a phrase that took `phraseMs` to write down, or the least before one was measured. */
export function echoGrace(phraseMs: number | null): number {
  if (phraseMs === null) return ECHO_GRACE_MIN_MS;
  return Math.min(ECHO_GRACE_MAX_MS, Math.max(ECHO_GRACE_MIN_MS, 2 * phraseMs + 1000));
}

/** What the talk bar says. */
export type TalkPhase = "listening" | "converting" | "answering" | "reading";

/**
 * Sends one turn's words from the box that talks, marked spoken: `taken` by the core, `refused` (the box says why under
 * the bar, as for a typed send), or `later` while the box cannot send at this moment (its last send still on its way, a
 * drag picking another area), which talk holds and sends again (`HOLD_RETRY_MS`).
 */
export type TalkSend = (text: string) => Promise<"taken" | "refused" | "later">;

/** How often a held turn is offered to its box again. */
export const HOLD_RETRY_MS = 400;
/** The turns held at once; past it the oldest goes, said in the log: the box has not been able to send for that long. */
export const HELD_TURNS = 8;

export type TalkState = {
  box: string;
  /** When talk started: an answer older than this is not the talk's to read. */
  since: number;
  /** A turn's words are being finished (the person paused, the engine writes the last phrase). */
  converting: boolean;
  /** Turns waiting for the box to send them (`TalkSend`'s `later`). */
  held: number;
  /**
   * A turn the core took whose conversation has not yet said it answers: between the core's taking it and its turn
   * reaching the snapshot nothing else says 답하는 중. It ends when the box first reports its conversation busy
   * (`talkBusy`), an answer lands, or the person speaks.
   */
  awaiting: boolean;
  /** The answer being read, by its item id; null while nothing is read. */
  reading: number | null;
  /** Whether this page reads aloud: null until its voices are known, false with none (Linux without a voice). */
  voice: boolean | null;
};

export const useTalkStore = create<{ talk: TalkState | null }>(() => ({ talk: null }));

const talkNow = () => useTalkStore.getState().talk;
const setTalk = (next: Partial<TalkState> | null) => useTalkStore.setState((now) => ({ talk: next === null || now.talk === null ? null : { ...now.talk, ...next } }));
const log = (message: string) => useShellStore.getState().noteDiagnostic(`voice: talk ${message}`);

/** Where each box sends its turns, put by the box while it shows (`useTalkPort`). */
const ports = new Map<string, TalkSend>();
/** The words said in a skipped code block's or table's place, in the interface's language, put by the box. */
let skipWords: SpeechWords = { code: "", table: "", rest: "" };
/**
 * The answers read lately for the echo test: every sentence of the one being read and of the one before it, each with
 * when its reading ended (null while it reads), kept until the grace after that end; the engine may join several read
 * sentences into one phrase, or write one down long after it was said.
 */
let lately: { parts: string[]; ended: number | null }[] = [];
/** What this machine's engine took to write down this talk's last measured phrase, for the grace (`echoGrace`). */
let phraseMs: number | null = null;
/** Answers waiting to be read after the one being read. */
let queue: { id: number; text: string }[] = [];
/** Turns the box could not send yet, oldest first, offered again every `HOLD_RETRY_MS`. */
let held: string[] = [];
let holdTimer: number | undefined;

/**
 * What the talk bar shows now, from talk's state, the turn's session, and whether the conversation the box sends to is
 * busy (`busy`: its turn runs, opens or waits, or a turn is still on its way), which the core says, not this screen.
 */
export function talkPhase(talk: TalkState, session: VoiceSession | null, busy: boolean): TalkPhase {
  if (talk.reading !== null) return "reading";
  if (talk.converting || (session?.phase === "finishing" && session.phrases.some(Boolean))) return "converting";
  if (session?.phrases.some(Boolean)) return "listening";
  return busy || talk.held > 0 || talk.awaiting ? "answering" : "listening";
}

/** Waveform or chord twice in `box`: talk starts there, listening; whatever keeps it from starting ends it again. */
export function startTalk(box: string): void {
  const now = talkNow();
  if (now !== null) {
    // Another box talks: this one's press says so under it and starts nothing (`dictation.ts`, `talking`).
    if (now.box !== box) pressVoice(box, "talk");
    return;
  }
  if (!ports.has(box)) {
    log("asked in a box that sends no talk");
    return;
  }
  lately = [];
  queue = [];
  phraseMs = null;
  useTalkStore.setState({ talk: { box, since: Date.now(), converting: false, held: 0, awaiting: false, reading: null, voice: null } });
  void voicesReady().then((voice) => {
    if (talkNow()?.box !== box) return;
    if (!voice) log("no voice to read with: answers only show");
    setTalk({ voice });
    // An answer that landed before the voices were known waits for them.
    if (!voice) queue = [];
    else if (talkNow()?.reading === null) readNext();
  });
  pressVoice(box, "talk");
}

/** `대화 끝`, esc or the chord: the reading, the microphone and the engine's session end, and the box comes back. */
export function endTalk(): void {
  if (talkNow() === null) return;
  closeTalkVoice();
  over();
}

function over(): void {
  stopReading();
  queue = [];
  lately = [];
  held = [];
  window.clearTimeout(holdTimer);
  holdTimer = undefined;
  useTalkStore.setState({ talk: null });
}

/** The sentences of the answers being read now or within the grace after their reading ended. */
function readingNow(at: number): string[] {
  lately = lately.filter((one) => one.ended === null || at - one.ended <= echoGrace(phraseMs));
  return lately.flatMap((one) => one.parts);
}

/** The answer being read ends now (read through, stopped or failed): its grace starts. */
function readingEnded(): void {
  const at = Date.now();
  lately = lately.map((one) => (one.ended === null ? { ...one, ended: at } : one));
}

/** A phrase heard: the reading heard back is dropped; the person's words stop the reading and are kept. */
function heard(text: string): boolean {
  const talk = talkNow();
  if (talk === null) return false;
  const reading = readingNow(Date.now());
  if (reading.length > 0 && isEcho(text, reading, talk.reading !== null)) {
    // Said in the log, never the words: a person who finds a reply ignored can read that it was taken for the reading.
    log(`a phrase of ${[...text].length} characters was taken for the reading heard back and dropped`);
    return false;
  }
  if (talk.awaiting) setTalk({ awaiting: false });
  if (talk.reading !== null) {
    log(`the person spoke over answer ${talk.reading}: reading stops`);
    stopReading();
    queue = [];
    readingEnded();
    setTalk({ reading: null });
  }
  return true;
}

/** The turn's words go: the core takes them as a message marked spoken, and the next turn listens meanwhile. */
function finished(text: string, capped: boolean, took: number | null): void {
  const talk = talkNow();
  if (talk === null) return;
  if (took !== null) phraseMs = took;
  setTalk({ converting: false });
  if (!text) return;
  if (capped) log("a turn reached the two-minute cap: what was heard goes");
  if (held.length >= HELD_TURNS) {
    held.shift();
    log(`more than ${HELD_TURNS} turns waited for the box: the oldest is dropped`);
  }
  held.push(text);
  // The bar says 답하는 중 while a turn waits for its box.
  setTalk({ held: held.length });
  if (held.length === 1) offerHeld();
}

/** Offers the oldest held turn to the talking box; one it cannot take now is offered again shortly. */
function offerHeld(): void {
  window.clearTimeout(holdTimer);
  holdTimer = undefined;
  const talk = talkNow();
  const text = held[0];
  if (talk === null || text === undefined) return;
  const send = ports.get(talk.box);
  if (!send) return endTalk();
  void send(text).then((answer) => {
    if (talkNow()?.box !== talk.box) return;
    // The cap dropped this turn while it was on its way: offer what waits now.
    if (held[0] !== text) {
      if (held.length > 0) offerHeld();
      return;
    }
    if (answer === "later") {
      holdTimer = window.setTimeout(offerHeld, HOLD_RETRY_MS);
      return;
    }
    // Taken, or refused and said under the bar as a typed send's refusal is: the next held turn goes.
    held.shift();
    setTalk({ held: held.length, ...(answer === "taken" ? { awaiting: true } : {}) });
    if (held.length > 0) offerHeld();
  });
}

/** An answer landed in the talking box's conversation: read it, or keep it for after the one being read. */
export function talkAnswered(box: string, answer: { id: number; text: string }): void {
  const talk = talkNow();
  if (talk?.box !== box) return;
  if (talk.awaiting) setTalk({ awaiting: false });
  // The person is speaking: the answer shows and is not read over them.
  const session = useVoiceStore.getState().session;
  if (!answer.text || talk.voice === false || session?.phrases.some(Boolean) || talk.converting) return;
  queue.push({ id: answer.id, text: answer.text });
  // Read once the page knows it has a voice (`startTalk`).
  if (talk.reading === null && talk.voice === true) readNext();
}

function readNext(): void {
  const next = queue.shift();
  const talk = talkNow();
  if (!next || talk === null) return;
  const parts = speechParts(next.text, skipWords);
  setTalk({ reading: next.id });
  // Every sentence of this answer is compared from its first word on, with the answer before it.
  readingEnded();
  lately = [...lately.slice(-1), { parts, ended: null }];
  readAloud(
    parts,
    (end, why) => {
      if (end === "failed") log(`reading answer ${next.id} failed: ${why ?? "unknown"}`);
      readingEnded();
      if (talkNow()?.reading !== next.id) return;
      setTalk({ reading: null });
      readNext();
    },
    (language) => log(`no ${language} voice on this system: the default voice reads it`),
  );
}

hookTalk({
  heard,
  paused: () => {
    if (talkNow() === null) return;
    setTalk({ converting: true });
    stopTalkTurn();
  },
  finished,
  ended: (box) => {
    if (talkNow()?.box !== box) return;
    log("ended with its session");
    over();
  },
});

/** The conversation box `box` talks to says it answers: a turn it took is its to show as 답하는 중 from now. */
export function talkBusy(box: string): void {
  if (talkNow()?.box === box && talkNow()?.awaiting) setTalk({ awaiting: false });
}

/** Box `box` sends talk's turns with `send` from now; the answer takes it back, and ends a talk there. */
export function openTalkPort(box: string, send: TalkSend): () => void {
  ports.set(box, send);
  return () => {
    if (ports.get(box) === send) ports.delete(box);
    // The box went: its talk ends with it (its session ends by `releaseVoiceBox`).
    if (talkNow()?.box === box) endTalk();
  };
}

/** The box `box` sends talk's turns with `send` while it shows; without one it offers no talk. */
export function useTalkPort(box: string | null | undefined, send: TalkSend | undefined): void {
  const { t } = useInterfaceTranslation();
  const latest = useRef(send);
  latest.current = send;
  const has = send !== undefined;
  useEffect(() => {
    if (!box || !has) return;
    return openTalkPort(box, (text) => latest.current?.(text) ?? Promise.resolve("refused" as const));
  }, [box, has]);
  // What a skipped code block or table is said as follows the interface's language.
  const code = t("voice.talk.skipCode");
  const table = t("voice.talk.skipTable");
  const rest = t("voice.talk.skipRest");
  useEffect(() => {
    skipWords = { code, table, rest };
  }, [code, table, rest]);
}

/**
 * The answers of the conversation box `box` sends to, as they land: each reply written since the talk started and not
 * seen before goes to talk once (`talkAnswered`). An older page drawn during the talk (이전 대화 보기, a find) and a page
 * that arrived after the start hold only older replies, so nothing of them is read.
 */
export function useTalkAnswers(box: string | null | undefined, items: readonly DeskItem[]): void {
  const talk = useTalkStore((s) => (box && s.talk?.box === box ? s.talk.since : null));
  const seen = useRef<Set<number> | null>(null);
  useEffect(() => {
    if (talk === null || !box) {
      seen.current = null;
      return;
    }
    // What stood when talk started, or when this conversation first drew during it, is not an answer to it.
    if (seen.current === null) {
      seen.current = new Set(items.filter((item) => item.kind !== "reply" || item.at_ms < talk).map((item) => item.id));
    }
    for (const item of items) {
      if (item.kind !== "reply" || item.at_ms < talk || seen.current.has(item.id)) continue;
      seen.current.add(item.id);
      talkAnswered(box, { id: item.id, text: item.text.trim() });
    }
  }, [box, talk, items]);
}

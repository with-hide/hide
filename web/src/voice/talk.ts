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
import { ownReply } from "../calledAnswers";
import type { DeskItem } from "../snapshot";
import { closeTalkVoice, hookTalk, pressVoice, resetLiveWords, stopTalkTurn, useVoiceStore, type Said, type VoiceSession } from "./dictation";
import { isEcho } from "./echo";
import { readAloud, speechParts, stopReading, voicesReady, type SpeechWords } from "./speech";

/**
 * How soon after a reading ends a phrase that starts is still compared with it, by when it was said (`Said`), however late
 * the engine writes it down: the voice's end may come before the speakers fall silent and the room's echo, and the
 * window's clock for a session's audio is a frame's length off at most. It is short, since it is when the person answers.
 */
export const ECHO_GRACE_MS = 3000;
/**
 * The readings kept for the echo test, the newest last: a phrase said during one of them may come long after the next one
 * started, on a processor without a GPU twenty seconds and more behind.
 */
export const READINGS_KEPT = 4;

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
  /** This talk, numbered in the window: the answers it reads are counted from its start (`useTalkAnswers`). */
  id: number;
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
 * The answers read lately for the echo test, the newest last, at most `READINGS_KEPT`: every sentence of each, with when
 * its reading started and ended (null while it reads), on this window's clock as a phrase's `Said` is; the engine may join
 * several read sentences into one phrase, or write one down long after it was said.
 */
let lately: { parts: string[]; started: number; ended: number | null }[] = [];
/** Talks started in this window, which number them. */
let talks = 0;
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
  if (session?.phrases.some(Boolean) || Boolean(session?.live?.trim())) return "listening";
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
  talks += 1;
  useTalkStore.setState({ talk: { box, id: talks, converting: false, held: 0, awaiting: false, reading: null, voice: null } });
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

/**
 * The readings a phrase said at `said` may have heard back: those it overlaps, or that ended at most `ECHO_GRACE_MS` before
 * it started; `during` when it overlaps one, said while the voice read.
 */
function readAround(said: Said): { parts: string[]; during: boolean } {
  const near = lately.filter((one) => said.to >= one.started && (one.ended === null || said.from <= one.ended + ECHO_GRACE_MS));
  return { parts: near.flatMap((one) => one.parts), during: near.some((one) => one.ended === null || said.from <= one.ended) };
}

/** The answer being read ends now (read through, stopped or failed): its grace starts. */
function readingEnded(): void {
  const at = Date.now();
  lately = lately.map((one) => (one.ended === null ? { ...one, ended: at } : one));
}

/**
 * A phrase heard, said at `said`: the reading heard back is dropped, judged by when it was said rather than when its text
 * came; the person's words stop the reading and are kept.
 */
function heard(text: string, said: Said): boolean {
  const talk = talkNow();
  if (talk === null) return false;
  const reading = readAround(said);
  if (reading.parts.length > 0 && isEcho(text, reading.parts, reading.during)) {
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
    resetLiveWords();
  }
  return true;
}

/** The turn's words go: the core takes them as a message marked spoken, and the next turn listens meanwhile. */
function finished(text: string, capped: boolean): void {
  const talk = talkNow();
  if (talk === null) return;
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
  // Every sentence of this answer is compared from its first word on, with the answers read before it.
  readingEnded();
  lately = [...lately.slice(1 - READINGS_KEPT), { parts, started: Date.now(), ended: null }];
  readAloud(
    parts,
    (end, why) => {
      if (end === "failed") log(`reading answer ${next.id} failed: ${why ?? "unknown"}`);
      readingEnded();
      if (talkNow()?.reading !== next.id) return;
      setTalk({ reading: null });
      resetLiveWords();
      readNext();
    },
    (language) => log(`no ${language} voice on this system: the default voice reads it`),
  );
}

hookTalk({
  heard,
  acceptsLive: () => talkNow()?.reading === null,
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

/** The newest time among `items`, on the clock of the core that keeps them; null when none has one. */
function newest(items: readonly DeskItem[]): number | null {
  let at: number | null = null;
  for (const item of items) if ("at_ms" in item && (at === null || item.at_ms > at)) at = item.at_ms;
  return at;
}

/**
 * The answers of the conversation box `box` sends to, as they land: each reply that came after the talk started goes to
 * talk once (`talkAnswered`). What the conversation held when the talk started, or when it first drew a timed post during
 * it, is not an answer, and neither is a reply older than the newest of those (`floor`): an older page drawn during the
 * talk (이전 대화 보기, a find) holds only those. Times are compared on one clock, the core's that wrote the posts
 * (`at_ms`), never with this window's: a device's conversation drawn here carries its own machine's clock, which may be
 * minutes off this one's.
 */
export function useTalkAnswers(box: string | null | undefined, items: readonly DeskItem[]): void {
  const talk = useTalkStore((s) => (box && s.talk?.box === box ? s.talk.id : null));
  const start = useRef<{ talk: number; seen: Set<number>; floor: number | null } | null>(null);
  useEffect(() => {
    if (talk === null || !box) {
      start.current = null;
      return;
    }
    if (start.current?.talk !== talk) start.current = { talk, seen: new Set(), floor: null };
    const { seen, floor } = start.current;
    if (floor === null) {
      for (const item of items) seen.add(item.id);
      start.current.floor = newest(items);
      return;
    }
    for (const item of items) {
      if (!ownReply(item) || seen.has(item.id)) continue;
      seen.add(item.id);
      if (item.at_ms >= floor) talkAnswered(box, { id: item.id, text: item.text.trim() });
    }
  }, [box, talk, items]);
}

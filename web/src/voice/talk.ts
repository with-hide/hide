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
import { readAloud, speechLanguage, speechParts, stopReading, voicesReady, type SpeechWords } from "./speech";

/** How long after a sentence is read a phrase is still compared with it: the engine writes a phrase down about a second after it was said. */
export const ECHO_GRACE_MS = 3000;

/** What the talk bar says. */
export type TalkPhase = "listening" | "converting" | "answering" | "reading";

/** Sends one turn's words from the box that talks, marked spoken; whether the core took them. */
export type TalkSend = (text: string) => Promise<boolean>;

export type TalkState = {
  box: string;
  /** When talk started: an answer older than this is not the talk's to read. */
  since: number;
  /** A turn's words are being finished (the person paused, the engine writes the last phrase). */
  converting: boolean;
  /** Turns sent whose answers have not landed yet. */
  waiting: number;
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
/** The sentences read lately, each with when its reading ended (null: being read), for the echo test. */
let lately: { text: string; ended: number | null }[] = [];
/** Answers waiting to be read after the one being read. */
let queue: { id: number; text: string }[] = [];

/** What the talk bar shows now, from talk's state and the turn's session. */
export function talkPhase(talk: TalkState, session: VoiceSession | null): TalkPhase {
  if (talk.reading !== null) return "reading";
  if (talk.converting || (session?.phase === "finishing" && session.phrases.some(Boolean))) return "converting";
  if (session?.phrases.some(Boolean)) return "listening";
  return talk.waiting > 0 ? "answering" : "listening";
}

/** Waveform or chord twice in `box`: talk starts there, listening; whatever keeps it from starting ends it again. */
export function startTalk(box: string): void {
  if (talkNow() !== null) return;
  if (!ports.has(box)) {
    log("asked in a box that sends no talk");
    return;
  }
  lately = [];
  queue = [];
  useTalkStore.setState({ talk: { box, since: Date.now(), converting: false, waiting: 0, reading: null, voice: null } });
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
  useTalkStore.setState({ talk: null });
}

/** The phrases being read now or within `ECHO_GRACE_MS` of now. */
function readingNow(at: number): string[] {
  lately = lately.filter((one) => one.ended === null || at - one.ended <= ECHO_GRACE_MS);
  return lately.map((one) => one.text);
}

/** A phrase heard: the reading heard back is dropped; the person's words stop the reading and are kept. */
function heard(text: string): boolean {
  const talk = talkNow();
  if (talk === null) return false;
  const reading = readingNow(Date.now());
  if (reading.length > 0 && isEcho(text, reading)) return false;
  if (talk.reading !== null) {
    log(`the person spoke over answer ${talk.reading}: reading stops`);
    stopReading();
    queue = [];
    lately = lately.map((one) => (one.ended === null ? { ...one, ended: Date.now() } : one));
    setTalk({ reading: null });
  }
  return true;
}

/** The turn's words go: the core takes them as a message marked spoken, and the next turn listens meanwhile. */
function finished(text: string, capped: boolean): void {
  const talk = talkNow();
  if (talk === null) return;
  setTalk({ converting: false });
  if (capped) log("a turn reached the two-minute cap: what was heard goes");
  if (!text) return;
  const send = ports.get(talk.box);
  if (!send) return endTalk();
  setTalk({ waiting: talk.waiting + 1 });
  void send(text).then((taken) => {
    // A refusal is said under the box as a typed send's is; no answer comes for it.
    if (!taken && talkNow()?.box === talk.box) setTalk({ waiting: Math.max(0, (talkNow()?.waiting ?? 1) - 1) });
  });
}

/** An answer landed in the talking box's conversation (a reply, or a failure's notice, `text` null): read it, or keep it for after. */
export function talkAnswered(box: string, answer: { id: number; text: string | null }): void {
  const talk = talkNow();
  if (talk?.box !== box) return;
  setTalk({ waiting: Math.max(0, talk.waiting - 1) });
  // The person is speaking: the answer shows and is not read over them.
  const session = useVoiceStore.getState().session;
  if (answer.text === null || talk.voice === false || session?.phrases.some(Boolean) || talk.converting) return;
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
  readAloud(
    parts,
    speechLanguage(next.text),
    (sentence) => {
      lately = [...lately.map((one) => (one.ended === null ? { ...one, ended: Date.now() } : one)), { text: sentence, ended: null }];
    },
    (end, why) => {
      if (end === "failed") log(`reading answer ${next.id} failed: ${why ?? "unknown"}`);
      lately = lately.map((one) => (one.ended === null ? { ...one, ended: Date.now() } : one));
      if (talkNow()?.reading !== next.id) return;
      setTalk({ reading: null });
      readNext();
    },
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
  ended: () => {
    if (talkNow() !== null) log("ended with its session");
    over();
  },
});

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
    return openTalkPort(box, (text) => latest.current?.(text) ?? Promise.resolve(false));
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
 * The answers of the conversation box `box` sends to, as they land: each reply, or a failure's notice, newer than the
 * talk and not seen before, goes to talk once (`talkAnswered`).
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
      if (seen.current.has(item.id)) continue;
      if (item.kind === "reply") {
        seen.current.add(item.id);
        talkAnswered(box, { id: item.id, text: item.text.trim() || null });
      } else if (item.kind === "notice" && item.notice !== "preparing") {
        seen.current.add(item.id);
        talkAnswered(box, { id: item.id, text: null });
      }
    }
  }, [box, talk, items]);
}

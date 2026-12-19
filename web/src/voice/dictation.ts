// Dictation in a message box (docs/ui-behavior/voice-input.md): the window's one controller. A box asks by its key
// (`pressVoice`); the controller opens the microphone, streams it to this window's own daemon, which transcribes on
// this machine (contract `voice`), and keeps what the box draws: where the model stands, the one session with its
// phrases so far, the line under the box, and the text a finished session leaves for its box to take. Sending stays
// the person's: the text only fills the box.
//
// The controller owns the microphone and the session and ends both on every way out: a stop, a cancel, a refusal,
// the box going (`releaseVoiceBox`), the window hidden and the connection lost (`loseVoiceConnection`).
//
// Talk mode (`talk.ts`) rides the same one session: a session's `mode` says whose it is, so dictation and talk never run
// at once. A talk session is one turn: the person's pause ends it (`stopTalkTurn`), its final is the turn's words, and
// the next turn's session starts on the microphone that stayed open (`receiveVoiceFrame`), so each turn keeps the
// engine's two-minute cap. Talk's own decisions (what is echo, what is sent, what is read) reach this controller
// through `TalkHooks`.
//
// The phone app has no daemon of its own: its own speech recognition takes the engine's place (`OwnVoice`, `onDevice.ts`),
// on the same store and with the same talk hooks, and each way in below hands over to it.

import { create } from "zustand";
import { liveSpeechBridge, type LiveSpeechBridge, type LiveSpeechEvent } from "../host";
import { clientI18n } from "../i18n/translator";
import type { VoiceError, VoiceFinal, VoiceModel, VoicePhrase } from "../snapshot";
import { useShellStore } from "../store";
import { MicrophoneError, openMicrophone, type Microphone } from "./microphone";
import { pcm16Bytes, audioFrame, VOICE_RATE } from "./pcm16";

/** The events a session sends, through the window's actions (`actions.ts`), and the socket its audio rides. */
export type VoiceLink = {
  events: {
    voiceModelRead(): boolean;
    voiceModelWarm(): boolean;
    voiceModelDownload(): boolean;
    voiceModelDownloadCancel(): void;
    voiceStart(session: string): boolean;
    voiceStop(session: string): void;
    voiceCancel(session: string): void;
  };
  sendAudio(bytes: Uint8Array): void;
};

/**
 * The one line under a box, each something the person can act on: `model` while the model is not ready (what it
 * says follows the model's state: get it, its progress with a cancel, or why it failed with a retry), the microphone
 * refused, missing or silent (`stalled`: no sound reached the engine for a while), the last words not turned into text
 * in time (`unfinished`), a processor the engine cannot run on, another window already listening, and a recording the
 * two-minute cap ended; `talking`, another box of this window holds a talk.
 */
export type VoiceLineKind = "model" | "mic_denied" | "mic_missing" | "live_denied" | "stalled" | "unfinished" | "cpu_unsupported" | "busy" | "talking" | "capped" | PhoneLineKind;

/**
 * The phone's own lines (`onDevice.ts`): speech recognition refused (iOS asks for it beside the microphone), no recognizer for
 * the language on this phone, a recognizer that needs the network and has none, and, as a quiet hint, a phone whose
 * recognition runs on its maker's service rather than on the phone, which then hears the sound.
 */
export type PhoneLineKind = "speech_denied" | "recognizer_missing" | "offline" | "off_device";

/** Whose session it is: dictation's, which fills its box, or talk mode's, which sends each turn. */
export type VoiceMode = "dictate" | "talk";

export type VoiceSession = {
  id: string;
  box: string;
  mode: VoiceMode;
  /** `opening` until the microphone is open, `listening` while audio flows, `finishing` while the last phrase is transcribed. */
  phase: "opening" | "listening" | "finishing";
  /** The phrases heard so far, by their index. */
  phrases: string[];
  /**
   * Unconfirmed words currently being spoken, from the system's on-device speech recognizer (macOS), shown in grey in
   * place of `···` until the engine confirms the phrase; never fills the box or sends as a message.
   */
  live?: string;
  /** When the microphone opened, for the elapsed time. */
  startedAt: number;
  /**
   * The phone's recognizer writes word by word and may still change the last word it wrote: drawn muted at the end of the
   * words (`VoiceWords`). The engine's phrases are final once sent, so its sessions never set it.
   */
  tentative?: boolean;
};

/** The text a finished session leaves for its box, which the box inserts at its caret once; `id` tells two apart. */
export type VoiceFilled = { box: string; text: string; id: number };

export type VoiceState = {
  model: VoiceModel | null;
  session: VoiceSession | null;
  line: { box: string; kind: VoiceLineKind } | null;
  filled: VoiceFilled | null;
  /** The loudness of the last frames heard, oldest first, for the waveform. */
  levels: number[];
};

/** How many loudness readings the waveform draws. */
export const LEVELS = 14;
/** Samples aggregated per waveform bar (100 ms at 16 kHz), keeping waveform updates at 10 Hz even with 10 ms audio frames. */
const WAVE_SAMPLES = VOICE_RATE / 10;
/**
 * How long a stopped session waits with no news from the engine before it gives up, cancels and says so: well past the
 * second the engine takes on a Mac's GPU, for a processor that transcribes slower. It counts from when the model is
 * loaded and starts again at each phrase, since a slow processor still sends the phrases it queued before the final.
 */
export const FINAL_WAIT_MS = 30_000;
/** How long a press waits for the model's first state before it is dropped (the read went out but nothing answered). */
export const MODEL_WAIT_MS = 10_000;

const QUIET: number[] = Array.from({ length: LEVELS }, () => 0);

export const useVoiceStore = create<VoiceState>(() => ({ model: null, session: null, line: null, filled: null, levels: QUIET }));

/**
 * When a phrase was said, on this window's clock: from its first sound to its last. The engine says where a phrase stands
 * in its session's audio (`VoicePhrase`'s span), and this window knows when it sent that audio's first frame, so a phrase
 * the engine writes down late, a processor without a GPU several seconds behind, still says when it was spoken. The
 * phone's recognizer writes its words as they are said, so they were said when they come.
 */
export type Said = { from: number; to: number };

/** What talk mode decides for its sessions (`talk.ts`): this controller only carries the sound and the engine's words. */
export type TalkHooks = {
  /** A phrase of a talk turn, said at `said`: whether it is the person's, kept for the turn, or the reading heard back, dropped. */
  heard(text: string, said: Said): boolean;
  /** Whether unconfirmed live words may show right now (false while the system voice is reading aloud, so speaker echo never flashes). */
  acceptsLive?(): boolean;
  /** The person stopped talking after speech (the engine's end of utterance). */
  paused(): void;
  /** The turn ended with these words (the kept phrases), at the cap when `capped`. The next turn listens after. */
  finished(text: string, capped: boolean): void;
  /** The talk of box `box` ended by itself (a refusal, the microphone, the engine, the box or the window gone): it is over. */
  ended(box: string): void;
};

/**
 * A recognizer on this device in the engine's place (the phone app's, `onDevice.ts`): each way in of this controller hands
 * over to it, and it keeps the same store and tells talk through the same hooks (`talkHooksNow`).
 */
export type OwnVoice = {
  press(box: string, mode: VoiceMode): void;
  stop(): void;
  stopTurn(): void;
  cancel(): void;
  closeTalk(): void;
  hide(): void;
};

let link: VoiceLink | null = null;
let talkHooks: TalkHooks | null = null;
let own: OwnVoice | null = null;
let microphone: Microphone | null = null;
/** The engine session the microphone's sound goes to now; none while a turn's words are finished or before a start. */
let engine: string | null = null;
/** Each microphone opened is numbered; `heldMic` is the one the session holds, whose sound and end count (0: none). */
let opened = 0;
let heldMic = 0;
/**
 * When the engine session `id`'s audio began on this window's clock: its first frame went out at `at` plus that frame's
 * length. A phrase's span in that audio (`VoicePhrase`) is when it was said from there (`Said`).
 */
let audioFrom: { id: string; at: number } | null = null;
let waveSamples = 0;
let waveEnergy = 0;
/** The box whose press waits for the model's first state, started at once if it reads ready, in its mode. */
let waiting: { box: string; mode: VoiceMode } | null = null;
let finalTimer: number | undefined;
let waitTimer: number | undefined;
/** When the session was stopped (`stopVoice` or `stopTalkTurn`), for logging stop-to-final latency. */
let stoppedAt: { id: string; at: number } | null = null;
/** The stopped session whose final is due once the model is loaded, which starts the final's wait. */
let finalDue: string | null = null;
let filledCount = 0;
/** A box asked where the model stands before the window had its link: asked once the link comes. */
let modelWanted = false;
/** A voice-capable box took focus before the model's state arrived: warm once ready. */
let warmWanted = false;
/** Test override for the host's live-speech bridge; `undefined` reads `liveSpeechBridge()`. */
let liveBridgeOverride: LiveSpeechBridge | null | undefined;
/** Test override for the live-speech BCP 47 language tag; `undefined` follows the active interface language. */
let liveLanguageOverride: (() => string) | null = null;
/** Active unsubscribe for the currently bound live-speech bridge. */
let liveUnsub: { bridge: LiveSpeechBridge; off: () => void } | null = null;
/** Session id currently streaming audio to the host's on-device live-speech helper, or null. */
let liveSession: string | null = null;
/** Monotonic confirm/reset counter for `liveSession`; partials from an older epoch are dropped. */
let liveEpoch = 0;
/** Last `(bridge, language)` pair already prewarmed on composer focus, to avoid redundant IPC. */
let livePrewarmed: { bridge: LiveSpeechBridge; language: string } | null = null;
/** When the first voiced frame went to live speech, for first-word latency diagnostics (numbers only). */
let liveSpeechAt: number | null = null;
let liveFirstLogged = false;
/** Whether the quiet speech-recognition-denied line has already been shown once in this window. */
let liveDeniedNoted = false;

const state = () => useVoiceStore.getState();
const set = (next: Partial<VoiceState>) => useVoiceStore.setState(next);
const log = (message: string) => useShellStore.getState().noteDiagnostic(`voice: ${message}`);

/**
 * The recognizer's language for the interface's: the device's own preferred language of the same tongue where it has
 * one (`en-GB` for an English interface on a British device), else the language's usual region. Shared by the phone's
 * on-device recognizer (`onDevice.ts`) and macOS live speech.
 */
export function recognitionLanguage(interfaceLanguage: string, preferred: readonly string[]): string {
  const base = interfaceLanguage.split("-")[0]!.toLowerCase();
  const own = base === "zh" ? null : preferred.find((one) => one.toLowerCase().split("-")[0] === base && one.includes("-"));
  if (own) return own;
  return { en: "en-US", ko: "ko-KR", ja: "ja-JP", zh: "zh-CN" }[base] ?? "en-US";
}

/** Language tag for the system's on-device live recognizer. */
function liveLanguageNow(): string {
  if (liveLanguageOverride) return liveLanguageOverride();
  const preferred = typeof navigator === "undefined" ? [] : (navigator.languages ?? [navigator.language]);
  return recognitionLanguage(clientI18n.language || "en", preferred);
}

function activeLiveBridge(): LiveSpeechBridge | null {
  return liveBridgeOverride !== undefined ? liveBridgeOverride : liveSpeechBridge();
}

function ensureLiveSubscription(bridge: LiveSpeechBridge): void {
  if (liveUnsub?.bridge === bridge) return;
  liveUnsub?.off();
  liveUnsub = { bridge, off: bridge.onEvent(receiveLiveEvent) };
}

/**
 * Overrides the host's on-device live-speech bridge for tests (`undefined` restores `liveSpeechBridge()`).
 * Also resets the per-window `live_denied` notice gate and prewarm cache so each test starts clean.
 */
export function configureLiveSpeech(bridge: LiveSpeechBridge | null | undefined, language?: () => string): void {
  stopLive();
  liveUnsub?.off();
  liveUnsub = null;
  liveBridgeOverride = bridge;
  liveLanguageOverride = language ?? null;
  livePrewarmed = null;
  liveDeniedNoted = false;
}

/**
 * Warms the macOS on-device live-speech helper when a voice-capable box takes focus (never at app start).
 * The helper checks authorization first and stays silent when permission has not been granted.
 */
export function prewarmLiveSpeech(): void {
  const bridge = activeLiveBridge();
  if (!bridge?.prewarm) return;
  const lang = liveLanguageNow();
  if (livePrewarmed?.bridge === bridge && livePrewarmed.language === lang) return;
  livePrewarmed = { bridge, language: lang };
  bridge.prewarm(lang);
}

/**
 * Warms dictation when a voice-capable box takes focus (never at app start):
 * prewarms the macOS live-speech helper and asks this machine's engine to load
 * the speech model when it is downloaded on disk (or restart its idle clock
 * when already loaded). Convergence and load-join live in the engine.
 */
export function prewarmVoice(): void {
  prewarmLiveSpeech();
  warmVoiceEngine();
}

function warmVoiceEngine(): void {
  if (own) return;
  if (state().session !== null) return;
  const model = state().model;
  if (model === null) {
    warmWanted = true;
    return;
  }
  if (model.state !== "ready") return;
  warmWanted = !link?.events.voiceModelWarm();
}

function startLive(sessionId: string): void {
  const bridge = activeLiveBridge();
  if (!bridge) return;
  ensureLiveSubscription(bridge);
  liveSession = sessionId;
  liveEpoch = 0;
  liveSpeechAt = null;
  liveFirstLogged = false;
  bridge.start(sessionId, liveLanguageNow());
}

function stopLive(sessionId?: string): void {
  const id = sessionId ?? liveSession;
  if (id === null) return;
  if (liveSession === id) {
    liveSession = null;
    liveEpoch = 0;
  }
  liveSpeechAt = null;
  liveFirstLogged = false;
  activeLiveBridge()?.stop(id);
}

/** Clears unconfirmed live words and rotates the helper from now (e.g. after talk mode finishes reading aloud). */
export function resetLiveWords(): void {
  const current = state().session;
  if (!current) return;
  if (current.live) set({ session: { ...current, live: "" } });
  if (liveSession === current.id) {
    liveEpoch += 1;
    activeLiveBridge()?.reset(current.id, liveEpoch);
  }
}

function receiveLiveEvent(event: LiveSpeechEvent): void {
  const current = state().session;
  if (!current || current.id !== event.session || liveSession !== event.session) return;
  switch (event.kind) {
    case "ready":
      liveDeniedNoted = false;
      log(`live speech ready (${event.locale})`);
      return;
    case "partial": {
      if (current.phase !== "listening") return;
      if ((event.epoch ?? 0) < liveEpoch) return;
      if (current.mode === "talk" && !(talkHooks?.acceptsLive?.() ?? true)) return;
      const text = event.text.trim();
      if (text && !liveFirstLogged) {
        liveFirstLogged = true;
        const since = liveSpeechAt ?? current.startedAt;
        log(`live first word shown ${Math.max(0, Math.round(Date.now() - since))} ms after speech`);
      }
      if ((current.live ?? "") !== text) set({ session: { ...current, live: text } });
      return;
    }
    case "unavailable":
      liveSession = null;
      liveEpoch = 0;
      log(`live speech unavailable (${event.reason})`);
      if (event.reason === "permission_denied" && !liveDeniedNoted) {
        liveDeniedNoted = true;
        if (state().line === null) set({ line: { box: current.box, kind: "live_denied" } });
      }
      return;
  }
}

/** Gives the controller the window's actions and socket, or takes them back (`null`); answers the link it replaces. */
export function configureVoice(next: VoiceLink | null): VoiceLink | null {
  const before = link;
  const wantedWarm = before === null && next !== null && warmWanted;
  if (before !== next) loseVoiceConnection();
  link = next;
  if (wantedWarm) warmWanted = true;
  // A box drawn in the same render as the window's connection asked before the link was set.
  if (next && modelWanted) readVoiceModel();
  return before;
}

/** Puts this device's own recognizer in the engine's place, or takes it back (`null`); answers the one it replaces. */
export function setOwnVoice(next: OwnVoice | null): OwnVoice | null {
  const before = own;
  if (before !== next) before?.cancel();
  own = next;
  return before;
}

/** Whether this device's own recognizer listens here, in the engine's place. */
export function hasOwnVoice(): boolean {
  return own !== null;
}

/** Talk's decisions, for this device's own recognizer. */
export function talkHooksNow(): TalkHooks | null {
  return talkHooks;
}

/** Asks where the model stands, once per connection: a box that can dictate does as it shows. */
export function readVoiceModel(): void {
  if (own || state().model !== null) return;
  modelWanted = !link?.events.voiceModelRead();
}

/** Gives talk mode's decisions to this controller, or takes them back (`null`). */
export function hookTalk(hooks: TalkHooks | null): void {
  talkHooks = hooks;
}

/**
 * 🎤 or its chord in `box` (`dictate`): starts listening there, or ends a session that listens (its text fills its own
 * box). Talk mode's start (`talk`): listens there for talk; a dictation this box just started, the first of the chord's
 * two presses, becomes the talk's first turn in place. Whatever keeps a talk from starting ends it (`TalkHooks.ended`).
 */
export function pressVoice(box: string, mode: VoiceMode = "dictate"): void {
  if (own) return own.press(box, mode);
  const current = state().session;
  if (current) {
    if (mode === "talk" && current.mode === "dictate" && current.box === box && current.phase !== "finishing") {
      set({ session: { ...current, mode: "talk", phrases: [], live: "" } });
      return;
    }
    // Another box of this window talks: this press starts nothing and says so; a talk ends by its own controls
    // (`talk.ts`), never by a dictation's press.
    if (current.mode === "talk" && current.box !== box) return refuse(box, mode, "talking");
    if (mode === "talk") return refuse(box, mode, current.box === box ? null : "busy");
    if (current.mode === "talk" || current.phase === "finishing") return;
    stopVoice();
    return;
  }
  if (!link) {
    log("press with no connection");
    return refuse(box, mode, null);
  }
  set({ line: null });
  const model = state().model;
  if (model === null) {
    // A read the socket did not take leaves no wait behind: a later connection must not start what this press asked.
    if (!link.events.voiceModelRead()) {
      log("press while the connection is not open");
      return refuse(box, mode, null);
    }
    const asked = { box, mode };
    waiting = asked;
    window.clearTimeout(waitTimer);
    waitTimer = window.setTimeout(() => {
      if (waiting !== asked) return;
      waiting = null;
      log(`no model state in ${MODEL_WAIT_MS} ms for a press`);
      refuse(box, mode, null);
    }, MODEL_WAIT_MS);
    return;
  }
  if (!modelPresent(model)) return refuse(box, mode, "model");
  void start(box, mode);
}

/** A press that started nothing: the line under its box says why, if it says anything, and a talk it asked for is over. */
function refuse(box: string, mode: VoiceMode, line: VoiceLineKind | null): void {
  if (line) set({ line: { box, kind: line } });
  if (mode === "talk") talkHooks?.ended(box);
}

/** The model is on this computer: ready, or being loaded for the first session after the daemon started. */
function modelPresent(model: VoiceModel): boolean {
  return model.state === "ready" || model.state === "loading";
}

/** `받기` or `다시 받기` on the model's line. */
export function downloadVoiceModel(): void {
  link?.events.voiceModelDownload();
}

/** `취소` beside the download's progress: it stops, keeps what arrived for the next one, and the line asks again. */
export function cancelVoiceModelDownload(): void {
  link?.events.voiceModelDownloadCancel();
}

/** `다 말했어요`, ↵, or 🎤 again: the last phrase is transcribed, and the text goes to the box. */
export function stopVoice(): void {
  if (own) return own.stop();
  const current = state().session;
  if (!current || current.phase === "finishing" || current.mode === "talk") return;
  if (current.phase === "opening") {
    cancelVoice();
    return;
  }
  set({ session: { ...current, phase: "finishing" } });
  stopLive(current.id);
  stoppedAt = { id: current.id, at: Date.now() };
  const mic = microphone;
  microphone = null;
  // The audio thread's last part frame goes out before the stop, which the engine reads in order.
  void (mic ? mic.finish() : Promise.resolve()).then(() => {
    engine = null;
    if (state().session?.id !== current.id) return;
    link?.events.voiceStop(current.id);
    // The model may still be loading for this first session: its final's wait starts once it is loaded.
    if (state().model?.state === "loading") finalDue = current.id;
    else waitForFinal(current.id);
  });
}

/**
 * The person paused in talk mode: the turn's session stops and its last phrase is transcribed, while the microphone
 * stays open for the next turn, whose session starts at this one's final. Sound until then goes nowhere: the person has
 * just stopped speaking.
 */
export function stopTalkTurn(): void {
  if (own) return own.stopTurn();
  const current = state().session;
  if (!current || current.mode !== "talk" || current.phase !== "listening") return;
  set({ session: { ...current, phase: "finishing" } });
  stopLive(current.id);
  stoppedAt = { id: current.id, at: Date.now() };
  engine = null;
  link?.events.voiceStop(current.id);
  if (state().model?.state === "loading") finalDue = current.id;
  else waitForFinal(current.id);
}

/** Gives the engine `FINAL_WAIT_MS` for `id`'s last words, then cancels the session and says so under its box. */
function waitForFinal(id: string): void {
  finalDue = null;
  window.clearTimeout(finalTimer);
  finalTimer = window.setTimeout(() => {
    const current = state().session;
    if (current?.id !== id) return;
    log(`no final for ${id} in ${FINAL_WAIT_MS} ms`);
    // The engine still holds the session until its final: cancelling frees it for the next press.
    link?.events.voiceCancel(id);
    end();
    set({ line: { box: current.box, kind: "unfinished" } });
  }, FINAL_WAIT_MS);
}

/** esc: the session ends, nothing is inserted, and the box stays as it was. */
export function cancelVoice(): void {
  if (own) return own.cancel();
  const current = state().session;
  if (!current) return;
  // A session still opening its microphone was never started on the engine.
  if (current.phase !== "opening") link?.events.voiceCancel(current.id);
  end();
}

/** Talk mode ended by its own controls (`대화 끝`, esc): the session, the microphone and a press waiting all end, silently. */
export function closeTalkVoice(): void {
  if (own) return own.closeTalk();
  if (waiting?.mode === "talk") waiting = null;
  const current = state().session;
  if (current?.mode !== "talk") return;
  if (current.phase !== "opening") link?.events.voiceCancel(current.id);
  end(false);
}

/** The box `box` is gone (unmounted): its session is cancelled and its line and text dropped. */
export function releaseVoiceBox(box: string): void {
  if (waiting?.box === box) {
    const was = waiting;
    waiting = null;
    if (was.mode === "talk") talkHooks?.ended(was.box);
  }
  if (state().session?.box === box) cancelVoice();
  const { line, filled } = state();
  if (line?.box === box) set({ line: null });
  if (filled?.box === box) set({ filled: null });
}

/** The box took its text (`filled`). */
export function takeVoiceText(id: number): void {
  if (state().filled?.id === id) set({ filled: null });
}

/** The person wrote in the box: a line about an earlier press is out of date. */
export function clearVoiceLine(box: string): void {
  const line = state().line;
  // The model's line stays while it downloads: its progress is still news.
  if (line?.box === box && !(line.kind === "model" && state().model?.state === "downloading")) set({ line: null });
}

/** The socket closed or the window lost its link: the daemon cancelled the session itself, so this side lets go of it. */
export function loseVoiceConnection(): void {
  const was = waiting;
  waiting = null;
  warmWanted = false;
  window.clearTimeout(waitTimer);
  if (was?.mode === "talk") talkHooks?.ended(was.box);
  end();
  set({ model: null });
}

/** A `voice_*` frame for this window. */
export function receiveVoiceFrame(frame: { type: string; payload?: unknown }): void {
  switch (frame.type) {
    case "voice_model":
      return heardModel(frame.payload as VoiceModel);
    case "voice_phrase": {
      const phrase = frame.payload as VoicePhrase;
      const current = state().session;
      if (current?.id !== phrase.session) return;
      const said = saidAt(phrase);
      // Talk keeps only the person's words; the reading heard back is dropped where it stood.
      if (current.mode === "talk" && !(talkHooks?.heard(phrase.text, said) ?? true)) return;
      const phrases = [...current.phrases];
      phrases[phrase.index] = phrase.text;
      // Whisper confirmed this phrase in black: clear grey live words, advance the epoch so any in-flight IPC partial
      // from before this confirm is dropped, and tell the helper to rotate from `end_ms`.
      set({ session: { ...current, phrases, live: "" } });
      if (liveSession === phrase.session) {
        liveEpoch += 1;
        activeLiveBridge()?.confirm(phrase.session, phrase.end_ms, liveEpoch);
      }
      // Numbers only, never the spoken words: how long from the phrase's audio end until it appeared here.
      if (phrase.end_ms !== undefined && audioFrom?.id === phrase.session) {
        log(`phrase ${phrase.index} shown ${Math.max(0, Math.round(Date.now() - said.to))} ms after phrase end`);
      }
      // A phrase after the stop is the engine working through what it queued: the wait starts again.
      if (current.phase === "finishing" && finalTimer !== undefined) waitForFinal(current.id);
      return;
    }
    case "voice_final": {
      const final = frame.payload as VoiceFinal;
      const current = state().session;
      if (current?.id !== final.session) return;
      if (current.mode === "talk") return finishTurn(current, final.capped);
      const fillMs = stoppedAt?.id === current.id ? Math.max(0, Date.now() - stoppedAt.at) : null;
      filledCount += 1;
      const keepDenied = !final.capped && state().line?.box === current.box && state().line?.kind === "live_denied";
      set({
        filled: final.text.trim() ? { box: current.box, text: final.text.trim(), id: filledCount } : null,
        line: final.capped ? { box: current.box, kind: "capped" } : keepDenied ? { box: current.box, kind: "live_denied" } : null,
      });
      if (fillMs !== null) log(`filled in ${fillMs} ms after stop`);
      end();
      return;
    }
    case "voice_utterance_end": {
      const current = state().session;
      // Dictation goes on listening; a talk turn with words in it ends.
      if (current?.id === (frame.payload as { session: string }).session && current.mode === "talk" && current.phrases.some(Boolean)) talkHooks?.paused();
      return;
    }
    case "voice_error":
      return heardError(frame.payload as VoiceError);
    default:
      return;
  }
}

/** A talk turn's final: its kept words go to talk, and the next turn listens on the open microphone. */
function finishTurn(current: VoiceSession, capped: boolean): void {
  const fillMs = stoppedAt?.id === current.id ? Math.max(0, Date.now() - stoppedAt.at) : null;
  stoppedAt = null;
  window.clearTimeout(finalTimer);
  finalTimer = undefined;
  finalDue = null;
  engine = null;
  set({ session: { ...current, phase: "finishing" } });
  if (fillMs !== null) log(`talk turn finished in ${fillMs} ms after stop`);
  talkHooks?.finished(current.phrases.filter(Boolean).join(" "), capped);
  // Talk ended while it took the words: nothing more listens.
  if (state().session?.id !== current.id) return;
  const id = crypto.randomUUID();
  if (!link?.events.voiceStart(id)) {
    log("next talk turn not started: the connection is not open");
    end();
    return;
  }
  engine = id;
  set({ session: { id, box: current.box, mode: "talk", phase: "listening", phrases: [], live: "", startedAt: Date.now() } });
  startLive(id);
}

/** When `phrase` was said, from its span in its session's audio; a daemon from before the span sends none, said as it comes. */
function saidAt(phrase: VoicePhrase): Said {
  if (phrase.start_ms === undefined || phrase.end_ms === undefined) return { from: Date.now(), to: Date.now() };
  // A phrase is made of the audio this window sent its session, so its first frame's time is known; a session that got
  // none here would be the engine's mistake, said in the log and taken as said now.
  if (audioFrom?.id !== phrase.session) {
    log(`phrase ${phrase.index} of ${phrase.session} with no audio sent to it`);
    return { from: Date.now(), to: Date.now() };
  }
  return { from: audioFrom.at + phrase.start_ms, to: audioFrom.at + phrase.end_ms };
}

/** Whether the window should ask for the model's state now: a dictating box shows on a live connection that has not. */
export function voiceModelUnread(): boolean {
  return state().model === null;
}

function heardModel(model: VoiceModel): void {
  const wantedWarm = warmWanted;
  warmWanted = false;
  set({ model });
  if (finalDue !== null && model.state !== "loading") waitForFinal(finalDue);
  if (model.state === "failed") log(`model failed: ${model.reason ?? "unknown"}`);
  const asked = waiting;
  waiting = null;
  window.clearTimeout(waitTimer);
  if (asked === null) {
    const line = state().line;
    if (line?.kind === "model" && modelPresent(model)) set({ line: null });
    if (wantedWarm && model.state === "ready" && state().session === null) warmVoiceEngine();
    return;
  }
  if (modelPresent(model)) void start(asked.box, asked.mode);
  else refuse(asked.box, asked.mode, "model");
}

function heardError(error: VoiceError): void {
  const current = state().session;
  if (error.session !== null && current?.id !== error.session) {
    log(`error ${error.reason} for an ended session`);
    return;
  }
  log(`error ${error.reason}${error.session ? ` for ${error.session}` : ""}`);
  // A session's error is its box's; one about the model (a read or a download refused) is the box that asked.
  const box = error.session !== null ? (current?.box ?? null) : (waiting?.box ?? state().line?.box ?? null);
  if (error.session === null) {
    if (waiting?.mode === "talk") talkHooks?.ended(waiting.box);
    waiting = null;
  }
  if (error.session !== null && current) end();
  if (box === null) return;
  switch (error.reason) {
    case "model_missing":
    case "model_failed":
      set({ line: { box, kind: "model" } });
      // The engine could not load what it had: ask again, so the line words where the model stands now.
      set({ model: null });
      link?.events.voiceModelRead();
      return;
    case "cpu_unsupported":
      set({ line: { box, kind: "cpu_unsupported" } });
      return;
    case "busy":
      set({ line: { box, kind: "busy" } });
      return;
    case "audio_stalled":
      set({ line: { box, kind: "stalled" } });
      return;
    // A phrase the engine could not transcribe, or a request this window got wrong: nothing for the person to do.
    default:
      return;
  }
}

async function start(box: string, mode: VoiceMode): Promise<void> {
  if (!link) return refuse(box, mode, null);
  const id = crypto.randomUUID();
  waveSamples = 0;
  waveEnergy = 0;
  set({ session: { id, box, mode, phase: "opening", phrases: [], startedAt: Date.now() }, line: null, filled: null, levels: QUIET });
  const send = link.sendAudio;
  let mic: Microphone;
  // The microphone opens first: the system's consent prompt may stand for as long as the person reads it, and the
  // engine, which counts silence from the start, holds this computer's one session only once there is sound to send.
  // Its sound goes to the session the engine holds now (`engine`): talk's turns follow one another on one microphone.
  const number = ++opened;
  try {
    mic = await openMicrophone(
      (frame, level) => {
        if (engine === null || number !== heldMic) return;
        // The frame just captured is the newest audio: a session's first one began its length ago.
        if (audioFrom?.id !== engine) audioFrom = { id: engine, at: Date.now() - (frame.length * 1000) / VOICE_RATE };
        send(audioFrame(engine, frame));
        if (liveSession === engine) {
          if (liveSpeechAt === null && level >= 0.01) liveSpeechAt = Date.now() - (frame.length * 1000) / VOICE_RATE;
          activeLiveBridge()?.audio(engine, pcm16Bytes(frame));
        }
        waveEnergy += level * level * frame.length;
        waveSamples += frame.length;
        if (waveSamples >= WAVE_SAMPLES) {
          const rms = Math.sqrt(waveEnergy / waveSamples);
          waveSamples = 0;
          waveEnergy = 0;
          set({ levels: [...state().levels.slice(1), rms] });
        }
      },
      (why) => {
        // This session's microphone: held, or still opening for it.
        const opening = state().session?.id === id && state().session?.phase === "opening";
        if (number !== heldMic && !opening) return;
        log(`microphone ended: ${why}`);
        // A turn between its final and the next start holds nothing on the engine.
        const current = state().session;
        if (current && current.phase !== "opening" && engine !== null) link?.events.voiceCancel(current.id);
        end();
        set({ line: { box, kind: "mic_missing" } });
      },
    );
  } catch (error) {
    // Ended while the microphone opened: whatever ended it has said so, and a newer talk is not this press's to end.
    if (state().session?.id !== id) return;
    end();
    const refusal = error instanceof MicrophoneError ? error.refusal : "other";
    log(`microphone: ${error instanceof Error ? error.message : String(error)}`);
    // A microphone that would not open for another reason (its audio module did not load) still leaves a line, so the
    // press does not look like nothing: the device line, whose check is what the person can do.
    set({ line: { box, kind: refusal === "denied" ? "mic_denied" : "mic_missing" } });
    return;
  }
  const current = state().session;
  // Cancelled, refused or ended while the microphone opened.
  if (current?.id !== id) {
    mic.close();
    return;
  }
  if (!link?.events.voiceStart(id)) {
    log("start not sent: the connection is not open");
    mic.close();
    end();
    return;
  }
  microphone = mic;
  heldMic = number;
  engine = id;
  // A first press turned into talk while the microphone opened keeps that mode (`pressVoice`).
  set({ session: { ...current, phase: "listening", startedAt: Date.now() } });
  startLive(id);
}

/**
 * Lets go of the session: the microphone stops, and the box draws its words again. A talk session that ends here, but
 * by talk's own controls (`closeTalkVoice`, `tell` false), ends the talk.
 */
function end(tell = true): void {
  const ended = state().session;
  stopLive();
  microphone?.close();
  microphone = null;
  heldMic = 0;
  engine = null;
  window.clearTimeout(finalTimer);
  finalTimer = undefined;
  finalDue = null;
  stoppedAt = null;
  waveSamples = 0;
  waveEnergy = 0;
  if (ended !== null) set({ session: null, levels: QUIET });
  if (tell && ended?.mode === "talk") talkHooks?.ended(ended.box);
}

/**
 * The page went out of sight: the window hidden, the small one put away, or another machine's tile gone (whose page is
 * never hidden to itself, so `ws.ts` calls this on the desktop's visibility message). A dictation stops and what was
 * heard fills the box, unsent, since losing someone's words is worse than a filled box they can clear; esc is the only
 * discard (operator decision 2026-12-18). A talk ends with nothing sent: no turn goes from a screen no one sees.
 */
export function hideVoice(): void {
  if (own) return own.hide();
  if (waiting?.mode === "talk") {
    const was = waiting;
    waiting = null;
    talkHooks?.ended(was.box);
  }
  if (state().session?.mode === "talk") cancelVoice();
  else stopVoice();
}

if (typeof document !== "undefined") {
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "hidden") hideVoice();
  });
}

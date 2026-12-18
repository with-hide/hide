// Dictation in a message box (docs/ui-behavior/voice-input.md): the window's one controller. A box asks by its key
// (`pressVoice`); the controller opens the microphone, streams it to this window's own daemon, which transcribes on
// this machine (contract `voice`), and keeps what the box draws: where the model stands, the one session with its
// phrases so far, the line under the box, and the text a finished session leaves for its box to take. Sending stays
// the person's: the text only fills the box.
//
// The controller owns the microphone and the session and ends both on every way out: a stop, a cancel, a refusal,
// the box going (`releaseVoiceBox`), the window hidden and the connection lost (`loseVoiceConnection`).

import { create } from "zustand";
import type { VoiceError, VoiceFinal, VoiceModel, VoicePhrase } from "../snapshot";
import { useShellStore } from "../store";
import { MicrophoneError, openMicrophone, type Microphone } from "./microphone";
import { audioFrame } from "./pcm16";

/** The events a session sends, through the window's actions (`actions.ts`), and the socket its audio rides. */
export type VoiceLink = {
  events: {
    voiceModelRead(): boolean;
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
 * two-minute cap ended.
 */
export type VoiceLineKind = "model" | "mic_denied" | "mic_missing" | "stalled" | "unfinished" | "cpu_unsupported" | "busy" | "capped";

export type VoiceSession = {
  id: string;
  box: string;
  /** `opening` until the microphone is open, `listening` while audio flows, `finishing` while the last phrase is transcribed. */
  phase: "opening" | "listening" | "finishing";
  /** The phrases heard so far, by their index. */
  phrases: string[];
  /** When the microphone opened, for the elapsed time. */
  startedAt: number;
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

let link: VoiceLink | null = null;
let microphone: Microphone | null = null;
/** The box whose press waits for the model's first state, started at once if it reads ready. */
let waiting: string | null = null;
let finalTimer: number | undefined;
let waitTimer: number | undefined;
/** The stopped session whose final is due once the model is loaded, which starts the final's wait. */
let finalDue: string | null = null;
let filledCount = 0;
/** A box asked where the model stands before the window had its link: asked once the link comes. */
let modelWanted = false;

const state = () => useVoiceStore.getState();
const set = (next: Partial<VoiceState>) => useVoiceStore.setState(next);
const log = (message: string) => useShellStore.getState().noteDiagnostic(`voice: ${message}`);

/** Gives the controller the window's actions and socket, or takes them back (`null`); answers the link it replaces. */
export function configureVoice(next: VoiceLink | null): VoiceLink | null {
  const before = link;
  if (before !== next) loseVoiceConnection();
  link = next;
  // A box drawn in the same render as the window's connection asked before the link was set.
  if (next && modelWanted) readVoiceModel();
  return before;
}

/** Asks where the model stands, once per connection: a box that can dictate does as it shows. */
export function readVoiceModel(): void {
  if (state().model !== null) return;
  modelWanted = !link?.events.voiceModelRead();
}

/** 🎤 or its chord in `box`: starts listening there, or ends a session that listens (its text fills its own box). */
export function pressVoice(box: string): void {
  const current = state().session;
  if (current) {
    if (current.phase === "finishing") return;
    stopVoice();
    return;
  }
  if (!link) {
    log("press with no connection");
    return;
  }
  set({ line: null });
  const model = state().model;
  if (model === null) {
    // A read the socket did not take leaves no wait behind: a later connection must not start what this press asked.
    if (!link.events.voiceModelRead()) {
      log("press while the connection is not open");
      return;
    }
    waiting = box;
    window.clearTimeout(waitTimer);
    waitTimer = window.setTimeout(() => {
      if (waiting !== box) return;
      waiting = null;
      log(`no model state in ${MODEL_WAIT_MS} ms for a press`);
    }, MODEL_WAIT_MS);
    return;
  }
  if (!modelPresent(model)) {
    set({ line: { box, kind: "model" } });
    return;
  }
  void start(box);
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
  const current = state().session;
  if (!current || current.phase === "finishing") return;
  if (current.phase === "opening") {
    cancelVoice();
    return;
  }
  set({ session: { ...current, phase: "finishing" } });
  const mic = microphone;
  microphone = null;
  // The audio thread's last part frame goes out before the stop, which the engine reads in order.
  void (mic ? mic.finish() : Promise.resolve()).then(() => {
    if (state().session?.id !== current.id) return;
    link?.events.voiceStop(current.id);
    // The model may still be loading for this first session: its final's wait starts once it is loaded.
    if (state().model?.state === "loading") finalDue = current.id;
    else waitForFinal(current.id);
  });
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
  const current = state().session;
  if (!current) return;
  // A session still opening its microphone was never started on the engine.
  if (current.phase !== "opening") link?.events.voiceCancel(current.id);
  end();
}

/** The box `box` is gone (unmounted, folded): its session is cancelled and its line and text dropped. */
export function releaseVoiceBox(box: string): void {
  if (waiting === box) waiting = null;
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
  waiting = null;
  window.clearTimeout(waitTimer);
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
      const phrases = [...current.phrases];
      phrases[phrase.index] = phrase.text;
      set({ session: { ...current, phrases } });
      // A phrase after the stop is the engine working through what it queued: the wait starts again.
      if (current.phase === "finishing" && finalTimer !== undefined) waitForFinal(current.id);
      return;
    }
    case "voice_final": {
      const final = frame.payload as VoiceFinal;
      const current = state().session;
      if (current?.id !== final.session) return;
      filledCount += 1;
      set({ filled: final.text.trim() ? { box: current.box, text: final.text.trim(), id: filledCount } : null, line: final.capped ? { box: current.box, kind: "capped" } : null });
      end();
      return;
    }
    case "voice_error":
      return heardError(frame.payload as VoiceError);
    // An utterance's end is talk mode's; dictation goes on listening.
    default:
      return;
  }
}

/** Whether the window should ask for the model's state now: a dictating box shows on a live connection that has not. */
export function voiceModelUnread(): boolean {
  return state().model === null;
}

function heardModel(model: VoiceModel): void {
  set({ model });
  if (finalDue !== null && model.state !== "loading") waitForFinal(finalDue);
  if (model.state === "failed") log(`model failed: ${model.reason ?? "unknown"}`);
  const box = waiting;
  waiting = null;
  window.clearTimeout(waitTimer);
  if (box === null) {
    const line = state().line;
    if (line?.kind === "model" && modelPresent(model)) set({ line: null });
    return;
  }
  if (modelPresent(model)) void start(box);
  else set({ line: { box, kind: "model" } });
}

function heardError(error: VoiceError): void {
  const current = state().session;
  if (error.session !== null && current?.id !== error.session) {
    log(`error ${error.reason} for an ended session`);
    return;
  }
  log(`error ${error.reason}${error.session ? ` for ${error.session}` : ""}`);
  // A session's error is its box's; one about the model (a read or a download refused) is the box that asked.
  const box = error.session !== null ? (current?.box ?? null) : (waiting ?? state().line?.box ?? null);
  if (error.session === null) waiting = null;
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

async function start(box: string): Promise<void> {
  if (!link) return;
  const id = crypto.randomUUID();
  set({ session: { id, box, phase: "opening", phrases: [], startedAt: Date.now() }, line: null, filled: null, levels: QUIET });
  const send = link.sendAudio;
  let mic: Microphone;
  // The microphone opens first: the system's consent prompt may stand for as long as the person reads it, and the
  // engine, which counts silence from the start, holds this computer's one session only once there is sound to send.
  let started = false;
  try {
    mic = await openMicrophone(
      (frame, level) => {
        if (!started || state().session?.id !== id) return;
        send(audioFrame(id, frame));
        set({ levels: [...state().levels.slice(1), level] });
      },
      (why) => {
        if (state().session?.id !== id) return;
        log(`microphone ended: ${why}`);
        // Before the start went out the engine holds nothing to cancel.
        if (started) link?.events.voiceCancel(id);
        end();
        set({ line: { box, kind: "mic_missing" } });
      },
    );
  } catch (error) {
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
  started = true;
  microphone = mic;
  set({ session: { ...current, phase: "listening", startedAt: Date.now() } });
}

/** Lets go of the session: the microphone stops, and the box draws its words again. */
function end(): void {
  microphone?.close();
  microphone = null;
  window.clearTimeout(finalTimer);
  finalTimer = undefined;
  finalDue = null;
  if (state().session !== null) set({ session: null, levels: QUIET });
}

if (typeof document !== "undefined") {
  // A hidden window, the small one put away included, listens to nobody: the microphone stops and what was heard
  // fills the box, unsent, since losing someone's words is worse than a filled box they can clear; esc is the only
  // discard (operator decision 2026-12-18). Another machine's screen in the desktop window is never hidden to its
  // page; its tile's own visibility does the same (`ws.ts`).
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "hidden") stopVoice();
  });
}

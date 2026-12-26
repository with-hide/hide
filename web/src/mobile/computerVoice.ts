// The computer's half of the phone's dictation (docs/ui-behavior/voice-input.md, On the phone): the microphone's sound goes to the
// open computer inside the phone's encrypted session, in `voice_audio` frames of one phone message each (hided/src/mobile/dictation.rs
// owns the frames and their numbers), and the engine a window dictates with answers its words. The computer confirms every frame, and
// the phone keeps at most `WINDOW` unconfirmed: a link that stalled sends what waited, joined into full frames, without filling the
// frames the computer takes at once. Sound waits here from the press until the computer took the session, so its first words are not
// lost. A computer that refuses, is late or goes away is told once (`failed`), and the phone's own words stand (`onDevice.ts`).

import type { Computer, ComputerEvent } from "../voice/onDevice";
import type { PhoneMessage, ServerFrame } from "./protocol";

/** The bytes of sound one `voice_audio` carries at most (hided `dictation::CHUNK`). */
export const CHUNK = 12_000;
/** `voice_audio` frames out that the computer has not confirmed (hided `dictation::WINDOW`). */
export const WINDOW = 2;
/** The sound that waits at most, the longest recording's: 16 kHz of 16-bit samples for two minutes. */
export const HELD_BYTES = 120 * 32_000;

type Session = { id: string; tell: (event: ComputerEvent) => void; taken: boolean; waiting: Uint8Array[]; held: number; out: number; seq: number; ending: boolean; ended: boolean };

let sender: (message: PhoneMessage) => boolean = () => false;
/** The open computer turns a phone's sound into text (its hello's `dictation`) and is connected. */
let can = false;
let session: Session | null = null;

/** The connection's sender; set once by `connection.ts`. */
export function bindComputerVoice(send: (message: PhoneMessage) => boolean): void {
  sender = send;
}

/** The computer said hello: whether it takes a phone's sound. */
export function computerVoiceConnected(takes: boolean): void {
  can = takes;
}

/** The connection went, and the computer's session with it. */
export function computerVoiceLost(): void {
  can = false;
  fail("lost");
}

/** A `voice_*` frame of the computer; one of a session let go changes nothing. */
export function onVoiceFrame(frame: Extract<ServerFrame, { type: `voice_${string}` }>): void {
  const now = session;
  if (!now || frame.session !== now.id) return;
  switch (frame.type) {
    case "voice_started":
      now.taken = true;
      now.tell({ kind: "started" });
      return pump(now);
    case "voice_taken":
      now.out = Math.max(0, now.out - 1);
      return pump(now);
    case "voice_phrase":
      return now.tell({ kind: "phrase", index: frame.index, text: frame.text });
    case "voice_final":
      session = null;
      return now.tell({ kind: "final", text: frame.text });
    case "voice_error":
      return fail(frame.reason);
  }
}

function fail(reason: string): void {
  const now = session;
  session = null;
  now?.tell({ kind: "failed", reason });
}

function send(message: PhoneMessage): void {
  if (!sender(message)) fail("lost");
}

/** Sends what waits while the window has room, then the stop once every sound went. */
function pump(now: Session): void {
  while (session === now && now.taken && now.out < WINDOW && now.waiting.length > 0) {
    now.out += 1;
    send({ type: "voice_audio", session: now.id, seq: now.seq++, data: base64(next(now)) });
  }
  if (session === now && now.taken && now.ending && !now.ended && now.waiting.length === 0) {
    now.ended = true;
    send({ type: "voice_stop", session: now.id });
  }
}

/** The next frame's sound: what waits, in order, up to one full frame. */
function next(now: Session): Uint8Array {
  const parts: Uint8Array[] = [];
  let size = 0;
  while (now.waiting.length > 0 && size < CHUNK) {
    const first = now.waiting[0]!;
    const room = CHUNK - size;
    parts.push(first.subarray(0, room));
    size += Math.min(room, first.length);
    if (first.length > room) now.waiting[0] = first.subarray(room);
    else now.waiting.shift();
  }
  now.held -= size;
  const joined = new Uint8Array(size);
  let at = 0;
  for (const part of parts) {
    joined.set(part, at);
    at += part.length;
  }
  return joined;
}

function base64(bytes: Uint8Array): string {
  let text = "";
  for (let at = 0; at < bytes.length; at += 8_192) text += String.fromCharCode(...bytes.subarray(at, at + 8_192));
  return btoa(text);
}

/** The open computer as the voice controller hears through it. */
export const computerVoice: Computer = {
  ready: () => can,
  warm: () => void (can && sender({ type: "voice_model_warm" })),
  begin(id, tell) {
    session = { id, tell, taken: false, waiting: [], held: 0, out: 0, seq: 0, ending: false, ended: false };
    send({ type: "voice_start", session: id });
  },
  sound(id, bytes) {
    const now = session;
    if (now?.id !== id || now.ending || bytes.length === 0) return;
    // Past the longest recording nothing more is said; a computer that never took it loses its place rather than the phone's memory.
    if (now.held + bytes.length > HELD_BYTES) {
      sender({ type: "voice_cancel", session: id });
      return fail("held");
    }
    now.waiting.push(bytes);
    now.held += bytes.length;
    pump(now);
  },
  stop(id) {
    if (session?.id !== id) return;
    session.ending = true;
    pump(session);
  },
  cancel(id) {
    if (session?.id !== id) return;
    session = null;
    sender({ type: "voice_cancel", session: id });
  },
};

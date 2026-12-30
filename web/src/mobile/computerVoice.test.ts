// The phone's sound on its way to the computer (docs/ui-behavior/voice-input.md, On the phone): what is said before the computer
// took the session waits, no frame goes without a place for it, a stalled link's sound goes joined and in order, and the
// stop follows the last of it.
import { beforeEach, expect, it } from "vitest";
import type { ComputerEvent } from "../voice/onDevice";
import { bindComputerVoice, CHUNK, computerVoice, computerVoiceConnected, computerVoiceGoesOn, computerVoiceLost, HELD_BYTES, onVoiceFrame } from "./computerVoice";
import type { PhoneMessage } from "./protocol";

let sent: PhoneMessage[];
let told: ComputerEvent[];
let up: boolean;
/** The places for sound among all the phone sends (`outgoing.ts`). */
let places: number;

const audio = () => sent.flatMap((one) => (one.type === "voice_audio" ? [one] : []));
const bytesOf = (data: string) => Uint8Array.from(atob(data), (one) => one.charCodeAt(0));
/** The computer took a frame, so its place is free again. */
const taken = (seq: number) => { onVoiceFrame({ type: "voice_taken", session: "a", seq }); places += 1; computerVoiceGoesOn(); };
/** `length` bytes that count on from `from`, so an order lost shows. */
const said = (length: number, from: number) => Uint8Array.from({ length }, (_, at) => (from + at) % 251);

beforeEach(() => {
  sent = [];
  told = [];
  up = true;
  places = 2;
  const send = (message: PhoneMessage) => {
    if (up) sent.push(message);
    return up;
  };
  bindComputerVoice(send, (message) => places > 0 && send(message) && (places -= 1) >= 0);
  computerVoiceConnected(true);
  computerVoice.begin("a", (event) => told.push(event));
});

it("holds what is said until the computer took the session, then sends it in order as places come, the stop last", () => {
  for (let at = 0; at < 5; at += 1) computerVoice.sound("a", said(8_000, at * 8_000));
  computerVoice.stop("a");
  expect(sent).toEqual([{ type: "voice_start", session: "a" }]);
  onVoiceFrame({ type: "voice_started", session: "a" });
  expect(audio()).toHaveLength(2);
  for (let seq = 0; seq < 4; seq += 1) taken(seq);
  // Five quarter seconds went as four frames, each full but the last.
  expect(audio().map((one) => [one.seq, bytesOf(one.data).length])).toEqual([[0, CHUNK], [1, CHUNK], [2, CHUNK], [3, 40_000 - 3 * CHUNK]]);
  const heard = audio().flatMap((one) => [...bytesOf(one.data)]);
  expect(heard).toEqual([...said(40_000, 0)]);
  expect(sent.at(-1)).toEqual({ type: "voice_stop", session: "a" });
  expect(sent.filter((one) => one.type === "voice_stop")).toHaveLength(1);
  onVoiceFrame({ type: "voice_final", session: "a", text: "다 했어", capped: false });
  expect(told).toEqual([{ kind: "started" }, { kind: "final", text: "다 했어" }]);
});

it("tells once why the computer hears no more, and another session's answers change nothing", () => {
  onVoiceFrame({ type: "voice_error", session: "before", reason: "busy" });
  expect(told).toEqual([]);
  onVoiceFrame({ type: "voice_error", session: "a", reason: "model_missing" });
  computerVoiceLost();
  expect(told).toEqual([{ kind: "failed", reason: "model_missing" }]);
  expect(computerVoice.ready()).toBe(false);
});

it("is told of a lost link by the send that found it, and by the connection's end", () => {
  onVoiceFrame({ type: "voice_started", session: "a" });
  up = false;
  computerVoice.stop("a");
  expect(told).toEqual([{ kind: "started" }, { kind: "failed", reason: "lost" }]);
});

it("keeps no more sound than the longest recording for a computer that never took it", () => {
  for (let at = 0; at <= HELD_BYTES; at += 64_000) computerVoice.sound("a", new Uint8Array(64_000));
  expect(sent.at(-1)).toEqual({ type: "voice_cancel", session: "a" });
  expect(told).toEqual([{ kind: "failed", reason: "held" }]);
});

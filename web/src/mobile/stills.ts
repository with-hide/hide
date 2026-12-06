// The kept pictures of done mission steps on the phone (mission-136): read from the computer by the name its mission frame lists
// (`PhonePicture.still`), over the phone link along a View's own transfer (`still_open`, answered by a `look_head` of mode
// `image`, its chunks under the phone's `look_ack` and a `look_end`, or a `look_result`; hided/src/mobile/looks.rs). The parts
// that draw a picture read it through the desktop's `StillReader` (`pageStills.ts`); this is the phone's reader.
//
// The computer sends one transfer at a time, so pictures are read one after another, and never while a View's own read is in
// flight, which a picture's request would replace; one a View's read replaced goes back first in line. A read no connection
// carried, or that a lost connection cut off, rejects with `BytesUnsent`, which `pageStills.ts` reads again once the phone is
// connected; an answer that is not a picture rejects with a plain error, and its step then draws no small frame.

import { BytesUnsent } from "../fileBytes";
import type { StillSource } from "../pageStills";
import { addChunk, assemblyImage, beginAssembly, type Assembly } from "./lookContent";
import type { PhoneMessage, ServerFrame } from "./protocol";
import { usePhone } from "./store";

type Send = (message: PhoneMessage) => boolean;

let sendMessage: Send = () => false;
let requestId: () => string = () => crypto.randomUUID();

/** Where messages go and how a request is named, set once by the connection (as `bindUploads`). */
export function bindStills(send: Send, newRequestId: () => string): void {
  sendMessage = send;
  requestId = newRequestId;
}

type Asked = { still: string; resolve: (picture: Blob) => void; reject: (error: Error) => void };
type Reading = Asked & { requestId: string; assembly: Assembly | null };

/** The pictures asked for and not yet read, the first asked first; at most the pictures the mission frames list. */
const waiting: Asked[] = [];
let reading: Reading | null = null;

/** Reads the kept picture `still` from the computer; rejects when the computer has no picture by that name or sends something else. */
export function readPhoneStill(still: string): Promise<Blob> {
  return new Promise((resolve, reject) => {
    waiting.push({ still, resolve, reject });
    pumpStills();
  });
}

/** A View's own read is in flight: a picture's request now would replace it on the computer. */
function viewReading(): boolean {
  const look = usePhone.getState().detail?.look;
  return look !== null && look !== undefined && (look.content.state === "loading" || look.refreshing);
}

/** Asks for the next picture in line, when none is read and no View's read is in flight. */
export function pumpStills(): void {
  if (reading || viewReading()) return;
  const next = waiting.shift();
  if (!next) return;
  const id = requestId();
  if (!sendMessage({ type: "still_open", request_id: id, still: next.still })) {
    // No connection now: every picture waiting is unsent, read again once the phone is connected.
    stillsLost();
    next.reject(new BytesUnsent("not_connected"));
    return;
  }
  reading = { ...next, requestId: id, assembly: null };
}

/** A View's read replaced the picture being read on the computer: it goes back first in line, read again by the next `pumpStills`. */
export function stillsInterrupted(): void {
  if (!reading) return;
  const { still, resolve, reject } = reading;
  reading = null;
  waiting.unshift({ still, resolve, reject });
}

/** The connection is gone: the picture being read and every one waiting reject as unsent, and are read again once it is back. */
export function stillsLost(): void {
  const unsent = [...(reading ? [reading] : []), ...waiting.splice(0)];
  reading = null;
  for (const asked of unsent) asked.reject(new BytesUnsent("socket_closed"));
}

function settle(picture: Blob | null): void {
  const done = reading;
  reading = null;
  if (done) {
    if (picture) done.resolve(picture);
    else done.reject(new Error("still_unreadable"));
  }
  pumpStills();
}

/**
 * Applies a frame of the picture being read: its head, a chunk (confirmed through `confirm`), its end, or a `look_result` that
 * says there is no picture. False for a frame of anything else, which the View reads take.
 */
export function onStillFrame(frame: ServerFrame, confirm: (requestId: string, seq: number) => void): boolean {
  if (!reading) return false;
  switch (frame.type) {
    case "look_head": {
      if (frame.request_id !== reading.requestId) return false;
      const assembly = frame.mode === "image" ? beginAssembly(frame) : null;
      if (!assembly) settle(null);
      else reading.assembly = assembly;
      return true;
    }
    case "look_chunk": {
      if (frame.request_id !== reading.requestId) return false;
      const next = reading.assembly ? addChunk(reading.assembly, frame.seq, frame.data) : null;
      if (!next) {
        settle(null);
        return true;
      }
      reading.assembly = next;
      confirm(frame.request_id, frame.seq);
      return true;
    }
    case "look_end": {
      if (frame.request_id !== reading.requestId) return false;
      settle(reading.assembly ? assemblyImage(reading.assembly) : null);
      return true;
    }
    case "look_result": {
      if (frame.request_id !== reading.requestId) return false;
      settle(null);
      return true;
    }
    default:
      return false;
  }
}

/** Whether the phone's link to its computer is up, which a picture can be read over. */
function usePhoneLive(): boolean {
  return usePhone((state) => state.connected);
}

/** The phone's source of kept pictures for the desktop's parts (`StillReaderContext`): its reader over the phone link and that link's state. */
export const phoneStillSource: StillSource = { read: readPhoneStill, useLive: usePhoneLive };

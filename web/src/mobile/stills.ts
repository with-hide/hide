// The pictures the phone reads from the computer by name, over the phone link along a View's own transfer (`still_open`, answered
// by a `look_head` of mode `image`, its chunks under the phone's `look_ack` and a `look_end`, or a `look_result`;
// hided/src/mobile/looks.rs): a done mission step's kept picture by the name its mission frame lists (`PhonePicture.still`,
// mission-136), and a picture the operator sent by the name Hide kept it under (`sent`, the desktop's `SentAttachment.stored`),
// on the machine its conversation runs on. The parts that draw a picture read it through the desktop's readers (`StillReader` in
// `pageStills.ts`, `SentPictureReader` in `sentPictures.ts`); this is the phone's reader for both.
//
// The computer sends one transfer at a time, and a `look_open`, an `open` or a `close` ends the one it is sending, so pictures are
// read one after another, never while a View's own read is in flight, and a message that ends the computer's transfer puts the
// picture it cut off back in line (`transferEnded`, which `send` asks of every message). A name has one asker: `pageStills.ts`
// reads a name once while any part draws it, so a name asked again is asked by a part that came after the one that asked before,
// which is gone; the earlier asker is let go and the read, waiting or in flight, goes on for the new one. The newest asked is read
// first, so the pictures on screen come before those of a page left behind, and past `WAITING_CAP` names, however a name came
// into line, the oldest is let go. A read no connection carried, or that a lost connection, a later asker or the cap let go,
// rejects with `BytesUnsent`, which `pageStills.ts` reads again once a part draws it on a live link; an answer that is not a
// picture rejects with a plain error, and its step then draws no small frame.

import { BytesUnsent } from "../fileBytes";
import type { StillSource } from "../pageStills";
import type { SentPictureReader } from "../sentPictures";
import { addChunk, assemblyPicture, beginAssembly, type Assembly } from "./lookContent";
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

/** A picture read whole: its bytes and the image type their signature says. */
type Picture = { bytes: Uint8Array; mime: string };
type Settle = { resolve: (picture: Picture) => void; reject: (error: Error) => void };
/** What a `still_open` names: a kept picture, or a sent one and the machine it was sent to (absent for the computer itself). */
type Named = { still: string } | { sent: string };
/** A picture asked for: `name` is what it is known by in line, one asker each. */
type Asked = { name: string; named: Named; settle: Settle };
type Reading = Asked & { requestId: string; assembly: Assembly | null };
type Unsent = "not_connected" | "socket_closed" | "dropped" | "replaced";

/**
 * The most names waiting: one mission's pictures (`MISSION_PICTURES` in hide-core's phone missions). A name waits once with one
 * asker, so the line holds at most this many names and as many askers.
 */
export const WAITING_CAP = 200;

/** The pictures asked for and not yet read, the newest asked last and read first. */
const waiting: Asked[] = [];
let reading: Reading | null = null;

/** Reads the kept picture `still` from the computer; rejects when the computer has no picture by that name or sends something else. */
export function readPhoneStill(still: string): Promise<Blob> {
  return readNamed(`still\n${still}`, { still }).then(({ bytes, mime }) => new Blob([bytes as BlobPart], { type: mime }));
}

/** Reads the picture the operator sent that the computer's Hide kept as `name`; rejects as `readPhoneStill` does. */
export function readPhoneSent(name: string): Promise<Picture> {
  return readNamed(`sent\n${name}`, { sent: name });
}

function readNamed(name: string, named: Named): Promise<Picture> {
  return new Promise((resolve, reject) => {
    const settle = { resolve, reject };
    if (reading?.name === name) {
      unsent(reading.settle, "replaced");
      reading.settle = settle;
      return;
    }
    const at = waiting.findIndex((asked) => asked.name === name);
    if (at >= 0) unsent(waiting.splice(at, 1)[0]!.settle, "replaced");
    queue({ name, named, settle });
    pumpStills();
  });
}

/** Puts a picture last in line, read next; past the cap the oldest in line is let go. */
function queue(asked: Asked): void {
  waiting.push(asked);
  while (waiting.length > WAITING_CAP) unsent(waiting.shift()!.settle, "dropped");
}

function unsent(settle: Settle, reason: Unsent): void {
  settle.reject(new BytesUnsent(reason));
}

/** A View's own read is in flight: a picture's request now would replace it on the computer. */
function viewReading(): boolean {
  const look = usePhone.getState().detail?.look;
  return look !== null && look !== undefined && (look.content.state === "loading" || look.refreshing);
}

/** Asks for the next picture in line, when none is read and no View's read is in flight. */
export function pumpStills(): void {
  if (reading || viewReading()) return;
  const next = waiting.pop();
  if (!next) return;
  const id = requestId();
  if (!sendMessage({ type: "still_open", request_id: id, ...next.named })) {
    // No connection now: every picture waiting is unsent, read again once the phone is connected.
    stillsLost();
    unsent(next.settle, "not_connected");
    return;
  }
  reading = { ...next, requestId: id, assembly: null };
}

/**
 * What a message does to the computer's one transfer: a `look_open` takes it for a View, an `open` or a `close` ends it and leaves
 * it free; null for a message that leaves it be. `send` puts a picture the message cuts off back in line before sending it, and
 * asks for the next picture once the transfer is free.
 */
export function transferEnded(message: PhoneMessage): "taken" | "freed" | null {
  switch (message.type) {
    case "look_open":
      return "taken";
    case "open":
    case "close":
      return "freed";
    default:
      return null;
  }
}

/** A message ended the picture being read on the computer: it goes back in line to be read next, by the next `pumpStills`. */
export function stillsInterrupted(): void {
  if (!reading) return;
  const { name, named, settle } = reading;
  reading = null;
  queue({ name, named, settle });
}

/** The connection is gone: the picture being read and every one waiting reject as unsent, and are read again once it is back. */
export function stillsLost(): void {
  const cut = [...(reading ? [reading] : []), ...waiting.splice(0)];
  reading = null;
  for (const asked of cut) unsent(asked.settle, "socket_closed");
}

function settle(picture: Picture | null): void {
  const done = reading;
  reading = null;
  if (done) {
    if (picture) done.settle.resolve(picture);
    else done.settle.reject(new Error("still_unreadable"));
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
      settle(reading.assembly ? assemblyPicture(reading.assembly) : null);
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

/**
 * The phone's reader of the pictures the operator sent, for the desktop's parts (`SentPictureReaderContext`): over the phone link,
 * the computer holding to its own cap. A read no connection carried is `BytesUnsent`, asked again later; any other failure is the
 * computer having no such picture, which stays its name. The phone shows no device pane's conversation, and Hide Bot's files are
 * the computer's, so a picture is never another machine's.
 */
export const phoneSentPictures: SentPictureReader = (name, device) =>
  (device === null ? readPhoneSent(name) : Promise.reject(new Error("not_found"))).then(
    ({ bytes }) => ({ bytes, total: bytes.byteLength }),
    (error: unknown) => {
      throw error instanceof BytesUnsent ? error : new Error("not_found");
    },
  );

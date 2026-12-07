// @vitest-environment jsdom
// The phone's reader of a done step's kept pictures (mission-136, `stills.ts`): one `still_open` at a time, the picture
// joined from a View's image read under its name, and never asked while a View's own read is in flight.
import { afterEach, beforeEach, expect, it } from "vitest";
import type { PhoneMessage, ServerFrame } from "./protocol";
import { BytesUnsent } from "../fileBytes";
import { bindStills, onStillFrame, phoneSentPictures, pumpStills, readPhoneStill, stillsInterrupted, stillsLost, transferEnded, WAITING_CAP } from "./stills";
import { patch, usePhone, type Detail } from "./store";

const JPEG = Uint8Array.from([0xff, 0xd8, 0xff, 0xe0, 1, 2, 3, 4, 5, 6, 7]);
const base64 = (bytes: Uint8Array) => btoa(String.fromCharCode(...Array.from(bytes)));

let sent: PhoneMessage[] = [];
let online = true;
let ids = 0;
const confirmed: [string, number][] = [];
const confirm = (requestId: string, seq: number) => void confirmed.push([requestId, seq]);
const opens = () => sent.filter((message) => message.type === "still_open") as Extract<PhoneMessage, { type: "still_open"; still: string }>[];
const sentOpens = () => sent.filter((message) => message.type === "still_open" && "sent" in message) as Extract<PhoneMessage, { type: "still_open"; sent: string }>[];
const settled = <T,>(promise: Promise<T>) => promise.then((value) => ({ value }), (error: unknown) => ({ error }));
const bytesOf = (blob: Blob) =>
  new Promise<Uint8Array>((resolve) => {
    const reader = new FileReader();
    reader.onload = () => resolve(new Uint8Array(reader.result as ArrayBuffer));
    reader.readAsArrayBuffer(blob);
  });

beforeEach(() => {
  sent = [];
  online = true;
  confirmed.length = 0;
  bindStills((message) => {
    if (!online) return false;
    sent.push(message);
    return true;
  }, () => `r${(ids += 1)}`);
});

afterEach(() => {
  stillsLost();
  patch({ detail: null });
});

function serveImage(requestId: string, still: string, bytes: Uint8Array) {
  const data = base64(bytes);
  const frames: ServerFrame[] = [
    { type: "look_head", request_id: requestId, view_id: still, mode: "image", size: bytes.length, total: bytes.length, truncated: false, chunks: 1 },
    { type: "look_chunk", request_id: requestId, seq: 0, data },
    { type: "look_end", request_id: requestId, view_id: still },
  ];
  return frames.map((frame) => onStillFrame(frame, confirm));
}

it("reads one picture at a time and joins it from an image read under its name", async () => {
  const first = settled(readPhoneStill("a".repeat(32)));
  const second = settled(readPhoneStill("b".repeat(32)));
  expect(opens().map((open) => open.still)).toEqual(["a".repeat(32)]);
  const id = opens()[0]!.request_id;
  expect(onStillFrame({ type: "look_chunk", request_id: "someone-else", seq: 0, data: "" }, confirm), "another read's frame is not the stills'").toBe(false);
  expect(serveImage(id, "a".repeat(32), JPEG)).toEqual([true, true, true]);
  const read = await first;
  expect("value" in read && read.value.type).toBe("image/jpeg");
  expect("value" in read && (await bytesOf(read.value))).toEqual(JPEG);
  expect(confirmed).toEqual([[id, 0]]);
  // The next waits until the first ended; an answer that is no picture rejects.
  expect(opens().map((open) => open.still)).toEqual(["a".repeat(32), "b".repeat(32)]);
  const next = opens()[1]!;
  onStillFrame({ type: "look_result", request_id: next.request_id, view_id: next.still, state: "not_found" }, confirm);
  expect(await second).toHaveProperty("error");
});

it("rejects a read that is not an image of a format the phone draws", async () => {
  const read = settled(readPhoneStill("c".repeat(32)));
  const id = opens()[0]!.request_id;
  serveImage(id, "c".repeat(32), Uint8Array.from([1, 2, 3]));
  expect(await read).toHaveProperty("error");
});

it("waits while a View's own read is in flight, and asks again a picture a View's read replaced under a new request", async () => {
  const loading = { row: { id: "v1", kind: "doc", name: "notes.md", unseen: false, at: 1 }, requestId: "look-1", content: { state: "loading" }, shown: false, refreshing: false } as Detail["look"];
  patch({ detail: { key: { device_id: "local", pane_id: "w1:p1" }, look: loading } as Detail });
  const read = settled(readPhoneStill("d".repeat(32)));
  expect(opens(), "a picture's request would replace the View's read on the computer").toEqual([]);
  patch({ detail: { ...usePhone.getState().detail!, look: null } });
  pumpStills();
  const cut = opens()[0]!;
  // A View's read replaced it on the computer: it goes back first in line and is asked again, under a new request.
  stillsInterrupted();
  pumpStills();
  const again = opens()[1]!;
  expect(again.still).toBe("d".repeat(32));
  expect(again.request_id).not.toBe(cut.request_id);
  expect(onStillFrame({ type: "look_end", request_id: cut.request_id, view_id: cut.still }, confirm), "a late frame of the cut read is not the stills'").toBe(false);
  serveImage(again.request_id, again.still, JPEG);
  expect(await read).toHaveProperty("value");
});

it("rejects as unsent a read no connection carried or that a lost connection cut off, which pageStills reads again", async () => {
  const cut = settled(readPhoneStill("e".repeat(32)));
  const behind = settled(readPhoneStill("f".repeat(32)));
  stillsLost();
  for (const read of [await cut, await behind]) expect("error" in read && read.error instanceof BytesUnsent).toBe(true);
  online = false;
  const offline = await settled(readPhoneStill("e".repeat(32)));
  expect("error" in offline && offline.error instanceof BytesUnsent).toBe(true);
  // A name the computer refuses is a plain failure, which marks the picture failed.
  online = true;
  const refused = settled(readPhoneStill("e".repeat(32)));
  const asked = opens().at(-1)!;
  onStillFrame({ type: "look_result", request_id: asked.request_id, view_id: asked.still, state: "refused" }, confirm);
  const answer = await refused;
  expect("error" in answer && !(answer.error instanceof BytesUnsent)).toBe(true);
});

it("keeps one asker per name, the latest, reads the newest asked first, and lets the oldest go unsent past the cap however it came into line", async () => {
  const name = (n: number) => n.toString(16).padStart(32, "0");
  const unsentRead = (read: { error: unknown } | { value: Blob }) => "error" in read && read.error instanceof BytesUnsent;
  const first = settled(readPhoneStill(name(1)));
  const again = settled(readPhoneStill(name(1)));
  expect(opens().map((open) => open.still), "a name asked again while it is read stays one read").toEqual([name(1)]);
  // The part that asked first is gone (pageStills reads a name once while a part draws it): it is let go, the read goes on.
  expect(unsentRead(await first)).toBe(true);
  // Pages visited one after another on a slow link: each name waits once with one asker, however often it is asked.
  const asked = Array.from({ length: WAITING_CAP + 1 }, (_, at) => settled(readPhoneStill(name(at + 2))));
  const repeats = Array.from({ length: 5 }, () => settled(readPhoneStill(name(WAITING_CAP + 2))));
  serveImage(opens()[0]!.request_id, name(1), JPEG);
  expect(await again).toHaveProperty("value");
  for (const read of await Promise.all(repeats.slice(0, -1))) expect(unsentRead(read)).toBe(true);
  // The newest asked is read next; the oldest went unsent once the line passed its cap.
  expect(opens()[1]!.still).toBe(name(WAITING_CAP + 2));
  expect(unsentRead(await asked[0]!)).toBe(true);
  // A read put back in line counts against the cap too: with the line full again, the oldest waiting goes.
  const filling = settled(readPhoneStill(name(WAITING_CAP + 3)));
  stillsInterrupted();
  expect(unsentRead(await asked[1]!)).toBe(true);
  pumpStills();
  expect(opens().at(-1)!.still).toBe(name(WAITING_CAP + 2));
  stillsLost();
  for (const read of [await filling, await repeats.at(-1)!]) expect(unsentRead(read)).toBe(true);
});

it("puts a picture back in line when a message ends the computer's transfer, and asks for it again once the transfer is free", () => {
  expect(transferEnded({ type: "open", device_id: "local", pane_id: "w1:p1", view: "conversation" })).toBe("freed");
  expect(transferEnded({ type: "close" })).toBe("freed");
  expect(transferEnded({ type: "look_open", request_id: "r", device_id: "local", pane_id: "w1:p1", view_id: "v" })).toBe("taken");
  expect(transferEnded({ type: "look_ack", request_id: "r", seq: 0 })).toBeNull();
  expect(transferEnded({ type: "still_open", request_id: "r", still: "a".repeat(32) })).toBeNull();
});

// mission-135 phone-files: a picture the operator sent is asked by the name the computer's Hide kept it under, in the same line as
// the kept pictures, and reaches the desktop's parts as its bytes; one the computer has none of is not found, another machine's is
// never asked, and one no connection carried is asked again later.
it("reads a sent picture by its stored name in the same line, as the desktop's reader answers", async () => {
  const stored = "01234567-0123-4123-8123-0123456789ab-0-screen.jpg";
  const gone = "11111111-1111-4111-8111-111111111111-0-gone.jpg";
  const still = settled(readPhoneStill("a".repeat(32)));
  const picture = settled(phoneSentPictures(stored, null, 1024));
  const missing = settled(phoneSentPictures(gone, null, 1024));
  expect(await settled(phoneSentPictures(stored, "studio", 1024))).toEqual({ error: new Error("not_found") });
  expect(sentOpens(), "one transfer at a time").toEqual([]);
  serveImage(opens()[0]!.request_id, "a".repeat(32), JPEG);
  await still;
  // The newest asked is read first.
  expect(sentOpens().map(({ sent }) => sent)).toEqual([gone]);
  expect(Object.keys(sentOpens()[0]!).sort(), "a name and nothing else").toEqual(["request_id", "sent", "type"]);
  onStillFrame({ type: "look_result", request_id: sentOpens()[0]!.request_id, view_id: gone, state: "not_found" }, confirm);
  expect(await missing).toEqual({ error: new Error("not_found") });
  expect(sentOpens().map(({ sent }) => sent)).toEqual([gone, stored]);
  serveImage(sentOpens()[1]!.request_id, stored, JPEG);
  expect(await picture).toEqual({ value: { bytes: JPEG, total: JPEG.length } });
  online = false;
  const unsent = await settled(phoneSentPictures(stored, null, 1024));
  expect("error" in unsent && unsent.error).toBeInstanceOf(BytesUnsent);
});
  expect(sentOpens().map(({ sent, device_id }) => [sent, device_id])).toEqual([[stored, undefined], [stored, "studio"]]);
  serveImage(sentOpens()[1]!.request_id, stored, JPEG);
  expect(await picture).toEqual({ value: { bytes: JPEG, total: JPEG.length } });
  online = false;
  const unsent = await settled(phoneSentPictures(stored, null, 1024));
  expect("error" in unsent && unsent.error).toBeInstanceOf(BytesUnsent);
});

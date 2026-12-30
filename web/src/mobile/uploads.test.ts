// The files of a reply on the phone (Doop 08, 09): each uploaded one phone message at a time, at most four upload frames out that the
// computer has not answered, across files and cancels; a cancel, a lost connection, a failed file and the relay's daily limit each
// end as the operator can act on; a reply takes only the files it named, and its photos are kept as the desktop keeps what it sent.
import { afterEach, beforeEach, expect, it } from "vitest";
import { attachPicked } from "./pickFiles";
import { attachedOf } from "../deskComposer";
import { lineFiles } from "../deskComposer";
import { phoneLines } from "./messages";
import { MAX_FRAME_BYTES, type ConversationMessage, type PhoneMessage, type ServerFrame } from "./protocol";
import { Outgoing } from "./outgoing";
import { patch, usePhone } from "./store";
import {
  BATCH_BYTES,
  REPLY_BAR,
  CHUNK,
  FILE_BYTES,
  addFile,
  bindUploads,
  boxNotices,
  fileName,
  onAttachAck as uploadAnswered,
  filesTaken,
  removeFile,
  replyFiles,
  reserveFile,
  resetUploads,
  retryFile,
  reuploadFiles,
  uploadsConnected,
  uploadsGoOn,
  uploadsLost,
} from "./uploads";

let sent: PhoneMessage[] = [];
/** The places of this phone's socket (`outgoing.ts`), which the uploads fill four of. */
let places: Outgoing;
const connect = () => { places = new Outgoing((text) => sent.push(JSON.parse(text) as PhoneMessage), () => undefined, uploadsGoOn); };
/** The computer's answer to the oldest upload frame out, as `connection.ts` takes it. */
const onAttachAck = (frame: Parameters<typeof uploadAnswered>[0]) => {
  uploadAnswered(frame);
  // A file that is in was answered frame by frame before that.
  if (frame.done) for (const one of ofType("attach_chunk").filter(({ stage }) => stage === frame.stage)) places.heard({ type: "attach_ack", stage: one.stage, seq: one.seq } as ServerFrame);
  places.heard({ type: "attach_ack", ...frame } as ServerFrame);
};

beforeEach(() => {
  sent = [];
  resetUploads();
  patch({ connected: true, files: [], fileNotices: {}, detail: null });
  connect();
  bindUploads((message) => usePhone.getState().connected && places.bulk(message));
});

afterEach(() => resetUploads());

function attach(name: string, size: number, kind: "photo" | "file" = "file"): string {
  const id = reserveFile(REPLY_BAR, name, kind)!;
  addFile(id, { name, bytes: new Uint8Array(size).fill(7), kind, thumb: kind === "photo" ? "data:image/jpeg;base64,AA==" : null });
  return id;
}

const lines = () => boxNotices(usePhone.getState().files, usePhone.getState().connected, usePhone.getState().fileNotices[REPLY_BAR]);
const ofType = <T extends PhoneMessage["type"]>(type: T) => sent.filter((message): message is Extract<PhoneMessage, { type: T }> => message.type === type);
const state = (id: string) => usePhone.getState().files.find((file) => file.id === id);

it("uploads a file in chunks of one phone message, four out at most, and names its stage once the computer has every byte", () => {
  const size = CHUNK * 6 + 5;
  const id = attach("holder.log", size);
  const begin = ofType("attach_begin")[0]!;
  expect(begin).toEqual({ type: "attach_begin", stage: begin.stage, name: "holder.log", size });
  expect(begin.stage).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  // Four upload frames (WINDOW) go before any is answered, the begin among them, each one phone message as JSON.
  expect(ofType("attach_chunk").map((chunk) => chunk.seq)).toEqual([0, 1, 2]);
  for (const chunk of ofType("attach_chunk")) expect(new TextEncoder().encode(JSON.stringify(chunk)).length).toBeLessThanOrEqual(MAX_FRAME_BYTES);
  expect(replyFiles(REPLY_BAR)).toBeNull();

  onAttachAck({ stage: begin.stage, begun: true });
  expect(ofType("attach_chunk").map((chunk) => chunk.seq)).toEqual([0, 1, 2, 3]);
  onAttachAck({ stage: begin.stage, seq: 0 });
  expect(ofType("attach_chunk").map((chunk) => chunk.seq)).toEqual([0, 1, 2, 3, 4]);
  expect(state(id)!.sent).toBe(CHUNK);
  for (let seq = 1; seq <= 6; seq += 1) onAttachAck({ stage: begin.stage, seq });
  // The last chunk is shorter, and the end follows it.
  expect(ofType("attach_chunk")).toHaveLength(7);
  expect(atob(ofType("attach_chunk")[6]!.data)).toHaveLength(5);
  expect(ofType("attach_end")).toEqual([{ type: "attach_end", stage: begin.stage }]);
  expect(state(id)!.state).toBe("uploading");

  onAttachAck({ stage: begin.stage, done: true });
  expect(state(id)).toMatchObject({ state: "ready", sent: size });
  expect(replyFiles(REPLY_BAR)?.stages).toEqual([begin.stage]);
});

it("uploads the files one after another in the order picked, and a reply names them in that order", () => {
  attach("a.log", 3);
  attach("b.log", 3);
  const [first] = ofType("attach_begin");
  expect(ofType("attach_begin")).toHaveLength(1);
  onAttachAck({ stage: first!.stage, seq: 0 });
  onAttachAck({ stage: first!.stage, done: true });
  const second = ofType("attach_begin")[1]!;
  expect(second.name).toBe("b.log");
  onAttachAck({ stage: second.stage, seq: 0 });
  onAttachAck({ stage: second.stage, done: true });
  expect(replyFiles(REPLY_BAR)?.stages).toEqual([first!.stage, second.stage]);
});

it("leaves out a file past 10 MB, or past the reply's 40 MB, with one line, and keeps the others", () => {
  const kept = attach("small.log", 10);
  attach("trace.json", FILE_BYTES + 1);
  expect(usePhone.getState().fileNotices[REPLY_BAR]).toEqual([{ kind: "too_large", files: [{ name: "trace.json", size: FILE_BYTES + 1 }] }]);
  expect(usePhone.getState().files.map((file) => file.id)).toEqual([kept]);
  for (let index = 0; index < 3; index += 1) attach(`big-${index}.bin`, FILE_BYTES);
  attach("over.bin", BATCH_BYTES - 3 * FILE_BYTES);
  attach("over-2.bin", BATCH_BYTES - 3 * FILE_BYTES);
  // Each reason has its line, and names every file left out for it.
  expect(usePhone.getState().fileNotices[REPLY_BAR]).toEqual([{ kind: "too_large", files: [{ name: "trace.json", size: FILE_BYTES + 1 }] }, { kind: "too_much", files: [{ name: "over.bin", size: 0 }, { name: "over-2.bin", size: 0 }] }]);
  expect(usePhone.getState().files).toHaveLength(4);
  // An eighth file is the last one a reply attaches.
  for (let index = 0; index < 4; index += 1) attach(`n-${index}.txt`, 1);
  expect(reserveFile(REPLY_BAR, "ninth.txt", "file")).toBeNull();
  expect(usePhone.getState().fileNotices[REPLY_BAR]).toContainEqual({ kind: "too_many", files: [{ name: "ninth.txt", size: 0 }] });
});

it("attaches the first eight of a pick past the cap and says how many it left out, for that pick alone", async () => {
  const picked = (count: number) => Array.from({ length: count }, (_, index) => new File(["a"], `${index}.txt`, { type: "text/plain" }));
  const left = (...names: string[]) => [{ kind: "too_many", files: names.map((name) => ({ name, size: 0 })) }];
  await attachPicked(REPLY_BAR, picked(11));
  expect(usePhone.getState().files.map((file) => file.name)).toEqual(picked(8).map((file) => file.name));
  expect(lines()).toEqual(left("8.txt", "9.txt", "10.txt"));
  await attachPicked(REPLY_BAR, picked(2));
  expect(usePhone.getState().files).toHaveLength(8);
  expect(lines()).toEqual(left("0.txt", "1.txt"));
  // A picker closed without a pick: those files are still left out.
  await attachPicked(REPLY_BAR, []);
  expect(lines()).toEqual(left("0.txt", "1.txt"));
  removeFile(usePhone.getState().files[0]!.id);
  await attachPicked(REPLY_BAR, picked(1));
  expect(usePhone.getState().files).toHaveLength(8);
  expect(lines()).toEqual([]);
});

/** Answers the oldest upload frame not yet answered, as the computer does, in order; returns false when none is out. */
function answerNext(answered: { count: number }): boolean {
  const uploads = sent.filter((message) => message.type.startsWith("attach_"));
  const frame = uploads[answered.count];
  if (!frame || !("stage" in frame)) return false;
  answered.count += 1;
  if (frame.type === "attach_begin") onAttachAck({ stage: frame.stage, begun: true });
  else if (frame.type === "attach_chunk") onAttachAck({ stage: frame.stage, seq: frame.seq });
  else if (frame.type === "attach_end") onAttachAck({ stage: frame.stage, done: true });
  else onAttachAck({ stage: frame.stage, cancelled: true });
  return true;
}

const outstanding = (answered: { count: number }) => sent.filter((message) => message.type.startsWith("attach_")).length - answered.count;

it("drops only the file whose × was pressed, and keeps four frames out at most across its cancel and the next file", () => {
  const first = attach("a.log", CHUNK * 8);
  const second = attach("b.log", CHUNK * 8);
  const stage = ofType("attach_begin")[0]!.stage;
  const answered = { count: 0 };
  expect(outstanding(answered)).toBe(4);
  // Pressed before any answer: the cancel and the next file wait for the frames already out to be answered.
  removeFile(first);
  expect(usePhone.getState().files.map((file) => file.id)).toEqual([second]);
  expect(ofType("attach_cancel")).toEqual([]);
  expect(ofType("attach_begin")).toHaveLength(1);
  while (answerNext(answered)) expect(outstanding(answered)).toBeLessThanOrEqual(4);
  // The cancel went before the next file began, and that file went whole.
  const order = sent.filter((message) => message.type === "attach_cancel" || message.type === "attach_begin").map((message) => message.type);
  expect(order).toEqual(["attach_begin", "attach_cancel", "attach_begin"]);
  expect(ofType("attach_cancel")).toEqual([{ type: "attach_cancel", stage }]);
  expect(state(second)).toMatchObject({ state: "ready", sent: CHUNK * 8 });
});

it("says why a file is red while one is: the line stays for the next as one is pressed, beside what was left out", () => {
  const [first, second] = [attach("a.log", 2), attach("b.log", 2)];
  onAttachAck({ stage: ofType("attach_begin")[0]!.stage, failed: "staging_full" });
  onAttachAck({ stage: ofType("attach_begin")[1]!.stage, failed: "stage_failed" });
  attach("trace.json", FILE_BYTES + 1);
  const leftOut = { kind: "too_large", files: [{ name: "trace.json", size: FILE_BYTES + 1 }] };
  expect(lines()).toEqual([{ kind: "failed", name: "a.log", reason: "staging_full" }, leftOut]);
  retryFile(first);
  expect(lines()).toEqual([{ kind: "failed", name: "b.log", reason: "stage_failed" }, leftOut]);
  retryFile(second);
  expect(lines()).toEqual([leftOut]);
});

it("fails only the file the computer refused; pressing it uploads it again under a new stage, and the reply waits for it", () => {
  const failing = attach("a.log", 2);
  const fine = attach("b.log", 2);
  const refused = ofType("attach_begin")[0]!.stage;
  // The frames of it already on their way are refused after it.
  for (const failed of ["staging_full", "unknown_stage", "unknown_stage"]) onAttachAck({ stage: refused, failed });
  expect(state(failing)).toMatchObject({ state: "failed", reason: "staging_full" });
  const next = ofType("attach_begin")[1]!;
  onAttachAck({ stage: next.stage, done: true });
  expect(state(fine)!.state).toBe("ready");
  expect(replyFiles(REPLY_BAR)).toBeNull();

  retryFile(failing);
  const again = ofType("attach_begin")[2]!;
  expect(again.stage).not.toBe(refused);
  onAttachAck({ stage: again.stage, done: true });
  expect(replyFiles(REPLY_BAR)?.stages).toEqual([again.stage, next.stage]);
});

it("uploads every unsent file again under new stages once a lost connection is back, since the computer released them", () => {
  const done = attach("a.log", 2);
  const first = ofType("attach_begin")[0]!.stage;
  onAttachAck({ stage: first, done: true });
  attach("b.log", CHUNK * 4);
  patch({ connected: false });
  uploadsLost(null);
  expect(usePhone.getState().files.map((file) => [file.state, file.sent])).toEqual([["uploading", 0], ["uploading", 0]]);
  sent = [];
  patch({ connected: true });
  connect();
  uploadsConnected();
  const restarted = ofType("attach_begin")[0]!;
  expect(restarted.name).toBe("a.log");
  // The computer had this one whole: it is named again, and no byte of it goes until the computer says it no longer holds it.
  expect(restarted.stage).toBe(first);
  expect(sent).toEqual([restarted]);
  onAttachAck({ stage: first, done: true });
  expect(state(done)!.state).toBe("ready");
  expect(ofType("attach_chunk").every((chunk) => chunk.stage !== first)).toBe(true);
  const half = ofType("attach_begin")[1]!;
  expect(half.name).toBe("b.log");
  expect(ofType("attach_chunk").map((chunk) => [chunk.stage, chunk.seq])).toEqual([[half.stage, 0], [half.stage, 1], [half.stage, 2]]);
});

it("asks about a file whose last answer was lost before it sends any byte of it again", () => {
  const id = attach("a.log", CHUNK);
  const first = ofType("attach_begin")[0]!.stage;
  expect(ofType("attach_end")).toHaveLength(1);
  patch({ connected: false });
  uploadsLost(null);
  sent = [];
  patch({ connected: true });
  connect();
  uploadsConnected();
  expect(sent).toEqual([{ type: "attach_begin", stage: first, name: "a.log", size: CHUNK }]);
  onAttachAck({ stage: first, done: true });
  expect(state(id)!.state).toBe("ready");
});

it("uploads a finished file again when the computer no longer holds it, or does not take its stage up", () => {
  const id = attach("a.log", CHUNK);
  const first = ofType("attach_begin")[0]!.stage;
  onAttachAck({ stage: first, done: true });
  const back = () => {
    patch({ connected: false });
    uploadsLost(null);
    sent = [];
    patch({ connected: true });
    uploadsConnected();
  };
  back();
  // A second loss before the answer asks again.
  back();
  expect(sent.map((message) => message.type)).toEqual(["attach_begin"]);
  onAttachAck({ stage: first, begun: true });
  expect(ofType("attach_chunk").map((chunk) => chunk.stage)).toEqual([first]);
  onAttachAck({ stage: first, seq: 0 });
  onAttachAck({ stage: first, done: true });
  expect(state(id)!.state).toBe("ready");
  back();
  onAttachAck({ stage: first, failed: "invalid_request_id" });
  const anew = ofType("attach_begin")[1]!;
  expect(anew.stage).not.toBe(first);
  expect(state(id)!.state).toBe("uploading");
  expect(usePhone.getState().fileNotices).toEqual({});
});

/** The link goes and comes back; what went out since. */
function cutLink(): string[] {
  patch({ connected: false });
  uploadsLost(null);
  sent = [];
  patch({ connected: true });
  connect();
  uploadsConnected();
  return ofType("attach_begin").map(({ name }) => name);
}
/** The computer's answer to the upload in front: it holds the file whole, or takes it as a new one. */
const answerFront = (answer: "done" | "begun") => onAttachAck({ stage: ofType("attach_begin").at(-1)!.stage, [answer]: true });

it("says how many files are in while the others go up again after a lost link, one that was in counted until the computer has it no more", () => {
  attach("a.log", 2);
  answerFront("done");
  attach("b.log", CHUNK * 2);
  attach("c.log", 2);
  expect(lines()).toEqual([]);
  patch({ connected: false });
  uploadsLost(null);
  // Out of reach the screen says so itself.
  expect(lines()).toEqual([]);
  sent = [];
  patch({ connected: true });
  connect();
  uploadsConnected();
  expect(lines()).toEqual([{ kind: "again", in: 1, of: 3 }]);
  answerFront("done");
  expect(lines()).toEqual([{ kind: "again", in: 1, of: 3 }]);
  answerFront("done");
  answerFront("done");
  expect(lines()).toEqual([]);
  cutLink();
  // All were in, and nothing goes up again unless the computer let one go.
  expect(lines()).toEqual([]);
  answerFront("begun");
  expect(lines()).toEqual([{ kind: "again", in: 2, of: 3 }]);
});

it("stops after three links lost under an upload with no file up in between, keeps what was in, and starts over at a press", () => {
  attach("a.log", CHUNK * 8);
  const second = attach("b.log", CHUNK * 8);
  expect([cutLink(), cutLink()]).toEqual([["a.log"], ["a.log"]]);
  answerFront("done");
  // One went up whole, so the count began again; that the computer still has it when asked is no file up.
  for (let at = 0; at < 2; at += 1) {
    cutLink();
    answerFront("done");
    expect(ofType("attach_begin").map(({ name }) => name)).toEqual(["a.log", "b.log"]);
  }
  // A try that never got through cuts nothing.
  patch({ connected: false });
  uploadsLost(null);
  expect(state(second)).toMatchObject({ state: "failed", reason: "cut" });
  uploadsLost(null);
  expect(cutLink()).toEqual(["a.log"]);
  answerFront("done");
  expect(usePhone.getState().files.map((file) => file.state)).toEqual(["ready", "failed"]);
  expect(lines()).toEqual([{ kind: "failed", name: "b.log", reason: "cut" }]);
  retryFile(second);
  expect([ofType("attach_begin").at(-1)!.name, lines()]).toEqual(["b.log", []]);
  cutLink();
  expect(state(second)).toMatchObject({ state: "uploading", lost: "again" });
});

it("ends the uploads with the daily limit's line when the relay's day is spent, and starts none on the retries", () => {
  attach("a.log", CHUNK * 2);
  uploadsLost("daily_limit");
  uploadsLost(null);
  expect(usePhone.getState().files.map((file) => file.state)).toEqual(["failed"]);
  expect(lines()).toEqual([{ kind: "daily_limit" }]);
  sent = [];
  uploadsConnected();
  expect(sent).toEqual([]);
});

it("uploads every file again when the computer refused a reply because it no longer holds one of them", () => {
  attach("a.log", 2);
  const first = ofType("attach_begin")[0]!.stage;
  onAttachAck({ stage: first, done: true });
  reuploadFiles(REPLY_BAR);
  // The stage the computer may still hold is dropped before the file goes up again.
  expect(ofType("attach_cancel")).toEqual([{ type: "attach_cancel", stage: first }]);
  const again = ofType("attach_begin")[1]!;
  expect(again.stage).not.toBe(first);
  expect(replyFiles(REPLY_BAR)).toBeNull();
});

it("keeps a name the computer takes as one file name, its extension kept", () => {
  expect(fileName("../../etc/passwd")).toBe(".._.._etc_passwd");
  expect(fileName("a\u0000b.log")).toBe("a_b.log");
  const long = `${"메모리 사용량 측정 ".repeat(10)}.log`;
  const kept = fileName(long);
  expect(new TextEncoder().encode(kept).length).toBeLessThanOrEqual(96);
  expect(kept.endsWith(".log")).toBe(true);
});

it("reads the quoted paths in front of an operator's message as its files and the rest as its words", () => {
  const stage = "01234567-0123-4123-8123-0123456789ab";
  const text = `"/Users/me/.hide/state/attachments/${stage}-holder.log" "C:\\\\Users\\\\me\\\\shot \\"1\\".png" 차이 나는 부분 봐 줘.`;
  expect(attachedOf(text)).toEqual({
    paths: [`/Users/me/.hide/state/attachments/${stage}-holder.log`, 'C:\\Users\\me\\shot "1".png'],
    words: "차이 나는 부분 봐 줘.",
  });
  // A record from before that holds a Windows path with each `\` doubled and `$` escaped, a device's path with only the latter.
  expect(attachedOf(`"C:\\\\work\\\\\\$5 a.png" "C:/work/\\$5.png" 봐 줘`)).toEqual({ paths: ["C:\\work\\$5 a.png", "C:/work/$5.png"], words: "봐 줘" });
  // A Windows path is typed as it is (with-hide/hide#4376), in single quotes when a shell would read something in its name.
  expect(attachedOf(`"C:\\Users\\me\\화면 1.png" 'C:\\a\\it''s $5.png' "C:/a/b.png" 봐 줘`)).toEqual({
    paths: ["C:\\Users\\me\\화면 1.png", "C:\\a\\it's $5.png", "C:/a/b.png"],
    words: "봐 줘",
  });
  // A share's path in either separator, and one a record from before holds doubled.
  expect(attachedOf(`"\\\\server\\share\\a b.png" '\\\\server\\c$\\a.png' '//wsl$/Ubuntu/a.png' "\\\\\\\\server\\\\share\\\\a.png" 봐 줘`)).toEqual({
    paths: ["\\\\server\\share\\a b.png", "\\\\server\\c$\\a.png", "//wsl$/Ubuntu/a.png", "\\\\server\\share\\a.png"],
    words: "봐 줘",
  });
  expect(attachedOf("'quoted' 그대로")).toEqual({ paths: [], words: "'quoted' 그대로" });
  expect(attachedOf('"not a path" 그대로')).toEqual({ paths: [], words: '"not a path" 그대로' });
});

/** The operator's message as hided projects it: its words, the images the agent recorded it with, and the files it recorded beside it. */
function you(id: number, text: string, images = 0, files: string[] = []): ConversationMessage {
  return { id, who: "you", text, truncated: false, at_ms: 1_000 + id, ...(images > 0 ? { images } : {}), ...(files.length > 0 ? { files } : {}) };
}

/** What the conversation draws over `message`: its files and the words after them, as the phone reads the message (`phoneLines`). */
function shown(message: ConversationMessage) {
  const line = phoneLines({ messages: [message], updates: [], parts: {}, sessions: {}, before: null }, []).lines.find((one) => one.kind === "user");
  if (line?.kind !== "user") throw new Error("the operator's message reads as their line");
  return lineFiles(line, "사진");
}

/** Uploads files to the end and the computer takes them with the words that named them; their stages. */
function sendFiles(names: readonly string[], kind: "photo" | "file" = "file"): string[] {
  const ids: string[] = [];
  const stages: string[] = [];
  for (const name of names) {
    ids.push(attach(name, 4, kind));
    const stage = ofType("attach_begin").at(-1)!.stage;
    stages.push(stage);
    onAttachAck({ stage, begun: true });
    onAttachAck({ stage, seq: 0 });
    onAttachAck({ stage, done: true });
  }
  filesTaken(ids);
  return stages;
}

it("draws a photo this phone sent at once from the bytes that went up, and names any other file with the name Hide kept it under", () => {
  const [stage] = sendFiles(["screen.jpg"], "photo");
  expect(usePhone.getState().files).toEqual([]);
  const mine = shown(you(20, `"/state/attachments/${stage}-screen.jpg" 확인해 줘.`));
  expect(mine.words).toBe("확인해 줘.");
  expect(mine.files).toEqual([{ name: "screen.jpg", size: null, preview: expect.stringMatching(/^blob:/), stored: `${stage}-screen.jpg` }]);
  // The same words sent again with no file attached nothing.
  expect(shown(you(30, "확인해 줘."))).toEqual({ files: [], words: "확인해 줘." });
  // A log is kept by its name alone; a file another screen sent is its name, read back by the name Hide kept it under.
  const [log] = sendFiles(["holder.log"]);
  const other = "01234567-0123-4123-8123-0123456789ab-shot.jpg";
  expect(shown(you(40, "", 1, [`${log}-holder.log`, other])).files).toEqual([
    { name: "holder.log", size: null, preview: null, stored: `${log}-holder.log` },
    { name: "shot.jpg", size: null, preview: null, stored: other },
  ]);
});

it("names images the agent kept with no path as photos, never tied to an upload by their count", () => {
  sendFiles(["IMG_0001.jpg"], "photo");
  const photo = { name: "사진", size: null, preview: null, stored: null };
  expect(shown(you(400, "", 1))).toEqual({ files: [photo], words: "" });
  expect(shown(you(500, "확인해줘", 2))).toEqual({ files: [photo, photo], words: "확인해줘" });
});

it("takes off the bar only the files the landed reply named, and keeps a file picked while it was on its way", () => {
  attach("sent.log", 2);
  const stage = ofType("attach_begin")[0]!.stage;
  onAttachAck({ stage, done: true });
  const reply = replyFiles(REPLY_BAR)!;
  const picked = attach("later.log", CHUNK * 2);
  filesTaken(reply.ids);
  expect(usePhone.getState().files.map((file) => [file.id, file.state])).toEqual([[picked, "uploading"]]);
});

it("leaves out a photo the phone cannot make smaller, by what is wrong with it, says no more of the pick before, and never sends the original", async () => {
  // Node has no image decoder, as a phone that cannot draw a photo's format has none for it.
  const photo = (name: string, type: string) => new File([new Uint8Array([0xff, 0xd8, 0xff, 0xe1])], name, { type });
  await attachPicked(REPLY_BAR, [photo("IMG_0042.HEIC", "image/heic"), photo("IMG_0043.heic", "")]);
  expect(lines()).toEqual([{ kind: "photo_kind", files: [{ name: "IMG_0042.HEIC", size: 0 }, { name: "IMG_0043.heic", size: 0 }] }]);
  await attachPicked(REPLY_BAR, [photo("broken.jpg", "image/jpeg")]);
  expect(lines()).toEqual([{ kind: "photo_failed", files: [{ name: "broken.jpg", size: 0 }] }]);
  expect(usePhone.getState().files).toEqual([]);
  expect(ofType("attach_begin")).toEqual([]);
});



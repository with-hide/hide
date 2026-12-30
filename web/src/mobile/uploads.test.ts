// The files of a reply on the phone (Doop 08, 09): each uploaded one phone message at a time, at most four upload frames out that the
// computer has not answered, across files and cancels; a cancel, a lost connection, a failed file and the relay's daily limit each
// end as the operator can act on; a reply takes only the files it named, and its photos are kept as the desktop keeps what it sent.
import { afterEach, beforeEach, expect, it } from "vitest";
import { attachPicked } from "./pickFiles";
import { attachedOf } from "../deskComposer";
import { lineFiles } from "../deskComposer";
import { phoneLines } from "./messages";
import { MAX_FRAME_BYTES, OLDER_MAX_FILES, type ConversationMessage, type PhoneMessage } from "./protocol";
import { patch, usePhone } from "./store";
import {
  BATCH_BYTES,
  REPLY_BAR,
  CHUNK,
  FILE_BYTES,
  HELD_BYTES,
  START_BOX,
  addFile,
  bindUploads,
  fileName,
  messageParts,
  onAttachAck,
  filesTaken,
  removeFile,
  replyFiles,
  reserveFile,
  resetUploads,
  retryFile,
  reuploadFiles,
  uploadsConnected,
  uploadsLost,
} from "./uploads";

let sent: PhoneMessage[] = [];

beforeEach(() => {
  sent = [];
  resetUploads();
  patch({ connected: true, files: [], fileNotices: {}, detail: null, bots: null, maxFiles: OLDER_MAX_FILES });
  bindUploads((message) => {
    if (!usePhone.getState().connected) return false;
    sent.push(message);
    return true;
  });
});

afterEach(() => resetUploads());

function attach(name: string, size: number, kind: "photo" | "file" = "file"): string {
  const id = reserveFile(REPLY_BAR, name, kind)!;
  addFile(id, { name, bytes: new Uint8Array(size).fill(7), kind, thumb: kind === "photo" ? "data:image/jpeg;base64,AA==" : null });
  return id;
}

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

it("leaves out a file past 10 MB with one line, and keeps the others", () => {
  const kept = attach("small.log", 10);
  attach("trace.json", FILE_BYTES + 1);
  expect(usePhone.getState().fileNotices[REPLY_BAR]).toEqual({ kind: "too_large", name: "trace.json", size: FILE_BYTES + 1 });
  expect(usePhone.getState().files.map((file) => file.id)).toEqual([kept]);
});

const picked = (count: number) => Array.from({ length: count }, (_, index) => new File(["a"], `${index}.txt`, { type: "text/plain" }));
const names = (parts: string[][]) => parts.map((ids) => ids.map((id) => state(id)!.name));

it.each([9, 20, 64, 70])("takes a pick of %i files whole and in order, in as few messages as the computer allows", async (count) => {
  patch({ maxFiles: 64 });
  await attachPicked(REPLY_BAR, picked(count));
  expect(usePhone.getState().fileNotices).toEqual({});
  const parts = names(messageParts(REPLY_BAR));
  expect(parts.flat()).toEqual(picked(count).map((file) => file.name));
  expect(parts.map((part) => part.length)).toEqual(count > 64 ? [64, count - 64] : [count]);
  // A computer that takes eight at once gets the same files in more messages.
  patch({ maxFiles: 8 });
  const older = names(messageParts(REPLY_BAR));
  expect(older.flat()).toEqual(parts.flat());
  expect(older.every((part) => part.length <= 8)).toBe(true);
});

it("starts another message where large files among small ones pass 40 MB, and stops only at what the phone holds", () => {
  patch({ maxFiles: 64 });
  attach("small.txt", 1);
  for (let index = 0; index < 5; index += 1) attach(`big-${index}.bin`, FILE_BYTES);
  attach("last.txt", 1);
  expect(names(messageParts(REPLY_BAR))).toEqual([["small.txt", "big-0.bin", "big-1.bin", "big-2.bin"], ["big-3.bin", "big-4.bin", "last.txt"]]);
  for (let index = 5; index < 8; index += 1) attach(`big-${index}.bin`, FILE_BYTES);
  expect(usePhone.getState().fileNotices[REPLY_BAR]).toEqual({ kind: "too_much", limit: HELD_BYTES });
  expect(usePhone.getState().files).toHaveLength(9);
});

it("keeps a start to one message, and says how many files of a pick it left out, for that pick alone", async () => {
  patch({ maxFiles: 8 });
  await attachPicked(START_BOX, picked(11));
  expect(usePhone.getState().files.map((file) => file.name)).toEqual(picked(8).map((file) => file.name));
  expect(usePhone.getState().fileNotices[START_BOX]).toEqual({ kind: "too_many", limit: 8, left: 3 });
  removeFile(usePhone.getState().files[0]!.id);
  await attachPicked(START_BOX, picked(1));
  expect(usePhone.getState().fileNotices[START_BOX]).toBeUndefined();
  for (const { id } of [...usePhone.getState().files]) removeFile(id);
  for (let index = 0; index < 5; index += 1) {
    const id = reserveFile(START_BOX, `big-${index}.bin`, "file")!;
    addFile(id, { name: `big-${index}.bin`, bytes: new Uint8Array(FILE_BYTES), kind: "file", thumb: null });
  }
  expect(usePhone.getState().fileNotices[START_BOX]).toEqual({ kind: "too_much", limit: BATCH_BYTES });
  expect(usePhone.getState().files).toHaveLength(4);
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

it("fails only the file the computer refused; pressing it uploads it again under a new stage, and the reply waits for it", () => {
  const failing = attach("a.log", 2);
  const fine = attach("b.log", 2);
  const refused = ofType("attach_begin")[0]!.stage;
  onAttachAck({ stage: refused, failed: "staging_full" });
  expect(state(failing)).toMatchObject({ state: "failed", reason: "staging_full" });
  expect(usePhone.getState().fileNotices[REPLY_BAR]).toEqual({ kind: "failed" });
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
  attach("b.log", CHUNK * 2);
  patch({ connected: false });
  uploadsLost(null);
  expect(usePhone.getState().files.map((file) => [file.state, file.sent])).toEqual([["uploading", 0], ["uploading", 0]]);
  sent = [];
  patch({ connected: true });
  uploadsConnected();
  const restarted = ofType("attach_begin")[0]!;
  expect(restarted.name).toBe("a.log");
  expect(restarted.stage).not.toBe(first);
  onAttachAck({ stage: restarted.stage, done: true });
  expect(state(done)!.state).toBe("ready");
});

it("ends the uploads with the daily limit's line when the relay's day is spent, and starts none on the retries", () => {
  attach("a.log", CHUNK * 2);
  uploadsLost("daily_limit");
  uploadsLost(null);
  expect(usePhone.getState().files.map((file) => file.state)).toEqual(["failed"]);
  expect(usePhone.getState().fileNotices[REPLY_BAR]).toEqual({ kind: "daily_limit" });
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

it("leaves out a photo the phone cannot make smaller with its line, and never sends the original", async () => {
  // Node has no image decoder, as a phone that cannot draw a photo's format has none for it.
  await attachPicked(REPLY_BAR, [new File([new Uint8Array([0xff, 0xd8, 0xff, 0xe1])], "IMG_0042.HEIC", { type: "image/heic" })]);
  expect(usePhone.getState().files).toEqual([]);
  expect(usePhone.getState().fileNotices[REPLY_BAR]).toEqual({ kind: "photo_failed", name: "IMG_0042.HEIC" });
  expect(ofType("attach_begin")).toEqual([]);
});



it("holds no more files than the computer keeps until their messages go, so the first of a pick is not let go for the last", () => {
  for (const [maxFiles, holds] of [[64, 512], [8, 128]] as const) {
    resetUploads();
    usePhone.setState({ files: [], fileNotices: {}, maxFiles });
    const slots = Array.from({ length: holds + 1 }, (_, at) => reserveFile(REPLY_BAR, `${at}.txt`, "file"));
    expect(slots.filter((slot) => slot === null)).toHaveLength(1);
    expect(slots.at(-1)).toBeNull();
    expect(usePhone.getState().fileNotices[REPLY_BAR]).toEqual({ kind: "too_many", limit: holds, left: 1 });
  }
});

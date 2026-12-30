// The files attached to the message being written (Doop 08, 09), on the open detail's reply bar, in the start sheet and on each Hide
// Bot box, every box holding its own (`ComposerFile.box`, contract B22): each one uploaded to the computer as soon as it is picked,
// one at a time, in `attach_chunk` frames of one phone message each (hided/src/mobile/uploads.rs owns the frames and their numbers),
// and sent with the words as one `input`, `start_agent` or `bot_thread` send naming their stages. The computer answers every upload frame once, so the phone counts the
// frames of every kind it has out on the connection, whichever file they belong to, and keeps at most `WINDOW` unanswered: it never
// fills the eight frames hided takes from it at once, not even across a cancel and the next file. A lost connection takes the
// copies still on their way with it, so such a file is uploaded again under a new stage once the phone is back, while one the computer
// had whole is named again under its own stage first and goes up again only when the computer no longer holds it (`finished`), the box saying how many are in; links lost `MAX_CUTS` times with no file up in between
// stop the uploads until a press, and the relay's daily limit ends them with its own line. A reply owns the files it
// named when it was sent, in a box of the message's own from the press (`sendFiles`) where the message stands in its conversation
// meanwhile: a file picked while it was on its way is the next one's. One the link was lost under waits there with its files, which go
// up again as every other does, and goes once they are in (`later.ts`). Each photo is kept by its stage as the desktop keeps a file it
// sent (`keepSent`), so the message draws it at once (`lineFiles` in `deskComposer.ts`).

import { useMemo } from "react";
import { keepSent } from "../deskComposer";
import type { PhoneMessage } from "./protocol";
import { patch, usePhone } from "./store";

/** The largest file one reply attaches, after a photo was made smaller (hided `uploads::FILE_BYTES`). */
export const FILE_BYTES = 10 * 1024 * 1024;
/** The bytes one `attach_chunk` carries (hided `uploads::CHUNK`). */
export const CHUNK = 12_000;
/** Upload frames out that the computer has not answered, of every kind and file (hided `uploads::WINDOW`). */
export const WINDOW = 4;
/** Files one reply attaches, and their bytes together: the attachment store's batch caps (hided `attachments::MAX_FILES`, `MAX_BATCH_BYTES`). */
export const MAX_FILES = 8;
export const BATCH_BYTES = 40 * 1024 * 1024;
/**
 * The bytes every box together holds on the phone until they are sent, a photo's once made smaller: two full messages' worth. Counted
 * as each file is put in (`addFile`, one at a time whatever is being read beside it), never over it. Past it nothing is dropped, since each is the operator's and not sent yet; the new file is left out with its line.
 */
export const HELD_BYTES = 2 * BATCH_BYTES;
/** Lost connections in a row that each cut an upload, with no file in between, before the uploads stop: a link that cannot carry a file would spend the relay's day on it. */
const MAX_CUTS = 3;
/** The longest name the computer keeps for a file, in UTF-8 bytes (hided `attachments::safe_component`). */
const NAME_BYTES = 96;

/** A file on the reply bar: a photo shows its thumbnail, any other file its name and size. */
export type ComposerFile = {
  id: string;
  /** The box it was picked in: the reply bar (`REPLY_BAR`), the start sheet (`START_BOX`) or a bot's (`boxKey`). */
  box: string;
  name: string;
  /** The bytes that leave the phone: a photo's after it was made smaller. */
  size: number;
  kind: "photo" | "file";
  /** A small JPEG of a photo, as a data URL; null for a file. */
  thumb: string | null;
  /** `preparing` while a photo is made smaller, `uploading` until the computer has every byte, `failed` with `reason`. */
  state: "preparing" | "uploading" | "ready" | "failed";
  /** The bytes the computer acknowledged. */
  sent: number;
  /** Why it failed: the computer's code, `daily_limit`, or `cut` past `MAX_CUTS`. */
  reason: string | null;
  /** What the lost link left of it while it is `uploading`: it was in, and the computer is asked whether it still is (`kept`), or it goes up again. */
  lost?: "kept" | "again";
};

/** A file as its box draws it (`ComposerFiles`), the scenes' and the practice's made-up ones too. */
export type DrawnFile = Omit<ComposerFile, "box">;

/**
 * Why a picked file is not in its box: past `FILE_BYTES`, `MAX_FILES`, `BATCH_BYTES` or `HELD_BYTES`, not to be read, or a photo the
 * phone cannot make smaller, `photo_kind` one of a kind it cannot draw at all.
 */
export type LeftOutKind = "too_large" | "too_many" | "too_much" | "too_held" | "unreadable" | "photo_failed" | "photo_kind";
/** The files of the last pick that were left out for one reason. */
export type LeftOut = { kind: LeftOutKind; files: readonly { name: string; size: number }[] };

/** A line under a box's files: why the first one that is red is (`ComposerFile.reason`), how many are in while the others go up again after a lost link, or what was left out. */
export type FileNotice = LeftOut | { kind: "failed"; name: string; reason: string | null } | { kind: "daily_limit" } | { kind: "again"; in: number; of: number };

/** A file as `addFile` takes it, once a photo was made smaller. */
export type PreparedFile = { name: string; bytes: Uint8Array; kind: "photo" | "file"; thumb: string | null };

type Upload = { id: string; stage: string; bytes: Uint8Array; chunks: number; next: number; acked: number; ended: boolean; /** The stage was finished on an earlier connection: no chunk goes until the computer says whether it still holds it. */ asking: boolean };

let sender: (message: PhoneMessage) => boolean = () => false;
const held = new Map<string, Uint8Array>();
/** The stage each file was uploaded under on this connection. */
const stages = new Map<string, string>();
/** The stage of each file the computer had whole when the connection went, until it says whether it still holds it. */
const finished = new Map<string, string>();
let active: Upload | null = null;
/** Upload frames sent on this connection that the computer has not answered yet. */
let unanswered = 0;
/** The links lost in a row under an upload, since a file last went up whole. */
let cuts = 0;
/** Stages to drop on the computer, sent ahead of any other upload frame once the window has room. */
const cancels: string[] = [];
let fileCounter = 0;
/** Moves on when a box is emptied, for another conversation or computer: what was picked before then goes nowhere. */
let generation = 0;
export const uploadGeneration = () => generation;

/** The connection's sender; set once by `connection.ts`. */
export function bindUploads(send: (message: PhoneMessage) => boolean): void {
  sender = send;
}

/** A random version-4 UUID, the stage shape the computer takes. */
export function newStage(): string {
  const bytes = new Uint8Array(16);
  crypto.getRandomValues(bytes);
  bytes[6] = (bytes[6]! & 0x0f) | 0x40;
  bytes[8] = (bytes[8]! & 0x3f) | 0x80;
  const hex = Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

/** A name the computer keeps as one file name: no separator or control character, at most `NAME_BYTES`, its extension kept. */
export function fileName(name: string): string {
  // eslint-disable-next-line no-control-regex
  const flat = name.replace(/[/\\\u0000-\u001f\u007f]/g, "_").trim() || "file";
  const safe = flat === "." || flat === ".." ? "file" : flat;
  const encoder = new TextEncoder();
  if (encoder.encode(safe).length <= NAME_BYTES) return safe;
  const dot = safe.lastIndexOf(".");
  const extension = dot > 0 && safe.length - dot <= 16 ? safe.slice(dot) : "";
  let stem = [...safe.slice(0, safe.length - extension.length)];
  while (stem.length > 0 && encoder.encode(stem.join("") + extension).length > NAME_BYTES) stem = stem.slice(0, -1);
  return stem.join("") + extension;
}

function files(): ComposerFile[] {
  return usePhone.getState().files;
}

function update(id: string, change: Partial<ComposerFile>): void {
  patch({ files: files().map((file) => (file.id === id ? { ...file, ...change } : file)) });
}

/** The files picked in `box`, in the order picked. */
const filesIn = (box: string): ComposerFile[] => files().filter((file) => file.box === box);

/** What was left out of `box`, each reason once; none clears it. */
function say(box: string, leftOut: readonly LeftOut[]): void {
  const others = Object.entries(usePhone.getState().fileNotices).filter(([one]) => one !== box);
  patch({ fileNotices: Object.fromEntries(leftOut.length > 0 ? [...others, [box, leftOut]] : others) });
}

/** One more file of this pick is left out of `box`, beside those left out for the same reason. */
function leaveOut(box: string, kind: LeftOutKind, file: LeftOut["files"][number]): void {
  const said = usePhone.getState().fileNotices[box] ?? [];
  const same = said.find((one) => one.kind === kind);
  say(box, [...said.filter((one) => one !== same), { kind, files: [...(same?.files ?? []), file] }]);
}

/** A pick into `box` begins: what the one before left out is said no more. */
export const pickBegins = (box: string): void => say(box, []);

/** A slot in `box` for a file being read or made smaller; null when its message already attaches as many as it can. */
export function reserveFile(box: string, name: string, kind: ComposerFile["kind"]): string | null {
  if (filesIn(box).length >= MAX_FILES) {
    leaveOut(box, "too_many", { name: fileName(name), size: 0 });
    return null;
  }
  fileCounter += 1;
  const id = `file-${fileCounter}`;
  patch({ files: [...files(), { id, box, name: fileName(name), size: 0, kind, thumb: null, state: "preparing", sent: 0, reason: null }] });
  return id;
}

/** Puts a prepared file in its slot and starts its upload; a file past `FILE_BYTES`, its message's `BATCH_BYTES` or the phone's `HELD_BYTES` leaves the bar with its line, and the others stay. */
export function addFile(id: string, file: PreparedFile): void {
  const slot = files().find((candidate) => candidate.id === id);
  if (!slot) return;
  const name = fileName(file.name);
  if (file.bytes.length > FILE_BYTES) {
    leaveFile(id, "too_large", file.bytes.length);
    return;
  }
  const bytes = (list: readonly ComposerFile[]) => list.reduce((total, candidate) => total + (candidate.id === id ? 0 : candidate.size), file.bytes.length);
  const over = bytes(filesIn(slot.box)) > BATCH_BYTES ? "too_much" : bytes(files()) > HELD_BYTES ? "too_held" : null;
  if (over) {
    leaveFile(id, over);
    return;
  }
  held.set(id, file.bytes);
  update(id, { name, size: file.bytes.length, kind: file.kind, thumb: file.thumb, state: "uploading", sent: 0 });
  pump();
}

/** A picked file that is not attached leaves the bar, named in the line that says why with the others of its pick left out for the same; `size` for one too large. */
export function leaveFile(id: string, kind: LeftOutKind, size = 0): void {
  // A slot gone with the computer it was picked for says nothing on the next one.
  const slot = files().find((candidate) => candidate.id === id);
  if (!slot) return;
  patch({ files: files().filter((candidate) => candidate.id !== id) });
  leaveOut(slot.box, kind, { name: slot.name, size });
}

/** Drops a stage on the computer: its frames already out stay counted until their answers come. */
function cancel(stage: string | undefined): void {
  if (stage) cancels.push(stage);
}

/** The computer drops what it has of a file, which goes up under a new stage if it goes up again. */
function forgetStage(id: string): void {
  cancel(stages.get(id) ?? finished.get(id));
  stages.delete(id);
  finished.delete(id);
}

/** The `×` of one file: only that file leaves, and the computer drops what it took of it. */
export function removeFile(id: string): void {
  if (active?.id === id) active = null;
  forgetStage(id);
  held.delete(id);
  patch({ files: files().filter((file) => file.id !== id) });
  pump();
}

/** A failed file pressed again: its upload starts over under a new stage. */
export function retryFile(id: string): void {
  const file = files().find((candidate) => candidate.id === id);
  if (!file || file.state !== "failed" || !held.has(id)) return;
  stages.delete(id);
  update(id, { state: "uploading", sent: 0, reason: null, lost: undefined });
  pump();
}

/** Every file leaves its box, and the computer drops what it took: the computer no longer takes files. */
export function dropFiles(): void {
  generation += 1;
  for (const box of new Set([...files().map((file) => file.box), ...Object.keys(usePhone.getState().fileNotices)])) dropFilesOf(box);
}

/** The open detail's reply bar, as the box its files are picked in; a Hide Bot box is its `boxKey`. */
export const REPLY_BAR = "reply";

/** The start sheet's words, whose files start with them. */
export const START_BOX = "start";

/** The files picked in `box` go, with their uploads: the detail closed, or its message was cleared. Every other box's stay. */
export function dropFilesOf(box: string): void {
  generation += 1;
  for (const { id } of filesIn(box)) {
    if (active?.id === id) active = null;
    forgetStage(id);
    held.delete(id);
  }
  patch({ files: files().filter((file) => file.box !== box) });
  say(box, []);
  pump();
}

/** What `from` still holds goes on as `to`'s, its uploads with it: a new thread's box once its first message made the thread, and a message's own that was not taken. */
export function moveFiles(from: string, to: string): void {
  patch({ files: files().map((file) => (file.box === from ? { ...file, box: to } : file)) });
  const notice = usePhone.getState().fileNotices[from];
  if (notice) {
    say(from, []);
    say(to, notice);
  }
}

const NO_FILES: readonly ComposerFile[] = [];

/** How many of `list` are in, and how many there are: one the computer had stays in until it says it has it no more. */
const countIn = (list: readonly ComposerFile[]) => ({ in: list.filter((file) => file.state === "ready" || file.lost === "kept").length, of: list.length });

/** The lines under `list`, a box's files: why the first that is red is, while one is; that the others go up again, over the link that is back; and what the last pick left out (`leftOut`). */
export function boxNotices(list: readonly ComposerFile[], connected: boolean, leftOut: readonly LeftOut[] = []): FileNotice[] {
  const failed = list.find((file) => file.state === "failed");
  const red: FileNotice[] = failed ? [failed.reason === "daily_limit" ? { kind: "daily_limit" } : { kind: "failed", name: failed.name, reason: failed.reason }] : [];
  const again: FileNotice[] = connected && list.some((file) => file.lost === "again") ? [{ kind: "again", ...countIn(list) }] : [];
  return [...red, ...again, ...leftOut];
}

/** The files on `box` and the lines under them. */
export function useBoxFiles(box: string): { files: readonly ComposerFile[]; notices: readonly FileNotice[] } {
  const all = usePhone((s) => s.files);
  const connected = usePhone((s) => s.connected);
  const files = useMemo(() => { const own = all.filter((file) => file.box === box); return own.length > 0 ? own : NO_FILES; }, [all, box]);
  return { files, notices: boxNotices(files, connected, usePhone((s) => s.fileNotices[box])) };
}

/** The files a message from `box` names, in its order, by what was picked and by the stage each is uploaded under, once the computer has every one; null while any still uploads or failed. `only` keeps to the files of an earlier press. */
export function replyFiles(box: string, only: readonly string[] | null = null): { ids: string[]; stages: string[] } | null {
  const list = filesIn(box).filter((file) => only === null || only.includes(file.id));
  if (list.some((file) => file.state !== "ready")) return null;
  const named = list.map((file) => stages.get(file.id));
  return named.every((stage): stage is string => typeof stage === "string") ? { ids: list.map((file) => file.id), stages: named } : null;
}

/** Whether a message may take `files`: the computer has every one or, with no link (`linked` false), the phone holds it, to go up before the message goes. */
export const filesMayGo = (files: readonly ComposerFile[], linked: boolean): boolean => files.every(({ state }) => state === "ready" || (!linked && state === "uploading"));

/** The files a press on send in `box` takes, by what was picked; null while one of them may not go (`filesMayGo`). */
export function pressedFiles(box: string, linked: boolean): string[] | null {
  const list = filesIn(box);
  return filesMayGo(list, linked) ? list.map((file) => file.id) : null;
}

/**
 * How far the files of `box` are: every one `in`, some still `going` up, one that `failed` and waits for a press, or none there
 * (`none`). `count` is how many are in and how many there are.
 */
export function boxFiles(box: string): { state: "none" | "going" | "failed" | "in"; count: { in: number; of: number } } {
  const list = filesIn(box);
  const count = countIn(list);
  if (list.length === 0) return { state: "none", count };
  return { state: list.some((file) => file.state === "failed") ? "failed" : list.every((file) => file.state === "ready") ? "in" : "going", count };
}

/** Sends one upload frame, counted until the computer answers it. */
function sendUpload(message: PhoneMessage): boolean {
  if (!sender(message)) return false;
  unanswered += 1;
  return true;
}

/** Sends what the window allows: the cancels first, then the upload in front, starting the next file when the last one is in. */
function pump(): void {
  if (!usePhone.getState().connected) return;
  while (cancels.length > 0 && unanswered < WINDOW) {
    if (!sendUpload({ type: "attach_cancel", stage: cancels[0]! })) return;
    cancels.shift();
  }
  if (cancels.length > 0 || unanswered >= WINDOW) return;
  if (!active) {
    const next = files().find((file) => file.state === "uploading");
    const bytes = next ? held.get(next.id) : undefined;
    if (!next || !bytes) return;
    const again = finished.get(next.id);
    const stage = again ?? newStage();
    stages.set(next.id, stage);
    active = { id: next.id, stage, bytes, chunks: Math.ceil(bytes.length / CHUNK), next: 0, acked: 0, ended: false, asking: again !== undefined };
    if (!sendUpload({ type: "attach_begin", stage, name: next.name, size: bytes.length })) {
      active = null;
      return;
    }
  }
  const upload = active;
  if (upload.asking) return;
  while (upload.next < upload.chunks && unanswered < WINDOW) {
    const start = upload.next * CHUNK;
    const data = base64(upload.bytes.subarray(start, start + CHUNK));
    if (!sendUpload({ type: "attach_chunk", stage: upload.stage, seq: upload.next, data })) return;
    upload.next += 1;
  }
  if (upload.next === upload.chunks && !upload.ended && unanswered < WINDOW) {
    if (!sendUpload({ type: "attach_end", stage: upload.stage })) return;
    upload.ended = true;
  }
}

function base64(bytes: Uint8Array): string {
  let binary = "";
  for (let at = 0; at < bytes.length; at += 4096) binary += String.fromCharCode(...bytes.subarray(at, at + 4096));
  return btoa(binary);
}

/**
 * The computer's answer to an upload frame, one for each: it frees a place in the window whichever file it names; for the upload in
 * front a chunk on disk moves the bar's band, the end makes the file ready, a refusal fails it.
 */
export function onAttachAck(frame: { stage: string; seq?: number; begun?: boolean; done?: boolean; cancelled?: boolean; failed?: string }): void {
  unanswered = Math.max(0, unanswered - 1);
  const upload = active;
  if (!upload || frame.stage !== upload.stage) {
    pump();
    return;
  }
  const asked = upload.asking;
  if (asked) {
    upload.asking = false;
    finished.delete(upload.id);
    // Taken up as it was, or it goes up again.
    update(upload.id, { lost: frame.done ? undefined : "again" });
    if (frame.failed) {
      // The computer has the stage in a state it does not take up: the file goes up under a new one.
      active = null;
      stages.delete(upload.id);
      pump();
      return;
    }
  }
  if (frame.failed) {
    active = null;
    update(upload.id, { state: "failed", reason: frame.failed, lost: undefined });
    pump();
    return;
  }
  if (frame.done) {
    active = null;
    if (!asked) cuts = 0;
    update(upload.id, { state: "ready", sent: upload.bytes.length, lost: undefined });
    pump();
    return;
  }
  if (typeof frame.seq === "number" && frame.seq + 1 > upload.acked) {
    upload.acked = frame.seq + 1;
    update(upload.id, { sent: Math.min(upload.acked * CHUNK, upload.bytes.length) });
  }
  pump();
}

/** The computer said hello: the uploads of the files not yet sent start, or start again. */
export function uploadsConnected(): void {
  pump();
}

/**
 * The connection is gone, and with it what the computer held of an upload on its way: every such file is uploaded again once the
 * phone is back, and one the computer had whole is asked about first (`finished`). Past `MAX_CUTS` what is not in waits for a press,
 * and the relay's daily limit (`daily_limit`) ends every upload with its line: no retry gets past it until the relay's day turns.
 */
export function uploadsLost(reason: string | null): void {
  if (active && !active.asking) cuts += 1;
  // Its last answer may be what was lost: the computer can have it whole.
  if (active && (active.ended || active.asking)) finished.set(active.id, active.stage);
  active = null;
  unanswered = 0;
  cancels.length = 0;
  for (const file of files()) {
    const stage = stages.get(file.id);
    if (file.state === "ready" && stage) finished.set(file.id, stage);
  }
  stages.clear();
  if (files().length === 0) return;
  if (reason === "daily_limit") {
    finished.clear();
    patch({ files: files().map((file) => (file.state === "preparing" ? file : { ...file, state: "failed", sent: 0, reason, lost: undefined })) });
    return;
  }
  const stops = cuts >= MAX_CUTS;
  if (stops) cuts = 0;
  patch({
    files: files().map((file) => {
      if (file.state !== "ready" && file.state !== "uploading") return file;
      if (file.state === "ready" || file.lost === "kept") return { ...file, state: "uploading", sent: 0, lost: "kept" };
      return stops && !finished.has(file.id) ? { ...file, state: "failed", sent: 0, reason: "cut", lost: undefined } : { ...file, state: "uploading", sent: 0, lost: "again" };
    }),
  });
}

/** A message from `box` was refused because the computer no longer holds a file it named: every file of that box is uploaded again. */
export function reuploadFiles(box: string): void {
  for (const { id } of filesIn(box)) {
    if (active?.id === id) active = null;
    forgetStage(id);
  }
  patch({ files: files().map((file) => (file.box !== box || file.state === "preparing" || !held.has(file.id) ? file : { ...file, state: "uploading", sent: 0, reason: null })) });
  pump();
}

/**
 * Keeps each photo of `ids` by its stage with the bytes that went up, as the desktop keeps what it sent (`keepSent`), so the message
 * draws it at once and opens it large.
 */
export function keepShown(ids: readonly string[]): void {
  for (const file of files()) {
    const stage = stages.get(file.id);
    const bytes = held.get(file.id);
    if (!ids.includes(file.id) || !stage) continue;
    keepSent(stage, file.name, file.kind === "photo" && bytes ? new Blob([bytes as BlobPart], { type: "image/jpeg" }) : null);
  }
}

/** The files `ids` leave their box for good: their bytes go, and the line under a box emptied by it. One still going up again stops: the computer had its message all along. */
function letGo(ids: readonly string[]): void {
  if (active && ids.includes(active.id)) {
    cancel(active.stage);
    active = null;
  }
  for (const id of ids) {
    held.delete(id);
    stages.delete(id);
    finished.delete(id);
  }
  const boxes = new Set(files().flatMap((file) => (ids.includes(file.id) ? [file.box] : [])));
  patch({ files: files().filter((file) => !ids.includes(file.id)) });
  for (const box of boxes) if (filesIn(box).length === 0) say(box, []);
  pump();
}

/** The computer took the files `ids` with the words that named them, a session's reply, a start's or a bot's post: they leave the bar, and a file picked since stays. */
export function filesTaken(ids: readonly string[]): void {
  keepShown(ids);
  letGo(ids);
}

/** The files of `box` leave it for `to`, the box of the message they were sent with, which draws them under these names until it is taken (`sentFilesTaken`) or they go back (`moveFiles`). */
export function sendFiles(box: string, to: string): { name: string; path: string }[] {
  const sent = filesIn(box);
  if (sent.length === 0) return [];
  say(box, []);
  // With no link a file has no stage: it is drawn by the one the computer may still hold it under, or by one of its own and goes up under another.
  for (const { id } of sent) if (!stages.has(id)) stages.set(id, finished.get(id) ?? newStage());
  keepShown(sent.map((file) => file.id));
  moveFiles(box, to);
  return sent.map((file) => ({ name: file.name, path: `${stages.get(file.id) ?? ""}-${file.name}` }));
}

/** The computer took the message whose files `box` held. */
export function sentFilesTaken(box: string): void {
  letGo(filesIn(box).map((file) => file.id));
}

/**
 * Forgets every file and upload of the computer that was open, its cancels included, so nothing of it is sent to the next one; the
 * store's own lines go with the store's reset.
 */
export function forgetUploads(): void {
  generation += 1;
  active = null;
  unanswered = 0;
  cuts = 0;
  cancels.length = 0;
  held.clear();
  stages.clear();
  finished.clear();
}

/** Forgets what this module holds; for tests. */
export function resetUploads(): void {
  forgetUploads();
  sender = () => false;
}

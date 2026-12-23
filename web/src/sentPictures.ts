// A picture the operator sent, drawn again when this window holds no
// thumbnail of its own (after a reload, or sent from another window): read by
// the name Hide gave the file, from Hide's own folders of sent files on the
// machine the pane runs on (docs/ui-behavior/session-thread.md, Session
// thread). The reads live here, so every row that draws the same picture
// shares one, and the pictures kept are bounded. A page reads through the
// reader its context hands in: the shell's socket here, the phone link on
// the phone (`mobile/stills.ts`).

import { createContext, useContext, useEffect, useMemo, useSyncExternalStore } from "react";
import type { SentAttachment } from "./deskComposer";
import { blobUrl, requestSentFileBytes } from "./fileBytes";

/**
 * The pictures a page draws, by the extension of the file's name; any other sent file stays its name. The daemon
 * reads back only these (`hide_node_link::attachments::PICTURE_EXTENSIONS`).
 */
const PICTURES: Record<string, string> = { png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", webp: "image/webp", avif: "image/avif", bmp: "image/bmp" };
/** One sent file's cap (`hided/src/attachments.rs`, `MAX_FILE_BYTES`): a longer file is not one Hide sent, and is not drawn. */
const MAX_PICTURE_BYTES = 20 * 1024 * 1024;
/** Pictures read back and kept, and their bytes together; past either the one read longest ago that no row draws goes first. */
export const KEPT_PICTURES = 32;
export const KEPT_PICTURE_BYTES = 64 * 1024 * 1024;
/** Answers that say the file is not there to read; any other failure is asked again after `RETRY_AFTER_MS`, then given up. */
const GONE = new Set(["not_found", "outside_checkout", "not_a_file", "too_large", "invalid_path"]);
const RETRY_AFTER_MS = [2_000, 8_000, 30_000];
/** A read that has no answer by then is counted as failed, so it never holds the reads behind it. */
const READ_TIMEOUT_MS = 30_000;

/**
 * Reads a sent picture back by the name Hide kept it under, from `device`'s folder of sent files (this machine's when null), up to
 * `cap` bytes: its bytes and the file's whole size. A refusal names why (`not_found`, `too_large`, ...), as the daemon answers it.
 */
export type SentPictureReader = (name: string, device: string | null, cap: number) => Promise<{ bytes: Uint8Array; total: number; /** The type its bytes say, where its name says none. */ mime?: string }>;

const RECORD = "record/";
/** What reads back a picture only a session's record holds (`SentAttachment.record`), beside the names of sent files, which hold no `/`. */
export const recordName = (name: string): string | null => (name.startsWith(RECORD) ? name.slice(RECORD.length) : null);
/** The name a file with no thumbnail here is read back by; null for one that is no picture or that nothing names. */
const readName = (file: SentAttachment): string | null => (file.preview ? null : file.stored ? (pictureType(file.stored) ? file.stored : null) : file.record ? `${RECORD}${file.record}` : null);

/** The pages' own reader: the `file_bytes` read with `sent` on the shell's socket. */
export const shellSentPictures: SentPictureReader = requestSentFileBytes;

/**
 * Opens a sent file no picture of which the page draws, by the name Hide kept it under (`SentAttachment.stored`): the phone's
 * full-screen viewer, where a document's text, a picture or why it cannot be shown is drawn (mission-135 tray-phone). Null where
 * a page has no such viewer, and the file stays its name.
 */
export const SentFileOpenerContext = createContext<((file: SentAttachment) => void) | null>(null);

/** The reader below; null where no sent picture can be read back now, and each stays its name. */
export const SentPictureReaderContext = createContext<SentPictureReader | null>(shellSentPictures);

type Read =
  | { state: "reading"; tries: number }
  | { state: "drawn"; url: string; bytes: number }
  | { state: "waiting"; tries: number; until: number }
  | { state: "gone" };
/** Each read by machine and name, oldest first; a picture that is gone stays gone, so it is never asked again. */
const reads = new Map<string, Read>();
/**
 * How many drawn rows show each picture now; one shown is never let go of, save one only `later` callers show (a
 * Hide Bot row's), which room for any other caller's read lets go of first.
 */
const held = new Map<string, number>();
const heldLater = new Map<string, number>();
const listeners = new Set<() => void>();
let version = 0;

function changed(): void {
  version += 1;
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Whether a sent file is a picture a page draws, by its name's extension: one the daemon reads back as a picture. */
export function sentPicture(name: string): boolean {
  return pictureType(name) !== null;
}

function pictureType(name: string): string | null {
  const dot = name.lastIndexOf(".");
  return dot < 0 ? null : (PICTURES[name.slice(dot + 1).toLowerCase()] ?? null);
}

const keyOf = (device: string | null, name: string) => `${device ?? ""}\n${name}`;

/**
 * Lets go of the pictures read longest ago that no row shows until the room asked for is free, and, for a read that
 * is not `later`, then of those only `later` rows show; false when it is not.
 */
function makeRoom(count: number, bytes: number, later: boolean): boolean {
  let kept = 0;
  for (const read of reads.values()) if (read.state === "drawn") kept += read.bytes;
  const fits = () => reads.size + count <= KEPT_PICTURES && kept + bytes <= KEPT_PICTURE_BYTES;
  for (const lightly of later ? [false] : [false, true]) {
    for (const [key, read] of reads) {
      if (fits()) return true;
      if (held.has(key) || (!lightly && heldLater.has(key)) || key === active) continue;
      if (read.state === "drawn") {
        URL.revokeObjectURL(read.url);
        kept -= read.bytes;
      }
      // A read still waiting its turn leaves the line with its room, so a later ask for it is the one job in line.
      if (read.state === "reading") unqueue(key);
      reads.delete(key);
    }
  }
  return fits();
}

type Job = { key: string; name: string; device: string | null; reading: Read; later: boolean; read: SentPictureReader };
/**
 * One read at a time: a hided client holds two device reads and a view four, and a newer read ends an older one. A
 * `later` read (a Hide Bot row's) waits behind every other, so a conversation's pictures come first.
 */
const waiting: Job[] = [];
let running = false;
/** The key the one read in flight asks for; a read still waiting its turn holds no room and may be let go of. */
let active: string | null = null;

/** Asks for one sent picture, once per machine and name, again after a failure that may pass, and never past the bound. */
function readBack(name: string, device: string | null, later: boolean, read: SentPictureReader): void {
  const key = keyOf(device, name);
  const known = reads.get(key);
  if (known?.state === "reading" && !later) promote(key);
  if (known && (known.state !== "waiting" || Date.now() < known.until)) return;
  if (!known && !makeRoom(1, 0, later)) return;
  const reading: Read = { state: "reading", tries: known?.state === "waiting" ? known.tries : 0 };
  reads.set(key, reading);
  queue({ key, name, device, reading, later, read });
  next();
}

/** Puts `job` in line: behind every other read when it is `later`, else ahead of the first `later` one. */
function queue(job: Job): void {
  const behind = job.later ? -1 : waiting.findIndex((one) => one.later);
  if (behind < 0) waiting.push(job);
  else waiting.splice(behind, 0, job);
}

/** Takes the job waiting for `key` out of the line. */
function unqueue(key: string): void {
  const at = waiting.findIndex((one) => one.key === key);
  if (at >= 0) waiting.splice(at, 1);
}

/** A picture a `later` caller queued that another caller now asks for moves ahead of the `later` reads. */
function promote(key: string): void {
  const reading = reads.get(key);
  const at = waiting.findIndex((one) => one.key === key && one.reading === reading && one.later);
  if (at < 0) return;
  const [job] = waiting.splice(at, 1);
  queue({ ...job!, later: false });
}

function next(): void {
  if (running) return;
  const job = waiting.shift();
  if (!job) return;
  // A read let go of before it began, or that no row shows any more, is not asked.
  if (reads.get(job.key) !== job.reading) return next();
  if (!held.has(job.key) && !heldLater.has(job.key)) {
    reads.delete(job.key);
    return next();
  }
  running = true;
  active = job.key;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, reject) => { timer = setTimeout(() => reject(new Error("timeout")), READ_TIMEOUT_MS); });
  void Promise.race([job.read(job.name, job.device, MAX_PICTURE_BYTES), late])
    .then(
      ({ bytes, total, mime }) => {
        const type = mime ?? pictureType(job.name);
        settle(job, !type || total > bytes.byteLength || bytes.byteLength === 0 ? { state: "gone" } : { state: "drawn", url: blobUrl(bytes, type), bytes: bytes.byteLength });
      },
      (error: unknown) => settle(job, failed(job, error instanceof Error ? error.message : "")),
    )
    .finally(() => {
      clearTimeout(timer);
      running = false;
      active = null;
      next();
    });
}

/** What a failed read leaves: gone when the file is not there, else asked again later while tries remain. */
function failed({ reading }: Job, reason: string): Read {
  const tries = reading.state === "reading" ? reading.tries : 0;
  if (GONE.has(reason) || tries >= RETRY_AFTER_MS.length) return { state: "gone" };
  const after = RETRY_AFTER_MS[tries]!;
  setTimeout(changed, after);
  return { state: "waiting", tries: tries + 1, until: Date.now() + after };
}

/** Keeps what a read answered, past the bound only while rows show it. */
function settle({ key, reading, later }: Job, read: Read): void {
  if (reads.get(key) !== reading) {
    if (read.state === "drawn") URL.revokeObjectURL(read.url);
    return;
  }
  reads.delete(key);
  if (read.state === "drawn" && !makeRoom(1, read.bytes, later) && !held.has(key) && !heldLater.has(key)) URL.revokeObjectURL(read.url);
  else reads.set(key, read);
  changed();
}

function hold(key: string, later: boolean): () => void {
  const by = later ? heldLater : held;
  by.set(key, (by.get(key) ?? 0) + 1);
  return () => {
    const count = (by.get(key) ?? 1) - 1;
    if (count > 0) by.set(key, count);
    else by.delete(key);
  };
}

/**
 * How a caller asks for its pictures: `read` false asks for and holds none (a Hide Bot row off screen), and `later`
 * puts its reads behind every other caller's (a Hide Bot row's, behind the open conversation's).
 */
export type PictureReads = { read?: boolean; later?: boolean };

/**
 * A message's sent files with a picture for each one this window holds no thumbnail of, read back from `device`
 * (this machine when null) by the name Hide gave it; a file it cannot read, gone past its folder's bounds, or not
 * read past the bound, stays its name.
 */
export function useSentPictures(files: readonly SentAttachment[], device: string | null, { read = true, later = false }: PictureReads = {}): readonly SentAttachment[] {
  const seen = useSyncExternalStore(subscribe, () => version);
  const reader = useContext(SentPictureReaderContext);
  useEffect(() => {
    if (!read || !reader) return;
    const wanted = files.flatMap((file) => readName(file) ?? []);
    const releases = wanted.map((name) => hold(keyOf(device, name), later));
    for (const name of wanted) readBack(name, device, later, reader);
    return () => { for (const release of releases) release(); };
  }, [files, device, seen, read, later, reader]);
  return useMemo(() => {
    void seen;
    return files.map((file) => {
      const name = readName(file);
      const read = name ? reads.get(keyOf(device, name)) : undefined;
      return read?.state === "drawn" ? { ...file, preview: read.url } : file;
    });
  }, [files, device, seen]);
}

/** Forgets every picture read back, for a test. */
export function forgetSentPictures(): void {
  for (const read of reads.values()) if (read.state === "drawn") URL.revokeObjectURL(read.url);
  reads.clear();
  held.clear();
  heldLater.clear();
  waiting.length = 0;
  running = false;
  active = null;
  changed();
}

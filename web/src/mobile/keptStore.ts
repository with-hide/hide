// The Views this phone keeps after a look, so one opens at once and still opens while its computer is out of reach (mission-177,
// docs/ui-behavior/phone-app.md, What was looked at; docs/adr/0059-mobile-companion/files-and-input.md, What the phone keeps).
//
// Each is encrypted with AES-256-GCM under keys derived from the pairing's own credential, which stands where the pairing does (the
// app's Keychain or Keystore, a browser's storage), so no key is written here and the copies cannot be read once the pairing is gone.
// Their records say only a computer's room, a size and a time; names, scopes and View ids stand under a keyed hash.
// At most `KEPT_BYTES` over every computer and `KEPT_MS` old, the oldest going first.
//
// The words of a Hide Bot box that ■ took out of a conversation are kept beside them the same way (`keptBoxes.ts`), and go by age alone.

import type { LookContent } from "./lookContent";
import type { LookRow } from "./protocol";
import type { BotDraft, LookScope } from "./store";

export const KEPT_BYTES = 50 * 1024 * 1024;
export const KEPT_MS = 7 * 24 * 60 * 60_000;

const DATABASE = "hide-phone-looks";
const HEADS = "heads";
const BODIES = "bodies";

/** The pairing a kept View belongs to: the computer's room and the credential it let this phone in with. */
export type KeptBy = { room: string; credential: string };
/** A kept View as it was drawn, and when the computer sent it. */
export type KeptLook = { scope: LookScope; row: LookRow; content: LookContent; at: number };
/** One line of the kept list: everything but what is drawn. */
export type KeptRow = Omit<KeptLook, "content">;
/** What a Hide Bot box holds, by its key (`boxKey`). */
export type KeptBox = { box: string; draft: BotDraft };

type Sealed = { iv: Uint8Array; data: ArrayBuffer };
/** `id` and `scope` are keyed hashes; `head` is the sealed `KeptRow`, `bytes` what the record and its body take together. A `box`'s seals its `KeptBox`, and has no body or scope. */
type Head = { id: string; room: string; scope: string; at: number; bytes: number; head: Sealed; box?: true };
type Body = { id: string; body: Sealed };
type Keys = { seal: CryptoKey; name: CryptoKey };

const encoder = new TextEncoder();
const decoder = new TextDecoder();

let derived: { by: KeptBy; keys: Promise<Keys> } | null = null;

/** The two keys of a pairing: one seals, one names. The same credential always gives the same two. */
function keysOf(by: KeptBy): Promise<Keys> {
  if (derived?.by.room === by.room && derived.by.credential === by.credential) return derived.keys;
  const keys = (async () => {
    const secret = await crypto.subtle.importKey("raw", encoder.encode(by.credential), "HKDF", false, ["deriveKey"]);
    const from = (info: string) => ({ name: "HKDF", hash: "SHA-256", salt: encoder.encode(by.room), info: encoder.encode(info) });
    const [seal, name] = await Promise.all([
      crypto.subtle.deriveKey(from("hide.phone.looks.v1.seal"), secret, { name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]),
      crypto.subtle.deriveKey(from("hide.phone.looks.v1.name"), secret, { name: "HMAC", hash: "SHA-256", length: 256 }, false, ["sign"]),
    ]);
    return { seal, name };
  })();
  const held = { by, keys };
  derived = held;
  // A derivation that failed is tried again on the next ask.
  keys.catch(() => { if (derived === held) derived = null; });
  return keys;
}

async function named(keys: Keys, words: string): Promise<string> {
  const hash = new Uint8Array(await crypto.subtle.sign("HMAC", keys.name, encoder.encode(words)));
  return Array.from(hash, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

const scopeWords = (scope: LookScope) => ("thread" in scope ? `thread\n${scope.thread}` : `pane\n${scope.device_id}\n${scope.pane_id}`);

/** What a sealed piece is bound to, so a record moved under another name or time does not open. */
const boundTo = (part: "head" | "body", record: Pick<Head, "id" | "room" | "at">) => encoder.encode(JSON.stringify([part, record.room, record.id, record.at]));

async function seal(keys: Keys, bound: Uint8Array, plain: Uint8Array): Promise<Sealed> {
  const iv = crypto.getRandomValues(new Uint8Array(12));
  return { iv, data: await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: bound as BufferSource }, keys.seal, plain as BufferSource) };
}

async function unseal(keys: Keys, bound: Uint8Array, sealed: Sealed): Promise<Uint8Array> {
  return new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv: sealed.iv as BufferSource, additionalData: bound as BufferSource }, keys.seal, sealed.data));
}

/** The content as bytes: a length, its JSON, and a PDF's own bytes after it, which JSON would hold at several times their size. */
function packed(content: LookContent): Uint8Array {
  const pdf = content.state === "pdf" ? content.bytes : null;
  const words = encoder.encode(JSON.stringify(pdf ? { ...content, bytes: null } : content));
  const whole = new Uint8Array(4 + words.length + (pdf?.length ?? 0));
  new DataView(whole.buffer).setUint32(0, words.length);
  whole.set(words, 4);
  if (pdf) whole.set(pdf, 4 + words.length);
  return whole;
}

function unpacked(whole: Uint8Array): LookContent {
  const length = new DataView(whole.buffer, whole.byteOffset).getUint32(0);
  const content = JSON.parse(decoder.decode(whole.subarray(4, 4 + length))) as LookContent;
  return content.state === "pdf" ? { ...content, bytes: whole.slice(4 + length) } : content;
}

/**
 * What of a drawn View is kept, or null for one that is not content: words that say why there is nothing to draw would only be stale.
 * A change list keeps the files whose lines were read.
 */
export function keepable(content: LookContent): LookContent | null {
  switch (content.state) {
    case "text":
    case "image":
    case "shot":
    case "html":
    case "pdf":
      return content;
    case "changes":
      return { ...content, code: Object.fromEntries(Object.entries(content.code).filter(([, lines]) => lines.state === "code" || lines.state === "binary")) };
    default:
      return null;
  }
}

/**
 * A change list as it is kept over the copy before it: a file whose lines this look did not read, the day's share spent or the link
 * lost before them, keeps the ones read before while its row says the same change; one whose counts moved has lost them.
 */
export function withLinesBefore(content: LookContent, before: LookContent): LookContent {
  if (content.state !== "changes" || before.state !== "changes") return content;
  const code = { ...content.code };
  content.files.forEach((file, at) => {
    if (code[at]) return;
    const held = before.files.findIndex((one) => one.path === file.path && one.status === file.status && one.added === file.added && one.removed === file.removed);
    const lines = before.code[held];
    if (lines) code[at] = lines;
  });
  return { ...content, code };
}

/** Whether this page can keep anything: a storage and a secure page's cryptography. */
const able = () => typeof indexedDB !== "undefined" && typeof crypto !== "undefined" && crypto.subtle !== undefined;

function open(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DATABASE, 1);
    request.onupgradeneeded = () => {
      request.result.createObjectStore(HEADS, { keyPath: "id" });
      request.result.createObjectStore(BODIES, { keyPath: "id" });
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error("looks_open_failed"));
    request.onblocked = () => reject(new Error("looks_open_blocked"));
  });
}

/** Runs `work` in one transaction over both stores, which lands whole or not at all; the value is what `work` left in `answer`. */
async function within<T>(mode: IDBTransactionMode, work: (heads: IDBObjectStore, bodies: IDBObjectStore, answer: (value: T) => void) => void): Promise<T | undefined> {
  const database = await open();
  try {
    return await new Promise<T | undefined>((resolve, reject) => {
      const transaction = database.transaction([HEADS, BODIES], mode);
      let value: T | undefined;
      transaction.oncomplete = () => resolve(value);
      transaction.onabort = () => reject(transaction.error ?? new Error("looks_write_failed"));
      work(transaction.objectStore(HEADS), transaction.objectStore(BODIES), (answer) => { value = answer; });
    });
  } finally {
    database.close();
  }
}

/** One at a time, in the order asked, so a removal never overtakes a write before it nor is undone by one. */
let tail: Promise<unknown> = Promise.resolve();
function inTurn<T>(work: () => Promise<T>, otherwise: T): Promise<T> {
  if (!able()) return Promise.resolve(otherwise);
  const run = tail.then(work).catch((error: unknown) => {
    // Not the operator's to act on: the View is read from its computer as if none were kept. No name or address is logged.
    console.warn("phone.kept_look_failed", { reason: error instanceof Error ? error.name : "unknown" });
    return otherwise;
  });
  tail = run;
  return run;
}

/** The computers whose pairing went in this page: a read that was still landing is not kept for one. */
const ended = new Set<string>();

function remove(heads: IDBObjectStore, bodies: IDBObjectStore, id: string): void {
  heads.delete(id);
  bodies.delete(id);
}

/** The records past the age, and then the oldest while the rest are past the size, `incoming` bytes with them. A box's words stand nowhere else, so no View takes their room. */
export function overLimit(heads: readonly Pick<Head, "id" | "at" | "bytes" | "box">[], now: number, incoming = 0): string[] {
  const kept = heads.filter((head) => now - head.at < KEPT_MS).sort((a, b) => a.at - b.at);
  const fresh = new Set(kept);
  const gone = heads.filter((head) => !fresh.has(head)).map((head) => head.id);
  let total = kept.reduce((sum, head) => sum + head.bytes, incoming);
  for (const head of kept) {
    if (total <= KEPT_BYTES) break;
    if (head.box) continue;
    gone.push(head.id);
    total -= head.bytes;
  }
  return gone;
}

/**
 * Keeps a View as it is drawn now, in place of the copy before it. Nothing for content that is not kept (`keepable`), nor for one
 * larger than all this phone keeps, which takes no other's room and leaves the copy before it.
 */
export function keepLook(by: KeptBy, look: KeptLook): Promise<void> {
  const content = keepable(look.content);
  if (!content) return Promise.resolve();
  return inTurn(async () => {
    if (ended.has(by.room)) return;
    const keys = await keysOf(by);
    const scope = await named(keys, scopeWords(look.scope));
    const record = { id: await named(keys, `${scopeWords(look.scope)}\n${look.row.id}`), room: by.room, scope, at: look.at };
    const row: KeptRow = { scope: look.scope, row: look.row, at: look.at };
    const head = await seal(keys, boundTo("head", record), encoder.encode(JSON.stringify(row)));
    const before = content.state === "changes" && content.files.some((_, at) => !content.code[at]) ? await opened(keys, record.id).catch(() => null) : null;
    const body = await seal(keys, boundTo("body", record), packed(before ? withLinesBefore(content, before.content) : content));
    const bytes = head.data.byteLength + body.data.byteLength;
    if (bytes > KEPT_BYTES) return;
    await within<void>("readwrite", (heads, bodies) => {
      heads.getAll().onsuccess = (event) => {
        const others = (event.target as IDBRequest<Head[]>).result.filter((one) => one.id !== record.id);
        for (const id of overLimit(others, Date.now(), bytes)) remove(heads, bodies, id);
        heads.put({ ...record, bytes, head } satisfies Head);
        bodies.put({ id: record.id, body } satisfies Body);
      };
    });
  }, undefined);
}

/** The record under `id`, opened; null when there is none. Throws for one these keys do not open. */
async function opened(keys: Keys, id: string): Promise<KeptLook | null> {
  const found = await within<{ head?: Head; body?: Body }>("readonly", (heads, bodies, answer) => {
    const record: { head?: Head; body?: Body } = {};
    answer(record);
    heads.get(id).onsuccess = (event) => { record.head = (event.target as IDBRequest<Head | undefined>).result; };
    bodies.get(id).onsuccess = (event) => { record.body = (event.target as IDBRequest<Body | undefined>).result; };
  });
  if (!found?.head || !found.body) return null;
  const row = JSON.parse(decoder.decode(await unseal(keys, boundTo("head", found.head), found.head.head))) as KeptRow;
  return { ...row, content: unpacked(await unseal(keys, boundTo("body", found.head), found.body.body)) };
}

/** The kept copy of a View, or null: none, past its age, or sealed under a pairing that is gone, which is then dropped. */
export function readKept(by: KeptBy, scope: LookScope, viewId: string): Promise<KeptLook | null> {
  return inTurn<KeptLook | null>(async () => {
    const keys = await keysOf(by);
    const id = await named(keys, `${scopeWords(scope)}\n${viewId}`);
    const drop = () => within<void>("readwrite", (heads, bodies) => remove(heads, bodies, id));
    try {
      const kept = await opened(keys, id);
      if (!kept || Date.now() - kept.at < KEPT_MS) return kept;
      await drop();
      return null;
    } catch (error) {
      await drop();
      throw error;
    }
  }, null);
}

/** What this phone keeps of a computer, newest first, without reading what is drawn. */
export const listKept = (by: KeptBy): Promise<KeptRow[]> => openedHeads<KeptRow>(by, (head) => !head.box);

function openedHeads<T>(by: KeptBy, wanted: (head: Head) => boolean): Promise<T[]> {
  return inTurn<T[]>(async () => {
    const keys = await keysOf(by);
    const now = Date.now();
    const found = (await readHeads()).filter((head) => head.room === by.room && now - head.at < KEPT_MS && wanted(head)).sort((a, b) => b.at - a.at);
    const rows: T[] = [];
    for (const head of found) {
      // One sealed under an earlier pairing of this computer does not open; the next sweep or its age takes it.
      try { rows.push(JSON.parse(decoder.decode(await unseal(keys, boundTo("head", head), head.head))) as T); } catch { continue; }
    }
    return rows;
  }, []);
}

/** The boxes of a computer whose words this phone keeps. */
export const readBoxes = (by: KeptBy): Promise<KeptBox[]> => openedHeads<KeptBox>(by, (head) => head.box === true);

/** Keeps `draft` as what `box` holds, in place of the words before it, or none of it for null; true once that is on the phone. */
export function keepBox(by: KeptBy, box: string, draft: BotDraft | null): Promise<boolean> {
  return inTurn(async () => {
    if (ended.has(by.room)) return false;
    const keys = await keysOf(by);
    const record = { id: await named(keys, `box\n${box}`), room: by.room, at: Date.now() };
    const head = draft && await seal(keys, boundTo("head", record), encoder.encode(JSON.stringify({ box, draft } satisfies KeptBox)));
    await within<void>("readwrite", (heads, bodies) => {
      if (head) heads.put({ ...record, scope: "", bytes: head.data.byteLength, head, box: true } satisfies Head);
      else remove(heads, bodies, record.id);
    });
    return true;
  }, false);
}

const readHeads = async (): Promise<Head[]> =>
  (await within<Head[]>("readonly", (heads, _bodies, answer) => { heads.getAll().onsuccess = (event) => answer((event.target as IDBRequest<Head[]>).result); })) ?? [];

function removeWhere(gone: (head: Head) => boolean): Promise<void | undefined> {
  return within<void>("readwrite", (heads, bodies) => {
    heads.getAll().onsuccess = (event) => {
      for (const head of (event.target as IDBRequest<Head[]>).result) if (gone(head)) remove(heads, bodies, head.id);
    };
  });
}

/** The computer says a View is gone: its copy goes too. */
export function dropKept(by: KeptBy, scope: LookScope, viewId: string): Promise<void> {
  return inTurn(async () => {
    const id = await named(await keysOf(by), `${scopeWords(scope)}\n${viewId}`);
    await within<void>("readwrite", (heads, bodies) => remove(heads, bodies, id));
  }, undefined);
}

/** A whole list of an agent's or a thread's Views came: a copy of one it no longer has goes. */
export function dropUnlisted(by: KeptBy, scope: LookScope, listed: readonly string[]): Promise<void> {
  return inTurn(async () => {
    const keys = await keysOf(by);
    const under = await named(keys, scopeWords(scope));
    if (!(await readHeads()).some((head) => head.scope === under)) return;
    const still = new Set(await Promise.all(listed.map((id) => named(keys, `${scopeWords(scope)}\n${id}`))));
    await removeWhere((head) => head.scope === under && !still.has(head.id));
  }, undefined);
}

/** The pairing with a computer went (removed here, refused by it): everything kept of it goes, and nothing of it is kept again. */
export function forgetKept(room: string): Promise<void> {
  ended.add(room);
  if (derived?.by.room === room) derived = null;
  return inTurn(async () => { await removeWhere((head) => head.room === room); }, undefined);
}

/** A computer paired: what an earlier pairing with it kept opens no more, so it goes, and this one may keep. */
export async function startKeeping(room: string): Promise<void> {
  await forgetKept(room);
  ended.delete(room);
}

/** Drops what is past its age and what belongs to no computer saved on this phone, once as the page opens. */
export function sweepKept(rooms: readonly string[]): Promise<void> {
  return inTurn(async () => {
    const saved = new Set(rooms);
    const gone = new Set(overLimit(await readHeads(), Date.now()));
    await removeWhere((head) => !saved.has(head.room) || gone.has(head.id));
  }, undefined);
}

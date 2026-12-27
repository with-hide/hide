// What this phone keeps of a computer (mission-177, docs/adr/0059-mobile-companion/kept-on-the-phone.md): the Views
// after a look, so one opens at once and still opens while its computer is out of reach, the last list it sent (`keptList.ts`), so the
// app opens on it, and the newest words of the conversations opened (`keptTalk.ts`), so one opens on them.
//
// Each is encrypted with AES-256-GCM under keys derived from the pairing's own credential, which stands where the pairing does (the
// app's Keychain or Keystore, a browser's storage), so no key is written here and the copies cannot be read once the pairing is gone.
// Their records say only a computer's room, a size and a time; names, scopes and View ids stand under a keyed hash.
// At most `KEPT_BYTES` of Views and conversations over every computer, `KEPT_TALKS` of them conversations, and `KEPT_MS` old, the oldest
// going first; a computer's list is one record per kind of frame, each at most one relay message, replaced as the next comes, and as old
// at most.

import type { LookContent } from "./lookContent";
import type { LookRow } from "./protocol";
import type { LookScope } from "./store";

export const KEPT_BYTES = 50 * 1024 * 1024;
export const KEPT_MS = 7 * 24 * 60 * 60_000;
/** How many conversations: more than a person goes back to in a day, and a few megabytes of the room the Views have. */
export const KEPT_TALKS = 50;

const DATABASE = "hide-phone-looks";
const HEADS = "heads";
const BODIES = "bodies";
const LISTS = "lists";

/** The pairing a kept View belongs to: the computer's room and the credential it let this phone in with. */
export type KeptBy = { room: string; credential: string };
/** A kept View as it was drawn, and when the computer sent it. */
export type KeptLook = { scope: LookScope; row: LookRow; content: LookContent; at: number };
/** One line of the kept list: everything but what is drawn. */
export type KeptRow = Omit<KeptLook, "content">;

type Sealed = { iv: Uint8Array; data: ArrayBuffer };
/** `id` and `scope` are keyed hashes; `head` is the sealed `KeptRow`, `bytes` what the record and its body take together. */
type LookHead = { id: string; room: string; scope: string; at: number; bytes: number; head: Sealed };
/** A conversation's record, whose body says all of it; it is no row of the kept Views. */
type TalkHead = Omit<LookHead, "head" | "scope"> & { talk: true };
type Head = LookHead | TalkHead;
type Body = { id: string; body: Sealed };
/** One frame of a computer's last list, a box's words or a message that waits (`keptBoxes.ts`); `id` is the keyed hash of its type. */
type List = { id: string; room: string; at: number; list: Sealed };
type Keys = { seal: CryptoKey; name: CryptoKey };

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** The keys of each computer used on this page, by room: as many as the computers a phone keeps. */
const derived = new Map<string, { by: KeptBy; keys: Promise<Keys> }>();

/** The two keys of a pairing: one seals, one names. The same credential always gives the same two. */
function keysOf(by: KeptBy): Promise<Keys> {
  const known = derived.get(by.room);
  if (known?.by.credential === by.credential) return known.keys;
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
  derived.set(by.room, held);
  // A derivation that failed is tried again on the next ask.
  keys.catch(() => { if (derived.get(by.room) === held) derived.delete(by.room); });
  return keys;
}

async function named(keys: Keys, words: string): Promise<string> {
  const hash = new Uint8Array(await crypto.subtle.sign("HMAC", keys.name, encoder.encode(words)));
  return Array.from(hash, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

const scopeWords = (scope: LookScope) => ("thread" in scope ? `thread\n${scope.thread}` : `pane\n${scope.device_id}\n${scope.pane_id}`);

/** What a sealed piece is bound to, so a record moved under another name or time does not open. */
const boundTo = (part: "head" | "body" | "list" | "talk", record: Pick<Head, "id" | "room" | "at">) => encoder.encode(JSON.stringify([part, record.room, record.id, record.at]));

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
    const request = indexedDB.open(DATABASE, 2);
    request.onupgradeneeded = () => {
      for (const store of [HEADS, BODIES, LISTS]) if (!request.result.objectStoreNames.contains(store)) request.result.createObjectStore(store, { keyPath: "id" });
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error("looks_open_failed"));
    request.onblocked = () => reject(new Error("looks_open_blocked"));
  });
}

/** Runs `work` in one transaction over every store, which lands whole or not at all; the value is what `work` left in `answer`. */
async function within<T>(mode: IDBTransactionMode, work: (heads: IDBObjectStore, bodies: IDBObjectStore, answer: (value: T) => void, lists: IDBObjectStore) => void): Promise<T | undefined> {
  const database = await open();
  try {
    return await new Promise<T | undefined>((resolve, reject) => {
      const transaction = database.transaction([HEADS, BODIES, LISTS], mode);
      let value: T | undefined;
      transaction.oncomplete = () => resolve(value);
      transaction.onabort = () => reject(transaction.error ?? new Error("looks_write_failed"));
      work(transaction.objectStore(HEADS), transaction.objectStore(BODIES), (answer) => { value = answer; }, transaction.objectStore(LISTS));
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
    // Not the operator's to act on: what is asked for is read from its computer as if none were kept. No name or address is logged.
    console.warn("phone.kept_failed", { reason: error instanceof Error ? error.name : "unknown" });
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

/** The records past the age, then the oldest conversations past their number, and then the oldest of all while the rest are past the size, `incoming` among them. */
export function overLimit(heads: readonly { id: string; at: number; bytes: number; talk?: true }[], now: number, incoming: { bytes: number; talk?: true } = { bytes: 0 }): string[] {
  const kept = heads.filter((head) => now - head.at < KEPT_MS).sort((a, b) => a.at - b.at);
  const fresh = new Set(kept);
  const gone = heads.filter((head) => !fresh.has(head)).map((head) => head.id);
  const talks = kept.filter((head) => head.talk);
  const spare = new Set(talks.slice(0, Math.max(0, talks.length + (incoming.talk ? 1 : 0) - KEPT_TALKS)));
  for (const head of spare) gone.push(head.id);
  const left = kept.filter((head) => !spare.has(head));
  let total = left.reduce((sum, head) => sum + head.bytes, incoming.bytes);
  for (const head of left) {
    if (total <= KEPT_BYTES) break;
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
    await put({ ...record, bytes, head }, body);
  }, undefined);
}

/** Writes one record in place of the one before it, and drops what no longer fits beside it; one larger than all this phone keeps is not written. */
async function put(head: Head, body: Sealed): Promise<void> {
  if (head.bytes > KEPT_BYTES) return;
  await within<void>("readwrite", (heads, bodies) => {
    heads.getAll().onsuccess = (event) => {
      const others = (event.target as IDBRequest<Head[]>).result.filter((one) => one.id !== head.id);
      for (const id of overLimit(others, Date.now(), head)) remove(heads, bodies, id);
      heads.put(head);
      bodies.put({ id: head.id, body } satisfies Body);
    };
  });
}

const talkName = (keys: Keys, scope: LookScope) => named(keys, `talk\n${scopeWords(scope)}`);

/** Keeps the words of a conversation (`keptTalk.ts`), a pane's or a Hide Bot thread's, as the computer had said them `at`, in place of the copy before it. */
export function keepTalk(by: KeptBy, scope: LookScope, text: string, at = Date.now()): Promise<void> {
  return inTurn(async () => {
    if (ended.has(by.room)) return;
    const keys = await keysOf(by);
    const record = { id: await talkName(keys, scope), room: by.room, at };
    const body = await seal(keys, boundTo("talk", record), encoder.encode(text));
    await put({ ...record, bytes: body.data.byteLength, talk: true }, body);
  }, undefined);
}

/** The words kept of a conversation, or null: none, past their age, or sealed under a pairing that is gone, which are then dropped. */
export function readTalk(by: KeptBy, scope: LookScope): Promise<string | null> {
  return inTurn<string | null>(async () => {
    const keys = await keysOf(by);
    const id = await talkName(keys, scope);
    const found = await recordOf(id);
    if (!found) return null;
    try {
      if (Date.now() - found.head.at < KEPT_MS) return decoder.decode(await unseal(keys, boundTo("talk", found.head), found.body.body));
    } catch (error) {
      await removeKept(id);
      throw error;
    }
    await removeKept(id);
    return null;
  }, null);
}

/** The computer has no such conversation any more: its copy goes too. */
export function dropTalk(by: KeptBy, scope: LookScope): Promise<void> {
  return inTurn(async () => { await removeKept(await talkName(await keysOf(by), scope)); }, undefined);
}

const removeKept = (id: string) => within<void>("readwrite", (heads, bodies) => remove(heads, bodies, id));

/** The record under `id` with its body, as written; null when there is none. */
async function recordOf(id: string): Promise<{ head: Head; body: Body } | null> {
  const found = await within<{ head?: Head; body?: Body }>("readonly", (heads, bodies, answer) => {
    const record: { head?: Head; body?: Body } = {};
    answer(record);
    heads.get(id).onsuccess = (event) => { record.head = (event.target as IDBRequest<Head | undefined>).result; };
    bodies.get(id).onsuccess = (event) => { record.body = (event.target as IDBRequest<Body | undefined>).result; };
  });
  return found?.head && found.body ? { head: found.head, body: found.body } : null;
}

/** The record under `id`, opened; null when there is none. Throws for one these keys do not open. */
async function opened(keys: Keys, id: string): Promise<KeptLook | null> {
  const found = await recordOf(id);
  if (!found || "talk" in found.head) return null;
  const row = JSON.parse(decoder.decode(await unseal(keys, boundTo("head", found.head), found.head.head))) as KeptRow;
  return { ...row, content: unpacked(await unseal(keys, boundTo("body", found.head), found.body.body)) };
}

/** The kept copy of a View, or null: none, past its age, or sealed under a pairing that is gone, which is then dropped. */
export function readKept(by: KeptBy, scope: LookScope, viewId: string): Promise<KeptLook | null> {
  return inTurn<KeptLook | null>(async () => {
    const keys = await keysOf(by);
    const id = await named(keys, `${scopeWords(scope)}\n${viewId}`);
    try {
      const kept = await opened(keys, id);
      if (!kept || Date.now() - kept.at < KEPT_MS) return kept;
      await removeKept(id);
      return null;
    } catch (error) {
      await removeKept(id);
      throw error;
    }
  }, null);
}

/** What this phone keeps of a computer, newest first, without reading what is drawn. */
export function listKept(by: KeptBy): Promise<KeptRow[]> {
  return inTurn<KeptRow[]>(async () => {
    const keys = await keysOf(by);
    const now = Date.now();
    const found = (await readHeads()).filter((head): head is LookHead => !("talk" in head) && head.room === by.room && now - head.at < KEPT_MS).sort((a, b) => b.at - a.at);
    const rows: KeptRow[] = [];
    for (const head of found) {
      // One sealed under an earlier pairing of this computer does not open; the next sweep or its age takes it.
      try { rows.push(JSON.parse(decoder.decode(await unseal(keys, boundTo("head", head), head.head))) as KeptRow); } catch { continue; }
    }
    return rows;
  }, []);
}

const readHeads = async (): Promise<Head[]> =>
  (await within<Head[]>("readonly", (heads, _bodies, answer) => { heads.getAll().onsuccess = (event) => answer((event.target as IDBRequest<Head[]>).result); })) ?? [];

/** Keeps each frame of a computer's list under its type, sealed, in place of the one before it; one with no `text` is kept no more. Its age counts from `at`. True once that is on the phone. */
export function keepList(by: KeptBy, frames: readonly { type: string; text: string | null }[], at = Date.now()): Promise<boolean> {
  return inTurn(async () => {
    if (ended.has(by.room)) return false;
    const keys = await keysOf(by);
    const records = await Promise.all(frames.map(async ({ type, text }): Promise<string | List> => {
      const record = { id: await named(keys, `list\n${type}`), room: by.room, at };
      return text === null ? record.id : { ...record, list: await seal(keys, boundTo("list", record), encoder.encode(text)) };
    }));
    await within<void>("readwrite", (_heads, _bodies, _answer, lists) => { for (const record of records) if (typeof record === "string") lists.delete(record); else lists.put(record); });
    return true;
  }, false);
}

/** The frames kept of a computer's last list, in no order; none past the age, nor any sealed under a pairing that is gone. */
export function readList(by: KeptBy): Promise<string[]> {
  return inTurn<string[]>(async () => {
    const keys = await keysOf(by);
    const all = await within<List[]>("readonly", (_heads, _bodies, answer, lists) => { lists.getAll().onsuccess = (event) => answer((event.target as IDBRequest<List[]>).result); });
    const texts: string[] = [];
    for (const record of all ?? []) {
      if (record.room !== by.room || Date.now() - record.at >= KEPT_MS) continue;
      // One an earlier pairing sealed does not open; the next sweep or its age takes it.
      try { texts.push(decoder.decode(await unseal(keys, boundTo("list", record), record.list))); } catch { continue; }
    }
    return texts;
  }, []);
}

/** Drops the lists `gone` names, in the transaction it is called in. */
function dropLists(lists: IDBObjectStore, gone: (list: List) => boolean): void {
  lists.getAll().onsuccess = (event) => {
    for (const list of (event.target as IDBRequest<List[]>).result) if (gone(list)) lists.delete(list.id);
  };
}

function removeWhere(gone: (head: Head) => boolean, goneList?: (list: List) => boolean): Promise<void | undefined> {
  return within<void>("readwrite", (heads, bodies, _answer, lists) => {
    heads.getAll().onsuccess = (event) => {
      for (const head of (event.target as IDBRequest<Head[]>).result) if (gone(head)) remove(heads, bodies, head.id);
    };
    if (goneList) dropLists(lists, goneList);
  });
}

/** The computer says a View is gone: its copy goes too. */
export function dropKept(by: KeptBy, scope: LookScope, viewId: string): Promise<void> {
  return inTurn(async () => {
    const id = await named(await keysOf(by), `${scopeWords(scope)}\n${viewId}`);
    await removeKept(id);
  }, undefined);
}

/** A whole list of an agent's or a thread's Views came: a copy of one it no longer has goes. */
export function dropUnlisted(by: KeptBy, scope: LookScope, listed: readonly string[]): Promise<void> {
  return inTurn(async () => {
    const keys = await keysOf(by);
    const under = await named(keys, scopeWords(scope));
    if (!(await readHeads()).some((head) => "scope" in head && head.scope === under)) return;
    const still = new Set(await Promise.all(listed.map((id) => named(keys, `${scopeWords(scope)}\n${id}`))));
    await removeWhere((head) => "scope" in head && head.scope === under && !still.has(head.id));
  }, undefined);
}

/** The pairing with a computer went (removed here, refused by it): everything kept of it goes, and nothing of it is kept again. */
export function forgetKept(room: string): Promise<void> {
  ended.add(room);
  derived.delete(room);
  const its = (one: { room: string }) => one.room === room;
  return inTurn(async () => { await removeWhere(its, its); }, undefined);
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
    const now = Date.now();
    await removeWhere((head) => !saved.has(head.room) || gone.has(head.id), (list) => !saved.has(list.room) || now - list.at >= KEPT_MS);
  }, undefined);
}

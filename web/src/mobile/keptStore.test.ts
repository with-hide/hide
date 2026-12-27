// What the phone keeps of a View after a look (mission-177 c3), over a real IndexedDB implementation and the platform's own cryptography.
import "fake-indexeddb/auto";
import { IDBFactory } from "fake-indexeddb";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { LookContent } from "./lookContent";
import type { LookRow } from "./protocol";

type Store = typeof import("./keptStore");
let store: Store;
const HOUR = 3_600_000;
const NOW = Date.UTC(2026, 11, 22, 3);
const A = { room: "room-a", credential: "credential-of-a" };
const PANE = { device_id: "local", pane_id: "w1:p1" };
const row = (id: string): LookRow => ({ id, kind: "doc", name: `secret-name-${id}.md`, unseen: true, at: 1 });
const text = (words: string): LookContent => ({ state: "text", markdown: false, text: words, truncated: false });

/** Everything the phone's database holds, as text, so a word left in the clear anywhere in it is found. */
async function onDisk(): Promise<{ heads: { room: string; bytes: number }[]; dump: string }> {
  const database = await new Promise<IDBDatabase>((resolve, reject) => { const open = indexedDB.open("hide-phone-looks"); open.onsuccess = () => resolve(open.result); open.onerror = () => reject(open.error); });
  const all = (name: string) => new Promise<unknown[]>((resolve) => { database.transaction(name).objectStore(name).getAll().onsuccess = (event) => resolve((event.target as IDBRequest<unknown[]>).result); });
  const [heads, bodies] = [await all("heads"), await all("bodies")];
  database.close();
  const plain = (value: unknown): string => value instanceof ArrayBuffer ? Buffer.from(value).toString("latin1") : value instanceof Uint8Array ? Buffer.from(value).toString("latin1") : value && typeof value === "object" ? Object.entries(value).map(([key, one]) => `${key}=${plain(one)}`).join(";") : String(value);
  return { heads: heads as { room: string; bytes: number }[], dump: plain([heads, bodies]) };
}

beforeEach(async () => {
  vi.useFakeTimers({ toFake: ["Date"], now: NOW });
  vi.stubGlobal("indexedDB", new IDBFactory());
  vi.resetModules();
  store = await import("./keptStore");
});
afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals(); vi.restoreAllMocks(); });

const keep = (id: string, content: LookContent, at = Date.now(), by = A) => store.keepLook(by, { scope: PANE, row: row(id), content, at });

describe("a kept View", () => {
  it("comes back as it was drawn, a PDF's bytes and a change's read lines with it", async () => {
    const pdf: LookContent = { state: "pdf", bytes: new Uint8Array([37, 80, 68, 70, 0, 255]), size: 6 };
    const lines = { state: "code" as const, lines: [{ text: "+one", kind: "added" as const, oldLine: null, newLine: 1 }], cut: false };
    const changes: LookContent = { state: "changes", list: "r", files: [], opened: null, count: 0, added: 0, removed: 0, code: { 0: lines, 1: { state: "loading" }, 2: { state: "failed" } } };
    await keep("pdf", pdf, NOW - 5);
    await keep("changes", changes);
    expect(await store.readKept(A, PANE, "pdf")).toEqual({ scope: PANE, row: row("pdf"), content: pdf, at: NOW - 5 });
    // A file whose lines were not read is asked again, never shown as loading for ever.
    expect((await store.readKept(A, PANE, "changes"))!.content).toEqual({ ...changes, code: { 0: lines } });
    expect((await store.listKept(A)).map((one) => one.row.id)).toEqual(["changes", "pdf"]);
  });

  it("leaves no name, id, pane or word of it readable on the phone, and opens for no other credential", async () => {
    await keep("v-notes", text("the operator's private words"));
    const { heads, dump } = await onDisk();
    expect(heads).toHaveLength(1);
    expect(dump).toContain("room-a");
    for (const secret of ["private words", "secret-name", "v-notes", "w1:p1", A.credential]) expect(dump).not.toContain(secret);
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    expect(await store.readKept({ ...A, credential: "another" }, PANE, "v-notes")).toBeNull();
    expect(await store.listKept({ ...A, credential: "another" })).toEqual([]);
  });

  it("keeps the lines read before under a newer list that brought none, but not for a file whose change moved", async () => {
    const file = (path: string, added: number) => ({ path, status: "modified" as const, added, removed: 0, binary: false });
    const lines = (word: string) => ({ state: "code" as const, lines: [{ text: `+${word}`, kind: "added" as const, oldLine: null, newLine: 1 }], cut: false });
    const list = (files: ReturnType<typeof file>[], code: Record<number, LookContent>): LookContent => ({ state: "changes", list: "r", files, opened: 0, count: files.length, added: 1, removed: 0, code });
    await keep("v", list([file("a", 1), file("b", 1), file("c", 1)], { 0: lines("a"), 1: lines("b"), 2: lines("c") }));
    // The new list has one file more, `b` changed again, and only `c` was read before the day's share was spent.
    await keep("v", list([file("new", 4), file("a", 1), file("b", 2), file("c", 1)], { 1: { state: "budget_spent", opensAt: null }, 3: lines("c again") }));
    const kept = (await store.readKept(A, PANE, "v"))!.content;
    if (kept.state !== "changes") throw new Error(kept.state);
    expect(kept.code).toEqual({ 1: lines("a"), 3: lines("c again") });
    expect(kept.files).toHaveLength(4);
  });

  it("is not kept when there is nothing to draw", async () => {
    await keep("gone", { state: "closed" });
    await keep("later", { state: "budget_spent", opensAt: null });
    expect(await store.listKept(A)).toEqual([]);
  });
});

describe("how much is kept", () => {
  it("drops what is seven days old, on reading and on opening the app", async () => {
    await keep("old", text("a"), NOW - store.KEPT_MS);
    await keep("new", text("b"), NOW - store.KEPT_MS + HOUR);
    expect((await store.listKept(A)).map((one) => one.row.id)).toEqual(["new"]);
    expect(await store.readKept(A, PANE, "old")).toBeNull();
    vi.setSystemTime(NOW + 2 * HOUR);
    await store.sweepKept([A.room]);
    expect((await onDisk()).heads).toEqual([]);
  });

  it("stays within its size over every computer, the oldest going first and the newest always kept", async () => {
    const big = (fill: string) => text(fill.repeat(9 * 1024 * 1024));
    const B = { room: "room-b", credential: "b" };
    for (let at = 0; at < 6; at += 1) await keep(`v${at}`, big("x"), NOW + at, at % 2 ? B : A);
    const { heads } = await onDisk();
    expect(heads.reduce((sum, head) => sum + head.bytes, 0)).toBeLessThanOrEqual(store.KEPT_BYTES);
    expect([...(await store.listKept(A)), ...(await store.listKept(B))].map((one) => one.row.id).sort()).toEqual(["v1", "v2", "v3", "v4", "v5"]);
    // The same View again replaces its copy rather than adding one.
    await keep("v5", text("small"), NOW + 9, B);
    expect((await onDisk()).heads).toHaveLength(5);
  });

  it("refuses one larger than all it keeps, with no other going for it and the copy before it staying", async () => {
    await keep("other", text("other"));
    await keep("grown", text("small"), NOW - 1);
    await keep("grown", text("x".repeat(store.KEPT_BYTES)));
    expect((await store.listKept(A)).map((one) => one.row.id)).toEqual(["other", "grown"]);
    expect((await store.readKept(A, PANE, "grown"))!.content).toEqual(text("small"));
  });
});

it("tries the pairing's keys again after a derivation that failed", async () => {
  vi.spyOn(console, "warn").mockImplementation(() => undefined);
  const derive = vi.spyOn(crypto.subtle, "deriveKey").mockRejectedValueOnce(new Error("busy"));
  await keep("a", text("a"));
  expect(await store.listKept(A)).toEqual([]);
  expect(derive).toHaveBeenCalled();
  await keep("a", text("a"));
  expect(await store.listKept(A)).toHaveLength(1);
});

describe("when a kept View goes", () => {
  it("goes once the computer says the View is gone, or lists its agent's Views without it", async () => {
    for (const id of ["a", "b", "c"]) await keep(id, text(id));
    await store.keepLook(A, { scope: { thread: 7 }, row: row("a"), content: text("thread"), at: NOW });
    await store.dropKept(A, PANE, "a");
    await store.dropUnlisted(A, PANE, ["b"]);
    expect((await store.listKept(A)).map((one) => [one.row.id, one.scope])).toEqual(expect.arrayContaining([["b", PANE], ["a", { thread: 7 }]]));
    expect(await store.listKept(A)).toHaveLength(2);
  });

  it("goes with the pairing, another computer's staying, and a read still landing is not kept after it", async () => {
    const B = { room: "room-b", credential: "b" };
    await keep("a", text("a"));
    await keep("b", text("b"), NOW, B);
    const landing = keep("late", text("late"));
    await store.forgetKept(A.room);
    await landing;
    await keep("after", text("after"));
    expect((await onDisk()).heads.map((head) => head.room)).toEqual(["room-b"]);
    // Paired again, with a new credential, it keeps again.
    await store.startKeeping(A.room);
    await keep("again", text("again"), NOW, { ...A, credential: "new" });
    expect((await store.listKept({ ...A, credential: "new" })).map((one) => one.row.id)).toEqual(["again"]);
  });

  it("goes when its computer is not among the saved ones as the app opens", async () => {
    await keep("a", text("a"));
    await store.sweepKept([]);
    expect((await onDisk()).heads).toEqual([]);
  });
});

it("reads as nothing kept, and never fails its caller, where the phone cannot store or the database refuses", async () => {
  vi.spyOn(console, "warn").mockImplementation(() => undefined);
  vi.stubGlobal("indexedDB", { open: () => { throw new DOMException("no", "SecurityError"); } });
  await expect(keep("a", text("a"))).resolves.toBeUndefined();
  await expect(store.readKept(A, PANE, "a")).resolves.toBeNull();
  vi.stubGlobal("indexedDB", undefined);
  await expect(store.listKept(A)).resolves.toEqual([]);
});

describe("a computer's last list", () => {
  const LIST = [{ type: "agents", text: '{"title":"secret-agent-title"}' }, { type: "missions", text: '{"title":"secret-mission"}' }];
  async function lists(): Promise<{ room: string; words: string }[]> {
    const database = await new Promise<IDBDatabase>((resolve) => { const open = indexedDB.open("hide-phone-looks"); open.onsuccess = () => resolve(open.result); });
    const all = await new Promise<Record<string, unknown>[]>((resolve) => { database.transaction("lists").objectStore("lists").getAll().onsuccess = (event) => resolve((event.target as IDBRequest<Record<string, unknown>[]>).result); });
    database.close();
    return all.map((one) => { const sealed = one.list as { iv: Uint8Array; data: ArrayBuffer }; return { room: String(one.room), words: `${String(one.id)} ${Buffer.from(sealed.data).toString("latin1")} ${Object.keys(one).sort().join()}` }; });
  }

  it("comes back whole to its own pairing alone, one record a kind, with nothing of it readable on the phone", async () => {
    await store.keepList(A, LIST);
    await store.keepList(A, [{ type: "agents", text: '{"title":"secret-newer"}' }]);
    expect((await store.readList(A)).sort()).toEqual(['{"title":"secret-mission"}', '{"title":"secret-newer"}']);
    const held = await lists();
    expect(held).toHaveLength(2);
    for (const { words } of held) for (const secret of ["secret", "agents", "missions", A.credential]) expect(words).not.toContain(secret);
    expect(held[0]!.words).toMatch(/at,id,list,room$/);
    expect(await store.readList({ ...A, credential: "another" })).toEqual([]);
  });

  it("goes with the pairing and with its age, another computer's staying", async () => {
    const B = { room: "room-b", credential: "b" };
    await store.keepList(A, LIST);
    await store.keepList(B, LIST);
    await store.forgetKept(A.room);
    await store.keepList(A, LIST);
    expect((await lists()).map((one) => one.room)).toEqual(["room-b", "room-b"]);
    vi.setSystemTime(NOW + store.KEPT_MS);
    expect(await store.readList(B)).toEqual([]);
    await store.sweepKept([A.room, B.room]);
    expect(await lists()).toEqual([]);
  });

  it("starts empty when the same computer is paired anew, and one kind goes when it is kept no more", async () => {
    await store.keepList(A, LIST);
    await store.startKeeping(A.room);
    expect(await lists()).toEqual([]);
    const anew = { ...A, credential: "new" };
    await store.keepList(anew, LIST);
    await store.keepList(anew, [{ type: "missions", text: null }]);
    expect(await store.readList(anew)).toEqual([LIST[0]!.text]);
  });

  it("goes when its computer is not among the saved ones as the app opens", async () => {
    await store.keepList(A, LIST);
    await store.sweepKept(["room-b"]);
    expect(await lists()).toEqual([]);
  });
});

describe("a conversation's words", () => {
  const WORDS = JSON.stringify({ session: "one", words: "the operator's private words" });

  it("come back whole to their own pairing alone, readable nowhere on the phone, and are no row of the kept Views", async () => {
    await keep("v", text("a View"));
    await store.keepTalk(A, PANE, WORDS);
    expect(await store.readTalk(A, PANE)).toBe(WORDS);
    expect(await store.readTalk(A, { thread: 7 })).toBeNull();
    const { dump } = await onDisk();
    for (const secret of ["private words", "w1:p1", A.credential]) expect(dump).not.toContain(secret);
    expect((await store.listKept(A)).map((one) => one.row.id)).toEqual(["v"]);
    // The agent's list of Views says nothing of its conversation.
    await store.dropUnlisted(A, PANE, []);
    expect(await store.readTalk(A, PANE)).toBe(WORDS);
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    expect(await store.readTalk({ ...A, credential: "another" }, PANE)).toBeNull();
  });

  it("are at most so many over every computer, the oldest going first and no View for them", async () => {
    const B = { room: "room-b", credential: "b" };
    await keep("v", text("a View"), NOW - HOUR);
    for (let at = 0; at <= store.KEPT_TALKS; at += 1) {
      vi.setSystemTime(NOW + at);
      await store.keepTalk(at % 2 ? B : A, { thread: at }, WORDS);
    }
    expect((await onDisk()).heads).toHaveLength(store.KEPT_TALKS + 1);
    expect(await store.readTalk(A, { thread: 0 })).toBeNull();
    expect(await store.readTalk(B, { thread: 1 })).toBe(WORDS);
    expect(await store.listKept(A)).toHaveLength(1);
    // The same one again takes its own copy's place.
    await store.keepTalk(B, { thread: 1 }, WORDS);
    expect((await onDisk()).heads).toHaveLength(store.KEPT_TALKS + 1);
  });

  it("go after seven days, when the computer has the conversation no more, and with the pairing", async () => {
    await store.keepTalk(A, PANE, WORDS);
    await store.keepTalk(A, { thread: 7 }, WORDS);
    await store.dropTalk(A, { thread: 7 });
    expect((await onDisk()).heads).toHaveLength(1);
    vi.setSystemTime(NOW + store.KEPT_MS);
    expect(await store.readTalk(A, PANE)).toBeNull();
    expect((await onDisk()).heads).toEqual([]);
    await store.keepTalk(A, PANE, WORDS);
    const landing = store.keepTalk(A, { thread: 8 }, WORDS);
    await store.forgetKept(A.room);
    await landing;
    await store.keepTalk(A, PANE, WORDS);
    expect((await onDisk()).heads).toEqual([]);
  });
});

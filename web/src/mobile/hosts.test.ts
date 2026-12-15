import { beforeEach, expect, it, vi } from "vitest";
import { PHONE_PROTOCOL } from "./phoneVersion";
import { APP_HOSTS_KEY, appStore, browserStore, bundlePath, HOSTS_KEY, hostToOpen, knownProtocol, MAX_HOSTS, readHosts, type PairedHost } from "./hosts";

// The Keychain the app's plugin keeps, as a map: what a call returns is what the native side would.
const held = vi.hoisted(() => new Map<string, { noiseKey: string; credential: string | null }>());
// How long a native call takes, so a test can interleave two operations the way a slow Keychain does.
const delay = vi.hoisted(() => ({ save: 0, list: 0 }));
const failing = vi.hoisted(() => ({ list: false }));
const later = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
vi.mock("./appBridge", () => ({
  keychain: {
    save: async (room: string, item: { noiseKey: string; credential: string | null }) => { await later(delay.save); held.set(room, item); },
    read: async (room: string) => held.get(room) ?? null,
    remove: async (room: string) => { held.delete(room); },
    list: async () => { if (failing.list) throw Object.assign(new Error("keychain_failed"), { code: "keychain_failed" }); const rooms = [...held.keys()]; await later(delay.list); return rooms.concat([...held.keys()].filter((room) => !rooms.includes(room))); },
  },
}));
beforeEach(() => { held.clear(); delay.save = 0; delay.list = 0; failing.list = false; });

function storage() {
  const entries = new Map<string, string>();
  return { getItem: (key: string) => entries.get(key) ?? null, setItem: (key: string, value: string) => { entries.set(key, value); } } as Storage;
}
const host: PairedHost = { room: "a".repeat(43), name: "기기 <img src=x> 日本語", noiseKey: "b".repeat(43), credential: "credential", protocol: 1, lastSeen: null };

it("retains each device's credential and protocol, replaces that device, and never stores the QR secret", async () => {
  const store = storage();
  const hosts = browserStore(store);
  await hosts.save({ ...host, code: "single-use secret" } as PairedHost);
  await hosts.save({ ...host, room: "c".repeat(43), protocol: 2 });
  await hosts.save({ ...host, lastSeen: 123 });
  expect(readHosts(store)).toEqual([{ ...host, lastSeen: 123 }, { ...host, room: "c".repeat(43), protocol: 2 }]);
  expect(store.getItem(HOSTS_KEY)).not.toContain("single-use secret");
  await hosts.forget(host.room);
  expect(readHosts(store).map((entry) => entry.room)).toEqual(["c".repeat(43)]);
});

it("keeps a revoked device's name and room without its credential, and a new pairing replaces it", async () => {
  const store = storage();
  // A list written before revoked rows existed reads unchanged.
  store.setItem(HOSTS_KEY, JSON.stringify([host, { ...host, room: "c".repeat(43) }]));
  await browserStore(store).revoke(host.room);
  expect(readHosts(store)).toEqual([{ ...host, credential: null }, { ...host, room: "c".repeat(43) }]);
  await browserStore(store).save({ ...host, credential: "fresh" });
  expect(readHosts(store)[0]).toEqual({ ...host, credential: "fresh" });
  expect(() => readHosts({ getItem: () => JSON.stringify([{ ...host, credential: "" }]) })).toThrow("host_storage_invalid");
});

it("rejects corrupt or unavailable storage and a seventeenth device without losing the existing list", async () => {
  const store = storage();
  for (let n = 0; n < MAX_HOSTS; n++) await browserStore(store).save({ ...host, room: String.fromCharCode(65 + n).repeat(43) });
  await expect(browserStore(store).save(host)).rejects.toThrow("host_limit");
  expect(readHosts(store)).toHaveLength(MAX_HOSTS);
  expect(() => readHosts({ getItem: () => "{" })).toThrow();
  expect(() => readHosts({ getItem: () => JSON.stringify([{ ...host, noiseKey: "broken" }]) })).toThrow("host_storage_invalid");
  await expect(browserStore({ ...store, getItem: store.getItem, setItem: () => { throw new Error("quota"); } } as Storage).save({ ...host, room: "A".repeat(43) })).rejects.toThrow("quota");
});

it("opens only explicitly available protocol bundles, with no newest-version fallback", () => {
  expect(bundlePath(1, [1, 3])).toBe("/p/1/");
  expect(bundlePath(3, [1, 3])).toBe("/p/3/");
  for (const version of [0, 2, -1, 1.5, NaN, Infinity]) expect(bundlePath(version, [1, 3])).toBeNull();
});

// mission-135: protocol 6 moved the phone onto the core's notice list. A Mac still at 5 opens the retained bundle 5 unchanged,
// and a Mac at 6 the bundle 6, whichever the phone last saved.
it("opens a computer at 5 in the retained bundle 5 and one at 6 in the bundle 6", () => {
  const supported = [1, 3, 4, 5, 6];
  expect(PHONE_PROTOCOL).toBe(6);
  expect([bundlePath(5, supported), bundlePath(6, supported)]).toEqual(["/p/5/", "/p/6/"]);
  // A computer saved at 5 is asked again, so one updated since opens the bundle 6, and one still at 5 the bundle 5.
  expect(knownProtocol({ room: host.room, protocol: 5 }, new URLSearchParams(`host=${host.room}`), supported)).toBeNull();
  // The bundle 6 that joined a computer at 5 hands 5 back, and the start page opens the bundle 5 at once.
  expect(knownProtocol({ room: host.room, protocol: 6 }, new URLSearchParams(`host=${host.room}&protocol=5`), supported)).toBe(5);
});

it("opens a saved computer at its saved protocol, or at the one its join handed back, without asking the relay", () => {
  const own = PHONE_PROTOCOL;
  const supported = [1, 3, own];
  const saved = { room: host.room, protocol: own };
  expect(knownProtocol(saved, new URLSearchParams(`host=${host.room}`), supported)).toBe(own);
  // A bundle whose join named another protocol hands it back; that wins over the saved one, bundle or not (the update screen).
  expect(knownProtocol(saved, new URLSearchParams(`host=${host.room}&protocol=1`), supported)).toBe(1);
  expect(knownProtocol(saved, new URLSearchParams(`host=${host.room}&protocol=9`), supported)).toBe(9);
  // Another computer's answer, or a broken one, is not this one's.
  expect(knownProtocol(saved, new URLSearchParams(`host=${"z".repeat(43)}&protocol=1`), supported)).toBe(own);
  for (const broken of ["0", "-1", "1.5", "x", ""]) expect(knownProtocol(saved, new URLSearchParams(`host=${host.room}&protocol=${broken}`), supported)).toBe(own);
  // A saved protocol this app carries no bundle for: only the relay can say.
  expect(knownProtocol(saved, new URLSearchParams(`host=${host.room}`), [1, 3])).toBeNull();
});

it("asks the relay for a computer saved at an older bundle's protocol, whose bundle would send the start page back without the answer", () => {
  // A retained older bundle returns to `/?host=<room>` alone on a changed protocol, and no build before this one rewrote the saved
  // number: opening it without asking would reopen the same bundle for ever.
  for (const older of [1, 3]) expect(knownProtocol({ room: host.room, protocol: older }, new URLSearchParams(`host=${host.room}`), [1, 3, PHONE_PROTOCOL])).toBeNull();
});

it("keeps the app's secrets in the Keychain and nothing secret in the web storage", async () => {
  const store = storage();
  const hosts = appStore(store);
  await hosts.save({ ...host, credential: "the-credential" });
  await hosts.save({ ...host, room: "c".repeat(43), noiseKey: "d".repeat(43), credential: "other" });
  const written = store.getItem(APP_HOSTS_KEY) ?? "";
  for (const secret of ["the-credential", "other", host.noiseKey, "d".repeat(43)]) expect(written).not.toContain(secret);
  expect(store.getItem(HOSTS_KEY)).toBeNull();
  expect(await hosts.list()).toEqual([{ ...host, credential: "the-credential" }, { ...host, room: "c".repeat(43), noiseKey: "d".repeat(43), credential: "other" }]);
  await hosts.revoke(host.room);
  expect((await hosts.list())[0]).toEqual({ ...host, credential: null });
  expect(held.get(host.room)).toEqual({ noiseKey: host.noiseKey, credential: null });
  await hosts.forget(host.room);
  expect((await hosts.list()).map((entry) => entry.room)).toEqual(["c".repeat(43)]);
  expect([...held.keys()]).toEqual(["c".repeat(43)]);
});

it("drops a row whose Keychain item is gone and removes an item no row names", async () => {
  const store = storage();
  const hosts = appStore(store);
  await hosts.save(host);
  await hosts.save({ ...host, room: "c".repeat(43) });
  held.delete(host.room);
  held.set("z".repeat(43), { noiseKey: "e".repeat(43), credential: "orphan" });
  expect((await hosts.list()).map((entry) => entry.room)).toEqual(["c".repeat(43)]);
  expect(JSON.parse(store.getItem(APP_HOSTS_KEY) ?? "[]").map((row: PairedHost) => row.room)).toEqual(["c".repeat(43)]);
  expect([...held.keys()]).toEqual(["c".repeat(43)]);
});

it("keeps every saved computer and its secret when the app cannot list its secrets", async () => {
  const store = storage();
  const hosts = appStore(store);
  await hosts.save(host);
  const rows = store.getItem(APP_HOSTS_KEY);
  failing.list = true;
  await expect(hosts.list()).rejects.toThrow("keychain_failed");
  expect(store.getItem(APP_HOSTS_KEY)).toBe(rows);
  expect([...held.keys()]).toEqual([host.room]);
  failing.list = false;
  expect((await hosts.list()).map((entry) => entry.room)).toEqual([host.room]);
});

it("refuses a seventeenth computer in the app before it writes a secret", async () => {
  const hosts = appStore(storage());
  for (let n = 0; n < MAX_HOSTS; n++) await hosts.save({ ...host, room: String.fromCharCode(65 + n).repeat(43) });
  await expect(hosts.save(host)).rejects.toThrow("host_limit");
  expect(held.size).toBe(MAX_HOSTS);
});

it("runs a list that was asked while a computer is being saved after the save, so the new item is not taken for an orphan", async () => {
  const store = storage();
  const hosts = appStore(store);
  delay.save = 20;
  delay.list = 30;
  const saving = hosts.save(host);
  // Asked while the Keychain write is in flight: its answer is read after the item exists, its row list before the row does.
  const listing = hosts.list();
  await saving;
  expect((await listing).map((entry) => entry.room)).toEqual([host.room]);
  expect([...held.keys()]).toEqual([host.room]);
  expect(JSON.parse(store.getItem(APP_HOSTS_KEY) ?? "[]").map((row: PairedHost) => row.room)).toEqual([host.room]);
});

it("keeps answering in order after an operation was refused", async () => {
  const hosts = appStore(storage());
  for (let n = 0; n < MAX_HOSTS; n++) await hosts.save({ ...host, room: String.fromCharCode(65 + n).repeat(43) });
  const refused = hosts.save(host);
  const listing = hosts.list();
  await expect(refused).rejects.toThrow("host_limit");
  expect(await listing).toHaveLength(MAX_HOSTS);
});

// docs/ui-behavior/phone-app.md (mission-131): one saved computer opens at launch, two or more open on 모든 기기 through the one
// reached last that still takes this phone; a refused one alone, or a way back to the list, stays on the list.
it("opens the computer the address names, else the one reached last that takes this phone, unless the list was asked for", () => {
  const other = { ...host, room: "c".repeat(43) };
  const open = (search: string, hosts: PairedHost[]) => hostToOpen(new URLSearchParams(search), hosts)?.room ?? null;
  expect(open("", [])).toBeNull();
  expect(open("", [host])).toBe(host.room);
  expect(open("", [{ ...host, lastSeen: 5 }, { ...other, lastSeen: 9 }])).toBe(other.room);
  expect(open("", [{ ...host, lastSeen: 9 }, { ...other, lastSeen: 5 }])).toBe(host.room);
  // One reached later that refused this phone is no door; the first kept wins a tie, never-reached ones included.
  expect(open("", [{ ...host, lastSeen: 5 }, { ...other, lastSeen: 9, credential: null }])).toBe(host.room);
  expect(open("", [{ ...host, lastSeen: null }, { ...other, lastSeen: null }])).toBe(host.room);
  expect(open("", [{ ...host, credential: null }, { ...other, credential: null }])).toBeNull();
  expect(open("?list=1", [host, other])).toBeNull();
  expect(open("", [{ ...host, credential: null }])).toBeNull();
  expect(open("?list=1", [host])).toBeNull();
  expect(open("?add=1", [host])).toBeNull();
  expect(open(`?host=${other.room}`, [host, other])).toBe(other.room);
  expect(open(`?host=${other.room}`, [host])).toBeNull();
});

// PRD device-connect-iroh B62, B56: a computer's last answer to whether it offers connections between two Hides, and the machine id
// its hello named, stay with its record in both stores, so a page opened on it while it is off still offers the gathered view and
// the phone knows which machine it already has; a record that says something else is refused.
it("keeps each computer's last connections answer and machine id in the browser and in the app", async () => {
  const browser = storage();
  await browserStore(browser).save({ ...host, deviceConnect: true, machine: "macbook-node" });
  expect(readHosts(browser)[0]).toMatchObject({ deviceConnect: true, machine: "macbook-node" });
  const app = storage();
  await appStore(app).save({ ...host, deviceConnect: true, machine: "macbook-node" });
  expect((await appStore(app).list())[0]).toMatchObject({ deviceConnect: true, machine: "macbook-node" });
  for (const odd of [{ deviceConnect: "yes" }, { machine: "" }, { machine: 7 }, { machine: "a\nb" }]) {
    const stored = storage();
    stored.setItem(HOSTS_KEY, JSON.stringify([{ ...host, ...odd }]));
    expect(() => readHosts(stored)).toThrow("host_storage_invalid");
  }
  // A record a bundle before mission-131 saved with its automations answer still reads, and the next save drops the answer.
  const older = storage();
  older.setItem(HOSTS_KEY, JSON.stringify([{ ...host, automations: true }]));
  await browserStore(older).save(readHosts(older)[0]!);
  expect(readHosts(older)[0]).not.toHaveProperty("automations");
});

// Where a remote screen's pages send their requests and keep their logins
// (docs/BROWSER_DISPLAYS.md, A page in another computer's screen).

import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";
import { remoteDevicePartition, remoteFilePartition, remotePagePartition } from "./browserSync";
import type { HostLog } from "./log";
import { egressWords, MAX_DEVICE_PARTITIONS, MAX_STORED, RemoteEgress, RemoteStorage, type Clearable } from "./remoteEgress";

vi.mock("electron", () => ({ session: {} }));

// Older windows pass an unknown route cause to this unchanged fallback.
it("keeps an existing sentence for a device cap unknown to an older window", () => {
  expect(egressWords("browser_device_limit")).toBe("remoteNetUnavailable");
});

const KEY = "ab".repeat(32);
const P1 = "11".repeat(16);
const P2 = "22".repeat(16);
const CORE = "laptop-core";
const folders: string[] = [];
afterEach(() => {
  for (const folder of folders.splice(0)) fs.rmSync(folder, { recursive: true, force: true });
});

function answer(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
}

function egress(fetched: (url: string, init: RequestInit) => Response) {
  const calls: string[] = [];
  const pages = { setProxy: vi.fn(async (config: unknown) => { calls.push(`proxy ${JSON.stringify(config)}`); }), closeAllConnections: vi.fn(async () => { calls.push("close"); }), clearStorageData: vi.fn(async () => { calls.push("clear storage"); }), clearCache: vi.fn(async () => { calls.push("clear cache"); }) };
  const fetch = vi.fn(async (url: string, init: RequestInit) => fetched(url, init));
  const subject = new RemoteEgress({ daemon: () => ({ origin: "http://127.0.0.1:7", token: "t" }), log: { event: vi.fn() } as unknown as HostLog, session: () => pages, owner: 4242, fetch: fetch as unknown as typeof globalThis.fetch });
  return { subject, pages, calls, fetch };
}

// with-hide/hide#3086: each device whose web pages a screen loads
// keeps one in-memory storage of its own, proxied before its answer, at most
// MAX_DEVICE_PARTITIONS per pair, cleared and dropped with the pair.
describe("a remote screen's device storage", () => {
  const ready = () => answer(200, { port: 54321, secret: "0123456789abcdef0123456789abcdef", pairing: P1, state: "ready" });
  function devices(inUse: (partition: string) => boolean = () => true) {
    const calls: string[] = [];
    const sessionOf = (partition: string) => ({
      setProxy: vi.fn(async () => { calls.push(`proxy ${partition}`); }),
      closeAllConnections: vi.fn(async () => { calls.push(`close ${partition}`); }),
      clearStorageData: vi.fn(async () => { calls.push(`clear ${partition}`); }),
      clearCache: vi.fn(async () => undefined),
    });
    const log = { event: vi.fn() };
    const subject = new RemoteEgress({ daemon: () => ({ origin: "http://127.0.0.1:7", token: "t" }), log: log as unknown as HostLog, owner: 4242, session: sessionOf, inUse, fetch: (async () => ready()) as unknown as typeof fetch });
    return { subject, calls, log };
  }
  const dev = (n: number) => remoteDevicePartition("mini", KEY, P1, `dev-${n}`);

  it("answers only live device listener logins, rotates their secret and forgets them with the pair", async () => {
    const { subject } = devices();
    await subject.ensure("mini", KEY);
    expect(subject.credentials("127.0.0.1", 4333)).toBeNull();
    await subject.devicePartition("mini", KEY, "dev-1", { port: 4333, secret: "first" });
    expect(subject.credentials("127.0.0.1", 4333)).toEqual({ username: "hide", password: "first" });
    expect(subject.credentials("elsewhere.test", 4333)).toBeNull();
    await subject.devicePartition("mini", KEY, "dev-1", { port: 4334, secret: "next" });
    expect(subject.credentials("127.0.0.1", 4333)).toBeNull();
    expect(subject.credentials("127.0.0.1", 4334)).toEqual({ username: "hide", password: "next" });
    subject.release("mini", KEY);
    expect(subject.credentials("127.0.0.1", 4334)).toBeNull();
  });

  it("is none before the pair is ready, and each device's is proxied before it is answered and held by the pair", async () => {
    const { subject, calls } = devices();
    expect(await subject.devicePartition("mini", KEY, "dev-1", { port: 4333, secret: "device-secret" })).toEqual({ refused: "not_connected" });
    await subject.ensure("mini", KEY);
    calls.length = 0;
    expect(await subject.devicePartition("mini", KEY, "dev-1", { port: 4333, secret: "device-secret" })).toBe(dev(1));
    expect(calls).toEqual([`proxy ${dev(1)}`, `close ${dev(1)}`]);
    expect(subject.holds("mini", KEY, dev(1))).toBe(true);
    expect(subject.holds("mini", KEY, dev(2))).toBe(false);
    // The same device again sets nothing again.
    expect(await subject.devicePartition("mini", KEY, "dev-1", { port: 4333, secret: "device-secret" })).toBe(dev(1));
    expect(calls).toHaveLength(2);
  });

  it("drops the oldest one no page uses for a new device at the limit, and refuses one when every one is in use", async () => {
    let busy = new Set<string>();
    const { subject, calls, log } = devices((partition) => busy.has(partition));
    await subject.ensure("mini", KEY);
    for (let n = 1; n <= MAX_DEVICE_PARTITIONS; n++) expect(await subject.devicePartition("mini", KEY, `dev-${n}`, { port: 4333, secret: "device-secret" })).toBe(dev(n));
    busy = new Set(Array.from({ length: MAX_DEVICE_PARTITIONS }, (_, at) => dev(at + 1)));
    expect(await subject.devicePartition("mini", KEY, "dev-9", { port: 4333, secret: "device-secret" })).toEqual({ refused: "browser_device_limit" });
    expect(log.event).toHaveBeenCalledWith("remote.device_storage_full", { device: "mini" });
    // dev-1 used again is the newest; dev-2 and dev-3 have no page now, and dev-2 is the oldest of them.
    expect(await subject.devicePartition("mini", KEY, "dev-1", { port: 4333, secret: "device-secret" })).toBe(dev(1));
    busy.delete(dev(2));
    busy.delete(dev(3));
    calls.length = 0;
    expect(await subject.devicePartition("mini", KEY, "dev-9", { port: 4333, secret: "device-secret" })).toBe(dev(9));
    await vi.waitFor(() => expect(calls).toContain(`clear ${dev(2)}`));
    expect(calls).not.toContain(`clear ${dev(3)}`);
    expect(subject.holds("mini", KEY, dev(2))).toBe(false);
    expect(subject.holds("mini", KEY, dev(3))).toBe(true);
  });

  it("is cleared and dropped with its pair", async () => {
    const { subject, calls } = devices();
    await subject.ensure("mini", KEY);
    await subject.devicePartition("mini", KEY, "dev-1", { port: 4333, secret: "device-secret" });
    subject.release("mini", KEY);
    await vi.waitFor(() => expect(calls).toContain(`clear ${dev(1)}`));
    expect(subject.holds("mini", KEY, dev(1))).toBe(false);
  });

  it("rotates a device's proxy without changing its storage and releases only the idle device's current listener", async () => {
    const deleted: string[] = [];
    const configured: unknown[] = [];
    const busy = new Set<string>();
    const subject = new RemoteEgress({
      daemon: () => ({ origin: "http://127.0.0.1:7", token: "t" }), log: { event: vi.fn() } as unknown as HostLog,
      inUse: (partition) => busy.has(partition),
      session: () => ({ setProxy: async (config) => { configured.push(config); }, closeAllConnections: async () => undefined, clearStorageData: async () => undefined, clearCache: async () => undefined }),
      fetch: (async (url: string, init: RequestInit) => { if (init.method === "DELETE") deleted.push(url); return ready(); }) as unknown as typeof fetch,
    });
    await subject.ensure("mini", KEY);
    configured.length = 0;
    const first = { port: 4333, secret: "ab".repeat(16) };
    expect(await subject.devicePartition("mini", KEY, "dev-1", first)).toBe(dev(1));
    busy.add(dev(1));
    subject.releaseIdleDevices("mini", KEY);
    expect(deleted).toEqual([]);
    const second = { port: 4334, secret: "cd".repeat(16) };
    expect(await subject.devicePartition("mini", KEY, "dev-1", second)).toBe(dev(1));
    expect(configured).toEqual([4333, 4334].map((port) => ({ mode: "fixed_servers", proxyRules: `http://127.0.0.1:${port}`, proxyBypassRules: "<-loopback>" })));
    busy.clear();
    subject.releaseIdleDevices("mini", KEY);
    expect(deleted).toHaveLength(1);
    expect(new URL(deleted[0]!).searchParams.get("page")).toBe("dev-1");
    expect(new URL(deleted[0]!).searchParams.get("port")).toBe("4334");
    expect(subject.holds("mini", KEY, dev(1))).toBe(true);
  });
});

describe("a remote screen's proxy", () => {
  // The logins' partition and the file pages' (that computer's checkout
  // HTML, kept apart from the logins) both send every request to it.
  it("is set exactly on both its partitions, before the pair counts as ready, with their connections closed after", async () => {
    const { subject, calls, fetch } = egress(() => answer(200, { port: 54321, secret: "0123456789abcdef0123456789abcdef", pairing: P1, state: "ready" }));
    expect(subject.ready("mini", KEY)).toBe(false);
    expect(subject.filePartition("mini", KEY)).toBeNull();
    expect(await subject.ensure("mini", KEY)).toBe("ready");
    expect(fetch.mock.calls[0]![0]).toBe(`http://127.0.0.1:7/peer-screen/mini/net?key=${KEY}&owner=4242`);
    const proxy = `proxy ${JSON.stringify({ mode: "fixed_servers", proxyRules: "http://127.0.0.1:54321", proxyBypassRules: "<-loopback>" })}`;
    expect(calls).toEqual([proxy, "close", proxy, "close"]);
    expect(subject.ready("mini", KEY)).toBe(true);
    expect(subject.filePartition("mini", KEY)).toBe(remoteFilePartition("mini", KEY, P1));
    // The same listener again sets nothing again.
    expect(await subject.ensure("mini", KEY)).toBe("ready");
    expect(calls).toHaveLength(4);
  });

  it("answers its proxy login by port, and no other", async () => {
    const { subject } = egress(() => answer(200, { port: 54321, secret: "0123456789abcdef0123456789abcdef", pairing: P1, state: "ready" }));
    await subject.ensure("mini", KEY);
    expect(subject.credentials("127.0.0.1", 54321)).toEqual({ username: "hide", password: "0123456789abcdef0123456789abcdef" });
    expect(subject.credentials("127.0.0.1", 54322)).toBeNull();
    expect(subject.credentials("proxy.example", 54321)).toBeNull();
    subject.release("mini", KEY);
    expect(subject.credentials("127.0.0.1", 54321)).toBeNull();
    expect(subject.ready("mini", KEY)).toBe(false);
  });

  it("reports why a request fails now, and an older daemon here", async () => {
    expect(await egress(() => answer(503, { reason: "not_paired" })).subject.ensure("mini", KEY)).toBe("not_paired");
    expect(await egress(() => answer(404, {})).subject.ensure("mini", KEY)).toBe("remote_update_here");
    const paused = egress(() => answer(200, { port: 54321, secret: "0123456789abcdef0123456789abcdef", pairing: P1, state: "paused_there" }));
    expect(await paused.subject.ensure("mini", KEY)).toBe("paused_there");
    // The listener is kept through a pause: its proxy is set and reached again once resumed.
    expect(paused.subject.ready("mini", KEY)).toBe(true);
    expect(await egress(() => answer(200, { port: 70000, secret: "x", pairing: P1, state: "ready" })).subject.ensure("mini", KEY)).toBe("not_connected");
    // An answer that names no pairing has no storage to give its pages.
    expect(await egress(() => answer(200, { port: 54321, secret: "0123456789abcdef0123456789abcdef", state: "ready" })).subject.ensure("mini", KEY)).toBe("not_connected");
  });

  it("names its pages' partition by the pairing, and moves them to a new pairing's with its proxy set first", async () => {
    let pairing = P1;
    const repaired: string[] = [];
    const proxied: string[] = [];
    const pages = { setProxy: vi.fn(async () => undefined), closeAllConnections: vi.fn(async () => undefined), clearStorageData: vi.fn(async () => undefined), clearCache: vi.fn(async () => undefined) };
    const subject = new RemoteEgress({
      daemon: () => ({ origin: "http://127.0.0.1:7", token: "t" }), log: { event: vi.fn() } as unknown as HostLog, owner: 4242,
      session: (partition) => { proxied.push(partition); return pages; },
      fetch: (async () => answer(200, { port: 54321, secret: "0123456789abcdef0123456789abcdef", pairing, state: "ready" })) as unknown as typeof fetch,
      repaired: (device) => repaired.push(device),
    });
    expect(subject.partition("mini", KEY)).toBeNull();
    await subject.ensure("mini", KEY);
    expect(subject.partition("mini", KEY)).toBe(remotePagePartition("mini", KEY, P1));
    // A pause, a restart of the daemon: the same pairing, the same storage.
    await subject.ensure("mini", KEY);
    expect(proxied).toEqual([remotePagePartition("mini", KEY, P1), remoteFilePartition("mini", KEY, P1)]);
    expect(repaired).toEqual([]);
    pairing = P2;
    await subject.ensure("mini", KEY);
    expect(subject.partition("mini", KEY)).toBe(remotePagePartition("mini", KEY, P2));
    expect(proxied).toEqual([remotePagePartition("mini", KEY, P1), remoteFilePartition("mini", KEY, P1), remotePagePartition("mini", KEY, P2), remoteFilePartition("mini", KEY, P2)]);
    expect(subject.ready("mini", KEY)).toBe(true);
    expect(repaired).toEqual(["mini"]);
  });

  // An ask that reached the daemon may have opened a listener whatever came
  // of it: a proxy that could not be set, an answer that never arrived.
  it("lets go of a listener after an ask whose proxy could not be set, or whose answer was lost", async () => {
    for (const failure of ["proxy", "answer"] as const) {
      const methods: string[] = [];
      const subject = new RemoteEgress({
        daemon: () => ({ origin: "http://127.0.0.1:7", token: "t" }), log: { event: vi.fn() } as unknown as HostLog, owner: 4242,
        session: () => ({
          setProxy: vi.fn(async () => { if (failure === "proxy") throw new Error("refused"); }),
          closeAllConnections: vi.fn(async () => undefined),
          clearStorageData: vi.fn(async () => undefined),
          clearCache: vi.fn(async () => undefined),
        }),
        fetch: (async (_url: string, init: RequestInit) => {
          methods.push(init.method ?? "GET");
          if (init.method === "POST" && failure === "answer") throw new Error("connection reset");
          return answer(200, { port: 54321, secret: "0123456789abcdef0123456789abcdef", pairing: P1, state: "ready" });
        }) as unknown as typeof fetch,
      });
      expect(await subject.ensure("mini", KEY)).toBe("not_connected");
      subject.release("mini", KEY);
      await vi.waitFor(() => expect(methods, failure).toEqual(["POST", "DELETE"]));
    }
  });

  it("asks nothing of the daemon on releasing a pair whose ask never reached it", async () => {
    const fetch = vi.fn();
    let daemon: { origin: string; token: string } | null = null;
    const subject = new RemoteEgress({ daemon: () => daemon, log: { event: vi.fn() } as unknown as HostLog, owner: 4242, fetch: fetch as unknown as typeof globalThis.fetch });
    expect(await subject.ensure("mini", KEY)).toBe("not_connected");
    daemon = { origin: "http://127.0.0.1:7", token: "t" };
    subject.release("mini", KEY);
    await vi.waitFor(() => Promise.resolve());
    expect(fetch).not.toHaveBeenCalled();
  });

  it("lets go of a listener its ask was opening when released, and asks again only after that", async () => {
    const events: string[] = [];
    let answerFirst: () => void = () => undefined;
    let asks = 0;
    const subject = new RemoteEgress({
      daemon: () => ({ origin: "http://127.0.0.1:7", token: "t" }), log: { event: vi.fn() } as unknown as HostLog, owner: 4242,
      session: () => ({ setProxy: vi.fn(async () => undefined), closeAllConnections: vi.fn(async () => undefined), clearStorageData: vi.fn(async () => undefined), clearCache: vi.fn(async () => undefined) }),
      fetch: (async (_url: string, init: RequestInit) => {
        events.push(init.method ?? "GET");
        if (init.method === "POST" && asks++ === 0) await new Promise<void>((done) => { answerFirst = done; });
        return answer(200, { port: 54321, secret: "0123456789abcdef0123456789abcdef", pairing: P1, state: "ready" });
      }) as unknown as typeof fetch,
    });
    const first = subject.ensure("mini", KEY);
    await vi.waitFor(() => expect(events).toEqual(["POST"]));
    subject.release("mini", KEY);
    const again = subject.ensure("mini", KEY);
    expect(events).toEqual(["POST"]);
    answerFirst();
    expect(await first).toBe("not_connected");
    expect(await again).toBe("ready");
    expect(events).toEqual(["POST", "DELETE", "POST"]);
    expect(subject.ready("mini", KEY)).toBe(true);
  });
});

function folder(): string {
  const made = fs.mkdtempSync(path.join(os.tmpdir(), "hide-remote-storage-"));
  folders.push(made);
  return made;
}

/** A session whose clear the test settles, step by step. */
function sessions(fail = false) {
  const steps: string[] = [];
  let release: () => void = () => undefined;
  const held = { wait: false };
  const made = new Map<string, Clearable>();
  const of = (partition: string): Clearable => {
    let session = made.get(partition);
    if (!session) {
      const step = (name: string) => async () => {
        steps.push(`${name} ${partition}`);
        if (name === "storage" && held.wait) await new Promise<void>((done) => { release = done; });
        if (name === "storage" && fail) throw new Error("disk full");
      };
      session = { closeAllConnections: step("close"), clearAuthCache: step("auth"), clearStorageData: step("storage"), clearCache: step("cache") } as unknown as Clearable;
      made.set(partition, session);
    }
    return session;
  };
  return { of, steps, held, release: () => release() };
}


/** A storage on `file`, its clears through `cleared`, its pages' closes into `closed`. */
function storageAt(file: string, cleared = sessions(), extra: Partial<ConstructorParameters<typeof RemoteStorage>[0]> = {}) {
  const closed: string[] = [];
  const log = { event: vi.fn() };
  const storage = new RemoteStorage({ file, log: log as unknown as HostLog, session: cleared.of, closePages: (partition) => closed.push(partition), ...extra });
  return { storage, closed, cleared, log };
}

const PAIRED = new Set([`mini\u0000${KEY}`]);

describe("a remote screen's login storage", () => {
  it("admits no pair before the shell names its core's set, then lets each paired one make its pages", () => {
    const retried: string[] = [];
    const { storage } = storageAt(path.join(folder(), "remote-partitions.json"), sessions(), { cleared: (device) => retried.push(device) });
    expect(storage.admit("mini", KEY, P1)).toBe("waiting");
    storage.keep(CORE, PAIRED);
    expect(retried).toEqual(["mini"]);
    expect(storage.admit("mini", KEY, P1)).toBe("live");
    storage.keep(CORE, PAIRED);
    expect(retried).toEqual(["mini"]);
  });

  it("is cleared in order, the auth cache with it, once its pair ends, and a re-pair of the same key waits for the clear and starts empty", async () => {
    const file = path.join(folder(), "remote-partitions.json");
    const { storage, closed, cleared } = storageAt(file);
    cleared.held.wait = true;
    storage.keep(CORE, PAIRED);
    expect(storage.admit("mini", KEY, P1)).toBe("live");
    storage.keep(CORE, new Set());
    expect(closed).toEqual([remotePagePartition("mini", KEY, P1)]);
    expect(JSON.parse(fs.readFileSync(file, "utf8")).entries[0]).toMatchObject({ device: "mini", key: KEY, pairing: P1, core: CORE, state: "clearing" });
    expect(storage.admit("mini", KEY, P1)).toBe("clearing");
    await vi.waitFor(() => expect(cleared.steps).toHaveLength(3));
    cleared.release();
    await storage.settled();
    const partition = remotePagePartition("mini", KEY, P1);
    expect(cleared.steps).toEqual([`close ${partition}`, `auth ${partition}`, `storage ${partition}`, `cache ${partition}`]);
    expect(JSON.parse(fs.readFileSync(file, "utf8")).entries).toEqual([]);
    expect(storage.admit("mini", KEY, P1)).toBe("live");
  });

  it("stays failed when a clear fails, keeps every page off it, and is cleared at the next launch", async () => {
    const file = path.join(folder(), "remote-partitions.json");
    const { storage } = storageAt(file, sessions(true));
    storage.keep(CORE, PAIRED);
    storage.admit("mini", KEY, P1);
    storage.keep(CORE, new Set());
    await storage.settled();
    expect(storage.state("mini", KEY, P1)).toBe("failed");
    expect(storage.admit("mini", KEY, P1)).toBe("clearing");
    const next = sessions();
    const launched = storageAt(file, next).storage;
    await launched.settled();
    expect(next.steps.map((step) => step.split(" ")[0])).toEqual(["close", "auth", "storage", "cache"]);
    expect(launched.state("mini", KEY, P1)).toBeNull();
  });

  // The order the review asked to close: the clear's own record and the
  // clear both fail, the app quits with the entry still live on disk, and
  // the machine is paired again under the same key. The new pairing's pages
  // get a partition of their own, and the old one is cleared, never used.
  it("never hands an ended pairing's storage to a new pairing of the same key, whatever its clear left", async () => {
    const dir = folder();
    const file = path.join(dir, "remote-partitions.json");
    const partitions = path.join(dir, "Partitions");
    const old = remotePagePartition("mini", KEY, P1);
    fs.mkdirSync(path.join(partitions, old.slice("persist:".length)), { recursive: true });
    const first = storageAt(file, sessions(true), { partitions });
    first.storage.keep(CORE, PAIRED);
    expect(first.storage.admit("mini", KEY, P1)).toBe("live");
    // The index cannot be written any more: a folder stands where it is staged.
    fs.mkdirSync(`${file}.${process.pid}.tmp`);
    first.storage.keep(CORE, new Set());
    await first.storage.settled();
    expect(first.storage.state("mini", KEY, P1)).toBe("failed");
    expect(JSON.parse(fs.readFileSync(file, "utf8")).entries[0].state).toBe("live");
    expect(first.log.event).toHaveBeenCalledWith("remote.storage_index_failed", expect.anything());
    fs.rmdirSync(`${file}.${process.pid}.tmp`);

    // Quit; launched again with the pair, paired again under the same key.
    const next = sessions();
    const launched = storageAt(file, next, { partitions });
    launched.storage.keep(CORE, PAIRED);
    expect(next.steps).toEqual([]);
    expect(launched.storage.admit("mini", KEY, P2)).toBe("live");
    expect(remotePagePartition("mini", KEY, P2)).not.toBe(old);
    await launched.storage.settled();
    expect(next.steps).toEqual([`close ${old}`, `auth ${old}`, `storage ${old}`, `cache ${old}`]);
    expect(launched.closed).toEqual([old]);
    expect(launched.storage.state("mini", KEY, P1)).toBeNull();
    expect(JSON.parse(fs.readFileSync(file, "utf8")).entries.map((entry: { pairing: string }) => entry.pairing)).toEqual([P2]);
  });

  it("keeps a live pair's storage across a launch and a set that names it", async () => {
    const file = path.join(folder(), "remote-partitions.json");
    const first = storageAt(file).storage;
    first.keep(CORE, PAIRED);
    first.admit("mini", KEY, P1);
    const cleared = sessions();
    const second = storageAt(file, cleared).storage;
    second.keep(CORE, PAIRED);
    expect(second.admit("mini", KEY, P1)).toBe("live");
    await second.settled();
    expect(cleared.steps).toEqual([]);
    expect(second.state("mini", KEY, P1)).toBe("live");
  });

  // The same profile attached to another core (another state folder) is told
  // that core's set, which names none of the first core's machines.
  it("clears only the logins of the core that named the set", async () => {
    const file = path.join(folder(), "remote-partitions.json");
    const { storage, cleared } = storageAt(file);
    storage.keep(CORE, PAIRED);
    storage.admit("mini", KEY, P1);
    storage.keep("another-core", new Set());
    await storage.settled();
    expect(cleared.steps).toEqual([]);
    expect(storage.state("mini", KEY, P1)).toBe("live");
    storage.keep(CORE, new Set());
    await storage.settled();
    expect(storage.state("mini", KEY, P1)).toBeNull();
  });

  it("deletes at launch the partition folders its index does not name, and only those", () => {
    const dir = folder();
    const file = path.join(dir, "remote-partitions.json");
    const partitions = path.join(dir, "Partitions");
    const first = storageAt(file).storage;
    first.keep(CORE, PAIRED);
    first.admit("mini", KEY, P1);
    const named = remotePagePartition("mini", KEY, P1).slice("persist:".length);
    const unnamed = remotePagePartition("pc", KEY, P2).slice("persist:".length);
    for (const name of [named, unnamed, "hide-browser-web", "hide-remote-page-not-ours"]) fs.mkdirSync(path.join(partitions, name), { recursive: true });
    storageAt(file, sessions(), { partitions });
    expect(fs.readdirSync(partitions).sort()).toEqual([named, "hide-browser-web", "hide-remote-page-not-ours"].sort());
    // An index that cannot be read names none.
    fs.writeFileSync(file, "{ not json");
    storageAt(file, sessions(), { partitions });
    expect(fs.readdirSync(partitions).sort()).toEqual(["hide-browser-web", "hide-remote-page-not-ours"]);
  });

  // A session the index does not name is deleted at the next launch, so
  // none is made before its row is on disk: the pair's pages wait, and a
  // later admission whose row is written is kept through a restart.
  it("admits no pairing whose row could not be written, and keeps one written later across a restart", () => {
    const dir = folder();
    const file = path.join(dir, "remote-partitions.json");
    const partitions = path.join(dir, "Partitions");
    const first = storageAt(file, sessions(), { partitions });
    first.storage.keep(CORE, PAIRED);
    fs.mkdirSync(`${file}.${process.pid}.tmp`);
    expect(first.storage.admit("mini", KEY, P1)).toBe("unrecorded");
    expect(first.storage.state("mini", KEY, P1)).toBeNull();
    expect(first.log.event).toHaveBeenCalledWith("remote.storage_index_failed", expect.anything());
    fs.rmdirSync(`${file}.${process.pid}.tmp`);
    expect(first.storage.admit("mini", KEY, P1)).toBe("live");
    const named = remotePagePartition("mini", KEY, P1).slice("persist:".length);
    fs.mkdirSync(path.join(partitions, named), { recursive: true });
    const launched = storageAt(file, sessions(), { partitions });
    launched.storage.keep(CORE, PAIRED);
    expect(launched.storage.admit("mini", KEY, P1)).toBe("live");
    expect(fs.readdirSync(partitions)).toEqual([named]);
  });

  // An earlier pairing of the same machine and key whose clear keeps
  // failing closes only its own pages, and is cleared again at a launch or
  // a paired set, never at each sync of the new pairing's screen.
  it("never closes a new pairing's pages while an old pairing's clear keeps failing", async () => {
    const file = path.join(folder(), "remote-partitions.json");
    const failing = sessions(true);
    const { storage, closed } = storageAt(file, failing);
    storage.keep(CORE, PAIRED);
    expect(storage.admit("mini", KEY, P1)).toBe("live");
    expect(storage.admit("mini", KEY, P2)).toBe("live");
    await storage.settled();
    const old = remotePagePartition("mini", KEY, P1);
    expect(storage.state("mini", KEY, P1)).toBe("failed");
    expect(closed).toEqual([old]);
    const clears = failing.steps.length;
    for (let sync = 0; sync < 5; sync++) expect(storage.admit("mini", KEY, P2)).toBe("live");
    await storage.settled();
    expect(failing.steps).toHaveLength(clears);
    storage.keep(CORE, PAIRED);
    await storage.settled();
    expect(failing.steps.length).toBeGreaterThan(clears);
    expect(closed).toEqual([old, old]);
    expect(storage.state("mini", KEY, P2)).toBe("live");
  });

  it("refuses a new pair's storage when the index is full rather than drop one that still needs clearing, and says so once", () => {
    const { storage, log } = storageAt(path.join(folder(), "remote-partitions.json"));
    storage.keep(CORE, new Set());
    for (let n = 0; n < MAX_STORED; n++) expect(storage.admit(`machine-${n}`, KEY, P1)).toBe("live");
    expect(storage.admit("one-more", KEY, P1)).toBe("full");
    expect(storage.admit("one-more", KEY, P1)).toBe("full");
    expect(log.event.mock.calls.filter(([kind]) => kind === "remote.storage_full")).toHaveLength(1);
  });
});

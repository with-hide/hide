import { serviceWorkerAllowed, appHost } from "./appHost";
import { keychain } from "./appBridge";
import { PHONE_PROTOCOL } from "./phoneVersion";
import { forgetKept } from "./keptStore";

/** Only paired-device identity and credentials persist, never a QR code or conversation. */
export interface PairedHost {
  room: string;
  name: string;
  noiseKey: string;
  /** Null once the device refused it: a revoked credential never connects again, and the row stays until removed or paired anew. */
  credential: string | null;
  protocol: number;
  lastSeen: number | null;
  /**
   * Whether the computer's last hello offered connections between two Hides (`device_connect`), so a page that opens on it while
   * it is out of reach still offers the gathered view; absent until a hello said it, and dropped by a bundle before it.
   */
  deviceConnect?: boolean;
  /**
   * The computer's product device id, which its last hello named (`machine`), so the phone knows which of the machines another
   * computer opens it already has (PRD device-connect-iroh B56); absent until a hello said it, and dropped by a bundle before it.
   */
  machine?: string;
  /**
   * The computer's tailnet name its last hello named as its direct door (mission-127), which the app tries before the relay;
   * absent until a hello named it, and dropped by a hello that names none.
   */
  direct?: string;
}
export const HOSTS_KEY = "hide.phone.hosts.v1";
/** The app's list: the same rows without the two secrets (the credential and the computer's key), which are in the Keychain. */
export const APP_HOSTS_KEY = "hide.phone.hosts.app.v1";
export const MAX_HOSTS = 16;
const KEY = /^[A-Za-z0-9_-]{43}$/;
const pushWorkers = new Map<string, Promise<ServiceWorkerRegistration>>();

/** Where paired computers are kept: a browser keeps all of a row in its storage, the app keeps the secrets in the Keychain. */
export interface HostStore {
  list(): Promise<PairedHost[]>;
  save(host: PairedHost): Promise<void>;
  forget(room: string): Promise<void>;
  /** The device refused this phone's credential: keep its name and room, drop the credential. */
  revoke(room: string): Promise<void>;
}

type Row = Omit<PairedHost, "noiseKey" | "credential"> & Partial<Pick<PairedHost, "noiseKey" | "credential">>;

/** A direct door's host as a computer's hello names it: a lowercase DNS name on a Tailscale tailnet, nothing else. */
export function validDirect(host: unknown): host is string {
  return typeof host === "string" && host.length <= 253 && /^(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+ts\.net$/.test(host);
}

/** A machine id as a computer's hello names it: some text, short, with no control character. */
export function validMachine(machine: unknown): machine is string {
  // eslint-disable-next-line no-control-regex
  return typeof machine === "string" && machine.length > 0 && machine.length <= 256 && !/[\u0000-\u001f\u007f]/.test(machine);
}

function checked(hosts: unknown, secrets: boolean): PairedHost[] | Row[] {
  if (!Array.isArray(hosts) || hosts.length > MAX_HOSTS) throw new Error("host_storage_invalid");
  const rooms = new Set<string>();
  for (const h of hosts) {
    if (!h || typeof h !== "object" || typeof h.room !== "string" || !KEY.test(h.room) ||
        (secrets && (typeof h.noiseKey !== "string" || !KEY.test(h.noiseKey))) ||
        (secrets && h.credential !== null && (typeof h.credential !== "string" || !h.credential || h.credential.length > 512)) ||
        typeof h.name !== "string" || !h.name.trim() || new TextEncoder().encode(h.name).length > 128 ||
        !Number.isSafeInteger(h.protocol) || h.protocol < 1 ||
        (h.lastSeen !== null && (!Number.isSafeInteger(h.lastSeen) || h.lastSeen < 0)) ||
        (h.deviceConnect !== undefined && typeof h.deviceConnect !== "boolean") ||
        (h.machine !== undefined && !validMachine(h.machine)) ||
        (h.direct !== undefined && !validDirect(h.direct)) || rooms.has(h.room)) {
      throw new Error("host_storage_invalid");
    }
    rooms.add(h.room);
  }
  return hosts as PairedHost[];
}

function parse(storage: Pick<Storage, "getItem">, key: string, secrets: boolean): PairedHost[] | Row[] {
  const raw = storage.getItem(key);
  if (raw === null) return [];
  if (raw.length > 32_768) throw new Error("host_storage_invalid");
  return checked(JSON.parse(raw), secrets);
}

/** Every row of a browser's list, validated; a bad list is an error, never an empty one. */
export function readHosts(storage: Pick<Storage, "getItem">): PairedHost[] {
  return parse(storage, HOSTS_KEY, true) as PairedHost[];
}

/** The site's store: the whole row, secrets included, in this browser's storage (the address stays the only other holder). */
export function browserStore(storage: Storage): HostStore {
  const write = (hosts: PairedHost[]) => {
    // Serialize named fields only; even a caller passing a QR cannot persist its code.
    const encoded = JSON.stringify(hosts.map(({ room, name, noiseKey, credential, protocol, lastSeen, deviceConnect, machine, direct }) => ({ room, name, noiseKey, credential, protocol, lastSeen, deviceConnect, machine, direct })));
    checked(JSON.parse(encoded), true);
    storage.setItem(HOSTS_KEY, encoded);
  };
  const save = (host: PairedHost) => {
    const hosts = readHosts(storage);
    const index = hosts.findIndex((h) => h.room === host.room);
    if (index < 0) {
      if (hosts.length >= MAX_HOSTS) throw new Error("host_limit");
      hosts.push(host);
    } else hosts[index] = host;
    write(hosts);
  };
  return {
    list: async () => readHosts(storage),
    save: async (host) => save(host),
    forget: async (room) => write(readHosts(storage).filter((h) => h.room !== room)),
    revoke: async (room) => {
      const host = readHosts(storage).find((h) => h.room === room);
      if (host?.credential) save({ ...host, credential: null });
    },
  };
}

/**
 * The app's store: the host list (name, room, protocol, last seen) in the web view's storage, where no secret is, and
 * each computer's credential and key in one Keychain item under its room. A row without its item cannot connect and a
 * item without its row belongs to nothing a person can see, so a list read drops both. Every operation runs on one
 * queue, in the order it was asked: a read that ran between a save's Keychain write and its row write would take the new
 * item for an orphan and delete it.
 */
export function appStore(storage: Storage): HostStore {
  const rows = () => parse(storage, APP_HOSTS_KEY, false) as Row[];
  const write = (hosts: Row[]) => {
    const encoded = JSON.stringify(hosts.map(({ room, name, protocol, lastSeen, deviceConnect, machine, direct }) => ({ room, name, protocol, lastSeen, deviceConnect, machine, direct })));
    checked(JSON.parse(encoded), false);
    storage.setItem(APP_HOSTS_KEY, encoded);
  };
  let tail: Promise<unknown> = Promise.resolve();
  const serial = <T>(operation: () => Promise<T>): Promise<T> => {
    const run = tail.then(operation, operation);
    tail = run.catch(() => undefined);
    return run;
  };
  const list = async (): Promise<PairedHost[]> => {
    const listed = rows();
    const held = new Set(await keychain.list());
    const found: PairedHost[] = [];
    for (const row of listed) {
      const item = held.has(row.room) ? await keychain.read(row.room) : null;
      if (item) found.push({ room: row.room, name: row.name, protocol: row.protocol, lastSeen: row.lastSeen, deviceConnect: row.deviceConnect, machine: row.machine, direct: row.direct, noiseKey: item.noiseKey, credential: item.credential });
    }
    if (found.length !== listed.length) write(found);
    for (const room of held) if (!found.some((host) => host.room === room)) await keychain.remove(room);
    return found;
  };
  const save = async (host: PairedHost) => {
    const listed = rows();
    const index = listed.findIndex((h) => h.room === host.room);
    if (index < 0 && listed.length >= MAX_HOSTS) throw new Error("host_limit");
    // The secret first: a failure between the two leaves an item with no row, which the next read removes.
    await keychain.save(host.room, { noiseKey: host.noiseKey, credential: host.credential });
    if (index < 0) listed.push(host); else listed[index] = host;
    write(listed);
  };
  return {
    list: () => serial(list),
    save: (host) => serial(() => save(host)),
    forget: (room) => serial(async () => {
      await keychain.remove(room);
      write(rows().filter((h) => h.room !== room));
    }),
    revoke: (room) => serial(async () => {
      const host = (await list()).find((h) => h.room === room);
      if (host?.credential) await save({ ...host, credential: null });
    }),
  };
}

let store: HostStore | undefined;
const changed = new Set<() => void>();

/** Calls `listener` after each change to the saved computers (a save, a revoke, a forget) has landed; returns its removal. */
export function onHostsChanged(listener: () => void): () => void {
  changed.add(listener);
  return () => { changed.delete(listener); };
}

/**
 * `inner`, telling every `onHostsChanged` listener once a change has landed, so a list on screen reads the computers again. A pairing
 * that goes takes what this phone kept of the computer with it (`keptStore.ts`), here where every way of ending one passes.
 */
function telling(inner: HostStore): HostStore {
  const after = (work: Promise<void>) => work.then(() => { for (const listener of changed) listener(); });
  return { list: () => inner.list(), save: (host) => after(inner.save(host)), forget: (room) => after(inner.forget(room).then(() => forgetKept(room))), revoke: (room) => after(inner.revoke(room).then(() => forgetKept(room))) };
}

/** The store of this page: the Keychain-backed one inside the app, the browser's storage everywhere else. */
export function hostStore(): HostStore {
  return store ??= telling(appHost() ? appStore(localStorage) : browserStore(localStorage));
}

/** One registration request per saved device, shared by words, notices and subscription. */
export async function registerHostPush(room: string): Promise<ServiceWorkerRegistration> {
  if (!(await hostStore().list()).some((host) => host.room === room && host.credential)) throw new Error("host_not_saved");
  const existing = pushWorkers.get(room);
  if (existing) return existing;
  if (pushWorkers.size >= MAX_HOSTS) throw new Error("host_limit");
  const pending = navigator.serviceWorker.register("/sw.js", { scope: `/push/${room}/` })
    .catch((error) => { pushWorkers.delete(room); throw error; });
  pushWorkers.set(room, pending);
  return pending;
}

async function removeHostPush(room: string): Promise<void> {
  if (serviceWorkerAllowed()) {
    // A removal waits for its admitted registration; it cannot leave a late worker behind.
    const pending = pushWorkers.get(room);
    if (pending) await pending.catch(() => undefined);
    const worker = await navigator.serviceWorker.getRegistration(`/push/${room}/`);
    if (worker && new URL(worker.scope).pathname === `/push/${room}/`) {
      // A Safari tab has workers without push; such a worker holds no subscription.
      const push = worker.pushManager as PushManager | undefined;
      if (push) await (await push.getSubscription())?.unsubscribe();
      if (!(await worker.unregister())) throw new Error("worker_remove_failed");
    }
    if ("caches" in window) await (await caches.open("hide-phone-words")).delete(`/push/${room}/words.json`);
  }
  pushWorkers.delete(room);
}

/** A revoked device keeps no notification worker; a failed removal is not the operator's to act on, so it goes to the log. */
export function dropHostPush(room: string): Promise<void> {
  return removeHostPush(room).catch((error: unknown) => { console.warn("phone.push_remove_failed", { room, error: String(error) }); });
}

export async function removeHost(room: string): Promise<void> {
  await removeHostPush(room);
  await hostStore().forget(room);
}

export function bundlePath(protocol: number, supported: readonly number[]): string | null {
  return Number.isSafeInteger(protocol) && protocol > 0 && supported.includes(protocol) ? `/p/${protocol}/` : null;
}

/**
 * The address key a bundle hands the start page when the computer's join named another phone protocol (`connection.ts`): the join's
 * own answer, so the start page opens that bundle, or its update screen, without asking the relay again or reading the stale saved one.
 */
export const JOINED_PROTOCOL_KEY = "protocol";

/**
 * The phone protocol the start page opens a saved computer at without asking the relay: the join's answer a bundle handed back in the
 * address, else the protocol saved with the computer when it is this start page's own one. Only a bundle of this build hands a changed
 * number back (an older one returns to `/?host=` alone, and no build before this one rewrote the saved number), and `/p/<own>/` is
 * always this build, so a saved number of an older bundle still asks the relay: opened without asking, its bundle would send the start
 * page back to the same stale number for ever. Null when only the relay can say.
 */
export function knownProtocol(host: Pick<PairedHost, "room" | "protocol">, query: URLSearchParams, supported: readonly number[]): number | null {
  const joined = Number(query.get(JOINED_PROTOCOL_KEY));
  if (query.get("host") === host.room && Number.isSafeInteger(joined) && joined > 0) return joined;
  return host.protocol === PHONE_PROTOCOL && bundlePath(host.protocol, supported) ? host.protocol : null;
}

/** The start page as the list of saved computers: it never opens one by itself, so a way back to the list stays there. */
export const HOST_LIST_LINK = "/?list=1";

/** 기기 추가: the start page's 컴퓨터 추가, its QR scan and paste page; any `add` value opens it, as `?add=computer` from an older bundle does. */
export const ADD_DEVICE_LINK = "/?add=1";

/**
 * The computer the start page opens without showing the list: the one its address names; else the only computer this phone
 * keeps, unless it refused this phone; else, with two or more, the door to the gathered 모든 기기 list (mission-131): the one
 * this phone reached last of those that still take its credential, the first kept on a tie, the others gathering from it even
 * while it is off. None when the address asks for the list or the scanner, or no kept computer takes this phone.
 */
export function hostToOpen(query: URLSearchParams, hosts: readonly PairedHost[]): PairedHost | null {
  const named = query.get("host");
  if (named) return hosts.find((host) => host.room === named) ?? null;
  if (query.has("list") || query.has("add")) return null;
  let door: PairedHost | null = null;
  for (const host of hosts) {
    if (host.credential !== null && (door === null || (host.lastSeen ?? -1) > (door.lastSeen ?? -1))) door = host;
  }
  return door;
}

/** What a start-page address asks of its computer besides naming it, which the start page hands on to the bundle. */
export const ASKED_KEYS = ["open", "one", "automation", "mission", "bot", "thread"] as const;

/** The start page that opens `host`: at `tag`'s agent when given, and on that computer's list alone with `one` (`gather.ts`). */
export function hostLink(host: Pick<PairedHost, "room">, tag?: string, one = false): string {
  const query = new URLSearchParams({ host: host.room });
  if (tag) query.set("open", tag);
  if (one) query.set("one", "1");
  return `/?${query}`;
}

/** The start page that opens `host` on its mission `id`'s page, for a mission that is its own 내 차례 item (`gather.ts`). */
export function missionLink(host: Pick<PairedHost, "room">, id: string): string {
  return `/?${new URLSearchParams({ host: host.room, mission: id })}`;
}

/** The start page that opens `host` on its bot `id`'s room, for another computer's bot tile in the 에이전트 tab's bot section (mission-131). */
export function botLink(host: Pick<PairedHost, "room">, id: string): string {
  return `/?${new URLSearchParams({ host: host.room, bot: id })}`;
}

/** The start page that opens `host` on its automation `id`'s page, for an automation that stopped for a person (`gather.ts`). */
export function automationLink(host: Pick<PairedHost, "room">, id: string): string {
  return `/?${new URLSearchParams({ host: host.room, automation: id })}`;
}

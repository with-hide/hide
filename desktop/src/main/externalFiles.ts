// Files outside every checkout that the operator clicked in this window's
// terminal, or that an agent on this machine opened, shown in Hide read-only
// (PRD outside-path-in-hide). The core never holds such a path: this process
// grants the file, and its folder for an HTML page's own files, to this
// window alone, and the core holds only the grant's id, the file's name and
// which viewer it opens in (D-05).
//
// A tab's file is awake or asleep. Awake, its grant is held and the file is
// read for the tab; at most `MAX_AWAKE_FILES` are, and past that the awake
// file seen longest ago falls asleep: its tab keeps its name and its place,
// the grant reads nothing, and an HTML page's session is cleared. Showing the
// tab wakes it, judging the file again as at its first open, so a file that
// is gone or turned into something Hide does not show says so on its tab.
// Where each file lies is remembered on this computer alone, in the app's
// data folder, readable by its user only (`outsideFilesPath`), so the tabs
// outlive a restart of the app asleep; nothing of it reaches the core, the
// log, a phone or another computer. hided keeps the place of a file an agent
// opened itself, for those (`hided/src/outside_files.rs`).
//
// The shell names the grants its tabs use on every sync, and one no tab names
// is forgotten, so closing a tab ends what it may read (B14). A reload of the
// window, whose first sync names nothing until it has the core's tabs again,
// forgets nothing (B15). At most `MAX_REMEMBERED_FILES` are remembered; past
// that the asleep file seen longest ago is forgotten and its tab closes.
//
// What opens here is judged on the file itself, the way `localPath.ts` judges
// what macOS is handed: a program, an installer or an app bundle is only
// revealed, audio, a folder and a file past the viewers' size go to the
// system, and every other file opens in its viewer, a script as read-only
// text, since nothing shown here runs (D-08, D-10). The log names a grant, a
// kind and an outcome, never a path or a file name (B22).

import { randomBytes } from "node:crypto";
import fs from "node:fs/promises";
import { constants, realpathSync } from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { executableHeader } from "./localPath";
import kinds from "../../../contracts/outside-kinds.json";
import { HTML_EXTENSIONS } from "../../../web/src/address";
import type { ExternalGrant, ExternalKind, ExternalRead } from "../../../web/src/host";
import type { LogFields } from "./log";
import { readJsonFile, writeJsonFile } from "./jsonFile";

export type { ExternalKind };

/**
 * Outside files awake at once, every viewer's alike: what it counts is the
 * grants that read a file now, which each open of a new file adds. A file
 * drawn on screen now is never put to sleep. Past it, the awake file seen
 * longest ago (opened, shown, or drawn in a sync) falls asleep for the new
 * one; an open is refused (`outside_files_full`, on the screen too) only when
 * every awake file is drawn now, since none can sleep.
 */
export const MAX_AWAKE_FILES = 64;
/**
 * Outside files asleep beside the awake ones: what it counts is the tabs
 * whose file sleeps, which each file put to sleep adds. Past it, the asleep
 * file seen longest ago is forgotten and its tab closes; nothing is refused.
 */
export const MAX_ASLEEP_FILES = 256;
/**
 * Every file this window remembers, awake or asleep. After a restart all of
 * them are asleep until shown, which is why this, and not the asleep count
 * alone, is what the forgetting holds to.
 */
export const MAX_REMEMBERED_FILES = MAX_AWAKE_FILES + MAX_ASLEEP_FILES;
/**
 * Page sessions an HTML file's page loads in (`externalPartition`): one per
 * awake HTML file, and room for those let go whose storage is still being
 * cleared, so a page put to sleep for a new one does not refuse it. An
 * in-memory session is never destroyed, so this bounds what they hold
 * (about 1.4 MB each, measured with Electron 44 on macOS); the pages
 * themselves are the browser displays' own cap (`MAX_LIVE_VIEWS`). Past it
 * an HTML open is refused, which only a run of clears that failed reaches.
 */
export const PAGE_SLOTS = MAX_AWAKE_FILES + 8;
/** How long a change waits before the remembered files are written, so a burst of them is one write. */
export const REMEMBER_DELAY_MS = 1_000;
/**
 * Wakes judging their files at once: what it counts is the file system work
 * a wake started and that has not answered, which a file system that stops
 * answering (a network folder gone away) would otherwise pile up. A judge
 * that outlives `WAKE_JUDGE_MS` answers its tab as unreadable and still
 * counts until the file system answers; past the cap a wake answers its tab
 * as unreadable at once, and showing the tab again tries again.
 */
export const MAX_WAKES_JUDGING = 8;
/** How long a wake waits for its file to be judged before its tab says the file cannot be read. */
export const WAKE_JUDGE_MS = 10_000;
/**
 * How long a grant no sync has named yet is kept: the shell learns of it only
 * from the click's answer, so a sync it sent before then cannot name it, and
 * one whose open never reached the core is let go after this.
 */
export const UNNAMED_GRANT_GRACE_MS = 10_000;
/** The largest file a viewer is handed, as `MAX_FILE_BYTES` caps a checkout file's bytes; hided's judgement reads the same table. */
const MAX_EXTERNAL_BYTES = kinds.max_file_bytes;
/** The largest text a tab holds, as `MAX_EDITABLE_BYTES` caps a checkout document; past it the tab is preview-only. */
export const MAX_EXTERNAL_TEXT_BYTES = 16 * 1024 * 1024;
/** How much of a file is read to tell a program, a PDF and text apart. */
const HEAD_BYTES = 8192;


// The extensions are `contracts/outside-kinds.json`'s, which hided reads too, as it judges a file with no window open.
/** The image kinds a checkout file opens as (`hide-host/src/document.rs`); the extension decides. */
const IMAGES = new Set(kinds.image);
/** The videos the View plays (`web/src/viewers/video.ts`). */
const VIDEOS = new Set(kinds.video);
const HTML = new Set(HTML_EXTENSIONS);
/** Audio has no player in the View (D-10). */
const AUDIO = new Set(kinds.audio);
/** Installers and packages a handler would install or run; revealed on every system. */
const INSTALLERS = new Set(kinds.installer);

const PDF_SIGNATURE = "%PDF-";

/** Where a clicked outside file goes: a viewer in Hide, the operating system's default route, or the file manager. */
export type ExternalRoute =
  | { action: "grant"; kind: ExternalKind }
  | { action: "system"; reason: "folder" | "audio" | "size" | "binary" | "special" }
  | { action: "reveal"; reason: "installer" | "program" };

function extension(file: string): string {
  // A leading dot is a hidden name, not an extension.
  const base = path.basename(file);
  const dot = base.lastIndexOf(".");
  return dot > 0 ? base.slice(dot + 1).toLowerCase() : "";
}

/** Whether `head` reads as text: no NUL, and UTF-8 but for a sequence the cut may have split at its end. */
export function looksLikeText(head: Uint8Array, whole: boolean): boolean {
  if (head.includes(0)) return false;
  try {
    new TextDecoder("utf-8", { fatal: true }).decode(head, { stream: !whole });
    return true;
  } catch {
    return false;
  }
}

/**
 * The route for an outside file the operator clicked: `real` is its physical
 * path on this computer. `source` asks for an HTML file's text. A file that
 * cannot be read is still granted by its extension, so its tab says it cannot
 * be opened (B16) rather than the click doing nothing.
 */
export async function externalRoute(real: string, source: boolean): Promise<ExternalRoute> {
  const ext = extension(real);
  if (INSTALLERS.has(ext)) return { action: "reveal", reason: "installer" };
  if (AUDIO.has(ext)) return { action: "system", reason: "audio" };
  let stat;
  try {
    stat = await fs.lstat(real);
  } catch {
    return { action: "grant", kind: byExtension(ext, source) };
  }
  if (stat.isDirectory()) return { action: "system", reason: "folder" };
  if (!stat.isFile()) return { action: "system", reason: "special" };
  let head: Uint8Array;
  try {
    head = await readHead(real);
  } catch {
    return { action: "grant", kind: byExtension(ext, source) };
  }
  return contentRoute(ext, head, stat.size, source);
}

/** The route the first bytes of a file with extension `ext` decide, `size` being the whole file's. */
function contentRoute(ext: string, head: Uint8Array, size: number, source: boolean): ExternalRoute {
  if (size > MAX_EXTERNAL_BYTES) return { action: "system", reason: "size" };
  // A script's `#!` is text to read; a compiled program is not.
  if (executableHeader(head) && !(head[0] === 0x23 && head[1] === 0x21)) return { action: "reveal", reason: "program" };
  if (HTML.has(ext)) return { action: "grant", kind: source ? "text" : "html" };
  if (IMAGES.has(ext)) return { action: "grant", kind: "image" };
  if (new TextDecoder().decode(head.subarray(0, PDF_SIGNATURE.length)) === PDF_SIGNATURE) return { action: "grant", kind: "pdf" };
  if (VIDEOS.has(ext)) return { action: "grant", kind: "video" };
  if (looksLikeText(head, size <= head.length)) return { action: "grant", kind: "text" };
  return { action: "system", reason: "binary" };
}

/**
 * The route for a click on `asked`, the physical path the shell probed. A
 * path that now resolves elsewhere was swapped for a link since the hover and
 * is refused; one that no longer resolves at all (deleted, or its folder made
 * unreadable) is still granted by its name, so its tab, or the one it already
 * has, says it cannot be opened (B16).
 */
export async function clickedRoute(asked: string, source: boolean): Promise<{ real: string; route: ExternalRoute } | { refused: "not_physical" }> {
  const real = await fs.realpath(asked).catch(() => null);
  if (real !== null && real !== asked) return { refused: "not_physical" };
  return { real: asked, route: await externalRoute(asked, source) };
}

/** Why an agent's open of an outside file was refused; each is a `reason` the agent reads with its next action from hided. */
export type AgentRefusal = "file_missing" | "file_unavailable" | "unsupported_kind" | "not_html" | "outside_files_full";

/**
 * An agent's `hide file open` or `hide browser open` of a file outside every
 * checkout on this computer, which hided passes on from the agent's pane: the
 * same judgment and the same grant a click gets, so its tab is the operator's
 * External tab. Unlike a click, which names the physical path the shell
 * probed, an agent names the path as it wrote it (`/tmp` is a link on macOS),
 * so its links are resolved here first; the grant holds the physical path.
 * What a click hands the operating system, an agent is refused, since nothing
 * opens outside Hide for it; and a file it cannot read is refused rather than
 * granted, since its tab could show nothing. A page asks for an HTML file in
 * its browser display, and a file open shows an HTML file's text, as both do
 * for a checkout's file.
 */
export async function agentOpen(files: ExternalFiles, asked: string, page: boolean): Promise<{ grant: GrantedFile } | { refused: AgentRefusal }> {
  let real: string;
  try {
    real = await fs.realpath(asked);
    await fs.access(real, constants.R_OK);
  } catch (error) {
    return { refused: errorCode(error) === "ENOENT" ? "file_missing" : "file_unavailable" };
  }
  const route = await externalRoute(real, !page);
  if (route.action !== "grant") return { refused: "unsupported_kind" };
  if (page && route.kind !== "html") return { refused: "not_html" };
  const grant = files.grant(real, route.kind);
  return grant ? { grant } : { refused: "outside_files_full" };
}

function byExtension(ext: string, source: boolean): ExternalKind {
  if (HTML.has(ext)) return source ? "text" : "html";
  if (IMAGES.has(ext)) return "image";
  if (ext === "pdf") return "pdf";
  if (VIDEOS.has(ext)) return "video";
  return "text";
}

async function readHead(file: string): Promise<Uint8Array> {
  const handle = await fs.open(file, constants.O_RDONLY | (constants.O_NOFOLLOW ?? 0));
  try {
    const buffer = new Uint8Array(HEAD_BYTES);
    const { bytesRead } = await handle.read(buffer, 0, HEAD_BYTES, 0);
    return buffer.subarray(0, bytesRead);
  } finally {
    await handle.close();
  }
}

/** What the core and the shell are told of a grant: never its path. */
export type GrantedFile = ExternalGrant;

type Remembered = GrantedFile & {
  /** The file's physical path on this computer. */
  real: string;
  /** Its folder, the one an HTML page loads its own files from (D-03). */
  folder: string;
  /** When the operator last saw it: opened, shown, drawn in a sync or read for a screen. */
  seen: number;
  /** Whether a sync has named it since it was last handed out. */
  named: boolean;
  /** Whether any sync ever named it, so a tab stood on it once. */
  known: boolean;
  /** When it was last handed out. */
  at: number;
  /** Held while awake, with an HTML page's session slot (`externalPartition`, null for any other viewer); null while asleep. */
  awake: { slot: number | null } | null;
};

/** Why showing an asleep file found nothing to show: it is gone, it is no longer a file its viewer shows, it cannot be read, nothing could sleep for it, or no tab of this window's stands on it. */
export type WakeFailure = "missing" | "changed" | "unreadable" | "full" | "gone";

export type WakeAnswer = { awake: true } | { failure: WakeFailure };

/** A file let go: put to sleep or forgotten with its tab, and the page session slot its storage is to be cleared from. */
export type LetGo = { id: string; slot: number | null; asleep: boolean };

/** Where the remembered files are kept: this computer's app data alone. */
export type RememberedStore = {
  read(): unknown;
  write(value: unknown): void;
};

export type GrantLog = (event: string, fields: LogFields) => void;

/** The remembered files' place in the app's data folder (`userData`). */
export function outsideFilesPath(userData: string): string {
  return path.join(userData, "outside-files.json");
}

/** The file in `userData`, written readable and writable by this computer's user alone. */
export function outsideFilesStore(userData: string): RememberedStore {
  const file = outsideFilesPath(userData);
  return { read: () => readJsonFile(file), write: (value) => writeJsonFile(file, value, 0o600) };
}

const STORE_VERSION = 1;
const KINDS = new Set<ExternalKind>(["text", "image", "pdf", "video", "html"]);
/** The longest path kept, past which no file of this computer's is named. */
const MAX_PATH_CHARS = 4096;

type StoredFile = { id: string; kind: ExternalKind; path: string; seen: number };

/** A file by its grant as the store or hided names it, `native` spelling its path this system's way, or null for one of another shape. */
function storedFile(entry: unknown, native: (path: string) => string | null = (path) => path): StoredFile | null {
  if (typeof entry !== "object" || entry === null) return null;
  const { id, kind, path: named, seen } = entry as Record<string, unknown>;
  if (typeof id !== "string" || !/^[0-9a-f]{32}$/u.test(id)) return null;
  if (typeof kind !== "string" || !KINDS.has(kind as ExternalKind)) return null;
  if (typeof named !== "string" || named.length > MAX_PATH_CHARS || named.includes("\0")) return null;
  const real = native(named);
  if (real === null || !path.isAbsolute(real)) return null;
  if (typeof seen !== "number" || !Number.isFinite(seen)) return null;
  return { id, kind: kind as ExternalKind, path: real, seen };
}

/** The files a store holds, every one checked; null when the store is not one this app wrote. */
export function parseRemembered(value: unknown): { files: StoredFile[]; skipped: number } | null {
  if (typeof value !== "object" || value === null) return null;
  const { version, files } = value as Record<string, unknown>;
  if (version !== STORE_VERSION || !Array.isArray(files)) return null;
  const kept = files.map((entry) => storedFile(entry)).filter((entry) => entry !== null);
  return { files: kept, skipped: files.length - kept.length };
}

/**
 * The outside files hided holds, from its answer to this window's
 * registration (`register_browser_control` in `hided/src/server.rs`), their
 * wire paths spelled by `native`; none from a daemon that answers nothing.
 */
export function parseHandedOver(value: unknown, native: (wire: string) => string | null): StoredFile[] {
  const files = typeof value === "object" && value !== null ? (value as Record<string, unknown>).outside_files : undefined;
  return Array.isArray(files) ? files.map((entry) => storedFile(entry, native)).filter((entry) => entry !== null) : [];
}

export class ExternalFiles {
  private readonly files = new Map<string, Remembered>();
  /** Page session slots let go whose storage is not cleared yet; none is handed out again until it is. */
  private readonly clearing = new Set<number>();
  /** The grants of the tabs the last sync drew; none of them is put to sleep. */
  private shown: ReadonlySet<string> = new Set();
  /** Wakes under way, so a tab shown twice judges its file once. */
  private readonly waking = new Map<string, Promise<WakeAnswer>>();
  /** File system work wakes started that has not answered (`MAX_WAKES_JUDGING`). */
  private judging = 0;
  private writing: ReturnType<typeof setTimeout> | null = null;
  private letGoListener: (gone: LetGo[]) => void = () => undefined;

  constructor(
    private readonly log: GrantLog,
    private readonly store: RememberedStore,
    /** Tells the window which files were forgotten, so their tabs close. */
    private readonly forgot: (grants: string[]) => void,
    private readonly now: () => number = Date.now,
  ) {
    this.load();
  }

  /**
   * Takes over the files hided holds that this window does not remember: the
   * ones it granted while no window was open, whose tabs stand in the core
   * already, and an agent's whose remembering was lost. Each is asleep until
   * its tab is shown, which judges it as any wake does. One whose open was
   * still under way may be named by no sync yet, so each has the grace of a
   * grant just handed out, and is known to have a tab: only a sync past that
   * grace which leaves it out lets go of it.
   */
  adopt(files: readonly StoredFile[]): void {
    const unknown = files.filter((file) => !this.files.has(file.id));
    if (unknown.length === 0) return;
    this.rememberAsleep(unknown, this.now());
    this.forgetPastCap();
    this.remember();
    this.log("external.adopted", { files: unknown.length });
  }

  /** Who destroys a page and clears its session when a file is let go: the browser displays. */
  onLetGo(listener: (gone: LetGo[]) => void): void {
    this.letGoListener = listener;
  }

  /**
   * A grant for the file at `real` (physical), just judged by the caller,
   * opened in `kind`'s viewer and awake, or null when none can be (every
   * awake file is drawn now, or no page session is free). The same file
   * opened again in the same viewer keeps its grant, so its one tab comes
   * forward (B10), awake again; its source beside its page is a grant of
   * its own, so neither replaces the other.
   */
  grant(real: string, kind: ExternalKind): GrantedFile | null {
    const now = this.now();
    for (const held of this.files.values()) {
      if (held.real !== real || held.kind !== kind) continue;
      if (!held.awake && !this.rouse(held)) return null;
      held.named = false;
      held.at = now;
      held.seen = now;
      this.remember();
      this.log("external.granted", { grant: held.id, kind, again: true });
      return { id: held.id, name: held.name, kind };
    }
    const id = randomBytes(16).toString("hex");
    const name = path.basename(real);
    const held: Remembered = { id, name, kind, real, folder: path.dirname(real), seen: now, named: false, known: false, at: now, awake: null };
    if (!this.rouse(held)) return null;
    this.files.set(id, held);
    this.forgetPastCap();
    this.remember();
    this.log("external.granted", { grant: id, kind, again: false });
    return { id, name, kind };
  }

  /**
   * The operator shows `id`'s tab, in this window or another computer's
   * screen: it counts as seen now, and an asleep file is judged again as at
   * its first open and woken, or the failure its tab says. Nothing else
   * wakes a file, an agent's connection to its page included.
   */
  wake(id: string): Promise<WakeAnswer> {
    const held = this.files.get(id);
    if (!held) return Promise.resolve({ failure: "gone" });
    held.seen = this.now();
    this.remember();
    if (held.awake) return Promise.resolve({ awake: true });
    let waking = this.waking.get(id);
    if (!waking) {
      const judging: Promise<WakeAnswer> = this.wakeAsleep(held).finally(() => {
        if (this.waking.get(id) === judging) this.waking.delete(id);
      });
      waking = judging;
      this.waking.set(id, waking);
    }
    return waking;
  }

  private async wakeAsleep(held: Remembered): Promise<WakeAnswer> {
    if (this.judging >= MAX_WAKES_JUDGING) {
      this.log("external.wake_failed", { grant: held.id, kind: held.kind, reason: "busy" });
      return { failure: "unreadable" };
    }
    this.judging += 1;
    const judged = judgeAgain(held).finally(() => {
      this.judging -= 1;
    });
    let timer: ReturnType<typeof setTimeout> | undefined;
    const late = new Promise<"late">((done) => {
      timer = setTimeout(() => done("late"), WAKE_JUDGE_MS);
    });
    const failure = await Promise.race([judged, late]).finally(() => clearTimeout(timer));
    if (failure === "late") {
      this.log("external.wake_failed", { grant: held.id, kind: held.kind, reason: "late" });
      return { failure: "unreadable" };
    }
    // Forgotten, or woken by an open, while the file was judged.
    if (this.files.get(held.id) !== held) return { failure: "gone" };
    if (held.awake) return { awake: true };
    if (failure) {
      this.log("external.wake_failed", { grant: held.id, kind: held.kind, reason: failure });
      return { failure };
    }
    if (!this.rouse(held)) return { failure: "full" };
    this.remember();
    this.log("external.woke", { grant: held.id, kind: held.kind });
    return { awake: true };
  }

  /**
   * Makes `held` awake: a page session slot for an HTML file, and room among
   * the awake ones, putting the one seen longest ago that is not drawn now
   * to sleep; false, with nothing changed, when either cannot be had.
   */
  private rouse(held: Remembered): boolean {
    this.releaseOrphans(held);
    const slot = held.kind === "html" ? this.freeSlot() : null;
    const awake = [...this.files.values()].filter((other) => other.awake && other !== held);
    const sleeper = awake.length < MAX_AWAKE_FILES ? null : awake.filter((other) => !this.shown.has(other.id)).sort((a, b) => a.seen - b.seen)[0];
    if (slot === undefined || sleeper === undefined) {
      this.log("external.cap_reached", { kind: held.kind, cap: slot === undefined ? PAGE_SLOTS : MAX_AWAKE_FILES });
      return false;
    }
    if (sleeper) this.sleep(sleeper);
    held.awake = { slot };
    return true;
  }

  /**
   * Lets go of every grant no sync ever named once its grace is over: an open
   * that never became a tab (the core refused it, or it was lost), which
   * would otherwise wait for the next sync to go and meanwhile put a tab's
   * file to sleep, or be remembered in its place. A grant that was a tab's
   * waits for the sync that leaves it out, as before; `waking`, the file
   * being opened again or woken now, is not let go.
   */
  private releaseOrphans(waking: Remembered): void {
    const now = this.now();
    const gone: LetGo[] = [];
    for (const held of [...this.files.values()]) {
      if (held === waking || held.known || now - held.at < UNNAMED_GRANT_GRACE_MS) continue;
      this.drop(held);
      const slot = held.awake?.slot ?? null;
      if (slot !== null) this.clearing.add(slot);
      this.log("external.released", { grant: held.id, kind: held.kind });
      gone.push({ id: held.id, slot, asleep: false });
    }
    if (gone.length > 0) this.letGoListener(gone);
  }

  /** Puts `held` to sleep: its grant reads nothing and its page goes, its tab staying as it was. */
  private sleep(held: Remembered): void {
    const slot = held.awake?.slot ?? null;
    held.awake = null;
    if (slot !== null) this.clearing.add(slot);
    this.log("external.asleep", { grant: held.id, kind: held.kind });
    this.letGoListener([{ id: held.id, slot, asleep: true }]);
  }

  /** Past `MAX_REMEMBERED_FILES`, forgets the asleep files seen longest ago and tells the window, whose tabs of them close. */
  private forgetPastCap(): void {
    const over = this.files.size - MAX_REMEMBERED_FILES;
    if (over <= 0) return;
    const oldest = [...this.files.values()].filter((held) => !held.awake).sort((a, b) => a.seen - b.seen).slice(0, over);
    for (const held of oldest) {
      this.drop(held);
      this.log("external.forgotten", { grant: held.id, kind: held.kind });
    }
    this.forgot(oldest.map((held) => held.id));
  }

  /** Forgets `held`, and a wake still judging it, whose late answer finds the file gone. */
  private drop(held: Remembered): void {
    this.files.delete(held.id);
    this.waking.delete(held.id);
  }

  /** The lowest page session slot neither held nor still being cleared, or undefined when every one is. */
  private freeSlot(): number | undefined {
    const used = new Set([...this.files.values()].map((held) => held.awake?.slot));
    for (let slot = 0; slot < PAGE_SLOTS; slot += 1) if (!used.has(slot) && !this.clearing.has(slot)) return slot;
    return undefined;
  }

  /** The session an awake HTML file's page uses, or null when it is asleep or gone. */
  partition(id: string): string | null {
    const slot = this.files.get(id)?.awake?.slot;
    return slot === undefined || slot === null ? null : externalPartition(slot);
  }

  /** Says a let-go slot's storage is cleared, so another page may use it. */
  slotCleared(slot: number): void {
    this.clearing.delete(slot);
  }

  /** The file `id` names, awake or asleep, or undefined once it is forgotten. */
  get(id: string): Readonly<Remembered> | undefined {
    return this.files.get(id);
  }

  /** Every file remembered now, awake or asleep, as the core is told when the window attaches. */
  live(): string[] {
    return [...this.files.keys()];
  }

  /**
   * Forgets every file `named` does not hold, but for one handed out in the
   * last `UNNAMED_GRANT_GRACE_MS` that no sync has named since, and counts
   * the ones `shown` draws as seen now, so none of them is put to sleep. A
   * forgotten page's slot waits for `slotCleared`.
   */
  keep(named: ReadonlySet<string>, shown: ReadonlySet<string> = new Set()): void {
    const now = this.now();
    this.shown = shown;
    const gone: LetGo[] = [];
    for (const held of [...this.files.values()]) {
      if (shown.has(held.id)) held.seen = now;
      if (named.has(held.id)) {
        held.named = true;
        held.known = true;
        continue;
      }
      if (!held.named && now - held.at < UNNAMED_GRANT_GRACE_MS) continue;
      this.drop(held);
      const slot = held.awake?.slot ?? null;
      if (slot !== null) this.clearing.add(slot);
      this.log("external.released", { grant: held.id, kind: held.kind });
      gone.push({ id: held.id, slot, asleep: false });
    }
    if (gone.length > 0) this.letGoListener(gone);
    if (gone.length > 0 || shown.size > 0) this.remember();
  }

  /** The page address an awake HTML file loads. */
  pageUrl(id: string): string | null {
    const held = this.files.get(id);
    return held?.awake ? pathToFileURL(held.real).href : null;
  }

  /**
   * Whether `file` is inside the folder of awake file `id`, links resolved, so
   * a link out of the folder carries nothing out; false while it is asleep.
   */
  inside(id: string, file: string): boolean {
    const held = this.files.get(id);
    return held?.awake ? within(held, file) !== null : false;
  }

  /**
   * The file's bytes, read now so a second open shows what is on the disk
   * (B10), for its tab in this window, which wakes it as showing does. The
   * path must still be its own physical spelling, so a link swapped in
   * since the open is not followed elsewhere.
   */
  async read(id: string): Promise<ExternalRead> {
    const woken = await this.awakeHeld(id);
    if ("failure" in woken) return woken;
    const { held, awake } = woken;
    const read = await this.readFile(held, held.real, (stat) => {
      if (held.kind === "text" && stat.size > MAX_EXTERNAL_TEXT_BYTES) return { preview_only: true };
      if (stat.size > MAX_EXTERNAL_BYTES) return { failure: "too_large" };
      return stat.size;
    });
    if (!this.stillAwake(held, awake)) return { failure: "grant_gone" };
    return "total" in read ? { bytes: read.bytes } : read;
  }

  /**
   * The first `limit` bytes of the file, or with `file` (a relative name with
   * `/` between its parts) of a file in its folder that its page names, and
   * the file's whole size: a read hided asks for another computer's screen or a
   * phone when macOS keeps the file from hided itself, made now each time, so
   * nothing is copied or kept (`hided/src/outside_files.rs`). It wakes the file as showing its
   * tab here does. A folder file is only an HTML file's, reached by the rule
   * its desktop page's files are (`within`, links resolved); the file itself
   * must still be its own physical spelling, so one swapped for a link is
   * refused, and what was read must still be what its viewer shows
   * (`changed`).
   *
   * The host is not sandboxed on macOS (no app-sandbox entitlement, so no
   * security-scoped bookmark), and reading a remembered path needs nothing
   * more there than on Windows or Linux. A file forgotten, or one this host
   * never had, reads nothing (`grant_gone`).
   */
  async readPart(id: string, file: string | null, limit: number): Promise<{ bytes: Uint8Array; total: number } | { failure: string }> {
    const woken = await this.awakeHeld(id);
    if ("failure" in woken) return woken;
    const { held, awake } = woken;
    let target = held.real;
    if (file !== null) {
      const parts = file.split("/");
      if (held.kind !== "html" || parts.some((part) => part === "" || /[\\\0]/u.test(part))) return { failure: "outside_folder" };
      const reached = within(held, path.join(held.folder, ...parts));
      if (reached === null) return { failure: "outside_folder" };
      target = reached;
    }
    const read = await this.readFile(held, target, (stat) => Math.min(stat.size, Math.max(limit, HEAD_BYTES)));
    if (!this.stillAwake(held, awake)) return { failure: "grant_gone" };
    if (!("total" in read)) return "failure" in read ? read : { failure: "read_failed" };
    // An awake file may have turned into something its viewer does not show since it woke: what is judged is what was read.
    if (file === null) {
      const route = contentRoute(extension(held.real), read.bytes.subarray(0, HEAD_BYTES), read.total, held.kind !== "html");
      if (route.action !== "grant" || route.kind !== held.kind) {
        this.log("external.read_failed", { grant: held.id, kind: held.kind, reason: "changed" });
        return { failure: "changed" };
      }
    }
    return { bytes: read.bytes.subarray(0, limit), total: read.total };
  }

  /**
   * Whether `held` is still remembered and awake by the same waking as when
   * a read of it began, so a read that outlived the file's sleep or its tab
   * gives nothing of what it read.
   */
  private stillAwake(held: Remembered, awake: NonNullable<Remembered["awake"]>): boolean {
    if (this.files.get(held.id) === held && held.awake === awake) return true;
    this.log("external.read_dropped", { grant: held.id, kind: held.kind });
    return false;
  }

  /**
   * The awake file `id` names, woken if it slept, with the waking a read of
   * it holds to (`stillAwake`), or why there is nothing to read.
   */
  private async awakeHeld(id: string): Promise<{ held: Remembered; awake: NonNullable<Remembered["awake"]> } | { failure: string }> {
    const woken = await this.wake(id);
    if ("failure" in woken) return { failure: woken.failure === "gone" ? "grant_gone" : woken.failure };
    const held = this.files.get(id);
    return held?.awake ? { held, awake: held.awake } : { failure: "grant_gone" };
  }

  /**
   * Reads the file at `real`, still its own physical spelling, as many bytes
   * as `wanted` says for its size, or the answer `wanted` gives instead.
   */
  private async readFile(
    held: Remembered,
    real: string,
    wanted: (stat: { size: number }) => number | ExternalRead,
  ): Promise<{ bytes: Uint8Array; total: number } | ExternalRead> {
    const fail = (reason: string): ExternalRead => {
      this.log("external.read_failed", { grant: held.id, kind: held.kind, reason });
      return { failure: reason };
    };
    try {
      if ((await fs.realpath(real)) !== real) return fail("not_physical");
    } catch (error) {
      return fail(errorCode(error));
    }
    let handle;
    try {
      handle = await fs.open(real, constants.O_RDONLY | (constants.O_NOFOLLOW ?? 0));
    } catch (error) {
      return fail(errorCode(error));
    }
    try {
      const stat = await handle.stat();
      if (!stat.isFile()) return fail("not_a_file");
      const length = wanted(stat);
      if (typeof length !== "number") return "failure" in length ? fail(length.failure) : length;
      const bytes = new Uint8Array(length);
      let filled = 0;
      while (filled < bytes.length) {
        const { bytesRead } = await handle.read(bytes, filled, bytes.length - filled, filled);
        if (bytesRead === 0) break;
        filled += bytesRead;
      }
      return { bytes: bytes.subarray(0, filled), total: stat.size };
    } catch (error) {
      return fail(errorCode(error));
    } finally {
      await handle.close();
    }
  }

  /**
   * The files remembered at the last run, every one asleep until shown, the
   * newest kept past the cap; a store this app cannot read is logged and the
   * window starts with none, so the core closes their tabs as it attaches.
   */
  private load(): void {
    const stored = this.store.read();
    if (stored === null) return;
    const parsed = parseRemembered(stored);
    if (parsed === null) {
      this.log("external.remembered_unreadable", {});
      return;
    }
    const files = parsed.files.sort((a, b) => b.seen - a.seen).slice(0, MAX_REMEMBERED_FILES);
    this.rememberAsleep(files, null);
    this.log("external.remembered", { files: this.files.size, skipped: parsed.skipped + parsed.files.length - files.length });
  }

  /**
   * Remembers `files` asleep: handed out at `at`, or with none not handed out
   * now, so the first sync that names the core's tabs forgets one no tab
   * stands on.
   */
  private rememberAsleep(files: readonly StoredFile[], at: number | null): void {
    for (const { id, kind, path: real, seen } of files) {
      this.files.set(id, { id, name: path.basename(real), kind, real, folder: path.dirname(real), seen, named: at === null, known: true, at: at ?? 0, awake: null });
    }
  }

  /** Writes the remembered files once the changes of the next moment are in. */
  private remember(): void {
    if (this.writing !== null) return;
    this.writing = setTimeout(() => this.flush(), REMEMBER_DELAY_MS);
    this.writing.unref?.();
  }

  /** Writes the remembered files now: on quit, and when a change's moment is over. */
  flush(): void {
    if (this.writing === null) return;
    clearTimeout(this.writing);
    this.writing = null;
    const files = [...this.files.values()].map(({ id, kind, real, seen }) => ({ id, kind, path: real, seen }));
    try {
      this.store.write({ version: STORE_VERSION, files });
    } catch (error) {
      // The tabs then do not outlive a restart; nothing the operator can do here.
      this.log("external.remember_failed", { reason: errorCode(error) });
    }
  }
}

/**
 * Why an asleep file cannot be shown now, judged as its first open was, or
 * null when it opens in the same viewer: one gone (its folder included) is
 * missing; a link at its path, or a file its viewer no longer shows (a
 * folder, a program, past the viewers' size, another kind), has changed.
 */
async function judgeAgain(held: Remembered): Promise<WakeFailure | null> {
  let real: string;
  try {
    real = await fs.realpath(held.real);
  } catch (error) {
    const code = errorCode(error);
    return code === "ENOENT" || code === "ENOTDIR" ? "missing" : "unreadable";
  }
  if (real !== held.real) return "changed";
  try {
    await fs.access(real, constants.R_OK);
  } catch {
    return "unreadable";
  }
  const route = await externalRoute(real, held.kind !== "html");
  return route.action === "grant" && route.kind === held.kind ? null : "changed";
}

/**
 * `file` with its links resolved when that is inside the folder of `held`,
 * else null: the one rule for which of a grant's folder files a page may
 * read, on the desktop and on a phone. A file that is not there keeps its
 * own spelling, so its read answers that it is missing.
 */
function within(held: Remembered, file: string): string | null {
  let real = file;
  try {
    real = realpathSync.native(file);
  } catch {
    // Not there: answered as missing inside the folder it names.
  }
  const relative = path.relative(held.folder, real);
  return relative !== ".." && !relative.startsWith(`..${path.sep}`) && !path.isAbsolute(relative) ? real : null;
}

/** An awake HTML file's page session: in memory, never two awake files' at once (PRD outside-path-in-hide B4). */
export function externalPartition(slot: number): string {
  return `hide-browser-external-${slot}`;
}

/** The platform's reason code alone: a message can carry the path. */
export function errorCode(error: unknown): string {
  const code = (error as NodeJS.ErrnoException | null)?.code;
  return typeof code === "string" && /^[A-Z][A-Z0-9_]{0,31}$/u.test(code) ? code : "read_failed";
}

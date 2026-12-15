// The screen reader Ask with a hotkey runs: the agent-desktop CLI
// (vercel-labs/agent-desktop, pinned in contracts/agent-desktop.json),
// started by this app, so on macOS it reads with the app's own Accessibility
// permission. It is never run from an agent pane, whose program macOS would
// hold responsible instead.
//
// Every call is one short child through `spawn.ts`, one at a time, each with
// a deadline of its own and agent-desktop's own deadline under it; the
// answer is agent-desktop's one JSON envelope, `{ok, data}` or `{ok, error}`.
// agent-desktop keeps the refs of each snapshot (with the names and values it
// read) in a state folder, `~/.agent-desktop` unless `AGENT_DESKTOP_HOME`
// names another; the app gives it a folder of its own under the profile and
// empties it when a pick ends, so nothing read stays behind or is shared with
// another program's use of agent-desktop.

import fs from "node:fs";
import path from "node:path";
import type { ChildResult } from "../spawn";
import { Cancelled, NotStarted, SerialChild } from "./serial";
import { BuiltPages, readWindowTree, treeArgs } from "./windowTree";

/** agent-desktop's rectangle, in points on macOS and physical pixels on Windows. */
export type AdRect = { x: number; y: number; width: number; height: number };

/** One entry of `list-windows`, front to back (CoreGraphics' order on macOS, `EnumWindows`' on Windows). */
export type AdWindow = {
  id: string;
  title: string;
  app_name: string;
  pid: number;
  bounds?: AdRect;
  is_focused: boolean;
  minimized?: boolean;
  visible?: boolean;
};

/** One node of a snapshot's tree (agent-desktop `AccessibilityNode`). */
export type AdNode = {
  ref_id?: string;
  role: string;
  /** What a role alone does not say, such as `heading` on Windows, where a web heading is `statictext`. */
  subrole?: string;
  name?: string;
  value?: string;
  description?: string;
  states?: string[];
  available_actions?: string[];
  bounds?: AdRect;
  children_count?: number;
  subtree_truncated?: boolean;
  children?: AdNode[];
};

export type AdSnapshot = { app: string; snapshot_id: string; complete: boolean; tree: AdNode };

/** Why a read gave nothing: macOS has not let the app read (`permission`), or the reader failed (`read`). */
export class AgentDesktopError extends Error {
  constructor(readonly reason: "permission" | "read", readonly code: string) {
    super(`agent-desktop ${reason}: ${code}`);
  }
}

/** agent-desktop's own deadlines, under the child's. */
const LIST_DEADLINE_MS = 4_000;
const SNAPSHOT_DEADLINE_MS = 4_000;
const ACTION_DEADLINE_MS = 4_000;

/** An act child's own deadline: what the act has left, never past the verb's own cap, never below a quarter second. */
const within = (ms: number, cap: number): number => Math.max(250, Math.min(Math.floor(ms), cap));
/** The child's deadline: agent-desktop's plus its start. */
const CHILD_SLACK_MS = 2_000;
/** A long web page's tree measured 289 KB; a window's read is refused past this rather than cut into broken JSON. */
const OUTPUT_CAP_BYTES = 8 * 1024 * 1024;
/** Reads waiting behind the one in flight: a pick lists the windows and reads each pickable one at most once, the front one at the press and others on first hover (`ask/askHost.ts`, 16 at most), and an act runs its children one at a time behind them (`act/actHost.ts`). */
const MAX_WAITING = 24;

/** The packaged file name of each system's reader; Linux has none this round. */
export function agentDesktopFile(platform: NodeJS.Platform): string | null {
  if (platform === "darwin" || platform === "win32") return platform === "win32" ? "agent-desktop.exe" : "agent-desktop";
  return null;
}

/**
 * Where the reader is: the override, the packaged app's resources folder,
 * or, run unpackaged, the pinned copy `desktop/scripts/agent-desktop.mjs`
 * fetched for this system. Null where none exists, which turns the hotkey off.
 */
export function locateAgentDesktop(options: { override: string | null; packaged: boolean; resourcesPath: string; desktopDir: string; platform: NodeJS.Platform; arch: string; exists: (file: string) => boolean }): string | null {
  if (options.override) return options.exists(options.override) ? options.override : null;
  const file = agentDesktopFile(options.platform);
  if (!file) return null;
  const candidate = options.packaged ? path.join(options.resourcesPath, file) : path.join(options.desktopDir, "vendor", "agent-desktop", `${options.platform}-${options.arch}`, file);
  return options.exists(candidate) ? candidate : null;
}

/** The `data` of a successful envelope, or the error the envelope or the child gives. */
export function readEnvelope(result: ChildResult): unknown {
  if (result.spawnError) throw new AgentDesktopError("read", "spawn_failed");
  if (result.timedOut) throw new AgentDesktopError("read", "timed_out");
  // Past the cap the answer is its first bytes, never one to parse.
  if (result.truncated) throw new AgentDesktopError("read", "too_large");
  let envelope: unknown;
  try {
    envelope = JSON.parse(result.stdout);
  } catch {
    throw new AgentDesktopError("read", "not_json");
  }
  if (typeof envelope !== "object" || envelope === null) throw new AgentDesktopError("read", "not_json");
  const { ok, data, error } = envelope as { ok?: unknown; data?: unknown; error?: { code?: unknown } };
  if (ok === true) return data;
  const code = typeof error?.code === "string" ? error.code : "unknown";
  throw new AgentDesktopError(code === "PERM_DENIED" ? "permission" : "read", code);
}

const isRect = (value: unknown): value is AdRect => typeof value === "object" && value !== null && ["x", "y", "width", "height"].every((key) => typeof (value as Record<string, unknown>)[key] === "number");

export function parseWindows(data: unknown): AdWindow[] {
  const list = Array.isArray(data) ? data : (data as { windows?: unknown } | null)?.windows;
  if (!Array.isArray(list)) throw new AgentDesktopError("read", "windows_shape");
  return list.filter((entry): entry is AdWindow => typeof entry === "object" && entry !== null && typeof entry.id === "string" && entry.id !== "" && typeof entry.app_name === "string" && typeof entry.pid === "number" && (entry.bounds === undefined || isRect(entry.bounds)));
}

export function parseSnapshot(data: unknown): AdSnapshot {
  const value = data as Partial<AdSnapshot> | null;
  if (!value || typeof value.tree !== "object" || value.tree === null || typeof value.tree.role !== "string") throw new AgentDesktopError("read", "snapshot_shape");
  return { app: typeof value.app === "string" ? value.app : "", snapshot_id: typeof value.snapshot_id === "string" ? value.snapshot_id : "", complete: value.complete === true, tree: dialogsIn(value.tree, false) };
}

/** Windows reads a page's dialog as a window of its own inside the page: called a dialog, as macOS reads it, so one rule tells it on both. */
const dialogsIn = (node: AdNode, inPage: boolean): AdNode => {
  const inside = inPage || node.role === "document" || node.role === "webarea";
  return { ...node, ...(inPage && node.role === "window" ? { role: "dialog" } : {}), ...(node.children ? { children: node.children.map((child) => dialogsIn(child, inside)) } : {}) };
};

/** What of the app's environment the reader gets: where programs and the account's folders are, and the language; nothing of Hide's own or of another tool's. */
const READER_KEYS = ["PATH", "HOME", "USERPROFILE", "SystemRoot", "TMPDIR", "TEMP", "TMP", "LANG", "LC_ALL", "APPDATA", "LOCALAPPDATA"];

export function readerEnvironment(inherited: Record<string, string | undefined>): Record<string, string> {
  return Object.fromEntries(READER_KEYS.flatMap((key) => (inherited[key] ? [[key, inherited[key]!]] : [])));
}

/**
 * Where the reader's state goes: one folder per pick beside the app's
 * profile files, `<profile>/agent-desktop-<n>`. The reader makes each itself:
 * it refuses a state folder whose access list lets in anyone but the account
 * (on Windows a folder the app made inherits its parent's, which may), and the
 * one it makes is private.
 */
export function readerHome(userData: string): string {
  return path.join(userData, "agent-desktop");
}

/** Waits before trying again to remove a pick's folder a file is still held in (Windows), about 3 s in all. */
const REMOVE_RETRY_MS = [250, 750, 2000];
/** Tries at quit, `STOP_RETRY_MS` apart, inside the quit's own bound (`askHost.ts`). */
const STOP_TRIES = 3;
const STOP_RETRY_MS = 200;

export type ReaderOptions = {
  /** A pick's folder could not be removed: the error's code and where, never the path, whose folder name is the user's. */
  cleanupFailed: (fields: { code: string; tries: number; at: "pick" | "stop" }) => void;
  /** Removes one folder; tests hold one. */
  removeFolder?: (folder: string) => void;
};

const removeFolderNow = (folder: string): void => fs.rmSync(folder, { recursive: true, force: true });
const errorCode = (error: unknown): string => (error instanceof Error && typeof (error as NodeJS.ErrnoException).code === "string" ? (error as NodeJS.ErrnoException).code! : "unknown");

export class AgentDesktop {
  private readonly child = new SerialChild(OUTPUT_CAP_BYTES, MAX_WAITING);
  private readonly built = new BuiltPages();
  private stopped = false;
  private readonly file: string;
  private readonly env: () => Record<string, string | undefined>;
  private readonly home: string;
  private readonly cleanupFailed: ReaderOptions["cleanupFailed"];
  private readonly removeFolder: (folder: string) => void;
  /** Every folder a child of this run was given and that is not removed yet, with its retry timer while one waits. */
  private readonly owned = new Map<string, ReturnType<typeof setTimeout> | null>();
  /** Owned folders whose removal failed for good this run: left for the quit or the next start. */
  private readonly stuck = new Set<string>();

  /**
   * `home` names the reader's state folders (`readerHome`); what a run that
   * ended without its cleanup (a crash, a kill, a file still held at quit)
   * left of them is removed now.
   */
  constructor(file: string, env: () => Record<string, string | undefined>, home: string, options: ReaderOptions) {
    this.file = file;
    this.env = env;
    this.home = home;
    this.cleanupFailed = options.cleanupFailed;
    this.removeFolder = options.removeFolder ?? removeFolderNow;
    this.sweep();
  }

  /** Every window on the screen (macOS: not in stacking order, `stack.ts`). */
  async listWindows(): Promise<AdWindow[]> {
    return parseWindows(await this.run(["list-windows", "--timeout-ms", String(LIST_DEADLINE_MS)], LIST_DEADLINE_MS));
  }

  /** One window's tree with bounds, as deep as the bundle reads (`treeArgs`). */
  async snapshot(windowId: string): Promise<AdSnapshot> {
    return readWindowTree(windowId, async (more, ms) => {
      const t = within(ms, SNAPSHOT_DEADLINE_MS);
      return parseSnapshot(await this.run([...treeArgs(windowId), ...more, "--timeout-ms", String(t)], t));
    }, SNAPSHOT_DEADLINE_MS, this.built);
  }

  /** State folder path for one act read session (`<home>-act-<seq>`), owned and cleaned on release or quit. */
  actFolder(seq: number): string {
    return `${this.home}-act-${seq}`;
  }

  /** Act state folders whose removal failed and that still stand (each logged once through `cleanupFailed`). */
  actFoldersHeld(): number {
    let held = 0;
    for (const folder of this.stuck) if (/-act-\d+$/.test(folder)) held += 1;
    return held;
  }

  /** Releases an earlier act read's state folder once the runner is idle. */
  releaseActFolder(folder: string): void {
    void this.child.idle().then(() => this.remove(folder, 0));
  }

  /** Window list for an act call (not cancelled by a hotkey pick ending), within `ms` (at most `LIST_DEADLINE_MS`). */
  async actListWindows(homeDir: string, ms = LIST_DEADLINE_MS): Promise<AdWindow[]> {
    const t = within(ms, LIST_DEADLINE_MS);
    return parseWindows(await this.runAct(["list-windows", "--timeout-ms", String(t)], t, homeDir));
  }

  /** Window snapshot for an act call, storing its refs in `homeDir` for follow-up actions. */
  async actSnapshot(windowId: string, homeDir: string, ms = SNAPSHOT_DEADLINE_MS): Promise<AdSnapshot> {
    return readWindowTree(windowId, async (more, left) => {
      const t = within(left, SNAPSHOT_DEADLINE_MS);
      return parseSnapshot(await this.runAct([...treeArgs(windowId), ...more, "--timeout-ms", String(t)], t, homeDir));
    }, within(ms, SNAPSHOT_DEADLINE_MS), this.built);
  }

  /** Headless accessibility set-value on a ref from `homeDir`'s latest snapshot. */
  async actSetValue(ref: string, value: string, homeDir: string, ms = ACTION_DEADLINE_MS): Promise<unknown> {
    return this.runAction(["set-value"], [ref, value], homeDir, ms);
  }

  /** Headless accessibility clear on a ref from `homeDir`'s latest snapshot. */
  async actClear(ref: string, homeDir: string, ms = ACTION_DEADLINE_MS): Promise<unknown> {
    return this.runAction(["clear"], [ref], homeDir, ms);
  }

  /** Gives a ref from `homeDir`'s latest snapshot its window's keyboard focus, without raising the window. */
  async actFocus(ref: string, homeDir: string, ms = ACTION_DEADLINE_MS): Promise<unknown> {
    return this.runAction(["focus"], [ref], homeDir, ms);
  }

  /** Headless accessibility click/press on a ref from `homeDir`'s latest snapshot. */
  async actClick(ref: string, homeDir: string, ms = ACTION_DEADLINE_MS): Promise<unknown> {
    return this.runAction(["click"], [ref], homeDir, ms);
  }

  /** Headless scroll-into-view on a ref from `homeDir`'s latest snapshot. */
  async actScrollTo(ref: string, homeDir: string, ms = ACTION_DEADLINE_MS): Promise<unknown> {
    return this.runAction(["scroll-to"], [ref], homeDir, ms);
  }

  /** Headless directional scroll on a container ref from `homeDir`'s latest snapshot. */
  async actScroll(ref: string, direction: "up" | "down" | "left" | "right", amount: number, homeDir: string, ms = ACTION_DEADLINE_MS): Promise<unknown> {
    return this.runAction(["scroll", "--direction", direction, "--amount", String(amount)], [ref], homeDir, ms);
  }

  /** Headless text typing into a ref from `homeDir`'s latest snapshot. */
  async actType(ref: string, text: string, homeDir: string, ms = ACTION_DEADLINE_MS): Promise<unknown> {
    return this.runAction(["type"], [ref, text], homeDir, ms);
  }

  /**
   * Headless key combo press (`escape`, `cmd+n`, ...) targeting a window or
   * app without focusing it. agent-desktop 1.4.1's `press` takes no
   * `--timeout-ms` (its `PressArgs` has none, and it refuses the flag), so
   * the child's own deadline alone bounds it.
   */
  async actPress(key: string, homeDir: string, options?: { windowId?: string; app?: string }, ms = ACTION_DEADLINE_MS): Promise<unknown> {
    const target = options?.windowId ? ["--window-id", options.windowId] : options?.app ? ["--app", options.app] : [];
    const t = within(ms, ACTION_DEADLINE_MS);
    return this.runAct(["press", ...target, "--", key], t, homeDir);
  }

  /** What one box on a ref from `homeDir`'s latest snapshot says it holds now; null when it says nothing. A snapshot leaves an empty value out, and this tells it from one never given. */
  async actValue(ref: string, homeDir: string, ms = ACTION_DEADLINE_MS): Promise<string | null> {
    const data = await this.runAction(["get", "--property", "value"], [ref], homeDir, ms);
    const value = (data as { value?: unknown } | null)?.value;
    return typeof value === "string" ? value : null;
  }

  /**
   * Runs `job` as one turn of the reader's line (`SerialChild.hold`): every
   * command it gives through `run` (agent-desktop's arguments, refs from
   * `homeDir`'s latest snapshot) runs before any read queued meanwhile, so
   * a write is checked and made with nothing between. Bounded by `ms` as a
   * whole.
   */
  async actUnit<T>(homeDir: string, ms: number, job: (run: (args: readonly string[]) => Promise<unknown>) => Promise<T>): Promise<T> {
    const until = Date.now() + ms + CHILD_SLACK_MS;
    const env = () => {
      if (!this.owned.has(homeDir)) this.owned.set(homeDir, null);
      return { ...this.env(), AGENT_DESKTOP_HOME: homeDir };
    };
    try {
      return await this.child.hold((run) => job(async (args) => readEnvelope(await run(this.file, args, ACTION_DEADLINE_MS + CHILD_SLACK_MS, env))), until);
    } catch (error) {
      if (error instanceof Cancelled) throw new AgentDesktopError("read", "stopped");
      if (error instanceof NotStarted) throw new AgentDesktopError("read", "not_started");
      throw error;
    }
  }

  /** One act verb with its options, then `--` and its words, bounded by `ms` (at most `ACTION_DEADLINE_MS`). */
  private runAction(verb: readonly string[], words: readonly string[], homeDir: string, ms: number): Promise<unknown> {
    const t = within(ms, ACTION_DEADLINE_MS);
    return this.runAct([...verb, "--timeout-ms", String(t), "--", ...words], t, homeDir);
  }

  /**
   * A pick ended: the read in flight is ended, every queued one refused, and
   * the pick's state folder removed once its last child has exited, so the
   * child cannot write into it after it went.
   */
  cancel(): void {
    const folder = this.folder(this.child.generation);
    this.child.cancel();
    void this.child.idle().then(() => this.remove(folder, 0));
  }

  /**
   * On quit or when the switch goes off: as `cancel`, no read starts after
   * it, and once every child has exited the folders of every pick of this run
   * go, a held one tried again shortly. It answers when they are gone, and
   * refuses, logged, when one stays; the next start removes it.
   */
  async stop(): Promise<void> {
    this.stopped = true;
    await this.child.stop();
    for (const timer of this.owned.values()) if (timer) clearTimeout(timer);
    const folders = new Set(this.owned.keys());
    this.owned.clear();
    this.stuck.clear();
    // Nothing left (no pick ran, or every pick's folder went with it) is a clean stop, with nothing to try.
    let failure: unknown = null;
    for (let tries = 1; folders.size > 0; tries += 1) {
      if (tries > 1) await new Promise((resolve) => setTimeout(resolve, STOP_RETRY_MS));
      for (const folder of [...folders]) {
        try {
          this.removeFolder(folder);
          folders.delete(folder);
        } catch (error) {
          failure = error;
        }
      }
      if (folders.size > 0 && tries === STOP_TRIES) {
        this.cleanupFailed({ code: errorCode(failure), tries, at: "stop" });
        throw new Error("reader_state_left");
      }
    }
  }

  private folder(generation: number): string {
    return `${this.home}-${generation}`;
  }

  /** Every state folder a run of the app left, the folder of older versions (`home` itself) too. */
  private sweep(): void {
    const parent = path.dirname(this.home);
    const name = path.basename(this.home);
    let entries: string[];
    try {
      entries = fs.readdirSync(parent);
    } catch {
      return;
    }
    for (const entry of entries) {
      const suffix = entry.startsWith(`${name}-`) ? entry.slice(name.length + 1) : null;
      const owned = entry === name || (suffix !== null && (/^\d+$/.test(suffix) || /^act-\d+$/.test(suffix)));
      if (!owned) continue;
      try {
        this.removeFolder(path.join(parent, entry));
      } catch (error) {
        this.cleanupFailed({ code: errorCode(error), tries: 1, at: "pick" });
      }
    }
  }

  /** Removes an ended pick's folder; one a file is still held in is tried again a few times, then logged and left for the quit or the next start. */
  private remove(folder: string, attempt: number): void {
    // A quit removes what is left itself, once its children have exited.
    if (this.stopped || !this.owned.has(folder)) return;
    try {
      this.removeFolder(folder);
      this.owned.delete(folder);
    } catch (error) {
      if (attempt >= REMOVE_RETRY_MS.length) {
        this.cleanupFailed({ code: errorCode(error), tries: attempt + 1, at: "pick" });
        this.owned.set(folder, null);
        this.stuck.add(folder);
        return;
      }
      const timer = setTimeout(() => this.remove(folder, attempt + 1), REMOVE_RETRY_MS[attempt]);
      timer.unref?.();
      this.owned.set(folder, timer);
    }
  }

  private async run(args: readonly string[], deadlineMs: number): Promise<unknown> {
    const folder = this.folder(this.child.generation);
    let result: ChildResult;
    try {
      // The reader makes the folder itself, private (`readerHome`).
      result = await this.child.run(this.file, args, deadlineMs + CHILD_SLACK_MS, () => {
        if (!this.owned.has(folder)) this.owned.set(folder, null);
        return { ...this.env(), AGENT_DESKTOP_HOME: folder };
      });
    } catch (error) {
      if (error instanceof Cancelled) throw new AgentDesktopError("read", this.stopped ? "stopped" : "cancelled");
      throw new AgentDesktopError("read", error instanceof Error ? error.message : String(error));
    }
    return readEnvelope(result);
  }

  /**
   * One act child, bounded from when it was asked for: the act's time left
   * is fixed now, so one that waits behind a pick's reads starts only with
   * what is left, and not at all once it ran out (`not_started`, nothing
   * done).
   */
  private async runAct(args: readonly string[], deadlineMs: number, homeDir: string): Promise<unknown> {
    const until = Date.now() + deadlineMs + CHILD_SLACK_MS;
    let result: ChildResult;
    try {
      result = await this.child.run(
        this.file,
        args,
        deadlineMs + CHILD_SLACK_MS,
        () => {
          if (!this.owned.has(homeDir)) this.owned.set(homeDir, null);
          return { ...this.env(), AGENT_DESKTOP_HOME: homeDir };
        },
        false,
        until,
      );
    } catch (error) {
      if (error instanceof Cancelled) throw new AgentDesktopError("read", "stopped");
      if (error instanceof NotStarted) throw new AgentDesktopError("read", "not_started");
      throw new AgentDesktopError("read", error instanceof Error ? error.message : String(error));
    }
    return readEnvelope(result);
  }
}

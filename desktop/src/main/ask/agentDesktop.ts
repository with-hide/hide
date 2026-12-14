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
import { ASK_LIMITS } from "../../../../web/src/hostAsk";
import { ChildRunner, type ChildResult } from "../spawn";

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
/** The child's deadline: agent-desktop's plus its start. */
const CHILD_SLACK_MS = 2_000;
/** A long web page's tree measured 289 KB; a window's read is refused past this rather than cut into broken JSON. */
const OUTPUT_CAP_BYTES = 8 * 1024 * 1024;
/** Reads waiting behind the one in flight; a press waits on two, so more means the reader is stuck. */
const MAX_WAITING = 4;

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
  return { app: typeof value.app === "string" ? value.app : "", snapshot_id: typeof value.snapshot_id === "string" ? value.snapshot_id : "", complete: value.complete === true, tree: value.tree };
}

/** What of the app's environment the reader gets: where programs and the account's folders are, and the language; nothing of Hide's own or of another tool's. */
const READER_KEYS = ["PATH", "HOME", "USERPROFILE", "SystemRoot", "TMPDIR", "TEMP", "TMP", "LANG", "LC_ALL", "APPDATA", "LOCALAPPDATA"];

export function readerEnvironment(inherited: Record<string, string | undefined>): Record<string, string> {
  return Object.fromEntries(READER_KEYS.flatMap((key) => (inherited[key] ? [[key, inherited[key]!]] : [])));
}

/** The reader's state folder under the app's profile. */
export function readerHome(userData: string): string {
  return path.join(userData, "agent-desktop");
}

export class AgentDesktop {
  private readonly runner = new ChildRunner(OUTPUT_CAP_BYTES);
  private queue: Promise<unknown> = Promise.resolve();
  private waiting = 0;
  /** Bumped by `cancel`: a read queued under an older one never starts. */
  private generation = 0;
  private stopped = false;

  /**
   * `home` is the folder the app gives agent-desktop's state, private to this
   * account; each pick gets a folder of its own inside it, so removing one
   * pick's never touches the next. What a run that ended without its cleanup
   * (a crash, a kill) left there is removed now.
   */
  constructor(private readonly file: string, private readonly env: () => Record<string, string | undefined>, private readonly home: string) {
    this.remove(home);
  }

  /** This pick's state folder. */
  private get folder(): string {
    return path.join(this.home, String(this.generation));
  }

  /** Every window on the screen (macOS: not in stacking order, `stack.ts`). */
  async listWindows(): Promise<AdWindow[]> {
    return parseWindows(await this.run(["list-windows", "--timeout-ms", String(LIST_DEADLINE_MS)], LIST_DEADLINE_MS));
  }

  /** One window's tree with bounds, as deep as the bundle reads (`ASK_LIMITS.depth`). */
  async snapshot(windowId: string): Promise<AdSnapshot> {
    return parseSnapshot(await this.run(["snapshot", "--window-id", windowId, "--include-bounds", "--max-depth", String(ASK_LIMITS.depth), "--timeout-ms", String(SNAPSHOT_DEADLINE_MS)], SNAPSHOT_DEADLINE_MS));
  }

  /**
   * A pick ended: the read in flight is ended, every queued one refused, and
   * the pick's state folder removed once its last child has exited, so the
   * child cannot write into it after it went.
   */
  cancel(): void {
    const folder = this.folder;
    this.generation += 1;
    this.runner.stop();
    void this.queue.then(() => this.remove(folder));
  }

  /** On quit or when the switch goes off: as `cancel`, and no read starts after it. */
  stop(): void {
    this.stopped = true;
    this.cancel();
  }

  private remove(folder: string): void {
    try {
      fs.rmSync(folder, { recursive: true, force: true });
    } catch {
      // A file Windows still holds is removed at the next start, which clears the whole folder.
    }
  }

  private run(args: readonly string[], deadlineMs: number): Promise<unknown> {
    if (this.stopped) return Promise.reject(new AgentDesktopError("read", "stopped"));
    if (this.waiting >= MAX_WAITING) return Promise.reject(new AgentDesktopError("read", "busy"));
    this.waiting += 1;
    const generation = this.generation;
    const turn = this.queue.then(async () => {
      this.waiting -= 1;
      if (generation !== this.generation || this.stopped) throw new AgentDesktopError("read", "cancelled");
      fs.mkdirSync(this.home, { recursive: true, mode: 0o700 });
      fs.mkdirSync(this.folder, { recursive: true, mode: 0o700 });
      return readEnvelope(await this.runner.run(this.file, args, deadlineMs + CHILD_SLACK_MS, { ...this.env(), AGENT_DESKTOP_HOME: this.folder }));
    });
    // The next read waits for this one to end, whatever its outcome.
    this.queue = turn.catch(() => undefined);
    return turn;
  }
}

// The screen reader Ask with a hotkey runs: the agent-desktop CLI
// (vercel-labs/agent-desktop, pinned in contracts/agent-desktop.json),
// started by this app, so on macOS it reads with the app's own Accessibility
// permission. It is never run from an agent pane, whose program macOS would
// hold responsible instead.
//
// Every call is one short child through `spawn.ts`, one at a time, each with
// a deadline of its own and agent-desktop's own deadline under it; the
// answer is agent-desktop's one JSON envelope, `{ok, data}` or `{ok, error}`.

import path from "node:path";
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

/** Deepest level read; Slack's composer sits 24 to 26 levels down, and reading deeper costs no more time. */
export const SNAPSHOT_DEPTH = 60;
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
  let envelope: unknown;
  try {
    envelope = JSON.parse(result.stdout);
  } catch {
    throw new AgentDesktopError("read", result.stdout.length >= OUTPUT_CAP_BYTES ? "too_large" : "not_json");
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

export class AgentDesktop {
  private readonly runner = new ChildRunner(OUTPUT_CAP_BYTES);
  private queue: Promise<unknown> = Promise.resolve();
  private waiting = 0;

  constructor(private readonly file: string, private readonly env: () => Record<string, string | undefined>) {}

  /** Every window on the screen, front to back. */
  async listWindows(): Promise<AdWindow[]> {
    return parseWindows(await this.run(["list-windows", "--timeout-ms", String(LIST_DEADLINE_MS)], LIST_DEADLINE_MS));
  }

  /** One window's tree with bounds, as deep as `SNAPSHOT_DEPTH`. */
  async snapshot(windowId: string): Promise<AdSnapshot> {
    return parseSnapshot(await this.run(["snapshot", "--window-id", windowId, "--include-bounds", "--max-depth", String(SNAPSHOT_DEPTH), "--timeout-ms", String(SNAPSHOT_DEADLINE_MS)], SNAPSHOT_DEADLINE_MS));
  }

  /** Ends the read in flight, on quit. */
  stop(): void {
    this.runner.stop();
  }

  private run(args: readonly string[], deadlineMs: number): Promise<unknown> {
    if (this.waiting >= MAX_WAITING) return Promise.reject(new AgentDesktopError("read", "busy"));
    this.waiting += 1;
    const turn = this.queue.then(async () => {
      this.waiting -= 1;
      return readEnvelope(await this.runner.run(this.file, args, deadlineMs + CHILD_SLACK_MS, this.env()));
    });
    // The next read waits for this one to end, whatever its outcome.
    this.queue = turn.catch(() => undefined);
    return turn;
  }
}


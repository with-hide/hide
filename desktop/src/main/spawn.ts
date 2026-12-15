// The one way this host starts a child process (process practice 1).
//
// Every child is short-lived: a `hide` CLI verb, the login shell asked for
// its PATH, VS Code being found or handed a folder (`editor.ts`), or the
// screen reader Ask with a hotkey runs (`ask/agentDesktop.ts`). At most
// one runs at a time per runner, each has a hard timeout, and quitting the
// host kills the one in flight. Only the child's own pid is signalled:
// a daemon `hide connect` just started leads its own process group and is
// not the host's to end (desktop PRD D-03).

import { spawn, type ChildProcess } from "node:child_process";

/** The file name an executable has on this system: `name.exe` on Windows, `name` elsewhere. */
export function executableFile(name: string): string {
  return process.platform === "win32" ? `${name}.exe` : name;
}

/** Children in flight at once; a second request while one runs is refused. */
export const MAX_CHILDREN = 1;
/** Bytes kept from each stream; a verb answers one JSON line. */
export const MAX_OUTPUT_BYTES = 256 * 1024;

export type ChildResult = {
  code: number | null;
  signal: NodeJS.Signals | null;
  stdout: string;
  stderr: string;
  timedOut: boolean;
  /** A stream passed the runner's byte cap: what is kept is its first bytes, which may end inside a character or a JSON value. */
  truncated: boolean;
  /** The spawn itself failed (ENOENT, EACCES); the child never ran. A later stream error is not this. */
  spawnError: string | null;
};

export class ChildRunner {
  private current: ChildProcess | null = null;

  /** Bytes kept from each stream; a reader of a whole window's tree needs more than a verb's one line. */
  private readonly maxOutputBytes: number;

  // A plain field, not a parameter property: a test imports this file with Node's type stripping, which takes no TypeScript-only syntax.
  constructor(maxOutputBytes = MAX_OUTPUT_BYTES) {
    this.maxOutputBytes = maxOutputBytes;
  }

  get busy(): boolean {
    return this.current !== null;
  }

  /** `env` is the child's whole environment; without it the child inherits this process's. */
  run(file: string, args: readonly string[], timeoutMs: number, env?: Record<string, string | undefined>): Promise<ChildResult> {
    if (this.current) return Promise.reject(new Error(`over budget: ${MAX_CHILDREN} child already running`));
    return new Promise((resolve) => {
      // The packaged app has no console, so on Windows a console child (the
      // `hide` CLI) would get a terminal window of its own; it gets a console
      // without one. On Windows only the CLI runs here: VS Code, a window
      // program, starts through `startDetached`.
      const child = spawn(file, args, { stdio: ["ignore", "pipe", "pipe"], env, windowsHide: true });
      this.current = child;
      // Bytes are kept up to the cap and decoded once at the end, so a character split across two chunks stays whole.
      const out: Buffer[] = [];
      const err: Buffer[] = [];
      const kept = { out: 0, err: 0 };
      let truncated = false;
      let timedOut = false;
      let spawnError: string | null = null;
      const keep = (chunks: Buffer[], stream: "out" | "err", chunk: Buffer) => {
        const room = this.maxOutputBytes - kept[stream];
        if (chunk.length > room) truncated = true;
        if (room <= 0) return;
        const part = chunk.length > room ? chunk.subarray(0, room) : chunk;
        chunks.push(part);
        kept[stream] += part.length;
      };
      child.stdout?.on("data", (chunk: Buffer) => keep(out, "out", chunk));
      child.stderr?.on("data", (chunk: Buffer) => keep(err, "err", chunk));
      let settled = false;
      const settle = (code: number | null, signal: NodeJS.Signals | null) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        this.current = null;
        resolve({ code, signal, stdout: Buffer.concat(out).toString("utf8"), stderr: Buffer.concat(err).toString("utf8"), timedOut, truncated, spawnError });
      };
      const timer = setTimeout(() => {
        timedOut = true;
        child.kill("SIGKILL");
      }, timeoutMs);
      // A spawn that never started reports only `error`; one that ran ends in `close`.
      child.once("error", (error) => {
        if (child.pid !== undefined) return;
        spawnError = error.message;
        settle(null, null);
      });
      child.once("close", settle);
    });
  }

  /** Ends the child in flight, on quit. A child whose start failed has nothing to end. */
  stop(): void {
    if (this.current?.pid !== undefined) this.current.kill("SIGKILL");
  }
}

/**
 * The children this host starts and does not own: on Windows VS Code's
 * `Code.exe` handed a folder (`editor.ts`), the operator's editor window,
 * which the operator closes. It leads its own session and keeps no pipe to
 * this process.
 */
export function startDetached(file: string, args: readonly string[], env: Record<string, string | undefined>): Promise<{ pid: number } | { spawnError: string }> {
  return new Promise((resolve) => {
    const child = spawn(file, args, { detached: true, stdio: "ignore", env });
    child.once("error", (error) => resolve({ spawnError: error.message }));
    child.once("spawn", () => {
      child.unref();
      resolve({ pid: child.pid! });
    });
  });
}

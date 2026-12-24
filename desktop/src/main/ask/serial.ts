// One child at a time for one of Ask with a hotkey's helpers (agent-desktop,
// the macOS stack read, Windows' frame read), each behind the one before it,
// through `spawn.ts`. `cancel` ends the child in flight and refuses every
// one still waiting, a check made again once the one before it has exited;
// `stop` does the same for good and answers when the last child has exited.

import { AsyncLocalStorage } from "node:async_hooks";
import { ChildRunner, type ChildResult } from "../spawn";

/** A run whose time ran out while it waited behind others: it never started. */
export class NotStarted extends Error {
  constructor() {
    super("not_started");
  }
}

/** Less time left than this when a run's turn comes: it does not start. */
const MIN_START_MS = 250;

/** A run that a cancel or a stop refused before or while it ran. */
export class Cancelled extends Error {
  constructor() {
    super("cancelled");
  }
}

/** A run asked for from inside a held turn of the same line, which would wait for that turn forever: refused at once. */
export class HeldTurn extends Error {
  constructor() {
    super("held_turn");
  }
}

/** The line whose held turn the code running now is inside (`hold`). */
const holding = new AsyncLocalStorage<SerialChild>();

export class SerialChild {
  private readonly runner: ChildRunner;
  private queue: Promise<unknown> = Promise.resolve();
  private waiting = 0;
  private stopped = false;
  private runningCancellable = true;
  /** Bumped by `cancel`: a cancellable run queued under an older one never starts. */
  generation = 0;

  private readonly maxWaiting: number;

  // Plain fields, not parameter properties, so a check can import this file with Node's type stripping.
  constructor(maxOutputBytes?: number, maxWaiting = 4) {
    this.runner = new ChildRunner(maxOutputBytes);
    this.maxWaiting = maxWaiting;
  }

  /** Whether a child is running now. */
  get busy(): boolean {
    return this.runner.busy;
  }

  /**
   * The child's result, or `Cancelled` when a cancel (for cancellable runs) or
   * a stop came first; `busy` past the waiting cap. With `until` (an
   * epoch time), the child gets only what is left of it when its turn
   * comes, and one whose time ran out while it waited never starts
   * (`NotStarted`).
   */
  run(
    file: string,
    args: readonly string[],
    timeoutMs: number,
    env: () => Record<string, string | undefined>,
    cancellable = true,
    until?: number,
  ): Promise<ChildResult> {
    if (holding.getStore() === this) return Promise.reject(new HeldTurn());
    if (this.stopped) return Promise.reject(new Cancelled());
    if (this.waiting >= this.maxWaiting) return Promise.reject(new Error("busy"));
    this.waiting += 1;
    const generation = this.generation;
    const turn = this.queue.then(async () => {
      this.waiting -= 1;
      // Checked again here, once the run before this one has exited.
      if (this.stopped || (cancellable && generation !== this.generation)) throw new Cancelled();
      const left = until === undefined ? timeoutMs : until - Date.now();
      if (left < MIN_START_MS) throw new NotStarted();
      this.runningCancellable = cancellable;
      try {
        return await this.runner.run(file, args, Math.min(timeoutMs, left), env());
      } finally {
        this.runningCancellable = true;
      }
    });
    this.queue = turn.catch(() => undefined);
    return turn;
  }

  /**
   * Runs `job` as one turn of the line: every child it starts through the
   * `run` it is handed runs at once, one after the other, and no run queued
   * meanwhile starts before `job` ends, so a check and the step it allows
   * have nothing between them. Not cancellable; a stop ends it. With
   * `until`, as `run`. A `run` or `hold` of this line asked for from inside
   * `job` is refused at once (`HeldTurn`), since it would wait for `job`.
   */
  hold<T>(job: (run: (file: string, args: readonly string[], timeoutMs: number, env: () => Record<string, string | undefined>) => Promise<ChildResult>) => Promise<T>, until?: number): Promise<T> {
    if (holding.getStore() === this) return Promise.reject(new HeldTurn());
    if (this.stopped) return Promise.reject(new Cancelled());
    if (this.waiting >= this.maxWaiting) return Promise.reject(new Error("busy"));
    this.waiting += 1;
    const turn = this.queue.then(async () => {
      this.waiting -= 1;
      if (this.stopped) throw new Cancelled();
      if (until !== undefined && until - Date.now() < MIN_START_MS) throw new NotStarted();
      this.runningCancellable = false;
      try {
        return await holding.run(this, () => job(async (file, args, timeoutMs, env) => {
          if (this.stopped) throw new Cancelled();
          const left = until === undefined ? timeoutMs : until - Date.now();
          if (left < MIN_START_MS) throw new NotStarted();
          return this.runner.run(file, args, Math.min(timeoutMs, left), env());
        }));
      } finally {
        this.runningCancellable = true;
      }
    });
    this.queue = turn.catch(() => undefined);
    return turn;
  }

  /** Ends a cancellable child in flight and refuses every cancellable run still waiting. */
  cancel(): void {
    this.generation += 1;
    if (this.runningCancellable) this.runner.stop();
  }

  /** As `cancel`, for good; ends any child in flight and answers once the last child has exited. */
  stop(): Promise<void> {
    this.stopped = true;
    this.generation += 1;
    this.runner.stop();
    return this.idle();
  }

  /** Answers once every run started so far has ended. */
  idle(): Promise<void> {
    return this.queue.then(() => undefined);
  }
}

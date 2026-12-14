// One child at a time for one of Ask with a hotkey's helpers (agent-desktop,
// the macOS stack read, Windows' frame read), each behind the one before it,
// through `spawn.ts`. `cancel` ends the child in flight and refuses every
// one still waiting, a check made again once the one before it has exited;
// `stop` does the same for good and answers when the last child has exited.

import { ChildRunner, type ChildResult } from "../spawn";

/** A run that a cancel or a stop refused before or while it ran. */
export class Cancelled extends Error {
  constructor() {
    super("cancelled");
  }
}

export class SerialChild {
  private readonly runner: ChildRunner;
  private queue: Promise<unknown> = Promise.resolve();
  private waiting = 0;
  private stopped = false;
  /** Bumped by `cancel`: a run queued under an older one never starts. */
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

  /** The child's result, or `Cancelled` when a cancel or a stop came first; `busy` past the waiting cap. */
  run(file: string, args: readonly string[], timeoutMs: number, env: () => Record<string, string | undefined>): Promise<ChildResult> {
    if (this.stopped) return Promise.reject(new Cancelled());
    if (this.waiting >= this.maxWaiting) return Promise.reject(new Error("busy"));
    this.waiting += 1;
    const generation = this.generation;
    const turn = this.queue.then(async () => {
      this.waiting -= 1;
      // Checked again here, once the run before this one has exited.
      if (generation !== this.generation || this.stopped) throw new Cancelled();
      return this.runner.run(file, args, timeoutMs, env());
    });
    this.queue = turn.catch(() => undefined);
    return turn;
  }

  /** Ends the child in flight and refuses every run still waiting. */
  cancel(): void {
    this.generation += 1;
    this.runner.stop();
  }

  /** As `cancel`, for good; answers once the last child has exited. */
  stop(): Promise<void> {
    this.stopped = true;
    this.cancel();
    return this.idle();
  }

  /** Answers once every run started so far has ended. */
  idle(): Promise<void> {
    return this.queue.then(() => undefined);
  }
}

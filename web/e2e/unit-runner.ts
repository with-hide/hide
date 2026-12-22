// Ends a timed-out unit test where it stands. vitest stops waiting for such a test but not its body, so an `act()` it was in
// stayed open under every later one: React then draws nothing again in that file, and one slow test failed 147 more
// (with-hide/hide#4137). Here each test's `act()` calls belong to it. Once vitest has its result, the ones still open are closed,
// innermost first, and the body's next step is never taken, so it neither draws nor presses into the tests after it.
import { AsyncLocalStorage } from "node:async_hooks";
import { createRequire } from "node:module";
import { getFn } from "vitest/suite";
import { VitestTestRunner } from "vitest/runners";

type Act = (callback: () => unknown) => PromiseLike<unknown>;
type Open = { close: () => void; closed: Promise<unknown> };
type Run = { over: boolean; open: Set<Open> };

const runs = new AsyncLocalStorage<Run>();
const never = new Promise<never>(() => undefined);
const thenable = (value: unknown): value is PromiseLike<unknown> => typeof (value as PromiseLike<unknown> | null)?.then === "function";

/** React's `act`, its call kept with the test that made it; a hook's call, made outside any test, is React's own. */
function ownedAct(act: Act): Act {
  return (callback) => {
    const run = runs.getStore();
    if (!run) return act(callback);
    if (run.over) return never;
    let close = () => undefined as void;
    const over = new Promise<void>((resolve) => { close = resolve; });
    // Kept before the callback runs, since an act() inside it is kept as it does: the order is which stands inside which.
    const open: Open = { close, closed: Promise.resolve() };
    run.open.add(open);
    const forget = () => void run.open.delete(open);
    let waits = false;
    let result: PromiseLike<unknown>;
    try {
      result = act(() => {
        const work = callback();
        waits = thenable(work);
        return waits ? Promise.race([work, over]) : work;
      });
    } catch (error) {
      forget();
      throw error;
    }
    if (!waits) {
      forget();
      return result;
    }
    const done = Promise.resolve(result);
    open.closed = done.then(forget, forget);
    return done.then((value) => (run.over ? never : value), (error: unknown) => (run.over ? never : Promise.reject(error)));
  };
}

export default class UnitRunner extends VitestTestRunner {
  onBeforeCollect(): void {
    // The imports of a test file copy React's `act` as they are read, so it is replaced before the file is.
    if (typeof document === "undefined") return;
    const react = createRequire(import.meta.url)("react") as { act: Act };
    react.act = ownedAct(react.act);
  }

  async runTask(test: Parameters<typeof getFn>[0]): Promise<void> {
    const run: Run = { over: false, open: new Set() };
    try {
      await runs.run(run, () => getFn(test)());
    } finally {
      run.over = true;
      for (const open of [...run.open].reverse()) {
        open.close();
        await open.closed;
      }
    }
  }
}

import { afterEach, beforeEach, expect, it } from "vitest";
import { forgetThreads, keepThread, KEPT_THREAD_BYTES, KEPT_THREADS, keptThread, keptUnder } from "./keptThreads";
import type { DeskThreadPage } from "./snapshot";
import { useShellStore } from "./store";

// The window's memory of the threads it left is bounded by count and by bytes, the one left longest ago going first, and
// holds only what this core run answered since its last sweep.

const page = (text: string): DeskThreadPage => ({ items: [{ kind: "user", id: 2, text, at_ms: 0, mentions: [] }], more: false }) as unknown as DeskThreadPage;
const on = (core: string | undefined, sweep_rev = 0) => useShellStore.setState({ connection: "live", coreLink: null, daemon: { core_instance: core } as never, deskThreads: { sweep_rev } as never });
const keep = (thread: number, text = "말") => keepThread(thread, keptUnder(), page(text), false);
const held = (threads: number[]) => threads.filter((thread) => keptThread(thread) !== null);

const before = useShellStore.getState();
beforeEach(() => on("a"));
afterEach(() => {
  forgetThreads();
  useShellStore.setState(before, true);
});

it("lets the thread left longest ago go past the count", () => {
  const all = Array.from({ length: KEPT_THREADS + 1 }, (_, at) => at + 1);
  for (const thread of all.slice(0, -1)) keep(thread);
  // Left again, thread 1 is the newest.
  keep(1);
  keep(all.at(-1)!);
  expect(all.filter((thread) => !held(all).includes(thread))).toEqual([2]);
});

it("lets the threads left longest ago go past the bytes, and keeps none that is past them alone", () => {
  const third = "x".repeat(Math.floor(KEPT_THREAD_BYTES * 0.4));
  for (const thread of [1, 2, 3]) keep(thread, third);
  expect(held([1, 2, 3])).toEqual([2, 3]);
  keep(4, "x".repeat(KEPT_THREAD_BYTES));
  expect(held([1, 2, 3, 4])).toEqual([]);
});

it("keeps and gives nothing read under another core run, before a sweep, or on a core that does not say its run", () => {
  const under = keptUnder();
  keep(1);
  on("a", 1);
  expect(keptThread(1)).toBeNull();
  keepThread(1, under, page("전"), false);
  expect(keptThread(1), "an answer from before the sweep").toBeNull();
  keep(1);
  on("b", 1);
  expect(keptThread(1)).toBeNull();
  on("a", 1);
  expect(keptThread(1), "nor when the first run's name comes back").toBeNull();
  on(undefined);
  keep(1);
  expect(keptThread(1)).toBeNull();
});

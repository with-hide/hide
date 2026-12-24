// What this window last read of the bots' conversations and threads it left, so coming back to one draws it in the first
// paint while it is read again behind it. The window's memory alone. A kept page is drawn only on the core run that
// answered it and only while no thread was swept since (`keptUnder`): another core numbers its own threads, and a sweep
// may have deleted the thread itself.

import type { DeskThreadPage, DeskThreadRow } from "./snapshot";
import { useShellStore } from "./store";
import { encodedBytes } from "./threadHistory";

/** The threads a conversation's lines knew past the snapshot's rows (`useStartedThreads`), and the change they were last read at. */
export type KeptLines = { rows: ReadonlyMap<number, DeskThreadRow>; gone: ReadonlySet<number>; rev: string };

/** A thread as it was left: its page, whether earlier replies were loaded into it, and the lines under its messages. */
export type KeptThread = { page: DeskThreadPage; earlier: boolean; lines: KeptLines | null };

/** How many threads are kept, and how many bytes of them encoded; past either the one left longest ago goes first. */
export const KEPT_THREADS = 16;
export const KEPT_THREAD_BYTES = 8 * 1024 * 1024;

type Shell = ReturnType<typeof useShellStore.getState>;

/** The run of the core this window is connected to: null while the socket or a screen's link to its core is down, "" for a core that does not say. */
export function linkedCore(state: Shell = useShellStore.getState()): string | null {
  return state.connection === "live" && state.coreLink === null ? (state.daemon?.core_instance ?? "") : null;
}

/** What a page must have been read under to be drawn now: the core run and its last sweep; null while nothing may be kept or drawn. */
export function keptUnder(state: Shell = useShellStore.getState()): string | null {
  const core = linkedCore(state);
  return core && state.deskThreads ? `${core}:${state.deskThreads.sweep_rev}` : null;
}

let under: string | null = null;
const kept = new Map<number, KeptThread & { bytes: number }>();

/** Lets every page go once they were read under another core or before a sweep. */
function settle(now: string): void {
  if (under === now) return;
  kept.clear();
  under = now;
}

function put(thread: number, one: KeptThread): void {
  const { items, ...rest } = one.page;
  const lines = [...(one.lines?.rows.values() ?? [])];
  const bytes = [...items, ...lines, rest].reduce((sum, part) => sum + encodedBytes(part), 0);
  kept.delete(thread);
  kept.set(thread, { ...one, bytes });
  let held = [...kept.values()].reduce((sum, { bytes }) => sum + bytes, 0);
  for (const [oldest, { bytes }] of kept) {
    if (kept.size <= KEPT_THREADS && held <= KEPT_THREAD_BYTES) return;
    kept.delete(oldest);
    held -= bytes;
  }
}

/** Keeps `thread` as it is left, `readUnder` being what its page was read under; one read under anything else than now is not kept. */
export function keepThread(thread: number, readUnder: string | null, page: DeskThreadPage, earlier: boolean): void {
  const now = keptUnder();
  if (now === null || now !== readUnder) return;
  settle(now);
  put(thread, { page, earlier, lines: kept.get(thread)?.lines ?? null });
}

/** Keeps the lines under the kept conversation `thread`'s messages beside its page. */
export function keepLines(thread: number, lines: KeptLines): void {
  const one = keptThread(thread);
  if (one) put(thread, { ...one, lines });
}

/** `thread` as it was left, null when it may not be drawn now. */
export function keptThread(thread: number): KeptThread | null {
  const now = keptUnder();
  if (now === null) return null;
  settle(now);
  return kept.get(thread) ?? null;
}

/** A thread that is gone or could not be read is drawn from no kept page. */
export function forgetThread(thread: number): void {
  kept.delete(thread);
}

/** Forgets every thread, for tests. */
export function forgetThreads(): void {
  kept.clear();
  under = null;
}

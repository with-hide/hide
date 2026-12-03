// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import type { DeskItem } from "../../desk";
import { configureDeskThreadCalls, receiveDeskThreadResult, type DeskThreadCall } from "../../deskThreadCall";
import type { DeskThreadPage } from "../../snapshot";
import { useDeskThreadPage } from "./desk-thread-panel";

const reply = (id: number): DeskItem => ({ kind: "reply", id, agent: "claude", text: `reply ${id}`, at_ms: id, state: "done", thought_ms: null, mentions: [], missions: [] });

/** A page as `thread_call.rs` answers it: the head apart, `items` the newest replies after `before` or at the end. */
function page(ids: number[], more: boolean): DeskThreadPage {
  return {
    row: null as never, agent: "claude", model: null, effort: null, head: { item: 1, text: "post", mentions: [], attachments: [], at_unix_ms: 0 },
    items: ids.map(reply), more, queued: [], queued_max: 8, queued_paused: false, queued_held: false, queued_cleared: null, spawned: [], cards: [], records: [], gone_threads: [],
  };
}

let shown: ReturnType<typeof useDeskThreadPage> | null = null;
function Probe({ rev, thread = 1 }: { rev: number; thread?: number }) {
  shown = useDeskThreadPage(thread, rev, 0);
  return null;
}

afterEach(() => {
  configureDeskThreadCalls(null);
  vi.unstubAllGlobals();
});

// Review round 1 O1: once earlier replies were loaded, a re-read keeps every
// reply older than the new newest page, the ones that slid off it between
// the two reads too, so none vanishes from the middle of the thread.
it("keeps the replies that slid off the newest page once earlier ones were loaded", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  let newest = page([5, 6, 7], true);
  configureDeskThreadCalls((event) => {
    const { request_id, call } = (event as unknown as { payload: { request_id: string; call: DeskThreadCall } }).payload;
    const value = "read" in call && call.read.before !== undefined ? page([3, 4], false) : newest;
    queueMicrotask(() => receiveDeskThreadResult({ request_id, ok: true, value }));
    return true;
  });
  const root = createRoot(document.createElement("div"));
  const settle = () => act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
  try {
    await act(async () => root.render(<Probe rev={1} />));
    await settle();
    await act(async () => shown!.earlier());
    await settle();
    expect(shown!.page?.items.map((item) => item.id)).toEqual([3, 4, 5, 6, 7]);
    // Two replies land; the newest page now starts at 7, and 5 and 6 slid off it.
    newest = page([7, 8, 9], true);
    await act(async () => root.render(<Probe rev={2} />));
    await settle();
    expect(shown!.page?.items.map((item) => item.id)).toEqual([3, 4, 5, 6, 7, 8, 9]);
    expect(shown!.page?.more).toBe(false);
  } finally { await act(async () => root.unmount()); }
});

// Review round 1 (second reviewer): earlier replies asked for one thread and
// answered after another opened never land in the other thread's page.
it("drops earlier replies that answer after another thread opened", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  let release: (() => void) | null = null;
  configureDeskThreadCalls((event) => {
    const { request_id, call } = (event as unknown as { payload: { request_id: string; call: DeskThreadCall } }).payload;
    if (!("read" in call)) return true;
    if (call.read.before !== undefined) {
      release = () => receiveDeskThreadResult({ request_id, ok: true, value: page([3, 4], false) });
      return true;
    }
    const value = "thread" in call.read && call.read.thread === 1 ? page([5, 6], true) : page([20, 21], false);
    queueMicrotask(() => receiveDeskThreadResult({ request_id, ok: true, value }));
    return true;
  });
  const root = createRoot(document.createElement("div"));
  const settle = () => act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
  try {
    await act(async () => root.render(<Probe rev={1} thread={1} />));
    await settle();
    await act(async () => shown!.earlier());
    await act(async () => root.render(<Probe rev={1} thread={2} />));
    await settle();
    await act(async () => release!());
    await settle();
    expect(shown!.page?.items.map((item) => item.id)).toEqual([20, 21]);
  } finally { await act(async () => root.unmount()); }
});

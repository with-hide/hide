import { describe, expect, it } from "vitest";
import { threadLines, type AcpSessionUpdate } from "../../desk";
import { runningWork, type RunningRow } from "./running-work";

// A record as the session readers write it: a shell call, the start of the work it moved to the background, its end.
const call = (id: string, command: string, at: number): AcpSessionUpdate => ({ sessionUpdate: "tool_call", toolCallId: id, kind: "execute", title: command, status: "completed", rawInput: { command }, _meta: { hide: { at_ms: at } } });
const started = (task: string, start: Record<string, unknown>): AcpSessionUpdate => ({ sessionUpdate: "tool_call_update", toolCallId: `bg:${task}`, _meta: { hide: { background_start: start as never } } });
const ended = (task: string): AcpSessionUpdate => ({ sessionUpdate: "tool_call", toolCallId: `bg:${task}`, title: "", _meta: { hide: { background_end: { result: "ended" } } } });

const row = (subagents: number, background: number, rows: RunningRow["subagent_rows"] = []): RunningRow => ({
  subagents: subagents || undefined,
  subagent_rows: rows.length ? rows : undefined,
  turn: { phase: "working", left: { background, children: 0, subagents } },
});

describe("runningWork", () => {
  const record = threadLines([
    call("c1", "pnpm test --watch", 1_000),
    started("t1", { kind: "command", call: "c1" }),
    call("c2", "cargo build", 2_000),
    started("t2", { kind: "command", call: "c2" }),
    ended("t2"),
    call("c3", "tail -f log", 3_000),
    started("t3", { kind: "monitor", call: "c3" }),
    call("c4", "Explore", 4_000),
    started("t4", { kind: "subagent", call: "c4", description: "찾기" }),
  ]);

  it("is nothing while the core counts nothing running, whatever the record says started", () => {
    expect(runningWork(row(0, 0), record)).toBeNull();
    expect(runningWork(null, record)).toBeNull();
  });

  it("names the background jobs the record started and has not ended, never a subagent, oldest first, with the subagents the hooks list", () => {
    const work = runningWork(row(1, 2, [{ id: "a1", kind: "Explore", task: "로그인 흐름 찾기", started_unix_ms: 2_500 }]), record)!;
    expect(work).toMatchObject({ subagents: 1, background: 2, since: 1_000 });
    expect(work.items.map((item) => [item.kind, item.name, item.words, item.since])).toEqual([
      ["background", null, "pnpm test --watch", 1_000],
      ["subagent", "Explore", "로그인 흐름 찾기", 2_500],
      ["background", null, "tail -f log", 3_000],
    ]);
  });

  it("names only as many background jobs as the core counts, the newest, so an older one the record never ended reads as done", () => {
    const work = runningWork(row(0, 1), record)!;
    expect(work.items.map((item) => item.words)).toEqual(["tail -f log"]);
  });

  it("counts what the core counts even when it names none of it", () => {
    const work = runningWork(row(3, 0), [])!;
    expect(work).toMatchObject({ subagents: 3, background: 0, items: [], since: null });
  });
});

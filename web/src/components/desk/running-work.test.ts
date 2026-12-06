import { describe, expect, it } from "vitest";
import { threadLines, type AcpSessionUpdate } from "../../desk";
import type { AgentRow } from "../../snapshot";
import { runningWork, threadRunningWork, threadWorkItem, type RunningItem, type RunningRow } from "./running-work";

// What a row names: a session by its row's title and pane, the rest by the kind and task its subagent line draws.
const named = (item: RunningItem) => item.kind === "session" ? [item.kind, item.child.identity_label, item.child.pane_id] : [item.kind, item.subagent.kind ?? null, item.subagent.task ?? null];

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

  it("names the background jobs the record started and has not ended, never a subagent, after the subagents the hooks list, each kind oldest first", () => {
    const work = runningWork(row(2, 2, [{ id: "a2", kind: "Plan", task: "취소 흐름 정리", started_unix_ms: 3_500 }, { id: "a1", kind: "Explore", task: "로그인 흐름 찾기", started_unix_ms: 2_500 }]), record)!;
    expect(work).toMatchObject({ subagents: 2, background: 2, since: 1_000 });
    // The kinds in the order the line counts them, sessions, subagents, background, and each oldest first.
    expect(work.items.map((item) => [...named(item), item.since])).toEqual([
      ["subagent", "Explore", "로그인 흐름 찾기", 2_500],
      ["subagent", "Plan", "취소 흐름 정리", 3_500],
      ["background", null, "pnpm test --watch", 1_000],
      ["background", null, "tail -f log", 3_000],
    ]);
  });

  it("names only as many background jobs as the core counts, the newest, so an older one the record never ended reads as done", () => {
    const work = runningWork(row(0, 1), record)!;
    expect(work.items.map(named)).toEqual([["background", null, "tail -f log"]]);
  });

  it("lists the sessions it started whose turn has not finished first, each with its own row to draw as the sidebar does", () => {
    const child = (pane: string, phase: "working" | "waiting" | "resting", started: number, line: string | null) => ({
      pane_id: pane, identity_label: `결제 ${pane}`, agent_kind: "codex", mark: "going", last_prompt_at_unix_ms: null,
      turn: { phase, started_at_unix_ms: started, left: { background: 0, children: 0, subagents: 0 } },
      state: { line: line ? { text: line, mode: "quiet" } : null },
    }) as unknown as AgentRow;
    const rows = new Map([child("p2", "working", 5_000, "명령 실행 중"), child("p3", "resting", 100, null), child("p4", "waiting", 3_000, null)].map((one) => [one.pane_id, one]));
    const work = runningWork({ ...row(0, 1), lineage_child_pane_ids: ["p2", "p3", "p4"], direct_child_counts: { error: 0, approval: 0, question: 0, working: 2, done: 0 } }, record, rows)!;
    expect(work).toMatchObject({ sessions: 2, background: 1 });
    expect(work.items.map(named)).toEqual([
      ["session", "결제 p4", "p4"],
      ["session", "결제 p2", "p2"],
      ["background", null, "tail -f log"],
    ]);
  });

  it("counts what the core counts even when it names none of it", () => {
    const work = runningWork(row(3, 0), [])!;
    expect(work).toMatchObject({ subagents: 3, background: 0, items: [], since: null });
  });
});

describe("threadRunningWork", () => {
  const session = (pane: string, phase: "working" | "waiting" | "resting", started: number) => ({
    pane_id: pane, identity_label: `결제 ${pane}`, agent_kind: "codex", mark: "going", last_prompt_at_unix_ms: null,
    turn: { phase, started_at_unix_ms: started, left: { background: 0, children: 0, subagents: 0 } }, state: { line: null },
  }) as unknown as AgentRow;

  it("is nothing while the thread's sessions rest and the core lists nothing its agent runs", () => {
    expect(threadRunningWork({}, [session("p1", "resting", 1)])).toBeNull();
    expect(threadRunningWork(null, [])).toBeNull();
  });

  it("lists its working sessions, then the subagents and background jobs the core lists, each kind oldest first, every one counted named", () => {
    const work = threadRunningWork({
      subagents: 2,
      background: 2,
      subagent_rows: [{ id: "bg:s2", kind: "Plan", task: "정리", started_unix_ms: 400 }, { id: "bg:s1", kind: "Explore", task: "찾기", started_unix_ms: 300 }],
      background_rows: [{ id: "bg:b2", task: "tail -f log", started_unix_ms: 500 }, { id: "bg:b1", task: "pnpm test --watch", started_unix_ms: 200 }],
    }, [session("p1", "resting", 1), session("p2", "working", 600), session("p3", "waiting", 100)])!;
    expect(work).toMatchObject({ sessions: 2, subagents: 2, background: 2, since: 100 });
    expect(work.items.map((item) => [...named(item), item.since])).toEqual([
      ["session", "결제 p3", "p3", 100],
      ["session", "결제 p2", "p2", 600],
      ["subagent", "Explore", "찾기", 300],
      ["subagent", "Plan", "정리", 400],
      ["background", null, "pnpm test --watch", 200],
      ["background", null, "tail -f log", 500],
    ]);
  });
});

describe("threadRunningWork past the core's named cap", () => {
  it("counts every one the core counts and names the ones it names, so the rest read as more, not as ended", () => {
    const work = threadRunningWork({ background: 70, background_rows: [{ id: "bg:b0", task: "pnpm test --watch", started_unix_ms: 100 }] }, [])!;
    expect(work).toMatchObject({ sessions: 0, subagents: 0, background: 70 });
    expect(work.items.map(named)).toEqual([["background", null, "pnpm test --watch"]]);
  });
});

describe("threadWorkItem", () => {
  const messages = [{ id: 1, at_ms: 0 }, { id: 2, at_ms: 100 }, { id: 3, at_ms: 300 }, { id: 4, at_ms: 300 }];

  it("is the newest message written by the time the work started, the later of one time", () => {
    expect(threadWorkItem(messages, 150)).toBe(2);
    expect(threadWorkItem(messages, 300)).toBe(4);
  });

  it("is none when no message held was written by then", () => {
    expect(threadWorkItem(messages.slice(1), 50)).toBeNull();
  });
});

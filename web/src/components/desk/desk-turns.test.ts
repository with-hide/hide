import { describe, expect, it } from "vitest";
import type { DeskItem, DeskTurnLine } from "../../desk";
import { deskItemRow, deskRows, type DeskRow, type DeskTurnSource } from "./desk-turns";

const bytes = (text: string) => new TextEncoder().encode(text).length;

const call = (at: number, id: string, status: "completed" | "failed" | "in_progress" = "completed"): DeskTurnLine => ({ kind: "tool", at, call: { sessionUpdate: "tool_call", toolCallId: id, title: "Bash", kind: "execute", status, rawInput: { command: `hide ${id}` } } });

function reply(id: number, text: string, lines: DeskTurnLine[], extra: Partial<Extract<DeskItem, { kind: "reply" }>> = {}): DeskItem {
  return { kind: "reply", id, agent: "claude", text, at_ms: 0, state: "done", thought_ms: null, mentions: [], missions: [], lines, ...extra };
}

const user = (id: number): DeskItem => ({ kind: "user", id, text: "hi", at_ms: 0, mentions: [] });
const job = (id: number, jobId: string): DeskItem => ({ kind: "job", id, job_id: jobId });
const handed = (id: number): DeskItem => ({ kind: "handed", id, agent_id: "agent-3", pane_id: "w1:p3", name: "fixer", project: null, letter_kind: "request", line: "check it", body: "check it\nand the dark one", letter_id: null, read: true, agent_kind: "claude", mark: null });
const approval = (id: number): DeskItem => ({ kind: "approval", id, card: "command", command: "rm -rf /tmp/x", folder: null, reason: null, options: [], state: "waiting", chosen: null, refusal: null });

/** What each row draws, in order: an item by its kind, a rule row by its kind and its words or its run's count. */
function shape(rows: readonly DeskRow[]): string[] {
  return rows.flatMap((row) => {
    switch (row.kind) {
      case "item":
        return [`item:${row.item.kind}`];
      case "segment":
        return row.segment.rows.map((one) => (one.kind === "text" || one.kind === "progress" ? `${one.kind}:${one.line.text}` : one.kind === "run" ? `run:${one.run.lines.length}` : one.kind === "letter" ? `letter:${one.letter.text}` : one.kind === "foot" ? `foot:${one.live?.id ?? ""}` : one.kind));
      case "end":
        return ["end"];
      case "cut":
        return [`cut:${row.source.cut}`];
      case "trail":
        return [`trail${row.open ? ":open" : ""}`];
      case "compaction":
        return ["compaction"];
      case "turn_end":
        return [`turn_end:${row.source.end?.reason}:${row.source.end?.worked_ms}:${row.steps.length}`];
    }
  });
}

// The steps of a finished reply, read unfolded; how they fold is told on its own below.
const closed = { open: new Set<string>(), working: false, fold: false };

describe("deskRows", () => {
  it("draws a reply's words led apart by the calls between them, and a session it started where it started it, not again at its own place", () => {
    const before = "먼저 볼게요.";
    const items = [user(1), job(2, "plan"), reply(3, `${before}\n\n시작했어요.`, [{ kind: "thought", at: 0, text: "check" }, call(0, "a"), call(bytes(before), "b"), call(bytes(before), "c"), { kind: "item", at: bytes(before), id: 2 }], { thought_ms: 100_000 })];
    const { rows } = deskRows(items, null, closed);
    expect(shape(rows)).toEqual(["item:user", "run:2", "text:먼저 볼게요.", "run:2", "part", "text:시작했어요."]);
    const segment = rows.find((row) => row.kind === "segment");
    if (segment?.kind !== "segment") throw new Error("no segment");
    // The turn's first gray line is the one that says how long it thought.
    expect(segment.segment.firstRun).toBe(segment.segment.rows[0]!.key);
    // Its first row is named by the reply's id, as a kept scroll place names it (pull request 3190 review, R5).
    expect(rows.find((row) => row.kind === "segment")!.key).toBe("3");
  });

  it("draws a letter Desk sent as its band with the whole letter, and an approval card where it came, between the turn's calls", () => {
    const items = [user(1), handed(2), approval(3), reply(4, "맡겼어요.", [call(0, "a"), { kind: "item", at: 0, id: 2 }, { kind: "item", at: 0, id: 3 }, call(0, "b")])];
    expect(shape(deskRows(items, null, closed).rows)).toEqual(["item:user", "run:1", "letter:check it\nand the dark one", "item:approval", "run:1", "text:맡겼어요."]);
    // Review round 1 (C2): an item that came inside the answer names that answer's turn, so it is the answer's message.
    expect(deskRows(items, null, closed).rows.flatMap((row) => (row.kind === "item" ? [[row.item.id, row.turn ?? null]] : []))).toEqual([[1, null], [3, "r4"]]);
  });

  it("draws where background work ended as its own line, joined to the call that started it in an earlier turn, and draws its start nowhere", () => {
    // The lines the core keeps from the Desk agent's record (`crate::desk::kept_mark`), in the reader's shape.
    const started: DeskTurnLine = { kind: "tool", at: 0, call: { sessionUpdate: "tool_call", toolCallId: "toolu_1", title: "Bash", kind: "execute", status: "completed", rawInput: { command: "make candidate" }, _meta: { hide: { at_ms: 1_000 } } } };
    const mark: DeskTurnLine = { kind: "tool", at: 0, call: { sessionUpdate: "tool_call_update", toolCallId: "bg:b1", _meta: { hide: { at_ms: 1_100, background_start: { kind: "command", call: "toolu_1" } } } } };
    const ended: DeskTurnLine = { kind: "tool", at: 0, call: { sessionUpdate: "tool_call", toolCallId: "bg:b1", title: "", kind: "execute", status: "failed", _meta: { hide: { at_ms: 16_000, background_end: { result: "failed", kind: "command", exit_code: 2, description: "Build the candidate", call: "toolu_1" } } } } };
    const items = [reply(1, "돌려 둘게요.", [call(0, "a"), started, mark]), user(2), reply(3, "빌드가 실패했어요.", [ended])];
    const { rows } = deskRows(items, null, closed);
    expect(shape(rows)).toEqual(["run:2", "text:돌려 둘게요.", "item:user", "background", "text:빌드가 실패했어요."]);
    const line = rows.flatMap((row) => (row.kind === "segment" ? row.segment.rows : [])).find((row) => row.kind === "background");
    if (line?.kind !== "background") throw new Error("no background line");
    expect({ command: line.line.command, durationMs: line.line.durationMs, end: line.line.end }).toEqual({ command: "make candidate", durationMs: 15_000, end: { result: "failed", kind: "command", exit_code: 2, description: "Build the candidate", call: "toolu_1" } });
  });

  it("keeps streamed code whole when a background command ends while the live turn writes it", () => {
    const opening = "확인 중이에요.\n\n```sh";
    const body = `${opening}\n  printf ok`;
    const code = `${body}\n\`\`\``;
    const end: DeskTurnLine = { kind: "tool", at: bytes(opening), call: { sessionUpdate: "tool_call", toolCallId: "bg:1", title: "", _meta: { hide: { at_ms: 105, background_end: { result: "ended", kind: "command", description: "Build the candidate" } } } } };
    const live: DeskTurnSource = { key: "live", text: body, lines: [end], cut: 0, compactions: [], thoughtMs: null, mentions: [], missions: [], live: true, stopped: false };
    const working = { ...closed, working: true };
    expect(shape(deskRows([], live, working).rows)).toEqual([`text:${body}`, "background", "foot:"]);
    expect(shape(deskRows([], { ...live, text: `${code}\n\n다음 확인.` }, working).rows)).toEqual([`text:${code}`, "background", "text:다음 확인.", "foot:"]);
  });

  it("keeps a fence whole whether a canceled task's start is in the conversation or outside it", () => {
    const opening = "확인 중이에요.\n\n```sh";
    const body = `${opening}\n  printf ok`;
    const code = `${body}\n\`\`\``;
    const done = `${code}\n\n다음 확인.`;
    const start: DeskTurnLine = { kind: "tool", at: 0, call: { sessionUpdate: "tool_call_update", toolCallId: "bg:cancel", _meta: { hide: { at_ms: 100, background_start: { kind: "command" } } } } };
    const end: DeskTurnLine = { kind: "tool", at: bytes(opening), call: { sessionUpdate: "tool_call", toolCallId: "bg:cancel", title: "", _meta: { hide: { at_ms: 105, background_end: { result: "stopped" } } } } };
    const live: DeskTurnSource = { key: "live", text: body, lines: [end], cut: 0, compactions: [], thoughtMs: null, mentions: [], missions: [], live: true, stopped: false };
    const working = { ...closed, working: true };
    expect(shape(deskRows([], live, working).rows)).toEqual([`text:${body}`, "foot:"]);
    expect(shape(deskRows([], { ...live, text: done }, working).rows)).toEqual([`text:${done}`, "foot:"]);
    const earlier = reply(1, "명령을 시작했어요.", [start]);
    expect(shape(deskRows([earlier], live, working).rows)).toEqual(["text:명령을 시작했어요.", `text:${body}`, "background", "foot:"]);
    expect(shape(deskRows([earlier], { ...live, text: done }, working).rows)).toEqual(["text:명령을 시작했어요.", `text:${code}`, "background", "text:다음 확인.", "foot:"]);
    const saved = reply(2, done, [end]);
    expect(shape(deskRows([saved], null, closed).rows)).toEqual([`text:${done}`]);
    expect(shape(deskRows([earlier, saved], null, closed).rows)).toEqual(["text:명령을 시작했어요.", `text:${code}`, "background", "text:다음 확인."]);
  });

  // Mission-124 compaction-line: the core keeps where the agent compacted beside the reply's lines, with the place
  // among them it decided (`before`), so a call or a card at the same place in the words keeps its side of the line.
  it("draws where the bot's agent compacted as a line between the answer's lines, before the one the core placed it before", () => {
    const at = bytes("앞 말. ");
    const items = [approval(5), reply(1, "앞 말. 뒷 말.", [call(0, "a"), call(at, "b"), { kind: "item", at, id: 5 }, call(at, "c")], { compactions: [{ at, before: 2, at_ms: 2_000 }] })];
    const { rows } = deskRows(items, null, closed);
    expect(shape(rows)).toEqual(["run:1", "text:앞 말.", "run:1", "compaction", "item:approval", "run:1", "text:뒷 말."]);
    expect(rows.filter((row) => row.kind === "compaction")).toHaveLength(1);
    // A reply from before the field, or with none, draws as it did.
    expect(shape(deskRows([reply(2, "앞 말. 뒷 말.", [call(0, "a"), call(at, "b")])], null, closed).rows)).toEqual(["run:1", "text:앞 말.", "run:1", "text:뒷 말."]);
  });

  it("keeps a wordless answer's end row beside where its agent compacted", () => {
    expect(shape(deskRows([reply(1, "", [], { compactions: [{ at: 0, before: 0, at_ms: 1 }] })], null, closed).rows)).toEqual(["compaction", "end"]);
  });

  it("opens a run the operator unfolded in place, its calls drawn by its own list", () => {
    const items = [reply(1, "끝.", [call(0, "a"), call(0, "b")])];
    const first = deskRows(items, null, closed).rows[0];
    if (first?.kind !== "segment") throw new Error("no segment");
    const key = first.segment.rows[0]!.key;
    const opened = deskRows(items, null, { open: new Set([key]), working: false, fold: false }).rows;
    expect(shape(opened)).toEqual(["run:2", "text:끝."]);
    const run = opened[0]?.kind === "segment" ? opened[0].segment.rows[0] : null;
    expect(run?.kind === "run" && run.open).toBe(true);
  });

  it("puts the call running now under the owl while the turn works, out of its gray line", () => {
    const live: DeskTurnSource = { key: "live", text: "찾았어요.", lines: [call(0, "a"), call(bytes("찾았어요."), "b", "in_progress")], cut: 0, compactions: [], thoughtMs: null, mentions: [], missions: [], live: true, stopped: false };
    expect(shape(deskRows([user(1)], live, { open: new Set(), working: true }).rows)).toEqual(["item:user", "run:1", "progress:찾았어요.", "foot:live~b"]);
    // With nothing written or run yet, the owl stands alone.
    expect(shape(deskRows([user(1)], { ...live, text: "", lines: [] }, { open: new Set(), working: true }).rows)).toEqual(["item:user", "foot:"]);
  });

  it("says how many lines a cap left out, with no run left to say it on its own gray line, and keeps a reply kept before lines as its words", () => {
    expect(shape(deskRows([reply(1, "정리했어요.", [], { lines_cut: 37 })], null, closed).rows)).toEqual(["cut:37", "text:정리했어요."]);
    const older = reply(2, "예전 답", []);
    delete (older as { lines?: unknown }).lines;
    expect(shape(deskRows([older], null, closed).rows)).toEqual(["text:예전 답"]);
  });

  it("says a reply with no words that ran only a command, and nothing more for a turn that only ran calls", () => {
    expect(shape(deskRows([reply(2, "", [])], null, closed).rows)).toEqual(["end"]);
    expect(shape(deskRows([reply(3, "", [call(0, "a", "failed")])], null, closed).rows)).toEqual(["run:1"]);
  });

  // Where a turn was stopped (operator 2026-12-06): one end line after the turn, with the reason and how long it worked
  // as the core wrote them on the reply, and the turn's calls to unfold, whether or not it had words (review S3, O4).
  it("ends a stopped reply with one turn-end line from the end the core wrote, holding the turn's calls", () => {
    const post: DeskItem = { kind: "user", id: 1, text: "봐 줘", at_ms: 1_000, mentions: [] };
    const stop = { state: "stopped" as const, end: { reason: "interrupted" as const, worked_ms: 3_000 } };
    expect(shape(deskRows([post, reply(2, "", [], stop)], null, closed).rows)).toEqual(["item:user", "turn_end:interrupted:3000:0"]);
    expect(shape(deskRows([post, reply(2, "보고 있어요.", [call(0, "a")], { ...stop, end: { reason: "exited", worked_ms: 60_000 } })], null, closed).rows)).toEqual(["item:user", "run:1", "text:보고 있어요.", "turn_end:exited:60000:1"]);
    // A stopped reply with no end (a size cap cut it, or it was kept before the core wrote one) draws no end line and
    // no guessed time, whatever post stands above it.
    expect(shape(deskRows([post, reply(2, "다 했어요", [], { state: "stopped" })], null, closed).rows)).toEqual(["item:user", "text:다 했어요"]);
    // A turn that failed says so once, in its notice.
    const failed: DeskItem = { kind: "notice", id: 3, notice: "turn_failed", agent: "claude", detail: null };
    expect(shape(deskRows([post, reply(2, "", [], { state: "stopped" }), failed], null, closed).rows)).toEqual(["item:user", "end", "item:notice"]);
  });
});

describe("deskItemRow", () => {
  it("finds the row drawing an item: its own, a reply's first, or the one it stands in inside the reply it came in", () => {
    // Cards the bot asked with while it answered (`hide thread ask`): one between the reply's calls, one as its first line.
    const items = [user(1), approval(2), reply(3, "골라 주세요.", [call(0, "a"), { kind: "item", at: 0, id: 2 }]), approval(4), reply(5, "다음.", [{ kind: "item", at: 0, id: 4 }, call(0, "b")])];
    const { rows } = deskRows(items, null, closed);
    const drawn = (key: string | null) => rows.find((row) => row.key === key);
    expect(deskItemRow(rows, 1)).toBe("1");
    expect(deskItemRow(rows, 3)).toBe("3");
    expect(drawn(deskItemRow(rows, 2))).toMatchObject({ kind: "item", item: { id: 2 }, turn: "r3" });
    // A card that opens its reply stands in the row the reply's id names.
    expect(deskItemRow(rows, 4)).toBe("5");
    expect(drawn("5")).toMatchObject({ kind: "item", item: { id: 4 } });
    expect(deskItemRow(rows, 9)).toBeNull();
  });
});

// Doop frame dqk_SRhC8M ③ (operator 2026-12-18): a finished reply's steps, the items that came inside it among them, fold
// into one line over its answer, which counts them and opens to them; a reply that only ran one run keeps that run.
describe("a finished reply's one line", () => {
  const at = bytes("앞 말. ");
  const items: DeskItem[] = [user(1), { kind: "answered", id: 3, agent_id: null, pane_id: "w1:p2", name: "fixer", sent: "화면 잠깐 써도 될까요?", at_ms: 0 }, reply(2, "앞 말. 뒷 말.", [call(0, "a"), { kind: "item", at, id: 3 }, call(at, "b"), call(at, "c")], { thought_ms: 41_000 })];
  it("folds its steps and the asks answered inside it, counting each, and opens to them", () => {
    const folded = deskRows(items, null, { open: new Set(), working: false }).rows;
    const trail = folded.find((row) => row.kind === "trail");
    if (trail?.kind !== "trail") throw new Error("no trail");
    expect(trail.summary).toMatchObject({ counts: { commands: 3 }, thoughtMs: 41_000, asks: 1 });
    expect(shape(folded)).not.toContain("item:answered");
    expect(shape(folded).filter((one) => one.startsWith("run"))).toEqual([]);
    const opened = deskRows(items, null, { open: new Set(["r2~trail"]), working: false }).rows;
    expect(shape(opened)).toContain("trail:open");
    expect(shape(opened)).toContain("item:answered");
  });

  it("keeps a reply's one run as its line", () => {
    const rows = deskRows([reply(2, "끝.", [call(0, "a")])], null, { open: new Set(), working: false }).rows;
    const segment = rows.find((row) => row.kind === "segment");
    expect(segment?.kind === "segment" && segment.segment.rows.find((one) => one.kind === "run")).toMatchObject({ bare: true });
    expect(shape(rows)).not.toContain("trail");
  });
});

// Operator 2026-12-18: a reply at work with one step draws no rail; from two steps on, across its pieces, the newest is
// the rail's current step.
describe("a reply at work", () => {
  const live = (lines: DeskTurnLine[]): DeskTurnSource => ({ key: "live", text: "", lines, cut: 0, compactions: [], thoughtMs: null, mentions: [], missions: [], live: true, stopped: false });
  const runs = (rows: readonly DeskRow[]) => rows.flatMap((row) => (row.kind === "segment" ? row.segment.rows.filter((one) => one.kind === "run").map((one) => (one.kind === "run" ? `${one.bare ? "bare" : ""}${one.now ? "now" : ""}` : "")) : []));
  it("draws its one step alone, off the rail", () => {
    expect(runs(deskRows([], live([call(0, "a"), call(0, "b", "in_progress")]), { ...closed, working: true }).rows)).toEqual(["bare"]);
  });

  it("marks the newest of several steps across its pieces, an item between them", () => {
    const items: DeskItem[] = [{ kind: "answered", id: 3, agent_id: null, pane_id: "w1:p2", name: "fixer", sent: "써도 될까요?", at_ms: 0 }];
    expect(runs(deskRows(items, live([call(0, "a"), { kind: "item", at: 0, id: 3 }, call(0, "b"), call(0, "c", "in_progress")]), { ...closed, working: true }).rows)).toEqual(["", "now"]);
  });
});

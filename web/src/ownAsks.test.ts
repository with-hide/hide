import { describe, expect, it } from "vitest";
import { initializeInterfaceI18n } from "./i18n/instance";
import { deskAskLine, deskReadSince, listedWorks, standOwnAsks, type OwnAsk } from "./ownAsks";
import { notice } from "../test/notices";
import type { DeskThreadRow, DeskThreadsSection } from "./snapshot";

const ask = (thread: number, since: number, device = "local"): OwnAsk => ({
  kind: "desk",
  group: "needs_you",
  ask: { id: `desk:${thread}:1`, thread, title: `thread ${thread}`, since_unix_ms: since, ask: { kind: "question", line: "?" }, bot: "hide", menu: { replies: 0, unread: false, running: 0 }, device_id: device },
});
type Row = { name: string; since: number | null; device: string };
const row = (name: string, since: number | null, device = "local"): Row => ({ name, since, device });
const names = (lines: ReturnType<typeof standOwnAsks<Row>>) => lines.map((line) => ("own" in line ? `ask ${line.own.kind === "desk" ? line.own.ask.thread : "?"}` : line.row.name));

// PRD hide-bot-threads D-29 with the operator decisions of 2026-11-08 and
// 2026-11-14: the sidebar, the 태스크 list and the Overview stand an own ask
// among the agents by this one rule, so each reads the same order.
describe("standOwnAsks", () => {
  it("stands each ask before the rows that wait since earlier, newest first, keeping the rows' order", () => {
    const lines = standOwnAsks([row("a", 300), row("b", 100)], [ask(1, 50), ask(2, 200), ask(3, 400)], "local", (r) => r.device, (r) => r.since);
    expect(names(lines)).toEqual(["ask 3", "a", "ask 2", "b", "ask 1"]);
  });

  it("lets every ask stand before a row that waits since no time", () => {
    const lines = standOwnAsks([row("blocked", null), row("a", 300)], [ask(1, 50), ask(2, 200)], "local", (r) => r.device, (r) => r.since);
    expect(names(lines)).toEqual(["ask 2", "ask 1", "blocked", "a"]);
  });

  it("draws device by device, the front device's first", () => {
    const lines = standOwnAsks([row("far", 900, "mini"), row("near", 100)], [ask(1, 500, "mini"), ask(2, 50)], "local", (r) => r.device, (r) => r.since);
    expect(names(lines)).toEqual(["near", "ask 2", "far", "ask 1"]);
  });
});

// with-hide/hide issue 3802: a thread whose mission asks is that question's one 내 차례 line, on the desktop and the phone alike.
describe("deskAskLine", () => {
  it("names a thread's mission and its question, or what it asks when it is no decision", () => {
    const t = initializeInterfaceI18n("ko").getFixedT(null, "translation");
    expect(deskAskLine({ ask: { kind: "mission", mission: "mission-140", title: "제보 8건", line: "바깥 파일을 어디까지 보여 줄까요?" } }, t)).toBe("M140 · 바깥 파일을 어디까지 보여 줄까요?");
    expect(deskAskLine({ ask: { kind: "mission", mission: "imported", title: "제보 8건" } }, t)).toBe("제보 8건 · 미션이 묻는 것");
  });

  // with-hide/hide issue 3838: a session's call stands in the thread's tray too; a letter it left unanswered has no line.
  it("names a session and what it asks, or the session alone for a letter left unanswered", () => {
    const t = initializeInterfaceI18n("ko").getFixedT(null, "translation");
    expect(deskAskLine({ ask: { kind: "session", name: "outside-files", line: "계정을 고르세요" } }, t)).toBe("outside-files · 계정을 고르세요");
    expect(deskAskLine({ ask: { kind: "session", name: "outside-files", line: "" } }, t)).toBe("outside-files");
  });

  // with-hide/hide issue 3841: a session stopped on a screen only a person ends is said by what stopped it, as its row says it.
  it("names a session stopped on a screen by what stopped it, in every language", () => {
    const ko = initializeInterfaceI18n("ko").getFixedT(null, "translation");
    const en = initializeInterfaceI18n("en").getFixedT(null, "translation");
    const stop = { kind: "session", name: "outside-files", line: "", subject: { cause: "screen", asks: "another_account" } } as const;
    expect(deskAskLine({ ask: stop }, ko)).toBe("outside-files · 다른 계정 세션이라 멈췄어요");
    expect(deskAskLine({ ask: stop }, en)).toBe("outside-files · Stopped: this session belongs to another account");
  });
});

// mission-147: a thread at work stands for the mission it started, so its row's time is since it or that mission's
// Conductor last moved (`moved_at_unix_ms`), the Conductor's own row having said so; an older core sends only its own.
describe("a thread at work in 작업 중", () => {
  const row = (extra: Partial<DeskThreadRow>) => ({ number: 1, last_at_unix_ms: 100, state: "working", mark: "waiting", ...extra }) as DeskThreadRow;
  const at = (one: DeskThreadRow) => {
    const threads = { rows: [one], live_rows: [] } as unknown as DeskThreadsSection;
    const notices = { items: [notice("bot_thread_working", { kind: "bot", device: "local", bot: "hide", thread: 1 }, "working")], tiles: [] };
    const [work] = listedWorks(notices, threads, "local");
    return work?.kind === "desk_thread" ? work.ask.since_unix_ms : null;
  };
  it("stands since its mission last moved, else since it did", () => {
    expect(at(row({ moved_at_unix_ms: 900 }))).toBe(900);
    expect(at(row({}))).toBe(100);
  });
});

// mission-147, verify round 1: a session's prompt that left no words (a native approval) is said by what it waits on.
describe("a session's 내 차례 line with no words", () => {
  it("names what it waits on after the session", () => {
    const t = ((key: string) => key) as never;
    expect(deskAskLine({ ask: { kind: "session", name: "conductor", line: "", asks: "approval" } }, t)).toBe("conductor · desk.list.child.hold.approval");
    expect(deskAskLine({ ask: { kind: "session", name: "conductor", line: "Allow git push?", asks: "approval" } }, t)).toBe("conductor · Allow git push?");
  });
});

// mission-147: a thread to read for a mission's end stands by when the mission closed, not by an older reply.
describe("a thread to read", () => {
  it("stands by its reply, or its mission's end when later", () => {
    expect(deskReadSince({ last_reply_at_unix_ms: 200, last_at_unix_ms: 300 })).toBe(200);
    expect(deskReadSince({ last_reply_at_unix_ms: 200, last_at_unix_ms: 300, ended_at_unix_ms: 900 })).toBe(900);
  });
});

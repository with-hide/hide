import { describe, expect, it } from "vitest";
import { gatherGroups, groupLines, hostLine, listScopeOf, rowsShown, type KindRows } from "./gather";
import type { PhoneBotAsk } from "./protocol";
import type { AgentGroup, GroupRow, PhoneAgent } from "./protocol";

function row(pane: string, changed: number | null, over: Partial<PhoneAgent> = {}): GroupRow {
  return { kind: "agent", device_id: "d", pane_id: pane, root_pane_id: pane, group: "needs_you", mark: "turn", wait: null, descendants_working: 0, agent_kind: "claude", title: pane, place: null, device_label: null, changed_at_unix_ms: changed, line: null, status_code: "waiting", demand: "none", emphasized: true, holds_notification: true, ...over };
}

const mac = { room: "a".repeat(43), name: "MacBook" };
const mini = { room: "b".repeat(43), name: "맥미니" };
const panes = (rows: readonly { row: GroupRow }[]) => rows.map(({ row: r }) => (r.kind === "agent" ? r.pane_id : r.sleep_id));

// PRD device-connect-iroh B55: every paired computer's groups in one place, each row with its computer.
describe("gatherGroups", () => {
  it("joins each computer's rows newest first, adds their counts and keeps each computer's own fold", () => {
    const macGroups: AgentGroup[] = [
      { group: "needs_you", count: 3, rows: [row("mac-new", 300), row("mac-old", 100)], more: [row("mac-folded", 50)] },
      { group: "working", count: 1, rows: [row("mac-working", 400, { group: "working" })] },
    ];
    const miniGroups: AgentGroup[] = [
      { group: "needs_you", count: 1, rows: [row("mini", 200)] },
      { group: "done", count: 1, rows: [row("mini-done", 10, { group: "done" })] },
      { group: "seen", count: 3, rows: [row("mini-seen", 5, { group: "seen" })], more: [row("mini-seen-old", 1, { group: "seen" })], more_asleep: 2 },
    ];
    const gathered = gatherGroups([{ host: mac, here: true, groups: macGroups }, { host: mini, here: false, groups: miniGroups }]);
    expect(gathered.map((group) => group.group)).toEqual(["needs_you", "done", "working", "seen"]);
    const needs = gathered[0]!;
    expect(needs.count).toBe(4);
    expect(panes(needs.rows)).toEqual(["mac-new", "mini", "mac-old"]);
    expect(needs.rows.map((item) => item.host.name)).toEqual(["MacBook", "맥미니", "MacBook"]);
    expect(needs.rows.map((item) => item.here)).toEqual([true, false, true]);
    expect(panes(needs.more)).toEqual(["mac-folded"]);
    expect(gathered[1]!.rows[0]!.host).toBe(mini);
    expect(panes(gathered[2]!.rows)).toEqual(["mac-working"]);
    expect(gathered[3]!.moreAsleep).toBe(2);
  });

  it("carries every group in list order and leaves out only groups no computer has", () => {
    const only = gatherGroups([
      { host: mac, here: true, groups: [{ group: "working", count: 2, rows: [row("w", 2, { group: "working" })] }, { group: "seen", count: 1, rows: [row("s", 1, { group: "seen" })] }] },
      { host: mini, here: false, groups: [{ group: "revisit", count: 1, rows: [row("r", 3, { group: "revisit" })] }] },
    ]);
    expect(only.map((group) => group.group)).toEqual(["revisit", "working", "seen"]);
    expect(gatherGroups([{ host: mac, here: true, groups: [] }])).toEqual([]);
  });

  it("keeps each computer's rows in the order its core stood them, whenever each moved", () => {
    const gathered = gatherGroups([
      { host: mac, here: true, groups: [{ group: "needs_you", count: 2, rows: [row("asked-last", 100), row("asked-first", 300)] }] },
      { host: mini, here: false, groups: [{ group: "needs_you", count: 1, rows: [row("mini", 200)] }] },
    ]);
    expect(panes(gathered[0]!.rows)).toEqual(["mini", "asked-last", "asked-first"]);
  });

  // mission-131: each core writes where a row's task stands (`tasks::Standing::key`), so two computers' rows mix in the desktop
  // 태스크 list's order, a 내 차례 row by when it asked, not by when its state last changed.
  it("mixes two computers' rows by the standing each core wrote, whenever each last changed", () => {
    const gathered = gatherGroups([
      { host: mac, here: true, groups: [{ group: "needs_you", count: 2, rows: [row("mac-asked-later", 100, { standing: "00|1" }), row("mac-asked-earlier", 900, { standing: "00|3" })] }] },
      { host: mini, here: false, groups: [{ group: "needs_you", count: 1, rows: [row("mini-asked-between", 50, { standing: "00|2" })] }] },
    ]);
    expect(panes(gathered[0]!.rows)).toEqual(["mac-asked-later", "mini-asked-between", "mac-asked-earlier"]);
  });

  it("puts a row the core has no time for after every timed one", () => {
    const gathered = gatherGroups([
      { host: mac, here: true, groups: [{ group: "needs_you", count: 1, rows: [row("untimed", null)] }] },
      { host: mini, here: false, groups: [{ group: "needs_you", count: 1, rows: [row("timed", 1)] }] },
    ]);
    expect(panes(gathered[0]!.rows)).toEqual(["timed", "untimed"]);
  });
});

// PRD device-connect-iroh D-69, B62: each other computer says its own state, and a list that arrived needs no line.
// Operator decision 2026-12-07: the phone stands its own lines among a group's rows by the desktop 태스크 list's rule (`standItems`).
describe("groupLines", () => {
  const face = { id: "deploy", name: "Deploy", default: false, look: null };
  const ask = (id: string, since: number): PhoneBotAsk => ({ id, thread: 1, bot: "deploy", title: id, since_unix_ms: since, ask: { kind: "bot", line: "?" } });
  const asks = (kind: "desk_asks" | "desk_rests", group: "needs_you" | "seen", ...rows: PhoneBotAsk[]): { own: KindRows } => ({ own: { kind, group, rows: rows.map((one) => ({ ask: one, bot: face, room: face.id })) } });
  const drawn = ({ runs }: ReturnType<typeof groupLines<GroupRow, { own: KindRows }>>) => runs.map((run) => ("rows" in run ? run.rows.map((r) => (r.kind === "agent" ? r.pane_id : r.sleep_id)) : run.own.own.rows.map((one) => ("ask" in one ? one.ask.id : ""))));

  it("stands 내 차례's items by when each row's request began, newest first, and keeps neighbours in one run", () => {
    const rows = [row("new", null, { request_since_unix_ms: 300 }), row("old", null, { request_since_unix_ms: 100 })];
    expect(drawn(groupLines("needs_you", rows, [asks("desk_asks", "needs_you", ask("a", 200), ask("b", 250))], (r) => r))).toEqual([["new"], ["b", "a"], ["old"]]);
    // A block waits since no time: every item left stands before it.
    expect(drawn(groupLines("needs_you", [row("block", 500)], [asks("desk_asks", "needs_you", ask("a", 200))], (r) => r))).toEqual([["a"], ["block"]]);
  });

  it("stands 쉬는 중's items by the time each row shows, an item of a row's own time before it", () => {
    const rows = [row("rest", null, { group: "seen", turn: { started_at_unix_ms: 200 } as PhoneAgent["turn"] }), row("older", null, { group: "seen", turn: { started_at_unix_ms: 50 } as PhoneAgent["turn"] })];
    expect(drawn(groupLines("seen", rows, [asks("desk_rests", "seen", ask("same", 200), ask("mid", 100))], (r) => r))).toEqual([["same"], ["rest"], ["mid"], ["older"]]);
  });

  it("folds an item that stands among folded rows with them, and counts it in the fold", () => {
    const rest = (pane: string, at: number) => row(pane, null, { group: "seen", turn: { started_at_unix_ms: at } as PhoneAgent["turn"] });
    const owns = [asks("desk_rests", "seen", ask("read", 150))];
    // 쉬는 중 folded whole: the read question folds too.
    const closed = groupLines("seen", [rest("a", 200), rest("b", 100)], owns, (r) => r, 0);
    expect(drawn(closed)).toEqual([]);
    expect(closed.folded).toBe(3);
    // Opened, it stands among them.
    const opened = groupLines("seen", [rest("a", 200), rest("b", 100)], owns, (r) => r);
    expect(drawn(opened)).toEqual([["a"], ["read"], ["b"]]);
    expect(opened.folded).toBe(0);
    // One row open: what stands up to it stays, the rest folds.
    const one = groupLines("seen", [rest("a", 200), rest("b", 100)], [asks("desk_rests", "seen", ask("new", 300), ask("read", 150))], (r) => r, 1);
    expect(drawn(one)).toEqual([["new"], ["a"]]);
    expect(one.folded).toBe(2);
    // A read question with no agent row beside it folds alone.
    const alone = groupLines("seen", [], owns, (r: GroupRow) => r, 0);
    expect(drawn(alone)).toEqual([]);
    expect(alone.folded).toBe(1);
  });

  it("leads any other group's rows with its items, which stand by no time there", () => {
    expect(drawn(groupLines("done", [row("done", 900, { group: "done" })], [asks("desk_asks", "needs_you", ask("a", 1))], (r) => r))).toEqual([["a"], ["done"]]);
  });
});

describe("rowsShown", () => {
  it("opens and folds 쉬는 중 whole by the phone's own choice, whatever the computer folded", () => {
    for (const seen of [{ group: "seen", rows: [], more: [1, 2] }, { group: "seen", rows: [1], more: [2] }, { group: "seen", rows: [] }] as const) {
      expect([rowsShown(seen, true, false), rowsShown(seen, false, true)]).toEqual([undefined, 0]);
    }
  });

  it("keeps the first rows of another group an older computer folded until its fold was opened", () => {
    const working = { group: "working", rows: [1, 2, 3], more: [4] } as const;
    expect([rowsShown(working, true, false), rowsShown(working, false, true)]).toEqual([3, undefined]);
    expect(rowsShown({ group: "working", rows: [1] }, false, false)).toBeUndefined();
  });
});

describe("hostLine", () => {
  it("names why another computer's rows are not there", () => {
    expect(hostLine(undefined)).toBe("connecting");
    expect(hostLine({ online: true, lastSeen: 1 })).toBe("connecting");
    expect(hostLine({ online: false, lastSeen: 1 })).toBe("offline");
    expect(hostLine({ online: false, lastSeen: null, protocolMismatch: 6 })).toBe("update");
    expect(hostLine({ online: true, lastSeen: 1, gathered: [] })).toBeNull();
  });

  it("says nothing of a short loss whose rows still stand, and then what the open computer's own line says", () => {
    const lost = (away: "retrying" | "reconnecting" | "unreachable") => hostLine({ online: false, lastSeen: 1, away, gathered: [] });
    expect([lost("retrying"), lost("reconnecting"), lost("unreachable")]).toEqual([null, "connecting", "offline"]);
    expect(hostLine({ online: false, lastSeen: 1, away: "retrying" })).toBe("connecting");
  });
});

describe("listScopeOf", () => {
  it("shows every computer unless the address asks for this one alone", () => {
    expect(listScopeOf(new URLSearchParams("host=x"))).toBe("all");
    expect(listScopeOf(new URLSearchParams("host=x&one=1"))).toBe("one");
  });
});

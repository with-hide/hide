import { describe, expect, it } from "vitest";
import { legacyAgentRow } from "../test/legacyAgentRow";
import type { BoardRow } from "./projectBoard";
import type { Checkout, Tab } from "./snapshot";
import { asleepThreadsKey, drawnCollection, drawnSegments, sidebarNamedGroups, sidebarTabGroups, threadFoldKey } from "./sidebarTabs";

const agent = (id: string, device_id = "local") => legacyAgentRow({ id, pane_id: id, device_id, identity_label: id, agent_kind: "codex", group: "working" });
const tab = (id: string, panes: string[]): Tab => ({ id, label: "Automatic task label", sidebar: { manual_name: null, number: Number(id.slice(1)), named_by_operator: false }, panes: panes.map((id) => ({ id })) } as Tab);
const checkout = (tabs: Tab[]) => ({ id: "c", tabs } as Checkout);
const row = (id: string, depth = 0): BoardRow => ({ agent: agent(id), depth });

describe("Projects sidebar tab groups", () => {
  it("draws a guide for every tab in both unnamed and named collections, and a tab line only for a tab holding no agent", () => {
    const tabs = [tab("t1", ["a"]), tab("t2", ["b", "child"]), tab("t3", ["shell"]), { ...tab("t4", ["c"]), sidebar: { number: 4, manual_name: "Review", named_by_operator: true, focused_pane_id: "", program: null } }];
    const base = { ...checkout(tabs), agent_groups: { selected: null, drafts: [], groups: [{ id: null, name: null, tabs: ["t1", "t2"] }, { id: "review", name: "Review", tabs: ["t3", "t4"] }], start_receipts: [] } };
    const agents = [agent("a"), agent("b"), agent("child"), agent("c")];
    const groups = sidebarNamedGroups(base, sidebarTabGroups(base, "local", [row("a"), row("b"), row("child", 1), row("c")], agents));
    expect(groups.flatMap((group) => group.segments.map((segment) => [segment.tab?.id, segment.count, segment.glyph, segment.line]))).toEqual([["t1", 1, true, false], ["t2", 2, true, false], ["t3", 0, true, true], ["t4", 1, true, false]]);
    const next = { ...base, tabs: tabs.map((tab) => tab.id === "t2" ? { ...tab, panes: tab.panes.slice(0, 1) } : tab) };
    const remaining = agents.filter((row) => row.pane_id !== "child");
    const updated = sidebarNamedGroups(next, sidebarTabGroups(next, "local", [row("a"), row("b"), row("c")], remaining));
    expect(updated[0]!.segments.map((segment) => [segment.tab?.id, segment.glyph, segment.line])).toEqual([["t1", true, false], ["t2", true, false]]);
  });

  it("draws no line for a checkout's only tab while it holds no agent and nothing tells it apart, and draws it again once something does", () => {
    const lines = (tabs: Tab[], groups: NonNullable<Checkout["agent_groups"]>["groups"], drafts: string[] = []) => {
      const value = { ...checkout(tabs), agent_groups: { selected: null, drafts, groups } } as Checkout;
      const agents = tabs.flatMap((tab) => tab.panes.filter((pane) => !pane.id.endsWith("shell")).map((pane) => agent(pane.id)));
      return sidebarNamedGroups(value, sidebarTabGroups(value, "local", agents.map((row) => ({ agent: row, depth: 0 })), agents)).flatMap((group) => group.segments.filter((segment) => segment.line).map((segment) => segment.tab?.id));
    };
    const shell = tab("t1", ["t1-shell"]);
    const bot = { id: "b", name: "리뷰 봇", tabs: [], role: "desk" as const, bot: "b1", threads: [] };
    // The checkout's row opens its one terminal tab, so `Tab 1` under it says nothing more: also beside an automation run's tab or a bot with no thread.
    expect(lines([shell], [{ id: null, name: null, tabs: ["t1"] }])).toEqual([]);
    expect(lines([shell, { ...tab("t2", ["run"]), automation: true }], [{ id: null, name: null, tabs: ["t1", "t2"] }])).toEqual([]);
    expect(lines([shell], [{ id: null, name: null, tabs: ["t1"] }, bot])).toEqual([]);
    // A second tab, a draft, the operator's name or the operator's own group gives the line something to tell apart.
    expect(lines([shell, tab("t2", ["a"])], [{ id: null, name: null, tabs: ["t1", "t2"] }])).toEqual(["t1"]);
    expect(lines([shell], [{ id: null, name: null, tabs: ["t1", "draft"] }], ["draft"])).toEqual(["t1"]);
    expect(lines([{ ...shell, sidebar: { manual_name: "서버 로그", number: 1, named_by_operator: true, focused_pane_id: "", program: null } }], [{ id: null, name: null, tabs: ["t1"] }])).toEqual(["t1"]);
    expect(lines([shell], [{ id: null, name: null, tabs: [] }, { id: "work", name: "작업", tabs: ["t1"] }])).toEqual(["t1"]);
  });

  it("orders complete root subtrees by tabs and keeps cross-tab descendants under their root", () => {
    const tabs = [tab("t1", ["a", "b", "shell"]), tab("t2", ["child", "c"]), tab("t3", ["d", "other-child"])];
    const rows = [row("c"), row("a"), row("child", 1), row("b")];
    const groups = sidebarTabGroups(checkout(tabs), "local", rows, [agent("a"), agent("b"), agent("child"), agent("c"), agent("d"), agent("other-child")]);
    expect(groups.map((group) => [group.tab?.id, group.count, group.rows.map((value) => value.agent.pane_id)])).toEqual([["t1", 2, ["a", "child", "b"]], ["t2", 2, ["c"]]]);
    expect(groups.every((group) => group.glyph)).toBe(true);
  });

  it("counts physical agents independently of rendered roots, shell panes, devices and child disclosure", () => {
    const groups = sidebarTabGroups(checkout([tab("t1", ["a", "child", "shell", "remote"])]), "local", [row("a")], [agent("a"), agent("child"), agent("remote", "mini")]);
    expect(groups[0]).toMatchObject({ count: 2, glyph: true });
    expect(groups[0]!.rows).toHaveLength(1);
  });

  it("keeps an unnamed and a named tab's guide through 2 -> 1 -> 2, and draws no tab line while it holds an agent", () => {
    const at = (base: Tab, panes: string[]) => sidebarTabGroups(checkout([{ ...base, panes: panes.map((id) => ({ id })) as Tab["panes"] }]), "local", panes.map((id) => row(id)), panes.map((id) => agent(id)))[0]!;
    const unnamed = tab("t1", ["a", "b"]);
    expect(at(unnamed, ["a", "b"])).toMatchObject({ glyph: true, line: false });
    expect(at(unnamed, ["a"])).toMatchObject({ count: 1, glyph: true, line: false });
    expect(at(unnamed, ["a", "b"])).toMatchObject({ count: 2, glyph: true, line: false });
    const named = { ...unnamed, sidebar: { manual_name: "긴 한국어 탭 이름", number: 1, named_by_operator: true, focused_pane_id: "", program: null } };
    expect(at(named, ["a", "b"])).toMatchObject({ glyph: true, line: false });
    expect(at(named, ["a"])).toMatchObject({ count: 1, glyph: true, line: false, tab: { sidebar: { manual_name: "긴 한국어 탭 이름" } } });
    expect(at(named, ["a", "b"])).toMatchObject({ count: 2, glyph: true });
  });

  it("keeps the segment of a tab the operator named when its last agent is gone, and drops an unnamed, spawn-named or delegated one", () => {
    const named = (id: string, { delegated = false, byOperator = true } = {}): Tab => ({ ...tab(id, [`${id}-shell`]), sidebar: { manual_name: `name ${id}`, number: 1, named_by_operator: byOperator, focused_pane_id: "", program: null }, delegated });
    const tabs = [tab("t1", ["a"]), named("t2"), tab("t3", ["t3-shell"]), named("t4", { delegated: true }), named("t5", { byOperator: false })];
    const groups = sidebarTabGroups(checkout(tabs), "local", [row("a")], [agent("a")]);
    expect(groups.map((group) => [group.tab?.id, group.rows.length, group.count, group.glyph])).toEqual([["t1", 1, 1, true], ["t2", 0, 0, true]]);
  });

  it("leaves an automation run's tab and its agent out of the tree, also when a collection lists it", () => {
    const tabs = [tab("t1", ["a"]), { ...tab("t2", ["run"]), automation: true }];
    const segments = sidebarTabGroups(checkout(tabs), "local", [row("a"), row("run")], [agent("a"), agent("run")]);
    expect(segments.map((group) => group.tab?.id)).toEqual(["t1"]);
    const listed = { ...checkout(tabs), agent_groups: { selected: null, drafts: [], groups: [{ id: null, name: null, tabs: ["t1", "t2"] }], start_receipts: [] } } as Checkout;
    expect(sidebarNamedGroups(listed, segments)[0]!.segments.map((group) => group.tab?.id)).toEqual(["t1"]);
  });

  it("leaves partial legacy snapshots readable without fabricating a tab name", () => {
    const legacy = { ...tab("t1", ["a", "b"]), sidebar: undefined as never };
    expect(sidebarTabGroups(checkout([legacy]), "local", [row("a"), row("b")], [agent("a"), agent("b")])[0]).toMatchObject({ glyph: false });
    expect(sidebarTabGroups(checkout([tab("t1", [])]), "local", [row("unplaced")], [agent("unplaced")])[0]).toMatchObject({ tab: null, glyph: false });
  });

  // Mission-132, final.html ⑤ and ⑧: a bot group's thread tab folds its sessions under its head, and the thread tabs
  // whose sessions all sleep fold into one `잠든 스레드 n` line at the group's end, by a project's sleeping fold's rule:
  // folded each time, and once opened open until one of them wakes.
  it("folds a bot group's sleeping thread tabs into one line at its end, open until one of them wakes", () => {
    const asleep = (id: string) => legacyAgentRow({ id, pane_id: id, identity_label: id, agent_kind: "claude", mark: "asleep", status_code: "sleeping", sleep: { since_unix_ms: 1 } as never });
    const tabs = [tab("t5", ["a"]), tab("t9", ["b"]), tab("t16", ["c"]), tab("t1", ["d"])];
    const groups = { selected: null, drafts: [], groups: [{ id: null, name: null, tabs: ["t1"] }, { id: "bot", name: "Hide", role: "desk", bot: "hide", tabs: ["t5", "t9", "t16"], threads: [{ thread: 5, tab_id: "t5" }, { thread: 9, tab_id: "t9" }, { thread: 16, tab_id: "t16" }] }] };
    const value = { ...checkout(tabs), agent_groups: groups } as unknown as Checkout;
    const drawn = (rows: BoardRow[], agents: ReturnType<typeof agent>[], closed: ReadonlySet<string>) => {
      const collections = sidebarNamedGroups(value, sidebarTabGroups(value, "local", rows, agents));
      return collections.map((collection) => drawnCollection(value, "local", collection, closed));
    };
    const sleeping = [asleep("a"), agent("b"), asleep("c"), asleep("d")];
    const rows = sleeping.map((one) => ({ agent: one, depth: 0 }));
    const [ungrouped, bot] = drawn(rows, sleeping, new Set());
    expect(ungrouped!.asleep, "only a bot's group folds its sleeping tabs").toBeNull();
    expect(bot!.segments.map((entry) => [entry.thread, entry.open])).toEqual([[9, true]]);
    expect(bot!.asleep).toMatchObject({ open: false, key: asleepThreadsKey("local", "c", "bot", [5, 16]) });
    expect(bot!.asleep!.segments.map((entry) => entry.thread)).toEqual([5, 16]);
    expect(drawnSegments(bot!).map((segment) => segment.tab?.id), "a folded line draws none of its sessions").toEqual(["t9"]);
    const opened = new Set([asleepThreadsKey("local", "c", "bot", [5, 16])]);
    expect(drawnSegments(drawn(rows, sleeping, opened)[1]!).map((segment) => segment.tab?.id)).toEqual(["t9", "t5", "t16"]);
    // #5 wakes: it stands in its place again, and the line that held #16 alone starts folded.
    const woken = [agent("a"), agent("b"), asleep("c"), asleep("d")];
    const after = drawn(woken.map((one) => ({ agent: one, depth: 0 })), woken, opened)[1]!;
    expect(after.segments.map((entry) => entry.thread)).toEqual([5, 9]);
    expect(after.asleep).toMatchObject({ open: false });
    // A thread tab's own fold takes its sessions out of the drawing and keeps its head.
    const folded = drawn(woken.map((one) => ({ agent: one, depth: 0 })), woken, new Set([threadFoldKey("local", "c", "t9")]))[1]!;
    expect(folded.segments.map((entry) => [entry.thread, entry.open])).toEqual([[5, true], [9, false]]);
    expect(drawnSegments(folded).map((segment) => segment.tab?.id)).toEqual(["t5"]);
  });
});

it("draws no line for a tab whose session is pinned and so stands under the project's row (issue 3587)", () => {
  const held = { ...checkout([tab("t1", ["lead"]), tab("t2", ["worker"]), tab("t3", ["shell"])]), agent_groups: { selected: null, drafts: [], groups: [{ id: null, name: null, tabs: ["t1", "t2", "t3"] }] } } as unknown as Parameters<typeof sidebarNamedGroups>[0];
  const agents = [{ ...agent("lead"), pinned_at_unix_ms: 1 }, agent("worker")];
  const tabs = (of: typeof agents) => sidebarNamedGroups(held, sidebarTabGroups(held, "local", [row("worker")], of), of)[0]!.segments.map((segment) => segment.tab?.id);
  expect(tabs(agents)).toEqual(["t2", "t3"]);
  expect(tabs([agent("lead"), agent("worker")])).toEqual(["t1", "t2", "t3"]);
});

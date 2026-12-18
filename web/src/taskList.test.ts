import { describe, expect, it } from "vitest";
import type { OwnGroups, TaskCardScope, StateGroup, TaskState } from "./agentScope";
import type { MissionAsk } from "./missions";
import { automationOwnAsks, listedRests, missionOwnAsks, ownAskGroup, type AutomationLook, type OwnAsk } from "./ownAsks";
import type { Notices } from "./notices";
import type { AgentRow, DeskThreadsSection, Workspace } from "./snapshot";
import { taskList } from "./taskList";

// Operator decision 2026-12-03: 내 차례 holds only the operator's work, so a
// once automation's ended run stands in 읽을 것 beside the finished tasks,
// while a mission's own ask stays in 내 차례. Each item stands in the group
// its scope's core counts it in (`own_groups`), which the item carries.

const project = { id: "p", label: "repo", device_id: "local", path: "/repo", checkouts: [{ id: "c", path: "/repo" }] } as unknown as Workspace;
const agent = (pane: string): AgentRow => ({ pane_id: pane, identity_label: pane, agent_kind: "claude", state: { request_since: null } }) as unknown as AgentRow;
/** A card in `group`, whose state is the group's own unless a block or a wait says otherwise. */
const card = (root: string, group: StateGroup, state: TaskState = group): TaskCardScope => ({ root, state, group, members: [root], checkouts: ["c"], recency: "" });
const groups: OwnGroups = { mission_asks: "needs_you", automation_asks: "needs_you", automation_looks: "done", desk_asks: "needs_you" };
const missionAsk = { mission: { id: "m1", title: "Ship it", workspace_id: "p", device_id: "local" }, since_unix_ms: 5 } as unknown as MissionAsk;
const lookAsk = { automation: { id: "once" }, run: null, since_unix_ms: 4, device_id: "local" } as unknown as AutomationLook;
const [mission] = missionOwnAsks(groups, [missionAsk]) as [OwnAsk];
const [look] = automationOwnAsks(groups, [], [lookAsk]) as [OwnAsk];

describe("a once automation's result", () => {
  const cards = [card("ask", "needs_you"), card("read", "done")];
  const rows = new Map(cards.map((c) => [c.root, agent(c.root)]));
  const asks: OwnAsk[] = [mission, look];

  it("stands in 읽을 것 and a mission's ask in 내 차례 in 상태별", () => {
    const list = taskList({ cards } as never, "local", rows, [project], "status", [], asks);
    const band = (state: string) => list.groups.find((group) => group.state === state)!.bands[0]!;
    expect(band("needs_you").asks).toEqual([mission]);
    expect(band("done").asks).toEqual([look]);
  });

  it("opens 읽을 것 on its own, with no 내 차례, when nothing else is there", () => {
    const list = taskList({ cards: [] } as never, "local", new Map(), [project], "status", [], [look]);
    expect(list.groups.map((group) => group.state)).toEqual(["done"]);
  });

  it("stands in the 읽을 것 band of no project in 프로젝트별, which does not count as asking", () => {
    const list = taskList({ cards: [] } as never, "local", new Map(), [project], "project", [], [look]);
    expect(list.groups.map((group) => [group.project?.id ?? null, group.bands.map((band) => band.state)])).toEqual([[null, ["done"]]]);
    expect(list.groups[0]?.counts).toEqual({ done: 1 });
  });

  it("stands where the core's own_groups puts it, a section of its own included, and a scope not yet published lists none", () => {
    const moved = automationOwnAsks({ ...groups, automation_looks: "needs_you" }, [], [lookAsk]);
    const list = taskList({ cards: [] } as never, "local", new Map(), [project], "status", [], moved);
    expect(list.groups.map((group) => [group.state, group.bands[0]!.asks.map((own) => own.kind)])).toEqual([["needs_you", ["automation_look"]]]);
    expect(automationOwnAsks(undefined, [], [lookAsk])).toEqual([]);
  });
});

// Operator 2026-12-04: a Hide Bot line the operator read rests in 쉬는 중 as a read session row does, beside a
// mission's ask that still stands in 내 차례, in no group's band and counted in no 내 차례 number.
describe("a Hide Bot line read", () => {
  const ask = { id: "desk:10:22", thread: 10, bot: "b1", title: "인프런 강의", since_unix_ms: 7, ask: { kind: "question", line: "정해 주세요" } } as const;
  const listed: Notices = { items: [{ kind: "bot_thread_read_question", place: { kind: "bot", device: "local", bot: "b1", thread: 10 }, group: "seen", alerts: { dot: true, count: false, push: false } }], tiles: [] };
  const [rest] = listedRests(listed, null, { resting: [ask] } as unknown as DeskThreadsSection, "local") as [OwnAsk];

  it("rests in 쉬는 중 while a mission still asks in 내 차례", () => {
    expect(ownAskGroup(rest)).toBeNull();
    const list = taskList({ cards: [] } as never, "local", new Map(), [project], "status", [], [mission], [], [rest]);
    expect(list.rests).toEqual([rest]);
    expect(list.groups.flatMap((group) => group.bands.flatMap((band) => band.asks))).toEqual([mission]);
  });
});

// issue 3587: the core puts a pinned task in 고정 and stands it by its pin; the list draws the group first in both views.
it("draws 고정 first, in the core's order, each card in its own state", () => {
  const pinned = (root: string, state: TaskState, at: number): TaskCardScope => ({ root, state, group: "pinned", pinned_at_unix_ms: at, members: [root], checkouts: ["c"], recency: "" });
  const cards = [pinned("lead", "resting", 1), pinned("notes", "working", 2), card("ask", "needs_you"), card("rest", "resting")];
  const rows = new Map(cards.map((one) => [one.root, agent(one.root)]));
  const byState = taskList({ cards } as never, "local", rows, [project], "status");
  expect(byState.groups.map((group) => [group.state, group.entries.map((entry) => entry.card.root)])).toEqual([["pinned", ["lead", "notes"]], ["needs_you", ["ask"]]]);
  expect(byState.resting.map((entry) => entry.card.root)).toEqual(["rest"]);
  const [only] = taskList({ cards } as never, "local", rows, [project], "project").groups;
  expect(only!.bands.map((band) => band.state)).toEqual(["pinned", "needs_you"]);
  expect(only!.counts).toEqual({ pinned: 2, needs_you: 1 });
});

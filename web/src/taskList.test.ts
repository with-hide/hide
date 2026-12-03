import { describe, expect, it } from "vitest";
import type { TaskCardScope, TaskState } from "./agentScope";
import type { MissionAsk } from "./missions";
import type { AutomationLook, OwnAsk } from "./ownAsks";
import type { AgentRow, Workspace } from "./snapshot";
import { taskList } from "./taskList";

// Operator decision 2026-12-03: 내 차례 holds only the operator's work, so a
// once automation's ended run stands in 읽을 것 beside the finished tasks,
// while a mission's own ask stays in 내 차례.

const project = { id: "p", label: "repo", device_id: "local", path: "/repo", checkouts: [{ id: "c", path: "/repo" }] } as unknown as Workspace;
const agent = (pane: string): AgentRow => ({ pane_id: pane, identity_label: pane, agent_kind: "claude", state: { request_since: null } }) as unknown as AgentRow;
const card = (root: string, state: TaskState): TaskCardScope => ({ root, state, members: [root], checkouts: ["c"], recency: "" }) as unknown as TaskCardScope;
const mission = { kind: "mission", ask: { mission: { id: "m1", title: "Ship it", workspace_id: "p", device_id: "local" }, since_unix_ms: 5 } as unknown as MissionAsk } as const satisfies OwnAsk;
const look = { kind: "automation_look", ask: { automation: { id: "once" }, run: null, since_unix_ms: 4, device_id: "local" } as unknown as AutomationLook } as const satisfies OwnAsk;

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
});

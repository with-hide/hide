// 고정 on the phone (issue 3587): the core sends the group and each row's standing, and the bundle draws both as they came.
import { expect, it } from "vitest";
import { gatherGroups } from "./gather";
import { workingCount, type AgentGroup, type GroupRow, type PhoneAgent } from "./protocol";

function row(pane: string, group: PhoneAgent["group"], standing: string): GroupRow {
  return { kind: "agent", device_id: "local", pane_id: pane, root_pane_id: pane, group, mark: "quiet", wait: null, descendants_working: 0, agent_kind: "claude", title: pane, place: null, device_label: null, changed_at_unix_ms: 0, line: null, status_code: "idle", demand: "none", emphasized: false, holds_notification: false, standing } as GroupRow & PhoneAgent;
}

it("keeps 고정 first and in pin order across computers, by each core's standing key", () => {
  const host = (room: string) => ({ room, name: room });
  const gathered = gatherGroups([
    { host: host("a"), here: true, groups: [{ group: "pinned", count: 1, rows: [row("a1", "seen", "!|00000000000000000020")] }] },
    { host: host("b"), here: false, groups: [{ group: "pinned", count: 2, rows: [row("b1", "working", "!|00000000000000000010"), row("b2", "seen", "!|00000000000000000030")] }, { group: "needs_you", count: 1, rows: [row("b3", "needs_you", "00|0")] }] },
  ]);
  expect(gathered.map((group) => group.group)).toEqual(["pinned", "needs_you"]);
  expect(gathered[0]!.rows.map(({ row }) => (row as PhoneAgent).pane_id)).toEqual(["b1", "a1", "b2"]);
});

it("counts a pinned session that works among a computer's working ones", () => {
  const groups: AgentGroup[] = [
    { group: "pinned", count: 2, rows: [row("p1", "working", "!|1"), row("p2", "seen", "!|2")] },
    { group: "working", count: 3, rows: [row("w1", "working", "02|1")] },
  ];
  expect(workingCount(groups)).toBe(4);
});

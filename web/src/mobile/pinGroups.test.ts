// The phone's 고정 group (with-hide/hide#3587): drawn by the bundle from each
// row's pin, first and in pin order, with a row that asks for the operator
// left in 내 차례, and across computers in the gathered view.
import { describe, expect, it } from "vitest";
import { gatherGroups } from "./gather";
import { pinnedFirst, type AgentGroup, type GroupRow, type PhoneAgent } from "./protocol";

function row(pane: string, pinned?: number, changed = 0): GroupRow {
  return { kind: "agent", device_id: "local", pane_id: pane, root_pane_id: pane, group: "seen", mark: "quiet", wait: null, descendants_working: 0, agent_kind: "claude", title: pane, place: null, device_label: null, changed_at_unix_ms: changed, line: null, status_code: "idle", demand: "none", emphasized: false, holds_notification: false, ...(pinned === undefined ? {} : { pinned_at_unix_ms: pinned }) } as GroupRow & PhoneAgent;
}
const panes = (group: AgentGroup | { rows: readonly { row: GroupRow }[] } | undefined) =>
  (group?.rows ?? []).map((entry) => ("row" in entry ? entry.row : entry)).map((entry) => (entry as PhoneAgent).pane_id);

describe("pinnedFirst", () => {
  it("lists pinned rows first in pin order, out of their groups, and leaves 내 차례 alone", () => {
    const groups: AgentGroup[] = [
      { group: "needs_you", count: 1, rows: [row("asking", 1)] },
      { group: "working", count: 2, rows: [row("w1", 30, 9), row("w2")] },
      { group: "seen", count: 2, rows: [row("s1", 20)], more: [row("s2")] },
      { group: "revisit", count: 1, rows: [row("r1", 40)] },
    ];
    const drawn = pinnedFirst(groups);
    expect(drawn.map((group) => [group.group, group.count])).toEqual([["pinned", 3], ["needs_you", 1], ["working", 1], ["seen", 1]]);
    expect(panes(drawn[0])).toEqual(["s1", "w1", "r1"]);
    expect(panes(drawn[1])).toEqual(["asking"]);
    expect(pinnedFirst([{ group: "seen", count: 1, rows: [row("s1")] }]).map((group) => group.group)).toEqual(["seen"]);
  });

  it("keeps pin order across computers in the gathered view, whatever moved last", () => {
    const host = (room: string) => ({ room, name: room });
    const gathered = gatherGroups([
      { host: host("a"), here: true, groups: pinnedFirst([{ group: "seen", count: 1, rows: [row("a1", 20, 1)] }]) },
      { host: host("b"), here: false, groups: pinnedFirst([{ group: "working", count: 1, rows: [row("b1", 10, 99)] }]) },
    ]);
    expect(gathered[0]!.group).toBe("pinned");
    expect(panes(gathered[0])).toEqual(["b1", "a1"]);
  });
});

import { describe, expect, it } from "vitest";
import { relationEntries } from "./lineage";
import type { AgentChip, PaneRow } from "./snapshot";

function chip(pane_id: string): AgentChip {
  return { tone: { kind: "working", read: false }, pane_id, label: pane_id, detail: null, status_word_visible: false, agent_kind: "codex", demand: "none", activity: "working", emphasized: false, mark: "going", status_code: "working", delegated: true, checkout_label: null };
}

describe("the relationship menu", () => {
  it("lists the parent and the other siblings, never the pane's own children", () => {
    const pane = {
      id: "me",
      children: { instrumented: true, uninstrumented_reason: null, uninstrumented_label: null, chips: [chip("kid")] },
      lineage_path: [
        { pane_id: "root", label: "root", siblings: [] },
        { pane_id: "me", label: "me", siblings: [chip("me"), chip("sister")] },
      ],
    } as unknown as PaneRow;
    expect(relationEntries(pane).map((entry) => [entry.relation, entry.paneId])).toEqual([
      ["parent", "root"],
      ["sibling", "sister"],
    ]);
  });
});

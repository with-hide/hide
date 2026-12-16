import { describe, expect, it } from "vitest";
import type { AdNode } from "../agentDesktop";
import { CELL, fingerprintOf, heldByRead, keptRead, pixelsOf, placeArea, sameCells } from "./held";

const button = (name: string, x = 10): AdNode => ({ role: "button", name, available_actions: ["Click"], bounds: { x, y: 10, width: 40, height: 20 } });
const windowOf = (...children: AdNode[]): AdNode => ({ role: "window", bounds: { x: 0, y: 0, width: 400, height: 300 }, children });

describe("holding a press at a place to what the picture showed there", () => {
  it("tells a control by its words at its place, and says it cannot tell rather than guess", () => {
    const kept = keptRead({ app: "x", snapshot_id: "s", complete: true, tree: windowOf(button("Save"), button("Open", 100)) });
    expect(heldByRead(kept, button("Save"))).toBe("same");
    expect(heldByRead(kept, button("Delete"))).toBe("changed");
    // Nothing of its role stood at its place then.
    expect(heldByRead(kept, button("Save", 200))).toBe("changed");
    // A nameless icon says nothing: its pixels tell.
    expect(heldByRead(kept, { ...button(""), name: "" })).toBe("unknown");
    // A read that stopped short may have left it out.
    expect(heldByRead(keptRead({ app: "x", snapshot_id: "s", complete: false, tree: windowOf() }), button("Save"))).toBe("unknown");
    // Two of its role at its place then, one saying its words and one not.
    expect(heldByRead(keptRead({ app: "x", snapshot_id: "s", complete: true, tree: windowOf(button("Save"), button("Undo")) }), button("Save"))).toBe("unknown");
    // A row named by the words inside it: a badge inside it is part of what it says.
    const row = (badge: string): AdNode => ({ role: "treeitem", available_actions: ["Click"], bounds: { x: 0, y: 40, width: 200, height: 28 }, children: [{ role: "statictext", value: "general" }, { role: "statictext", value: badge }] });
    expect(heldByRead(keptRead({ app: "x", snapshot_id: "s", complete: true, tree: windowOf(row("2")) }), row("3"))).toBe("changed");
  });

  it("compares the pixels the part pressed covers and no others", () => {
    const width = 64, height = 32;
    const bitmap = () => new Uint8Array(width * height * 4);
    const then = fingerprintOf(bitmap(), width, height);
    const changed = bitmap();
    // One pixel at (40, 20) changed.
    changed.fill(9, (20 * width + 40) * 4, (20 * width + 41) * 4);
    const now = fingerprintOf(changed, width, height);
    expect(sameCells(then, now, { x: 0, y: 0, width: 40 - CELL, height: 32 })).toBe(true);
    expect(sameCells(then, now, { x: 38, y: 18, width: 4, height: 4 })).toBe(false);
    expect(sameCells(then, fingerprintOf(bitmap(), width, height), { x: 0, y: 0, width, height })).toBe(true);
    // At most the side of a place around the point, inside the part and the picture, in the picture's pixels.
    expect(placeArea({ x: 5, y: 100, unit: "point" }, { x: 0, y: 0, width: 400, height: 300 }, { x: 0, y: 90, width: 200, height: 28 })).toEqual({ x: 0, y: 90, width: 27, height: 28 });
    expect(pixelsOf({ x: 10, y: 20, width: 5, height: 5 }, { width: 800, height: 600, area: { x: 0, y: 0, width: 400, height: 300 } })).toEqual({ x: 20, y: 40, width: 10, height: 10 });
  });
});

import { describe, expect, it } from "vitest";
import type { AdNode } from "../agentDesktop";
import { alike, calledAs, findSameNode, followList, pinList } from "./find";

const at = (y: number, height = 24) => ({ x: 10, y, width: 300, height });
const text = (value: string, y: number): AdNode => ({ role: "statictext", value, bounds: at(y + 2, 18) });

describe("who an element is", () => {
  it("tells a part with no name that takes a click by its words, and nothing that scrolls or takes words", () => {
    const row = (words: string, y: number): AdNode => ({ role: "group", ref_id: `@s:${words}`, available_actions: ["Click"], bounds: at(y), children: [text(words, y)] });
    // Each row inside a wrapper with no name of its own size: by role and place alone every wrapper would be it too.
    const tree: AdNode = { role: "window", bounds: at(0, 600), children: [0, 1, 2].map((n) => ({ role: "group", bounds: at(100 + n * 30), children: [row(`항목 ${n}`, 100 + n * 30)] })) };
    const target = tree.children![1]!.children![0]!;
    expect(calledAs(target)).toBe("항목 1");
    expect(findSameNode(structuredClone(tree), target)?.ref_id).toBe("@s:항목 1");
    // A list, a scroll area and a box are told by their name alone, whatever they hold now.
    for (const node of [{ role: "list", available_actions: ["Click"] }, { role: "scrollarea", available_actions: ["Click", "Scroll"] }, { role: "group", available_actions: ["Click", "Scroll"] }, { role: "textfield", available_actions: ["Click"] }, { role: "group", available_actions: ["Click", "SetValue"] }]) {
      expect(calledAs({ ...node, children: [text("words", 0)] }), node.role).toBe("");
    }
  });

  it("follows a scrolled list with no name by the same name, though what it shows changed", () => {
    const list = (words: string[]): AdNode => ({ role: "list", available_actions: ["Click", "Scroll"], bounds: at(100, 200), children: words.map((one, n) => text(one, 100 + n * 24)) });
    const before: AdNode = { role: "window", bounds: at(0, 600), children: [list(["a", "b"])] };
    const after: AdNode = { role: "window", bounds: at(0, 600), children: [list(["c", "d"])] };
    expect(followList(after, pinList(before, before.children![0]!)).here).toBe(true);
    expect(alike(after, before.children![0]!)).toHaveLength(1);
  });
});

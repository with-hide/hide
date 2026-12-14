import { describe, expect, it } from "vitest";
import { readAskUpdate, type AskBundle } from "../../../../web/src/hostAsk";
import type { AdNode, AdSnapshot, AdWindow } from "./agentDesktop";
import { buildBundle, type BundleInput } from "./bundle";

// A chat window at (100, 50), 800 by 600 points, on one display, with
// another window in front of its lower right corner. The expected bundles
// below are worked out by hand from these rectangles.
const WINDOW: AdWindow & { bounds: { x: number; y: number; width: number; height: number } } = {
  id: "w-35883",
  title: "Chat",
  app_name: "Chat",
  pid: 4242,
  is_focused: true,
  bounds: { x: 100, y: 50, width: 800, height: 600 },
};
const box = (x: number, y: number, width: number, height: number) => ({ x, y, width, height });
const TREE: AdNode = {
  role: "window",
  name: "Chat",
  bounds: box(100, 50, 800, 600),
  children: [
    {
      role: "toolbar",
      bounds: box(100, 55, 800, 30),
      children: [
        { role: "button", ref_id: "@s1:e1", name: "Back", available_actions: ["Click"], bounds: box(110, 60, 30, 20) },
        { role: "textfield", ref_id: "@s1:e2", name: "Address", value: "example.com/chat", bounds: box(150, 60, 300, 20) },
      ],
    },
    {
      role: "webarea",
      name: "Chat",
      bounds: box(100, 90, 800, 560),
      children: [
        {
          role: "list",
          bounds: box(100, 90, 800, 400),
          children: [
            { role: "listitem", bounds: box(100, 100, 800, 40), children: [{ role: "statictext", value: "Hello there", bounds: box(110, 105, 100, 20) }] },
            // Below the window's bottom edge (650): loaded, never shown.
            { role: "listitem", bounds: box(100, 700, 800, 40), children: [{ role: "statictext", value: "Older", bounds: box(110, 705, 80, 20) }] },
          ],
        },
        // Wholly under the window in front.
        { role: "statictext", value: "Behind", bounds: box(650, 450, 100, 20) },
        { role: "textarea", ref_id: "@s1:e3", name: "Message", value: "draft", states: ["focused"], available_actions: ["SetValue"], bounds: box(110, 600, 600, 30) },
        { role: "image" },
      ],
    },
  ],
};
const SNAPSHOT: AdSnapshot = { app: "Chat", snapshot_id: "s1", complete: true, tree: TREE };
const INPUT: BundleInput = {
  kind: "window",
  unit: "point",
  capturedAt: 1_797_250_000_000,
  window: WINDOW,
  snapshot: SNAPSHOT,
  displays: [box(0, 0, 1728, 1117)],
  inFront: [box(600, 400, 400, 300)],
  image: null,
  imageState: "failed",
  textState: "read",
};

describe("the ask bundle", () => {
  it("is a window's text in reading order with bounds, its controls, its focus and what showed", () => {
    const expected: AskBundle = {
      v: 1,
      kind: "window",
      unit: "point",
      capturedAt: 1_797_250_000_000,
      app: { name: "Chat", pid: 4242 },
      window: { id: "w-35883", title: "Chat", bounds: [100, 50, 800, 600], url: "example.com/chat" },
      focus: { ref: "@s1:e3", role: "field", name: "Message", value: "draft" },
      pieces: [
        { role: "toolbar", text: "", depth: 0, bounds: { screen: [100, 55, 800, 30], window: [0, 5, 800, 30] }, visible: true },
        { role: "button", text: "Back", depth: 1, ref: "@s1:e1", bounds: { screen: [110, 60, 30, 20], window: [10, 10, 30, 20] }, visible: true },
        { role: "field", text: "Address", depth: 1, ref: "@s1:e2", value: "example.com/chat", bounds: { screen: [150, 60, 300, 20], window: [50, 10, 300, 20] }, visible: true },
        { role: "webarea", text: "Chat", depth: 0, bounds: { screen: [100, 90, 800, 560], window: [0, 40, 800, 560] }, visible: true },
        { role: "list", text: "", depth: 1, bounds: { screen: [100, 90, 800, 400], window: [0, 40, 800, 400] }, visible: true },
        { role: "item", text: "", depth: 2, bounds: { screen: [100, 100, 800, 40], window: [0, 50, 800, 40] }, visible: true },
        { role: "text", text: "Hello there", depth: 3, bounds: { screen: [110, 105, 100, 20], window: [10, 55, 100, 20] }, visible: true },
        { role: "item", text: "", depth: 2, bounds: { screen: [100, 700, 800, 40], window: [0, 650, 800, 40] }, visible: false },
        { role: "text", text: "Older", depth: 3, bounds: { screen: [110, 705, 80, 20], window: [10, 655, 80, 20] }, visible: false },
        { role: "text", text: "Behind", depth: 1, bounds: { screen: [650, 450, 100, 20], window: [550, 400, 100, 20] }, visible: false },
        { role: "field", text: "Message", depth: 1, ref: "@s1:e3", value: "draft", states: ["focused"], bounds: { screen: [110, 600, 600, 30], window: [10, 550, 600, 30] }, visible: true },
      ],
      elements: [
        { ref: "@s1:e1", role: "button", name: "Back", actions: ["click"], bounds: { screen: [110, 60, 30, 20], window: [10, 10, 30, 20] }, visible: true },
        { ref: "@s1:e2", role: "field", name: "Address", value: "example.com/chat", actions: [], bounds: { screen: [150, 60, 300, 20], window: [50, 10, 300, 20] }, visible: true },
        { ref: "@s1:e3", role: "field", name: "Message", value: "draft", states: ["focused"], actions: ["set-value"], bounds: { screen: [110, 600, 600, 30], window: [10, 550, 600, 30] }, visible: true },
      ],
      image: null,
      completeness: { source: "accessibility", complete: true, lists: [], dropped: { empty: 1 }, text: "read", image: "failed" },
    };
    expect(buildBundle(INPUT)).toEqual(expected);
  });

  it("keeps a region's pieces with how much of each it covers, and counts what lay outside", () => {
    const bundle = buildBundle({ ...INPUT, kind: "region", region: box(105, 100, 200, 30) });
    expect(bundle.region).toEqual({ screen: [105, 100, 200, 30], window: [5, 50, 200, 30] });
    expect(bundle.pieces.map(({ role, text, depth, coverage, covered, confidence }) => ({ role, text, depth, coverage, covered, confidence }))).toEqual([
      { role: "webarea", text: "Chat", depth: 0, coverage: "partial", covered: 0.01, confidence: 0.5 },
      { role: "list", text: "", depth: 1, coverage: "partial", covered: 0.02, confidence: 0.5 },
      { role: "item", text: "", depth: 2, coverage: "partial", covered: 0.19, confidence: 0.5 },
      { role: "text", text: "Hello there", depth: 3, coverage: "full", covered: 1, confidence: 1 },
    ]);
    expect(bundle.elements).toEqual([]);
    expect(bundle.focus).toBeNull();
    // Back, Address, Older, Behind and Message lie outside; the image has no bounds and no words.
    expect(bundle.completeness.dropped).toEqual({ outside: 5, empty: 1 });
  });

  it("drops what did not show, then the oldest lines, past the text cap, and counts both", () => {
    const line = (index: number, y: number): AdNode => ({ role: "statictext", value: `${String(index).padStart(3, "0")}${"x".repeat(997)}`, bounds: box(110, y, 600, 20) });
    // Twenty shown lines and five below the window, a thousand characters each.
    const children = [...Array.from({ length: 20 }, (_, index) => line(index, 60 + index * 25)), ...Array.from({ length: 5 }, (_, index) => line(20 + index, 700 + index * 25))];
    const bundle = buildBundle({ ...INPUT, inFront: [], snapshot: { ...SNAPSHOT, tree: { role: "window", bounds: box(100, 50, 800, 600), children } } });
    // 16,000 characters hold the newest sixteen of the twenty shown.
    expect(bundle.pieces.map((piece) => piece.text.slice(0, 3))).toEqual(Array.from({ length: 16 }, (_, index) => String(index + 4).padStart(3, "0")));
    expect(bundle.completeness.dropped).toEqual({ offscreen: 5, over_budget: 4 });
  });

  it("notes a list the app gave a total for, and a long web list as loaded only, at most ten", () => {
    const rows = (count: number): AdNode[] => Array.from({ length: count }, (_, index) => ({ role: "statictext", value: `row ${index}`, bounds: box(110, 100 + index, 100, 1) }));
    // A table that says it has 80 rows and shows 5, then twelve web lists of 10 to 21 rows and one of 3.
    const table: AdNode = { role: "table", children_count: 80, bounds: box(100, 100, 300, 200), children: rows(5) };
    const lists: AdNode[] = Array.from({ length: 12 }, (_, index) => ({ role: "list", bounds: box(100, 100, 300, 200), children: rows(10 + index) }));
    const web: AdNode = { role: "webarea", bounds: box(100, 90, 800, 560), children: [...lists, { role: "list", bounds: box(100, 100, 300, 200), children: rows(3) }] };
    const bundle = buildBundle({ ...INPUT, snapshot: { ...SNAPSHOT, tree: { role: "window", bounds: box(100, 50, 800, 600), children: [table, web] } } });
    expect(bundle.completeness.lists).toEqual([
      { role: "table", shown: 5, total: 80, range: "complete" },
      ...[21, 20, 19, 18, 17, 16, 15, 14, 13].map((shown) => ({ role: "list", shown, total: null, range: "loaded" })),
    ]);
    expect(bundle.completeness.dropped).toMatchObject({ rows_not_loaded: 75, lists: 3 });
  });

  it("is read back by the page's reader, and another version is refused", () => {
    const bundle = buildBundle(INPUT);
    const update = { session: "p1", picking: true, state: "ready", target: { kind: "window", app: "Chat", title: "Chat" }, bundle, failure: null };
    expect(readAskUpdate(JSON.parse(JSON.stringify(update)))).toEqual(update);
    expect(readAskUpdate({ ...update, bundle: { ...bundle, v: 2 } })).toBeNull();
    expect(readAskUpdate({ ...update, bundle: null })).toBeNull();
  });
});

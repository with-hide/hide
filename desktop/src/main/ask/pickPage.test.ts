import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { describe, expect, it } from "vitest";

/** The overlay page's script run against a stand-in page: its elements, the document's listeners and the bridge. */
function loadPage() {
  const element = () => ({ hidden: false, dataset: {} as Record<string, string>, style: {} as Record<string, string>, textContent: "" });
  const elements = new Map<string, ReturnType<typeof element>>();
  const listeners = new Map<string, (event: unknown) => void>();
  const sent: unknown[][] = [];
  let onState: ((state: unknown) => void) | null = null;
  const context = {
    document: {
      getElementById: (id: string) => elements.get(id) ?? elements.set(id, element()).get(id),
      addEventListener: (type: string, listener: (event: unknown) => void) => listeners.set(type, listener),
      body: { dataset: {} },
    },
    window: { hidePick: { onState: (listener: (state: unknown) => void) => (onState = listener), pointer: (...args: unknown[]) => sent.push(args) } },
    JSON,
    Math,
  };
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../../../static/pick.js"), "utf8"), context);
  const mouse = (type: string, x: number, y: number) => listeners.get(type)!({ clientX: x, clientY: y, button: 0 });
  return { state: (state: unknown) => onState!(state), mouse, sent, elements };
}

const state = (session: string, target = [100, 100, 400, 300]) => ({
  session,
  display: { x: 0, y: 0, width: 1280, height: 800 },
  windows: [{ rect: { x: 100, y: 100, width: 400, height: 300 }, app: "Chat" }],
  target: { kind: "window", rect: { x: target[0], y: target[1], width: target[2], height: target[3] }, app: "Chat" },
  words: { window: "Click", region: "Area" },
  unit: "point",
});

describe("the pick overlay page", () => {
  // Round 2: a window's frame arriving redrew the pick while the operator dragged, and the drag was lost.
  it("ends a drag as one region even when the pick is redrawn between the press and the release", () => {
    const page = loadPage();
    page.state(state("p1"));
    page.mouse("mousedown", 200, 200);
    page.mouse("mousemove", 300, 260);
    page.state(state("p1", [98, 100, 404, 300]));
    page.mouse("mousemove", 400, 300);
    page.mouse("mouseup", 400, 300);
    expect(page.sent).toEqual([["region", 200, 200, 400, 300]]);
  });

  it("forgets a press of an earlier pick session", () => {
    const page = loadPage();
    page.state(state("p1"));
    page.mouse("mousedown", 200, 200);
    page.state(state("p2"));
    page.mouse("mouseup", 400, 300);
    expect(page.sent).toEqual([]);
  });

  it("calls a press that barely moved a click", () => {
    const page = loadPage();
    page.state(state("p1"));
    page.mouse("mousedown", 200, 200);
    page.mouse("mousemove", 202, 201);
    page.mouse("mouseup", 202, 201);
    expect(page.sent).toEqual([["click", 202, 201]]);
  });
});

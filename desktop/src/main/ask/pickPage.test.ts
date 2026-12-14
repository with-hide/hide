import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { describe, expect, it } from "vitest";
import { coordsFor } from "./coords";
import { extractPickElements } from "./pick";
import { buildOverlayState } from "./pickPage";

/** The overlay page's script run against a stand-in page: its elements, the document's listeners and the bridge. */
function loadPage() {
  const element = () => ({ hidden: false, dataset: {} as Record<string, string>, style: {} as Record<string, string>, textContent: "", offsetWidth: 100, offsetHeight: 20 });
  const elements = new Map<string, ReturnType<typeof element>>();
  const listeners = new Map<string, (event: unknown) => void>();
  const sent: unknown[][] = [];
  const classes = new Set<string>();
  const rootDataset: Record<string, string> = {};
  let onState: ((state: unknown) => void) | null = null;
  const context = {
    document: {
      documentElement: {
        dataset: rootDataset,
        classList: {
          toggle: (name: string, force?: boolean) => {
            if (force) classes.add(name);
            else classes.delete(name);
          },
        },
      },
      getElementById: (id: string) => elements.get(id) ?? elements.set(id, element()).get(id),
      addEventListener: (type: string, listener: (event: unknown) => void) => listeners.set(type, listener),
      body: { dataset: {} },
    },
    window: { hidePick: { onState: (listener: (state: unknown) => void) => (onState = listener), pointer: (...args: unknown[]) => sent.push(args) } },
    JSON,
    Math,
    Set,
    Array,
    Object,
    Boolean,
  };
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../../../static/pick.js"), "utf8"), context);
  const mouse = (type: string, x: number, y: number) => listeners.get(type)!({ clientX: x, clientY: y, button: 0 });
  return { state: (state: unknown) => onState!(state), mouse, sent, elements, classes, rootDataset };
}

const state = (session: string, target = [100, 100, 400, 300], extra: Record<string, unknown> = {}) => ({
  session,
  display: { x: 0, y: 0, width: 1280, height: 800 },
  dark: false,
  platform: "darwin",
  windows: [{ id: "w-1", rect: { x: 100, y: 100, width: 400, height: 300 }, app: "Chat", loaded: true, elements: [] }],
  target: { kind: "window", windowId: "w-1", rect: { x: target[0], y: target[1], width: target[2], height: target[3] }, app: "Chat", tag: "Chat · 창" },
  words: { window: "누르면 창 전체", region: "고른 영역", element: "누르면 이것만" },
  unit: "point",
  ...extra,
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
    expect(page.sent).toEqual([["click", 202, 201, "w-1", null]]);
  });

  it("highlights the smallest hovered element with its quiet tag and syncs OS theme and platform", () => {
    const page = loadPage();
    page.state(
      state("p1", [100, 100, 400, 300], {
        dark: true,
        platform: "win32",
        windows: [
          {
            id: "w-1",
            rect: { x: 100, y: 100, width: 400, height: 300 },
            app: "Chat",
            loaded: true,
            elements: [
              { id: "0.0", rect: { x: 140, y: 180, width: 80, height: 28 }, tag: "버튼 · 보내기" },
              { id: "0", rect: { x: 120, y: 150, width: 320, height: 100 }, tag: "목록 · 누르면 이것만" },
            ],
          },
        ],
      }),
    );
    expect(page.classes.has("dark")).toBe(true);
    expect(page.rootDataset.platform).toBe("win32");
    page.mouse("mousemove", 160, 190);
    expect(page.elements.get("hover")!.hidden).toBe(false);
    expect(page.elements.get("hover")!.dataset.kind).toBe("element");
    expect(page.elements.get("hover-label")!.textContent).toBe("버튼 · 보내기");
    expect(page.elements.get("target-tag")!.hidden).toBe(true);
  });

  // Review S3: the host tested a click again in native pixels, and at an edge (150 %) it landed beside what was outlined.
  it("names in a click the window and element it outlines at that point, so the pick is what the hover showed", () => {
    const page = loadPage();
    const elements = [{ id: "0.3", rect: { x: 201, y: 180, width: 21, height: 20 }, tag: "버튼 · 보내기" }];
    page.state(state("p1", [100, 100, 400, 300], { windows: [{ id: "w-1", rect: { x: 100, y: 100, width: 400, height: 300 }, app: "Chat", loaded: true, elements }] }));
    page.mouse("mousemove", 221.5, 190);
    expect(page.elements.get("hover-label")!.textContent).toBe("버튼 · 보내기");
    page.mouse("mousedown", 221.5, 190);
    page.mouse("mouseup", 221.5, 190);
    // Past the outline's last DIP the click names the window alone.
    page.mouse("mousedown", 222.5, 190);
    page.mouse("mouseup", 222.5, 190);
    expect(page.sent).toEqual([
      ["click", 221.5, 190, "w-1", "0.3"],
      ["click", 222.5, 190, "w-1", null],
    ]);
  });

  // Review S5: the pointer moved to another display or over the small window, and the outline stayed, or came back with a late tree.
  it("drops its outline when the pointer leaves this display's overlay, and a later redraw does not bring it back", () => {
    const page = loadPage();
    const elements = [{ id: "0.0", rect: { x: 140, y: 180, width: 80, height: 28 }, tag: "버튼 · 보내기" }];
    const drawn = state("p1", [100, 100, 400, 300], { windows: [{ id: "w-1", rect: { x: 100, y: 100, width: 400, height: 300 }, app: "Chat", loaded: true, elements }] });
    page.state(drawn);
    page.mouse("mousemove", 160, 190);
    expect(page.elements.get("hover")!.hidden).toBe(false);
    page.mouse("mouseout", 160, 190);
    expect(page.elements.get("hover")!.hidden).toBe(true);
    expect(page.elements.get("hover-label")!.hidden).toBe(true);
    page.state(drawn);
    expect(page.elements.get("hover")!.hidden).toBe(true);
  });

  it("lazily requests unread background windows once on hover and highlights immediately when elements arrive", () => {
    const page = loadPage();
    const base = state("p1", [100, 100, 400, 300], {
      windows: [
        { id: "w-1", rect: { x: 100, y: 100, width: 400, height: 300 }, app: "Chat", loaded: true, elements: [] },
        { id: "w-2", rect: { x: 600, y: 100, width: 500, height: 400 }, app: "Aside", loaded: false, elements: [] },
      ],
    });
    page.state(base);
    page.mouse("mousemove", 700, 200);
    page.mouse("mousemove", 710, 205);
    // Only one lazy hover request for w-2, with window outline fallback while loading.
    expect(page.sent).toEqual([["hover", 700, 200, "w-2"]]);
    expect(page.elements.get("hover")!.dataset.kind).toBe("window");
    // When w-2's snapshot arrives, the element under the stationary cursor lights up immediately.
    page.state({
      ...base,
      windows: [
        base.windows[0],
        { id: "w-2", rect: { x: 600, y: 100, width: 500, height: 400 }, app: "Aside", loaded: true, elements: [{ id: "0.1", rect: { x: 680, y: 190, width: 120, height: 30 }, tag: "링크 · 소개" }] },
      ],
    });
    expect(page.elements.get("hover")!.dataset.kind).toBe("element");
    expect(page.elements.get("hover-label")!.textContent).toBe("링크 · 소개");
  });

  it("builds scale-corrected overlay state with localized element tags (Windows 150% DPI)", () => {
    const scale150 = coordsFor("win32", {
      screenToDipRect: (_w, r) => ({ x: Math.round(r.x / 1.5), y: Math.round(r.y / 1.5), width: Math.round(r.width / 1.5), height: Math.round(r.height / 1.5) }),
      dipToScreenRect: (_w, r) => ({ x: Math.round(r.x * 1.5), y: Math.round(r.y * 1.5), width: Math.round(r.width * 1.5), height: Math.round(r.height * 1.5) }),
    });
    const win = { id: "w-1", title: "App", app_name: "Aside", pid: 1, is_focused: true, bounds: { x: 150, y: 150, width: 900, height: 600 } };
    const els = extractPickElements(
      {
        role: "window",
        bounds: win.bounds,
        children: [
          { role: "button", name: "보내기", bounds: { x: 300, y: 300, width: 120, height: 45 } },
          { role: "statictext", value: "다음 주 화요일", bounds: { x: 300, y: 450, width: 300, height: 30 } },
        ],
      },
      win.bounds,
      [{ x: 0, y: 0, width: 2880, height: 1800 }],
      [],
    );
    const t = ((key: string, values?: Record<string, string>) => {
      const map: Record<string, string> = {
        "ask.role.button": "버튼",
        "ask.role.text": "글",
        "native.pick.window": "누르면 창 전체",
        "native.pick.region": "고른 영역",
        "native.pick.element": "누르면 이것만",
      };
      if (key === "ask.target.elementNamed") return `${values!.role} · ${values!.name}`;
      if (key === "ask.target.window") return `${values!.app} · 창`;
      return map[key] ?? key;
    }) as never;

    const overlay = buildOverlayState({
      session: "s1",
      display: { x: 0, y: 0, width: 1920, height: 1200 },
      dark: false,
      platform: "win32",
      coords: scale150,
      windows: [win],
      elementsByWindow: new Map([["w-1", els]]),
      target: { kind: "window", window: win },
      t,
    });
    expect(overlay.target.tag).toBe("Aside · 창");
    expect(overlay.windows[0]!.elements).toEqual([
      { id: "0", rect: { x: 200, y: 200, width: 80, height: 30 }, tag: "버튼 · 보내기" },
      { id: "1", rect: { x: 200, y: 300, width: 200, height: 20 }, tag: "글 · 누르면 이것만" },
    ]);
  });
});

import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { describe, expect, it } from "vitest";
import { coordsFor } from "./coords";
import { extractPickElements } from "./pick";
import { buildOverlayState } from "./pickPage";

/** The overlay page's script run against a stand-in page: its elements, the document's listeners and the bridge. */
function loadPage() {
  const element = () => ({ hidden: false, clientLeft: 2, dataset: {} as Record<string, string>, style: {} as Record<string, string>, textContent: "", offsetWidth: 100, offsetHeight: 20 });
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
    window: { requestAnimationFrame: (run: () => void) => run(), hidePick: { onState: (listener: (state: unknown) => void) => (onState = listener), pointer: (...args: unknown[]) => sent.push(args) } },
    JSON,
    Math,
    Set,
    Array,
    Object,
    Boolean,
  };
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../../../static/pick.js"), "utf8"), context);
  const mouse = (type: string, x: number, y: number, keys: { metaKey?: boolean; ctrlKey?: boolean } = {}) => listeners.get(type)!({ clientX: x, clientY: y, button: 0, metaKey: false, ctrlKey: false, ...keys });
  return { state: (state: unknown) => onState!(state), mouse, sent, elements, classes, rootDataset };
}

const state = (session: string, target = [100, 100, 400, 300], extra: Record<string, unknown> = {}) => ({
  session,
  display: { x: 0, y: 0, width: 1280, height: 800 },
  dark: false,
  platform: "darwin",
  pointer: null as { x: number; y: number } | null,
  choosing: false,
  windows: [{ id: "w-1", rect: { x: 100, y: 100, width: 400, height: 300 }, app: "Chat", elements: [] as { id: string; rect: object }[] }],
  target: { kind: "window", windowId: "w-1", rect: { x: target[0], y: target[1], width: target[2], height: target[3] }, tag: "Chat · 앱 전체 · 고름" } as { kind: string; windowId: string; rect: object; tag: string } | null,
  words: { window: "누르면 앱 전체", face: "무엇을 볼까요?" },
  ...extra,
});
/** The press as the host first draws it: the pointer still, nothing listed and nothing picked. */
const pressed = (extra: Record<string, unknown> = {}) => state("p1", undefined, { pointer: { x: 300, y: 200 }, choosing: true, windows: [], target: null, ...extra });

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
    expect(page.sent.filter(([kind]) => kind !== "outline")).toEqual([["drag", 300, 260], ["region", 200, 200, 400, 300]]);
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
    expect(page.sent.filter(([kind]) => kind !== "outline")).toEqual([["click", 202, 201, "w-1", null]]);
  });

  it("outlines the smallest hovered element of the pick and syncs OS theme and platform", () => {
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
            elements: [
              { id: "0.0", rect: { x: 140, y: 180, width: 80, height: 28 } },
              { id: "0", rect: { x: 120, y: 150, width: 320, height: 100 } },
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
    expect(page.elements.get("hover")!.style).toMatchObject({ left: "140px", top: "180px", width: "80px" });
    // What is picked keeps its name while the pointer is over something else in it.
    expect(page.elements.get("target-tag")!.hidden).toBe(false);
  });

  // Review S3: the host tested a click again in native pixels, and at an edge (150 %) it landed beside what was outlined.
  it("names in a click the window and element it outlines at that point, so the pick is what the hover showed", () => {
    const page = loadPage();
    const elements = [{ id: "0.3", rect: { x: 201, y: 180, width: 21, height: 20 } }];
    page.state(state("p1", [100, 100, 400, 300], { windows: [{ id: "w-1", rect: { x: 100, y: 100, width: 400, height: 300 }, app: "Chat", elements }] }));
    page.mouse("mousemove", 221.5, 190);
    expect(page.elements.get("hover")!.dataset.kind).toBe("element");
    page.mouse("mousedown", 221.5, 190);
    page.mouse("mouseup", 221.5, 190);
    // Past the outline's last DIP the click names the window alone.
    page.mouse("mousedown", 222.5, 190);
    page.mouse("mouseup", 222.5, 190);
    expect(page.sent.filter(([kind]) => kind !== "outline")).toEqual([
      ["click", 221.5, 190, "w-1", "0.3"],
      ["click", 222.5, 190, "w-1", null],
    ]);
  });

  // The whole app first, narrowing only when wanted (operator, 2026-12-17).
  const chat = (elements: { id: string; rect: object }[]) => ({ id: "w-1", rect: { x: 100, y: 100, width: 400, height: 300 }, app: "Chat", elements });
  const aside = { id: "w-2", rect: { x: 600, y: 100, width: 500, height: 400 }, app: "Aside", elements: [{ id: "0.1", rect: { x: 680, y: 190, width: 120, height: 30 } }] };
  const send = { id: "0.3", rect: { x: 200, y: 180, width: 40, height: 20 } };
  const clicks = (page: ReturnType<typeof loadPage>) => page.sent.filter(([kind]) => kind === "click");
  const click = (page: ReturnType<typeof loadPage>, x: number, y: number, keys: { metaKey?: boolean; ctrlKey?: boolean } = {}) => {
    page.mouse("mousedown", x, y, keys);
    page.mouse("mouseup", x, y, keys);
  };

  it("outlines only the window under the pointer before anything is picked, even over a read element, and a click picks it whole", () => {
    const page = loadPage();
    page.state(state("p1", undefined, { target: null, windows: [chat([send])] }));
    page.mouse("mousemove", 210, 190);
    expect(page.elements.get("hover")!.dataset.kind).toBe("window");
    expect(page.elements.get("hover-label")!.textContent).toBe("Chat · 누르면 앱 전체");
    expect(page.sent.filter(([kind]) => kind === "outline").at(-1)).toEqual(["outline", 210, 190, "w-1", null]);
    click(page, 210, 190);
    expect(clicks(page)).toEqual([["click", 210, 190, "w-1", null]]);
  });

  it("outlines the picked window's elements once it is picked, and a click on one narrows the pick to it", () => {
    const page = loadPage();
    const blank = { x: 400, y: 350 };
    page.state(state("p1", undefined, { target: null, windows: [chat([send])] }));
    page.mouse("mousemove", 210, 190);
    click(page, 210, 190);
    // The host draws the window it picked: the element under the still pointer lights up at once.
    page.state(state("p1", undefined, { windows: [chat([send])] }));
    expect(page.elements.get("hover")!.dataset.kind).toBe("element");
    click(page, 210, 190);
    // Narrowed to the element, the window's blank space outlines the whole window again, which a click takes back.
    page.state(state("p1", undefined, { windows: [chat([send])], target: { kind: "element", windowId: "w-1", elementId: "0.3", rect: send.rect, tag: "Chat · 버튼 · 보내기", tagBelow: false } }));
    expect(page.elements.get("hover")!.hidden).toBe(true);
    page.mouse("mousemove", blank.x, blank.y);
    expect(page.elements.get("hover")!.dataset.kind).toBe("window");
    click(page, blank.x, blank.y);
    expect(clicks(page)).toEqual([["click", 210, 190, "w-1", null], ["click", 210, 190, "w-1", "0.3"], ["click", blank.x, blank.y, "w-1", null]]);
  });

  it("outlines and picks another window whole while a pick stands, whatever element of it is under the pointer", () => {
    const page = loadPage();
    page.state(state("p1", undefined, { windows: [chat([send]), aside] }));
    page.mouse("mousemove", 700, 200);
    expect(page.elements.get("hover")!.dataset.kind).toBe("window");
    expect(page.elements.get("hover-label")!.textContent).toBe("Aside · 누르면 앱 전체");
    click(page, 700, 200);
    expect(clicks(page)).toEqual([["click", 700, 200, "w-2", null]]);
  });

  it("narrows inside the window of a dragged region too, and a drag picks a region after a window pick as before it", () => {
    const page = loadPage();
    page.state(state("p1", undefined, { windows: [chat([send]), aside], target: { kind: "region", windowId: "w-1", rect: { x: 300, y: 300, width: 100, height: 50 }, tag: "Chat · 고른 영역", tagBelow: false } }));
    page.mouse("mousemove", 210, 190);
    expect(page.elements.get("hover")!.dataset.kind).toBe("element");
    page.mouse("mousemove", 700, 200);
    expect(page.elements.get("hover")!.dataset.kind).toBe("window");
    page.state(state("p1", undefined, { windows: [chat([send])] }));
    page.mouse("mousedown", 150, 150);
    page.mouse("mousemove", 250, 250);
    page.mouse("mouseup", 250, 250);
    expect(page.sent.filter(([kind]) => kind === "drag" || kind === "region")).toEqual([["drag", 250, 250], ["region", 150, 150, 250, 250]]);
  });

  it("takes a ⌘-click on macOS and a Ctrl-click on Windows as an ordinary click", () => {
    for (const [platform, keys] of [["darwin", { metaKey: true }], ["win32", { ctrlKey: true }]] as const) {
      const page = loadPage();
      page.state(state("p1", undefined, { platform, target: null, windows: [chat([send])] }));
      page.mouse("mousemove", 210, 190, keys);
      click(page, 210, 190, keys);
      page.state(state("p1", undefined, { platform, windows: [chat([send])] }));
      page.mouse("mousemove", 210, 190, keys);
      expect(page.elements.get("hover")!.dataset.kind, platform).toBe("element");
      click(page, 210, 190, keys);
      expect(clicks(page), platform).toEqual([["click", 210, 190, "w-1", null], ["click", 210, 190, "w-1", "0.3"]]);
    }
  });

  it("says only its question beside Hide's face", () => {
    const page = loadPage();
    page.state(pressed());
    expect(page.elements.get("face-words")!.textContent).toBe("무엇을 볼까요?");
    expect(page.elements.has("face-whole")).toBe(false);
  });

  // Review S5: the pointer moved to another display or over the small window, and the outline stayed, or came back with a late tree.
  it("drops its outline when the pointer leaves this display's overlay, and a later redraw does not bring it back", () => {
    const page = loadPage();
    const elements = [{ id: "0.0", rect: { x: 140, y: 180, width: 80, height: 28 } }];
    const drawn = state("p1", [100, 100, 400, 300], { windows: [{ id: "w-1", rect: { x: 100, y: 100, width: 400, height: 300 }, app: "Chat", elements }] });
    page.state(drawn);
    page.mouse("mousemove", 160, 190);
    expect(page.elements.get("hover")!.hidden).toBe(false);
    page.mouse("mouseout", 160, 190);
    expect(page.elements.get("hover")!.hidden).toBe(true);
    expect(page.elements.get("hover-label")!.hidden).toBe(true);
    page.state(drawn);
    expect(page.elements.get("hover")!.hidden).toBe(true);
  });

  it("tells the host what it outlines once per change, and outlines an element under a still pointer as it arrives", () => {
    const page = loadPage();
    // A region of w-2 is picked, so w-2 is outlined whole until its elements are read, and then they are.
    const inW2 = { kind: "region", windowId: "w-2", rect: { x: 1000, y: 400, width: 50, height: 50 }, tag: "Aside · 고른 영역" };
    const base = state("p1", [100, 100, 400, 300], {
      windows: [
        { id: "w-1", rect: { x: 100, y: 100, width: 400, height: 300 }, app: "Chat", elements: [] },
        { id: "w-2", rect: { x: 600, y: 100, width: 500, height: 400 }, app: "Aside", elements: [] },
      ],
    });
    page.state({ ...base, target: inW2 });
    page.mouse("mousemove", 700, 200);
    page.mouse("mousemove", 710, 205);
    // The window's own outline stands until its elements are read.
    expect(page.sent).toEqual([["outline", 700, 200, "w-2", null]]);
    expect(page.elements.get("hover")!.dataset.kind).toBe("window");
    // When w-2's snapshot arrives, the element under the stationary cursor lights up immediately.
    page.state({
      ...base,
      target: inW2,
      windows: [
        base.windows[0],
        { id: "w-2", rect: { x: 600, y: 100, width: 500, height: 400 }, app: "Aside", elements: [{ id: "0.1", rect: { x: 680, y: 190, width: 120, height: 30 } }] },
      ],
    });
    expect(page.elements.get("hover")!.dataset.kind).toBe("element");
    expect(page.sent.at(-1)).toEqual(["outline", 710, 205, "w-2", "0.1"]);
    page.mouse("mouseout", 710, 205);
    expect(page.sent.at(-1)!.slice(3)).toEqual([null, null]);
  });

  // The face first (operator, 2026-12-15).
  it("stands Hide's face beside a still pointer and outlines what is under it once listed", () => {
    const page = loadPage();
    page.state(pressed());
    const face = page.elements.get("face")!;
    expect([face.hidden, face.style.translate, page.elements.get("face-words")!.textContent]).toEqual([false, "316px 218px", "무엇을 볼까요?"]);
    expect(page.sent).toEqual([["outline", 300, 200, null, null]]);
    page.state(pressed({ windows: state("p1").windows }));
    expect(page.elements.get("hover")!.hidden).toBe(false);
    expect(page.sent.at(-1)).toEqual(["outline", 300, 200, "w-1", null]);
    // Picked, the face is gone.
    page.state(state("p1", undefined, { pointer: { x: 300, y: 200 } }));
    expect(face.hidden).toBe(true);
  });

  // The pick seen at once, and the pick told apart from what a click would narrow to (operator, 2026-12-17).
  describe("what the screen shows in each state", () => {
    /** The four dim panels as [left, top, width, height], with the empty ones left out. */
    const dims = (page: ReturnType<typeof loadPage>) =>
      ["top", "bottom", "left", "right"]
        .map((side) => page.elements.get(`dim-${side}`)!.style)
        .map((style) => [style.left, style.top, style.width, style.height].map((v) => Number.parseFloat(v ?? "0")))
        .filter(([, , width, height]) => width! > 0 && height! > 0);
    const around = [[0, 0, 1280, 100], [0, 400, 1280, 400], [0, 100, 100, 300], [500, 100, 780, 300]];
    const box = (page: ReturnType<typeof loadPage>, id: string) => {
      const { left, top, width, height } = page.elements.get(id)!.style;
      return [left, top, width, height].map((v) => Number.parseFloat(v!));
    };

    it("before a pick: dims the whole screen from the face's first frame, then all but the window under the pointer, outlined with its tag", () => {
      const page = loadPage();
      page.state(pressed());
      expect(dims(page)).toEqual([[0, 0, 1280, 800]]);
      page.state(pressed({ windows: state("p1").windows }));
      expect(dims(page)).toEqual(around);
      const hover = page.elements.get("hover")!;
      expect([hover.hidden, hover.dataset.kind, box(page, "hover")]).toEqual([false, "window", [100, 100, 400, 300]]);
      expect(page.elements.get("hover-label")!.textContent).toBe("Chat · 누르면 앱 전체");
      // Over the bare desktop, and with the pointer on another display, all of this display stays dimmed.
      page.mouse("mousemove", 900, 600);
      expect([hover.hidden, dims(page)]).toEqual([true, [[0, 0, 1280, 800]]]);
      page.mouse("mousemove", 300, 200);
      page.mouse("mouseout", 300, 200);
      expect([hover.hidden, dims(page)]).toEqual([true, [[0, 0, 1280, 800]]]);
    });

    it("before the face may show (macOS, while the screen's picture begins) draws no dim, since it would be in the picture", () => {
      const page = loadPage();
      page.state(pressed({ choosing: false }));
      expect([dims(page), page.elements.get("face")!.hidden]).toEqual([[], true]);
      page.state(pressed());
      expect(dims(page)).toEqual([[0, 0, 1280, 800]]);
      // An early click unfolds the small window before the list is in: the press stays dimmed until its pick is drawn.
      page.state(pressed({ choosing: false }));
      expect(dims(page)).toEqual([[0, 0, 1280, 800]]);
    });

    it("a full-screen window: nothing outside it to dim, so it is outlined at the screen's edge and tagged inside", () => {
      for (const rect of [[0, 0, 1280, 800], [-8, -8, 1296, 816]] as const) {
        const page = loadPage();
        page.state(pressed({ windows: [{ id: "w-1", rect: { x: rect[0], y: rect[1], width: rect[2], height: rect[3] }, app: "Chat", elements: [] }] }));
        expect(dims(page)).toEqual([]);
        expect([page.elements.get("hover")!.dataset.kind, box(page, "hover")]).toEqual(["window", [0, 0, 1280, 800]]);
        const tag = page.elements.get("hover-label")!;
        expect([tag.hidden, tag.textContent, Number.parseInt(tag.style.left!), Number.parseInt(tag.style.top!)]).toEqual([false, "Chat · 누르면 앱 전체", 6, 6]);
      }
    });

    it("picked app: its strong edge and its tag inside its bottom left, all else dimmed, and no outline of its own over its blank space", () => {
      const page = loadPage();
      page.state(state("p1", undefined, { pointer: { x: 300, y: 200 } }));
      const target = page.elements.get("target")!;
      const tag = page.elements.get("target-tag")!;
      expect([target.hidden, target.dataset.kind, tag.textContent]).toEqual([false, "window", "Chat · 앱 전체 · 고름"]);
      // The window is 100,100 400×300 and the tag 20 high: 6 in from its left and its bottom, clear of its title bar.
      expect([tag.style.left, tag.style.top]).toEqual(["106px", "374px"]);
      expect(page.elements.get("hover")!.hidden).toBe(true);
      expect(dims(page)).toEqual(around);
    });

    it("element under the pointer after the pick: outlined alone, with no tag, while the app stays the one picked", () => {
      const page = loadPage();
      page.state(state("p1", undefined, { pointer: { x: 210, y: 190 }, windows: [chat([send])] }));
      const hover = page.elements.get("hover")!;
      expect([hover.hidden, hover.dataset.kind, box(page, "hover")]).toEqual([false, "element", [200, 180, 40, 20]]);
      expect(page.elements.get("hover-label")!.hidden).toBe(true);
      expect([page.elements.get("target")!.dataset.kind, page.elements.get("target-tag")!.textContent]).toEqual(["window", "Chat · 앱 전체 · 고름"]);
      expect(dims(page)).toEqual(around);
    });

    it("narrowed: the element takes the strong edge, and only it stays clear of the dim", () => {
      const page = loadPage();
      page.state(state("p1", undefined, { pointer: { x: 210, y: 190 }, windows: [chat([send])], target: { kind: "element", windowId: "w-1", elementId: "0.3", rect: send.rect, tag: "Chat · 버튼 · 보내기", tagBelow: false } }));
      expect([page.elements.get("target")!.dataset.kind, page.elements.get("hover")!.hidden]).toEqual(["element", true]);
      expect(dims(page)).toEqual([[0, 0, 1280, 180], [0, 200, 1280, 600], [0, 180, 200, 20], [240, 180, 1040, 20]]);
    });

    it("region: the drag is the clear cutout with its size, and the picked region keeps the dashed look", () => {
      const page = loadPage();
      page.state(state("p1", undefined, { pointer: { x: 150, y: 150 }, windows: [chat([send])] }));
      page.mouse("mousedown", 150, 150);
      page.mouse("mousemove", 250, 230);
      expect([page.elements.get("drag")!.hidden, box(page, "drag"), page.elements.get("drag-label")!.textContent]).toEqual([false, [150, 150, 100, 80], "100 × 80"]);
      expect(dims(page)).toEqual([[0, 0, 1280, 150], [0, 230, 1280, 570], [0, 150, 150, 80], [250, 150, 1030, 80]]);
      page.mouse("mouseup", 250, 230);
      page.state(state("p1", undefined, { windows: [chat([send])], target: { kind: "region", windowId: "w-1", rect: { x: 150, y: 150, width: 100, height: 80 }, tag: "Chat · 고른 영역", tagBelow: false } }));
      expect([page.elements.get("drag")!.hidden, page.elements.get("target")!.dataset.kind, box(page, "target")]).toEqual([true, "region", [150, 150, 100, 80]]);
    });

    it("draws an element under the pointer dashed and unfilled, and the window it would pick lightly tinted", () => {
      const css = fs.readFileSync(path.join(__dirname, "../../../static/pick.css"), "utf8");
      const rule = (selector: string) => css.match(new RegExp(`\\n${selector.replace(/[[\]"]/g, "\\$&")} \\{([^}]*)\\}`))![1]!;
      // Dashed in the pick's own colour, lighter than its solid edge, so it shows over an app of either theme.
      expect(rule('#hover[data-kind="element"]')).toMatch(/border: [^;]* dashed color-mix\(in oklab, var\(--primary\) calc\(var\(--opacity-dimmed\)/);
      expect(rule('#hover[data-kind="element"]')).not.toMatch(/background/);
      expect(rule('#hover[data-kind="window"]')).toMatch(/background: color-mix\(in oklab, var\(--primary\) calc\(var\(--opacity-subtle-fill\)/);
    });
  });

  it("keeps the face on the pointer's other side at the screen's edges, and only on the display the pointer is on", () => {
    const page = loadPage();
    page.state(pressed({ pointer: null }));
    const face = page.elements.get("face")!;
    expect(face.hidden).toBe(true);
    page.mouse("mousemove", 1270, 790);
    // 100 by 20 as the stand-in lays it out.
    expect([face.hidden, face.style.translate]).toEqual([false, "1154px 752px"]);
    page.mouse("mouseout", 1270, 790);
    expect(face.hidden).toBe(true);
  });

  it("takes a drag and a click before any window is listed, the face alone following the drag", () => {
    const page = loadPage();
    page.state(pressed());
    page.mouse("mousedown", 300, 200);
    page.mouse("mousemove", 400, 260);
    expect(page.elements.get("face")!.dataset.dragging).toBe("true");
    page.mouse("mouseup", 400, 260);
    page.mouse("mousedown", 50, 50);
    page.mouse("mouseup", 50, 50);
    expect(page.sent.filter(([kind]) => kind !== "outline")).toEqual([["drag", 400, 260], ["region", 300, 200, 400, 260], ["click", 50, 50, null, null]]);
  });

  it("draws nothing once the pick ends, says so, and draws the next press with the same page", () => {
    const page = loadPage();
    page.state(state("p1", undefined, { pointer: { x: 300, y: 200 } }));
    page.state(null);
    expect(["target", "target-tag", "hover", "face"].map((id) => page.elements.get(id)!.hidden)).toEqual([true, true, true, true]);
    expect(page.sent.at(-1)).toEqual(["cleared", 0, 0]);
    page.state(pressed());
    expect(page.elements.get("face")!.hidden).toBe(false);
  });

  // A region's tag stood under the small window, which opens below it (seen on Windows, 2026-12-15).
  it("names a region or an element above it, and below it where the small window stands above it or the screen ends", () => {
    for (const [tagBelow, top, above] of [[false, 200, true], [true, 200, false], [false, 10, false]] as const) {
      for (const kind of ["region", "element"]) {
        const page = loadPage();
        page.state(state("p1", undefined, { target: { kind, windowId: "w-1", rect: { x: 200, y: top, width: 200, height: 100 }, tag: "Chat", tagBelow } }));
        expect([kind, tagBelow, Number.parseInt(page.elements.get("target-tag")!.style.top!) < top]).toEqual([kind, tagBelow, above]);
      }
    }
  });

  // A full-screen app's window reaches every edge of its display, where an edge drawn around it was cut off.
  it("draws the edge and the name of a window that fills the screen, or reaches past it, inside the screen", () => {
    for (const rect of [[0, 0, 1280, 800], [-8, -8, 1296, 816]]) {
      const page = loadPage();
      page.state(state("p1", rect, { windows: [{ id: "w-1", rect: { x: rect[0], y: rect[1], width: rect[2], height: rect[3] }, app: "Chat", elements: [] }] }));
      expect(page.elements.get("target")!.style).toMatchObject({ left: "0px", top: "0px", width: "1280px", height: "800px" });
      // Inside the screen's bottom left, which is the shown part's.
      expect([page.elements.get("target-tag")!.style.left, page.elements.get("target-tag")!.style.top]).toEqual(["6px", "774px"]);
    }
    // With room around it the edge stands around the window, so it covers none of it.
    const page = loadPage();
    page.state(state("p1"));
    expect(page.elements.get("target")!.style).toMatchObject({ left: "98px", top: "98px", width: "404px", height: "304px" });
  });

  it("builds scale-corrected overlay state, a picked window's tag saying it is picked (Windows 150% DPI)", () => {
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
        "native.pick.window": "누르면 앱 전체",
        "native.pick.face": "무엇을 볼까요?",
      };
      if (key === "ask.target.elementNamed") return `${values!.role} · ${values!.name}`;
      if (key === "native.pick.windowPicked") return `${values!.app} · 앱 전체 · 고름`;
      return map[key] ?? key;
    }) as never;

    const overlay = buildOverlayState({
      session: "s1",
      display: { x: 0, y: 0, width: 1920, height: 1200 },
      dark: false,
      platform: "win32",
      coords: scale150,
      pointer: { x: 2000, y: 10 },
      choosing: false,
      windows: [win],
      elementsByWindow: new Map([["w-1", els]]),
      target: { kind: "window", window: win },
      cardAbove: false,
      t,
    });
    expect(overlay.target!.tag).toBe("Aside · 앱 전체 · 고름");
    expect(overlay.words).toEqual({ window: "누르면 앱 전체", face: "무엇을 볼까요?" });
    // The pointer stood on another display.
    expect(overlay.pointer).toBeNull();
    expect(overlay.windows[0]!.elements).toEqual([
      { id: "0", rect: { x: 200, y: 200, width: 80, height: 30 } },
      { id: "1", rect: { x: 200, y: 300, width: 200, height: 20 } },
    ]);
  });
});

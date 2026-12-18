import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { describe, expect, it } from "vitest";
import { coordsFor } from "./coords";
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
  shown: true,
  windows: [{ id: "w-1", rect: { x: 100, y: 100, width: 400, height: 300 }, app: "Chat" }],
  looks: {} as Record<string, { picture: string | null; icon: string | null }>,
  target: { kind: "window", windowId: "w-1", rect: { x: target[0], y: target[1], width: target[2], height: target[3] }, tag: null } as { kind: string; windowId: string; rect: object; tag: string | null; tagBelow?: boolean } | null,
  words: { picked: "고름" },
  ...extra,
});
/** The press as the host first draws it: the pointer still, nothing listed and nothing picked. */
const pressed = (extra: Record<string, unknown> = {}) => state("p1", undefined, { pointer: { x: 300, y: 200 }, windows: [], target: null, ...extra });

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
    expect(page.sent.filter(([kind]) => kind !== "outline")).toEqual([["click", 202, 201, "w-1"]]);
  });

  it("syncs the OS theme and platform", () => {
    const page = loadPage();
    page.state(state("p1", undefined, { dark: true, platform: "win32" }));
    expect([page.classes.has("dark"), page.rootDataset.platform]).toEqual([true, "win32"]);
  });

  // Review S3: the host tested a click again in native pixels, and at an edge (150 %) it landed beside what was outlined.
  it("names in a click the window under that point, so the pick is what the label named", () => {
    const page = loadPage();
    page.state(state("p1", undefined, { target: null }));
    for (const x of [499.5, 500.5]) {
      page.mouse("mousedown", x, 190);
      page.mouse("mouseup", x, 190);
    }
    // Past the window's last DIP the click names no window.
    expect(page.sent.filter(([kind]) => kind === "click")).toEqual([
      ["click", 499.5, 190, "w-1"],
      ["click", 500.5, 190, null],
    ]);
  });

  // A pick is a whole app or a dragged region, nothing inside an app (operator, 2026-12-17).
  const chat = { id: "w-1", rect: { x: 100, y: 100, width: 400, height: 300 }, app: "Chat" };
  const aside = { id: "w-2", rect: { x: 600, y: 100, width: 500, height: 400 }, app: "Aside" };
  const clicks = (page: ReturnType<typeof loadPage>) => page.sent.filter(([kind]) => kind === "click");
  const click = (page: ReturnType<typeof loadPage>, x: number, y: number, keys: { metaKey?: boolean; ctrlKey?: boolean } = {}) => {
    page.mouse("mousedown", x, y, keys);
    page.mouse("mouseup", x, y, keys);
  };

  it("names the window under the pointer in the label before anything is picked, and a click picks it whole", () => {
    const page = loadPage();
    page.state(state("p1", undefined, { target: null, windows: [chat] }));
    page.mouse("mousemove", 210, 190);
    expect([page.elements.get("face-name")!.hidden, page.elements.get("face-name")!.textContent, page.elements.get("face")!.dataset.picked]).toEqual([false, "Chat", "false"]);
    expect(page.sent.filter(([kind]) => kind === "outline").at(-1)).toEqual(["outline", 210, 190, "w-1"]);
    click(page, 210, 190);
    expect(clicks(page)).toEqual([["click", 210, 190, "w-1"]]);
  });

  it("says in the label that the app under the pointer is the pick, and a click there picks the same app whole again", () => {
    const page = loadPage();
    page.state(state("p1", undefined, { windows: [chat] }));
    page.mouse("mousemove", 210, 190);
    expect([page.elements.get("face-name")!.textContent, page.elements.get("face")!.dataset.picked]).toEqual(["Chat · 고름", "true"]);
    click(page, 210, 190);
    expect(clicks(page)).toEqual([["click", 210, 190, "w-1"]]);
  });

  it("names and picks another window whole while a pick stands", () => {
    const page = loadPage();
    page.state(state("p1", undefined, { windows: [chat, aside] }));
    page.mouse("mousemove", 700, 200);
    expect([page.elements.get("face-name")!.textContent, page.elements.get("face")!.dataset.picked]).toEqual(["Aside", "false"]);
    click(page, 700, 200);
    expect(clicks(page)).toEqual([["click", 700, 200, "w-2"]]);
  });

  it("picks a region's window whole with a click in it, and a drag picks a region after a window pick as before it", () => {
    const page = loadPage();
    page.state(state("p1", undefined, { windows: [chat, aside], target: { kind: "region", windowId: "w-1", rect: { x: 300, y: 300, width: 100, height: 50 }, tag: "Chat · 고른 영역", tagBelow: false } }));
    page.mouse("mousemove", 210, 190);
    expect(page.elements.get("face-name")!.textContent).toBe("Chat");
    click(page, 210, 190);
    page.state(state("p1", undefined, { windows: [chat] }));
    page.mouse("mousedown", 150, 150);
    page.mouse("mousemove", 250, 250);
    page.mouse("mouseup", 250, 250);
    expect(page.sent.filter(([kind]) => kind === "click" || kind === "drag" || kind === "region")).toEqual([["click", 210, 190, "w-1"], ["drag", 250, 250], ["region", 150, 150, 250, 250]]);
  });

  it("takes a ⌘-click on macOS and a Ctrl-click on Windows as an ordinary click", () => {
    for (const [platform, keys] of [["darwin", { metaKey: true }], ["win32", { ctrlKey: true }]] as const) {
      const page = loadPage();
      page.state(state("p1", undefined, { platform, target: null, windows: [chat] }));
      click(page, 210, 190, keys);
      expect(clicks(page), platform).toEqual([["click", 210, 190, "w-1"]]);
    }
  });

  // Review S5: the pointer moved to another display or over the small window, and the outline stayed, or came back with a late tree.
  // Review S5: the pointer moved to another display or over the small window, and the outline stayed, or came back with a late tree.
  it("drops its label when the pointer leaves this display's overlay, and a later redraw does not bring it back", () => {
    const page = loadPage();
    const drawn = state("p1", undefined, { target: null });
    page.state(drawn);
    page.mouse("mousemove", 160, 190);
    expect(page.elements.get("face")!.hidden).toBe(false);
    page.mouse("mouseout", 160, 190);
    expect(page.elements.get("face")!.hidden).toBe(true);
    page.state(drawn);
    expect(page.elements.get("face")!.hidden).toBe(true);
  });

  it("tells the host the window it outlines once per change, and nothing once the pointer leaves", () => {
    const page = loadPage();
    page.state(state("p1", undefined, { windows: [chat, aside] }));
    page.mouse("mousemove", 700, 200);
    page.mouse("mousemove", 710, 205);
    page.mouse("mousemove", 300, 200);
    page.mouse("mouseout", 300, 200);
    expect(page.sent).toEqual([["outline", 700, 200, "w-2"], ["outline", 300, 200, "w-1"], ["outline", 0, 0, null]]);
  });

  // The face first (operator, 2026-12-15); with the card open at the press it stands for as long as a press here picks,
  // a pick standing or not, and says nothing (operator, 2026-12-17: it had gone).
  // The face first (operator, 2026-12-15); with the card open at the press it stands for as long as a press here picks,
  // a pick standing or not (operator, 2026-12-17: it had gone).
  it("stands Hide's face beside a still pointer while the pick shows, picked or not, and names what is under it once listed", () => {
    const page = loadPage();
    page.state(pressed());
    const face = page.elements.get("face")!;
    expect([face.hidden, face.style.translate, page.elements.get("face-name")!.hidden]).toEqual([false, "316px 218px", true]);
    expect(page.sent).toEqual([["outline", 300, 200, null]]);
    page.state(pressed({ windows: state("p1").windows }));
    expect(page.elements.get("face-name")!.textContent).toBe("Chat");
    expect(page.sent.at(-1)).toEqual(["outline", 300, 200, "w-1"]);
    page.state(state("p1", undefined, { pointer: { x: 300, y: 200 } }));
    expect(face.hidden).toBe(false);
  });

  // Nothing painted over the apps; the label at the pointer says what a press attaches (operator, 2026-12-17, Doop
  // "Hide & Peek 마우스 옆 이름표" A).
  describe("what the screen shows in each state", () => {
    const box = (page: ReturnType<typeof loadPage>, id: string) => {
      const { left, top, width, height } = page.elements.get(id)!.style;
      return [left, top, width, height].map((v) => Number.parseFloat(v!));
    };

    // Operator, 2026-12-17: the window a click picks has to be clear; a dim at the press startled.
    it("rings the window under the pointer, dims nothing, and rings neither the desktop, one of Hide's own nor the picked window", () => {
      const page = loadPage();
      const chat = state("p1").windows[0]!;
      const own = { id: "w-9", rect: { x: 600, y: 100, width: 300, height: 300 }, app: "Hide", own: true };
      page.state(pressed({ windows: [chat, own] }));
      page.mouse("mousemove", 210, 190);
      const hover = page.elements.get("hover")!;
      // It stands just outside the window, by its own edge.
      expect([hover.hidden, hover.style.left, hover.style.width]).toEqual([false, "98px", "404px"]);
      expect(page.elements.has("dim-top")).toBe(false);
      expect([page.elements.get("target")!.hidden, page.elements.get("target-tag")!.hidden]).toEqual([true, true]);
      page.mouse("mousemove", 700, 200);
      expect(hover.hidden).toBe(true);
      page.mouse("mousemove", 50, 50);
      expect(hover.hidden).toBe(true);
      page.mouse("mousemove", 210, 190);
      page.state(pressed({ windows: [chat, own], target: { kind: "window", windowId: chat.id, rect: chat.rect, tag: null, tagBelow: false } }));
      expect(hover.hidden).toBe(true);
    });

    it("before the face may show (macOS, while the screen's picture begins) draws nothing, since it would be in the picture", () => {
      const page = loadPage();
      page.state(pressed({ shown: false }));
      expect(page.elements.get("face")!.hidden).toBe(true);
      page.state(pressed());
      expect(page.elements.get("face")!.hidden).toBe(false);
    });

    it("shows the window's picture with its app's icon on it, the icon alone until the picture is in, and the face alone over no window", () => {
      const page = loadPage();
      const windows = state("p1").windows;
      page.state(pressed({ windows }));
      page.mouse("mousemove", 210, 190);
      const face = page.elements.get("face")!;
      const picture = page.elements.get("face-picture")!;
      const icon = page.elements.get("face-icon")!;
      // Nothing in yet: the name alone.
      expect([picture.hidden, icon.hidden, face.dataset.picture]).toEqual([true, true, "false"]);
      page.state(pressed({ windows, looks: { "w-1": { picture: null, icon: "data:image/png;base64,icon" } } }));
      expect([picture.hidden, icon.hidden, face.dataset.picture]).toEqual([true, false, "false"]);
      page.state(pressed({ windows, looks: { "w-1": { picture: "data:image/jpeg;base64,pic", icon: "data:image/png;base64,icon" } } }));
      expect([picture.hidden, icon.hidden, face.dataset.picture]).toEqual([false, false, "true"]);
      // Over the bare desktop the face stands alone.
      page.mouse("mousemove", 900, 600);
      expect([face.hidden, page.elements.get("face-name")!.hidden, picture.hidden, icon.hidden]).toEqual([false, true, true, true]);
    });

    it("picked app: its strong edge around it and no tag of its own, the label saying it while the pointer is over it", () => {
      const page = loadPage();
      page.state(state("p1", undefined, { pointer: { x: 300, y: 200 } }));
      const target = page.elements.get("target")!;
      expect([target.hidden, target.dataset.kind, page.elements.get("target-tag")!.hidden]).toEqual([false, "window", true]);
      expect([page.elements.get("face-name")!.textContent, page.elements.get("face")!.dataset.picked]).toEqual(["Chat · 고름", "true"]);
    });

    it("region: the drag is the live dashed rectangle with its size, the face alone beside it, and the picked region keeps the dashed look", () => {
      const page = loadPage();
      page.state(state("p1", undefined, { pointer: { x: 150, y: 150 }, windows: [chat] }));
      page.mouse("mousedown", 150, 150);
      page.mouse("mousemove", 250, 230);
      expect([page.elements.get("drag")!.hidden, box(page, "drag"), page.elements.get("drag-label")!.textContent]).toEqual([false, [150, 150, 100, 80], "100 × 80"]);
      expect([page.elements.get("face")!.hidden, page.elements.get("face-name")!.hidden]).toEqual([false, true]);
      page.mouse("mouseup", 250, 230);
      page.state(state("p1", undefined, { windows: [chat], target: { kind: "region", windowId: "w-1", rect: { x: 150, y: 150, width: 100, height: 80 }, tag: "Chat · 고른 영역", tagBelow: false } }));
      expect([page.elements.get("drag")!.hidden, page.elements.get("target")!.dataset.kind, box(page, "target")]).toEqual([true, "region", [150, 150, 100, 80]]);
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
    expect(page.elements.get("face")!.hidden).toBe(false);
    page.mouse("mouseup", 400, 260);
    page.mouse("mousedown", 50, 50);
    page.mouse("mouseup", 50, 50);
    expect(page.sent.filter(([kind]) => kind !== "outline")).toEqual([["drag", 400, 260], ["region", 300, 200, 400, 260], ["click", 50, 50, null]]);
  });

  it("draws nothing once the pick ends, says so, and draws the next press with the same page", () => {
    const page = loadPage();
    page.state(state("p1", undefined, { pointer: { x: 300, y: 200 } }));
    page.state(null);
    expect(["target", "target-tag", "face"].map((id) => page.elements.get(id)!.hidden)).toEqual([true, true, true]);
    expect(page.sent.at(-1)).toEqual(["cleared", 0, 0]);
    page.state(pressed());
    expect(page.elements.get("face")!.hidden).toBe(false);
  });

  // A region's tag stood under the small window, which opens below it (seen on Windows, 2026-12-15).
  it("names a region above it, and below it where the small window stands above it or the screen ends", () => {
    for (const [tagBelow, top, above] of [[false, 200, true], [true, 200, false], [false, 10, false]] as const) {
      const page = loadPage();
      page.state(state("p1", undefined, { target: { kind: "region", windowId: "w-1", rect: { x: 200, y: top, width: 200, height: 100 }, tag: "Chat", tagBelow } }));
      expect([tagBelow, Number.parseInt(page.elements.get("target-tag")!.style.top!) < top]).toEqual([tagBelow, above]);
    }
  });

  // A full-screen app's window reaches every edge of its display, where an edge drawn around it was cut off.
  it("draws the edge of a window that fills the screen, or reaches past it, inside the screen", () => {
    for (const rect of [[0, 0, 1280, 800], [-8, -8, 1296, 816]]) {
      const page = loadPage();
      page.state(state("p1", rect, { windows: [{ id: "w-1", rect: { x: rect[0], y: rect[1], width: rect[2], height: rect[3] }, app: "Chat" }] }));
      expect(page.elements.get("target")!.style).toMatchObject({ left: "0px", top: "0px", width: "1280px", height: "800px" });
    }
    // With room around it the edge stands around the window, so it covers none of it.
    const page = loadPage();
    page.state(state("p1"));
    expect(page.elements.get("target")!.style).toMatchObject({ left: "98px", top: "98px", width: "404px", height: "304px" });
  });

  it("builds scale-corrected overlay state with the windows' looks, a picked window carrying no tag (Windows 150% DPI)", () => {
    const scale150 = coordsFor("win32", {
      screenToDipRect: (_w, r) => ({ x: Math.round(r.x / 1.5), y: Math.round(r.y / 1.5), width: Math.round(r.width / 1.5), height: Math.round(r.height / 1.5) }),
      dipToScreenRect: (_w, r) => ({ x: Math.round(r.x * 1.5), y: Math.round(r.y * 1.5), width: Math.round(r.width * 1.5), height: Math.round(r.height * 1.5) }),
    });
    const win = { id: "w-1", title: "App", app_name: "Aside", pid: 1, is_focused: true, bounds: { x: 150, y: 150, width: 900, height: 600 } };
    const t = ((key: string) => ({ "native.pick.picked": "고름" })[key] ?? key) as never;
    const look = { picture: "data:image/jpeg;base64,pic", icon: null };

    const overlay = buildOverlayState({
      session: "s1",
      display: { x: 0, y: 0, width: 1920, height: 1200 },
      dark: false,
      platform: "win32",
      coords: scale150,
      pointer: { x: 2000, y: 10 },
      shown: true,
      windows: [win],
      looks: new Map([["w-1", look]]),
      target: { kind: "window", window: win },
      cardAbove: false,
      t,
    });
    expect(overlay.target!.tag).toBeNull();
    expect([overlay.words, overlay.looks]).toEqual([{ picked: "고름" }, { "w-1": look }]);
    // The pointer stood on another display.
    expect(overlay.pointer).toBeNull();
    // The window alone, in DIPs: no element of it goes to the page.
    expect(overlay.windows).toEqual([{ id: "w-1", rect: { x: 100, y: 100, width: 600, height: 400 }, app: "Aside" }]);
  });
});

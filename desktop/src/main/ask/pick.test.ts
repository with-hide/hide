import { describe, expect, it } from "vitest";
import type { AdNode, AdWindow } from "./agentDesktop";
import { dragRegion, elementAt, extractPickElements, findNodeByPath, inFrontOf, NO_WINDOW, pickable, regionWindow, windowAt } from "./pick";

const win = (id: string, x: number, y: number, width: number, height: number, extra: Partial<AdWindow> = {}): AdWindow => ({ id, title: id, app_name: id, pid: 1, is_focused: false, bounds: { x, y, width, height }, ...extra });
const box = (x: number, y: number, width: number, height: number) => ({ x, y, width, height });

// Front to back: a chat window over a browser, a status sliver, a minimized editor, and Hide's own small window and main window (pid 7).
const HIDE = 7;
const LIST = [win("chat", 100, 100, 400, 300), win("sliver", 0, 0, 20, 1117), win("browser", 300, 200, 800, 600, { is_focused: true }), win("editor", 0, 0, 900, 700, { minimized: true }), win("ask", 900, 100, 380, 176, { pid: HIDE }), win("hide", 0, 0, 1200, 800, { pid: HIDE })];

describe("a pick", () => {
  it("offers the windows a person can pick, leaving out slivers, minimized windows and every window of Hide's own", () => {
    expect(pickable(LIST, HIDE).map((window) => window.id)).toEqual(["chat", "browser"]);
  });

  it("gives a region the window its drag began on, else the frontmost it reaches into, and none over the bare desktop", () => {
    const windows = pickable(LIST, HIDE);
    const drag = (from: { x: number; y: number }, to: { x: number; y: number }) => regionWindow(windows, from, dragRegion(from, to)).id;
    expect(drag({ x: 350, y: 250 }, { x: 1000, y: 700 })).toBe("chat");
    expect(drag({ x: 1150, y: 750 }, { x: 900, y: 600 })).toBe("browser");
    expect(drag({ x: 50, y: 50 }, { x: 350, y: 250 })).toBe("chat");
    expect(regionWindow(windows, { x: 1200, y: 900 }, dragRegion({ x: 1200, y: 900 }, { x: 1300, y: 1000 }))).toBe(NO_WINDOW);
  });

  it("lands a click on the frontmost window under it, and knows what stood in front", () => {
    const windows = pickable(LIST, HIDE);
    expect(windowAt(windows, { x: 350, y: 250 })?.id).toBe("chat");
    expect(windowAt(windows, { x: 1000, y: 700 })?.id).toBe("browser");
    expect(windowAt(windows, { x: 1500, y: 1000 })).toBeNull();
    expect(inFrontOf(windows, "browser")).toEqual([{ x: 100, y: 100, width: 400, height: 300 }]);
    expect(inFrontOf(windows, "chat")).toEqual([]);
  });

  it("makes a region from a drag in any direction, never an empty one", () => {
    expect(dragRegion({ x: 500, y: 400 }, { x: 300, y: 250 })).toEqual({ x: 300, y: 250, width: 200, height: 150 });
    expect(dragRegion({ x: 500, y: 400 }, { x: 500, y: 403 })).toEqual({ x: 500, y: 400, width: 1, height: 3 });
  });
});

describe("inspector hit-testing (I2, I5)", () => {
  const DISPLAYS = [box(0, 0, 1920, 1080)];
  const WIN = box(100, 100, 800, 600);

  it("picks the smallest visible element under the cursor, breaks ties to the deepest, and skips pure layout wrappers", () => {
    const tree: AdNode = {
      role: "window",
      bounds: WIN,
      children: [
        // Pure layout group with no text or action -> skipped.
        {
          role: "group",
          bounds: box(110, 110, 780, 580),
          children: [
            // Button with an inner statictext leaf -> inner statictext is absorbed so hovering the button picks the button.
            {
              role: "button",
              ref_id: "@s1:e1",
              name: "보내기",
              available_actions: ["Click"],
              bounds: box(120, 120, 80, 32),
              children: [{ role: "statictext", value: "보내기", bounds: box(136, 128, 48, 16) }],
            },
            // Same-size tie: outer container vs deeper control -> deepest wins.
            {
              role: "article",
              name: "Card",
              bounds: box(300, 200, 200, 100),
              children: [{ role: "link", ref_id: "@s1:e2", name: "자세히", bounds: box(300, 200, 200, 100) }],
            },
            // Complex chat row (has sender button + message text): message text stays independently pickable.
            {
              role: "listitem",
              bounds: box(120, 320, 600, 70),
              children: [
                { role: "button", ref_id: "@s1:e3", name: "민지", bounds: box(130, 325, 50, 20) },
                { role: "group", bounds: box(130, 350, 300, 30), children: [{ role: "statictext", value: "다음 주 화요일 7시에 어때요?", bounds: box(135, 354, 240, 22) }] },
              ],
            },
          ],
        },
      ],
    };

    const elements = extractPickElements(tree, WIN, DISPLAYS, []);
    // Pure layout groups are never emitted.
    expect(elements.some((el) => el.role === "group")).toBe(false);
    // Hovering center of button picks button, not inner statictext.
    const hitBtn = elementAt(elements, { x: 150, y: 136 });
    expect(hitBtn).toMatchObject({ role: "button", name: "보내기", named: true, ref: "@s1:e1", fullyVisible: true });
    expect(findNodeByPath(tree, hitBtn!.id)?.ref_id).toBe("@s1:e1");
    // Same-bounds tie breaks to deeper link.
    expect(elementAt(elements, { x: 400, y: 250 })).toMatchObject({ role: "link", name: "자세히", depth: 3 });
    // Hovering message line inside complex chat row picks the text line itself.
    expect(elementAt(elements, { x: 200, y: 365 })).toMatchObject({ role: "text", named: false, snippet: "다음 주 화요일 7시에 어때요?" });
    // Hovering empty background inside layout group yields null (falls back to window).
    expect(elementAt(elements, { x: 850, y: 650 })).toBeNull();
  });

  it("supports browser web elements (heading, paragraph, link, button, table, list, image description, landmark)", () => {
    const webTree: AdNode = {
      role: "window",
      bounds: WIN,
      children: [
        {
          role: "webarea",
          bounds: box(100, 140, 800, 560),
          children: [
            {
              role: "navigation",
              name: "주요 메뉴",
              bounds: box(110, 150, 780, 40),
              children: [{ role: "link", ref_id: "@s1:e1", name: "소개", bounds: box(120, 160, 50, 20), children: [{ role: "statictext", value: "소개", bounds: box(122, 162, 46, 16) }] }],
            },
            {
              role: "heading",
              name: "핵심 동작 확인",
              bounds: box(110, 200, 300, 32),
              children: [{ role: "statictext", value: "핵심 동작 확인", bounds: box(110, 204, 200, 24) }],
            },
            {
              role: "paragraph",
              bounds: box(110, 240, 500, 44),
              children: [{ role: "statictext", value: "마우스를 올리면 테두리가 나타납니다.", bounds: box(110, 242, 480, 40) }],
            },
            { role: "image", name: "주간 응답 속도 막대 그래프", bounds: box(110, 300, 160, 60) },
            {
              role: "table",
              bounds: box(110, 380, 500, 120),
              children: [
                {
                  role: "row",
                  bounds: box(110, 380, 500, 40),
                  children: [{ role: "cell", bounds: box(110, 380, 200, 40), children: [{ role: "statictext", value: "항목", bounds: box(118, 390, 60, 20) }] }],
                },
              ],
            },
            {
              role: "list",
              bounds: box(110, 520, 300, 80),
              children: [{ role: "listitem", bounds: box(110, 520, 300, 24), children: [{ role: "statictext", value: "첫 번째 항목", bounds: box(120, 522, 120, 20) }] }],
            },
          ],
        },
      ],
    };

    const elements = extractPickElements(webTree, WIN, DISPLAYS, []);
    // Navigation landmark around link, and link itself inside it.
    expect(elementAt(elements, { x: 140, y: 170 })).toMatchObject({ role: "link", name: "소개" });
    expect(elementAt(elements, { x: 500, y: 170 })).toMatchObject({ role: "navigation", name: "주요 메뉴" });
    // Heading & paragraph absorb inner statictext.
    expect(elementAt(elements, { x: 200, y: 215 })).toMatchObject({ role: "heading", name: "핵심 동작 확인" });
    expect(elementAt(elements, { x: 200, y: 260 })).toMatchObject({ role: "paragraph", named: false });
    // Image with alt description.
    expect(elementAt(elements, { x: 180, y: 330 })).toMatchObject({ role: "image", name: "주간 응답 속도 막대 그래프" });
    // Table cell & table background.
    expect(elementAt(elements, { x: 150, y: 395 })).toMatchObject({ role: "cell" });
    expect(elementAt(elements, { x: 400, y: 460 })).toMatchObject({ role: "table" });
    // Simple list item & list background.
    expect(elementAt(elements, { x: 150, y: 530 })).toMatchObject({ role: "item", snippet: "첫 번째 항목" });
    expect(elementAt(elements, { x: 150, y: 580 })).toMatchObject({ role: "list" });
  });

  // Review S4: a named table filling the window was dropped as a wrapper, so its empty part picked the whole window.
  it("keeps a named container as large as its window, and drops an unnamed one", () => {
    const tree: AdNode = {
      role: "window",
      bounds: WIN,
      children: [
        { role: "group", bounds: WIN, children: [{ role: "table", name: "주문 목록", bounds: { x: WIN.x, y: WIN.y + 20, width: WIN.width, height: WIN.height - 20 }, children: [{ role: "cell", bounds: box(110, 140, 100, 30), children: [{ role: "statictext", value: "1", bounds: box(112, 142, 20, 20) }] }] }] },
      ],
    };
    const elements = extractPickElements(tree, WIN, DISPLAYS, []);
    expect(elementAt(elements, { x: WIN.x + WIN.width - 10, y: WIN.y + WIN.height - 10 })).toMatchObject({ role: "table", name: "주문 목록" });
    expect(elements.some((element) => element.role === "group")).toBe(false);
    // An unnamed table as large as its window is a table all the same: its empty part picks it, not the window.
    const unnamed: AdNode = { role: "window", bounds: WIN, children: [{ role: "table", bounds: WIN, children: [{ role: "row", bounds: box(100, 100, 800, 30), children: [{ role: "cell", bounds: box(100, 100, 200, 30), children: [{ role: "statictext", value: "1", bounds: box(102, 102, 20, 20) }] }] }] }] };
    expect(elementAt(extractPickElements(unnamed, WIN, DISPLAYS, []), { x: 800, y: 600 })).toMatchObject({ role: "table" });
  });

  // Recheck F1: a web page's unnamed wrapper carries an action, so its blank space picked the whole page as one element.
  it("drops an unnamed page-sized group even when it has an action, and keeps what is inside it", () => {
    // The shape of the Aside test page: the wrapper about 82 % of the window, a smaller clickable card, a table and a button inside.
    const page = box(130, 160, 720, 540);
    const tree: AdNode = {
      role: "window",
      bounds: WIN,
      children: [
        {
          role: "group",
          available_actions: ["Click"],
          bounds: page,
          children: [
            { role: "group", available_actions: ["Click"], bounds: box(140, 170, 300, 200), children: [{ role: "statictext", value: "카드", bounds: box(150, 180, 40, 20) }] },
            { role: "table", bounds: box(460, 170, 380, 300), children: [{ role: "cell", bounds: box(470, 180, 100, 30), children: [{ role: "statictext", value: "1", bounds: box(472, 182, 20, 20) }] }] },
            { role: "button", name: "보내기", available_actions: ["Click"], bounds: box(140, 600, 80, 30) },
          ],
        },
      ],
    };
    const elements = extractPickElements(tree, WIN, DISPLAYS, []);
    // Blank space on the page picks no element (the click then takes the window), and nothing listed is the page.
    expect(elementAt(elements, { x: 600, y: 600 })).toBeNull();
    expect(elements.some((element) => element.id === "0")).toBe(false);
    expect(elementAt(elements, { x: 300, y: 300 })).toMatchObject({ role: "group", id: "0.0" });
    expect(elementAt(elements, { x: 800, y: 450 })).toMatchObject({ role: "table" });
    expect(elementAt(elements, { x: 150, y: 610 })).toMatchObject({ role: "button", name: "보내기" });
    // A named one of the same size is a real element and stays.
    const named = { ...tree, children: [{ ...tree.children![0]!, name: "본문" }] };
    expect(elementAt(extractPickElements(named, WIN, DISPLAYS, []), { x: 600, y: 600 })).toMatchObject({ id: "0" });
  });

  it("reads a Windows web heading, a statictext with the subrole heading, as the heading over its own text", () => {
    // The shape Windows' reader gave for an <h2> in Aside: the heading's text again as a smaller statictext inside it.
    const tree: AdNode = {
      role: "window",
      bounds: WIN,
      children: [{ role: "statictext", subrole: "heading", name: "핵심 동작 확인", bounds: box(110, 200, 600, 36), children: [{ role: "statictext", subrole: "description", name: "핵심 동작 확인", bounds: box(110, 202, 150, 32) }] }],
    };
    const elements = extractPickElements(tree, WIN, DISPLAYS, []);
    expect(elementAt(elements, { x: 150, y: 215 })).toMatchObject({ role: "heading", name: "핵심 동작 확인", named: true });
    expect(elements).toHaveLength(1);
  });

  it("filters occluded/offscreen elements, marks partial visibility, and returns empty for apps exposing no elements", () => {
    const inFront = [box(500, 100, 450, 300)];
    const tree: AdNode = {
      role: "window",
      bounds: WIN,
      children: [
        // Wholly covered by inFront -> excluded.
        { role: "button", name: "Covered", bounds: box(550, 150, 80, 30) },
        // Partly covered by inFront -> kept with fullyVisible: false.
        { role: "button", name: "Half", bounds: box(460, 150, 80, 30) },
        // Clipped past window bottom -> kept with fullyVisible: false and hitBounds clamped to window.
        { role: "button", name: "Clipped", bounds: box(120, 680, 80, 40) },
        // Marked offscreen -> excluded.
        { role: "button", name: "Off", states: ["offscreen"], bounds: box(120, 200, 80, 30) },
      ],
    };
    const elements = extractPickElements(tree, WIN, DISPLAYS, inFront);
    expect(elements.map((e) => [e.name, e.fullyVisible])).toEqual([
      ["Clipped", false],
      ["Half", false],
    ]);
    expect(elements[0]!.hitBounds).toEqual(box(120, 680, 80, 20));
    expect(extractPickElements({ role: "window", bounds: WIN }, WIN, DISPLAYS, [])).toEqual([]);
  });
});

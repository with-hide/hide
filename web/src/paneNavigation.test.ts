// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { adjacentPane } from "./paneNavigation";

/** DOM geometry is the browser's boundary; the navigation decision stays real. */
function pane(canvas: HTMLElement, id: string, x: number, y: number, width: number, height: number) {
  const leaf = document.createElement("div");
  leaf.dataset.layoutPane = id;
  leaf.innerHTML = `<div data-pane-view="${id}"></div>`;
  leaf.getBoundingClientRect = () => new DOMRect(x, y, width, height);
  canvas.append(leaf);
}
function canvas(tab: string, remote = false) {
  const element = document.createElement("div");
  element.dataset.canvas = tab;
  if (remote) element.dataset.remoteCanvas = "true";
  document.body.append(element);
  return element;
}

afterEach(() => { document.body.replaceChildren(); vi.unstubAllGlobals(); });

describe("directional terminal navigation", () => {
  it.each([false, true])("uses shared edges in the drawn canvas (remote: %s)", (remote) => {
    vi.stubGlobal("CSS", { escape: (id: string) => id });
    const tab = canvas("current", remote);
    pane(tab, "left", 0, 0, 400, 600);
    pane(tab, "top", 400, 0, 400, 200);
    pane(tab, "bottom", 400, 200, 400, 400);
    pane(canvas("other-tab"), "unrelated", 400, 0, 400, 600);
    // The larger shared edge wins; the result is not DOM order or a pane id sort.
    expect(adjacentPane("left", "right")).toBe("bottom");
    expect(adjacentPane("bottom", "up")).toBe("top");
    expect(adjacentPane("top", "down")).toBe("bottom");
    expect(adjacentPane("bottom", "left")).toBe("left");
    expect(adjacentPane("bottom", "right")).toBeNull();
    tab.dataset.zoomed = "true";
    expect(adjacentPane("bottom", "left")).toBeNull();
  });

  it("crosses fractional edges at page zoom, but never jumps a pane-sized gap", () => {
    vi.stubGlobal("CSS", { escape: (id: string) => id });
    const tab = canvas("scaled", true);
    // Observed in Chromium at page zoom: the shared edge differs by 0.000015px.
    pane(tab, "top", 722, 64.80000305175781, 381.20001220703125, 327.20001220703125);
    pane(tab, "bottom", 722, 392, 381.20001220703125, 327.20001220703125);
    pane(tab, "left", 340.8000183105469, 64.80000305175781, 381.20001220703125, 654.4000244140625);
    pane(tab, "distant", 1600, 392, 300, 327);
    expect(adjacentPane("left", "right")).toBe("top");
    expect(adjacentPane("bottom", "up")).toBe("top");
    expect(adjacentPane("top", "down")).toBe("bottom");
    expect(adjacentPane("bottom", "right")).toBeNull();
  });

  it("ignores parked zero-sized panes, a missing owner and a single pane", () => {
    vi.stubGlobal("CSS", { escape: (id: string) => id });
    const tab = canvas("single");
    pane(tab, "only", 0, 0, 400, 600);
    pane(tab, "parked", 400, 0, 0, 0);
    expect(adjacentPane("only", "right")).toBeNull();
    expect(adjacentPane("retired", "left")).toBeNull();
  });

  it("crosses the 6px card gap between adjacent panes without jumping across another pane", () => {
    vi.stubGlobal("CSS", { escape: (id: string) => id });
    document.documentElement.style.setProperty("--size-pane-gap", "6px");
    try {
      const tab = canvas("cards");
      pane(tab, "left", 6, 6, 394, 588);
      pane(tab, "top", 406, 6, 394, 291);
      pane(tab, "bottom", 406, 303, 394, 291);
      pane(tab, "far", 806, 6, 394, 588);
      expect(adjacentPane("left", "right")).toBe("top");
      expect(adjacentPane("top", "down")).toBe("bottom");
      expect(adjacentPane("bottom", "up")).toBe("top");
      expect(adjacentPane("bottom", "left")).toBe("left");
      expect(adjacentPane("left", "left")).toBeNull();
      expect(adjacentPane("far", "left")).toBe("top");
    } finally {
      document.documentElement.style.removeProperty("--size-pane-gap");
    }
  });

  it("scales --size-pane-gap by effective CSS zoom when crossing zoomed pane gaps", () => {
    vi.stubGlobal("CSS", { escape: (id: string) => id });
    document.documentElement.style.setProperty("--size-pane-gap", "6px");
    try {
      const tab = canvas("zoomed-css") as HTMLElement & { currentCSSZoom?: number };
      tab.currentCSSZoom = 1.25;
      // 6px gap at 1.25 CSS zoom renders as 7.5px between getBoundingClientRect edges.
      pane(tab, "left", 7.5, 7.5, 492.5, 735);
      pane(tab, "top", 507.5, 7.5, 492.5, 363.75);
      pane(tab, "bottom", 507.5, 378.75, 492.5, 363.75);
      expect(adjacentPane("bottom", "up")).toBe("top");
      expect(adjacentPane("top", "left")).toBe("left");
      expect(adjacentPane("left", "right")).toBe("top");
      expect(adjacentPane("top", "down")).toBe("bottom");
    } finally {
      document.documentElement.style.removeProperty("--size-pane-gap");
    }
  });

  it("throws when --size-pane-gap is set to an unparsable value", () => {
    vi.stubGlobal("CSS", { escape: (id: string) => id });
    document.documentElement.style.setProperty("--size-pane-gap", "auto");
    try {
      const tab = canvas("broken");
      pane(tab, "left", 0, 0, 400, 600);
      pane(tab, "right", 400, 0, 400, 600);
      expect(() => adjacentPane("left", "right")).toThrow("Invalid --size-pane-gap");
    } finally {
      document.documentElement.style.removeProperty("--size-pane-gap");
    }
  });
});

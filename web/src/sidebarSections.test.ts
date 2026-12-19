import { describe, expect, it } from "vitest";
import { adjacentSidebarSection, applySidebarSectionsEvent, canHideSidebarSection, moveSidebarSection, visibleSidebarSections } from "./sidebarSections";
import { sidebarSectionsOf, type SidebarSection } from "./snapshot";

const ALL = new Set<SidebarSection>(["shortcuts", "bots", "list"]);

describe("sidebarSectionsOf", () => {
  it("defaults to shortcuts, bots, list with nothing folded or hidden", () => {
    expect(sidebarSectionsOf()).toEqual({
      order: ["shortcuts", "bots", "list"],
      folded: [],
      hidden: [],
    });
  });

  it("repairs duplicates, missing entries, unknown values, and never hides list", () => {
    expect(
      sidebarSectionsOf({
        order: ["list", "list", "unknown" as SidebarSection],
        folded: ["bots", "bots", "unknown" as SidebarSection],
        hidden: ["list", "shortcuts", "shortcuts"],
      }),
    ).toEqual({
      order: ["list", "shortcuts", "bots"],
      folded: ["bots"],
      hidden: ["shortcuts"],
    });
  });
});

describe("visibleSidebarSections and moveSidebarSection", () => {
  it("moves sections up and down across all three visible sections", () => {
    const sections = sidebarSectionsOf();
    const visible = visibleSidebarSections(sections, ALL);
    expect(visible).toEqual(["shortcuts", "bots", "list"]);
    expect(adjacentSidebarSection(visible, "shortcuts", "up")).toBeNull();
    expect(adjacentSidebarSection(visible, "shortcuts", "down")).toBe("bots");
    expect(adjacentSidebarSection(visible, "list", "down")).toBeNull();

    expect(moveSidebarSection(sections.order, visible, "shortcuts", "up")).toBeNull();
    expect(moveSidebarSection(sections.order, visible, "shortcuts", "down")).toEqual(["bots", "shortcuts", "list"]);
    expect(moveSidebarSection(sections.order, visible, "list", "up")).toEqual(["shortcuts", "list", "bots"]);
    expect(moveSidebarSection(sections.order, visible, "list", "down")).toBeNull();
  });

  it("jumps past a hidden or unavailable middle section in one step", () => {
    const sections = sidebarSectionsOf({ order: ["shortcuts", "bots", "list"], hidden: ["bots"] });
    const visible = visibleSidebarSections(sections, ALL);
    expect(visible).toEqual(["shortcuts", "list"]);
    expect(adjacentSidebarSection(visible, "shortcuts", "down")).toBe("list");
    expect(adjacentSidebarSection(visible, "list", "up")).toBe("shortcuts");

    // Moving shortcuts down places it below list, keeping bots in the full order.
    expect(moveSidebarSection(sections.order, visible, "shortcuts", "down")).toEqual(["bots", "list", "shortcuts"]);
    // Moving list up places it above shortcuts, keeping bots in the full order.
    expect(moveSidebarSection(sections.order, visible, "list", "up")).toEqual(["list", "shortcuts", "bots"]);
  });

  it("keeps list visible even when hidden contains list, and cannot hide list", () => {
    expect(canHideSidebarSection("shortcuts")).toBe(true);
    expect(canHideSidebarSection("bots")).toBe(true);
    expect(canHideSidebarSection("list")).toBe(false);

    const visible = visibleSidebarSections(
      { order: ["shortcuts", "bots", "list"], folded: [], hidden: ["list", "shortcuts"] },
      ALL,
    );
    expect(visible).toEqual(["bots", "list"]);
  });
});

describe("applySidebarSectionsEvent", () => {
  it("applies order, fold, and hide changes while refusing to hide list", () => {
    let state = sidebarSectionsOf();
    state = applySidebarSectionsEvent(state, { order: ["list", "shortcuts", "bots"] });
    expect(state.order).toEqual(["list", "shortcuts", "bots"]);

    state = applySidebarSectionsEvent(state, { fold: { section: "shortcuts", folded: true } });
    expect(state.folded).toEqual(["shortcuts"]);

    state = applySidebarSectionsEvent(state, { hide: { section: "bots", hidden: true } });
    expect(state.hidden).toEqual(["bots"]);

    state = applySidebarSectionsEvent(state, { hide: { section: "list", hidden: true } });
    expect(state.hidden).toEqual(["bots"]);

    state = applySidebarSectionsEvent(state, { hide: { section: "bots", hidden: false } });
    expect(state.hidden).toEqual([]);
  });
});

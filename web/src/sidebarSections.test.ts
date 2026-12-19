import { describe, expect, it } from "vitest";
import { adjacentSidebarSection, canHideSidebarSection, HIDEABLE_SIDEBAR_SECTIONS, moveSidebarSection, visibleSidebarSections } from "./sidebarSections";
import { sidebarSectionsOf, type SidebarSection } from "./snapshot";

const ALL = new Set<SidebarSection>(["shortcuts", "bots", "list"]);

describe("sidebarSectionsOf", () => {
  it("fills the default layout when absent and returns the core's value as-is when present", () => {
    expect(sidebarSectionsOf()).toEqual({
      order: ["shortcuts", "bots", "list"],
      folded: [],
      hidden: [],
    });
    const stored = { order: ["list", "shortcuts", "bots"] as SidebarSection[], folded: ["shortcuts"] as SidebarSection[], hidden: ["bots"] as SidebarSection[] };
    expect(sidebarSectionsOf(stored)).toBe(stored);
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
    const sections = { order: ["shortcuts", "bots", "list"] as SidebarSection[], folded: [], hidden: ["bots"] as SidebarSection[] };
    const visible = visibleSidebarSections(sections, ALL);
    expect(visible).toEqual(["shortcuts", "list"]);
    expect(adjacentSidebarSection(visible, "shortcuts", "down")).toBe("list");
    expect(adjacentSidebarSection(visible, "list", "up")).toBe("shortcuts");

    expect(moveSidebarSection(sections.order, visible, "shortcuts", "down")).toEqual(["bots", "list", "shortcuts"]);
    expect(moveSidebarSection(sections.order, visible, "list", "up")).toEqual(["list", "shortcuts", "bots"]);
  });

  it("exposes one canHideSidebarSection rule and derives hideable sections from it", () => {
    expect(canHideSidebarSection("shortcuts")).toBe(true);
    expect(canHideSidebarSection("bots")).toBe(true);
    expect(canHideSidebarSection("list")).toBe(false);
    expect(HIDEABLE_SIDEBAR_SECTIONS).toEqual(["shortcuts", "bots"]);
  });
});

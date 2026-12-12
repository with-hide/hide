import { describe, expect, it } from "vitest";
import { openedFiles } from "./explorerOpened";
import type { ViewDisplaySnapshot, ViewLayoutSnapshot } from "./snapshot";

const tab = (id: string, path: string, more: Partial<ViewDisplaySnapshot> = {}): ViewDisplaySnapshot => ({ id, tab_id: `t-${id}`, path, label: path.split("/").pop() ?? path, kind: "file", committed: null, preview: false, state: "open", reason: null, ...more });

function layout(...areas: ViewDisplaySnapshot[][]): ViewLayoutSnapshot {
  const area = (index: number) => ({ area: { id: `a${index + 1}`, active: areas[index]![0]?.id ?? "", displays: areas[index]! } });
  const root = areas.length === 1 ? area(0) : { split: { id: "s1", axis: "row" as const, ratio: 0.5, first: area(0), second: area(1) } };
  return { root, active_area: "a1", limits: { areas: 8, depth: 4, displays: 64 }, display_count: areas.flat().length } as ViewLayoutSnapshot;
}

describe("openedFiles", () => {
  it("marks a Workspace desk's file tabs of the tree's checkout, a path once however many areas show it", () => {
    const desk = { device_id: "mac", path: "/repo", layout: layout([tab("d1", "/repo/a.md"), tab("d2", "/repo/b.md", { kind: "diff" })], [tab("d3", "/repo/a.md"), tab("d4", "/repo/c.md")]) };
    const opened = openedFiles(desk, { device: "mac", root: "/repo" });
    expect([...opened]).toEqual(["/repo/a.md", "/repo/c.md"]);
  });

  it("reads no tab of another machine or another checkout as open, though its path repeats", () => {
    const desk = { device_id: "mac", path: "/repo", layout: layout([tab("d2", "/repo/a.md")]) };
    expect(openedFiles(desk, { device: "studio", root: "/repo" }).size).toBe(0);
    expect(openedFiles(desk, { device: "mac", root: "/other" }).size).toBe(0);
  });

  it("matches a tab of Hide Bot's desk by the checkout it names, not the desk's own", () => {
    const desk = { device_id: "mac", path: "/desk", layout: layout([tab("d2", "/repo/a.md", { origin: { device_id: "studio", path: "/repo" } }), tab("d3", "/repo/b.md", { origin: { device_id: "mac", path: "/repo" } })]) };
    expect([...openedFiles(desk, { device: "studio", root: "/repo" })]).toEqual(["/repo/a.md"]);
    expect([...openedFiles(desk, { device: "mac", root: "/repo" })]).toEqual(["/repo/b.md"]);
  });

  it("marks an HTML file the View shows as its page as open, but no web page and no page of another checkout", () => {
    const page = (id: string, url: string, more: Partial<ViewDisplaySnapshot> = {}) => tab(id, "", { kind: "browser", url, label: url, ...more });
    const desk = { device_id: "mac", path: "/repo", layout: layout([page("d1", "file:///repo/site/index.html"), page("d2", "https://example.com/a.html"), tab("d3", "/repo/notes.html")]) };
    expect([...openedFiles(desk, { device: "mac", root: "/repo" })]).toEqual(["/repo/site/index.html", "/repo/notes.html"]);
    expect(openedFiles(desk, { device: "studio", root: "/repo" }).size).toBe(0);
    const bot = { device_id: "mac", path: "/desk", layout: layout([page("d1", "file:///repo/index.html", { origin: { device_id: "studio", path: "/repo" } })]) };
    expect([...openedFiles(bot, { device: "studio", root: "/repo" })]).toEqual(["/repo/index.html"]);
    expect(openedFiles(bot, { device: "mac", root: "/repo" }).size).toBe(0);
  });

  it("has nothing open with no desk, no layout or no tree", () => {
    expect(openedFiles(null, { device: "mac", root: "/repo" }).size).toBe(0);
    expect(openedFiles({ device_id: "mac", path: "/repo" }, { device: "mac", root: "/repo" }).size).toBe(0);
    expect(openedFiles({ device_id: "mac", path: "/repo", layout: layout([tab("d1", "/repo/a.md")]) }, null).size).toBe(0);
  });
});

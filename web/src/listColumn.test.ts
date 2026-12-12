import { describe, expect, it } from "vitest";
import { draggedListColumn, listColumnToSend, resetListColumn, storedListColumn } from "./listColumn";

// A floor of 180, a ceiling of 440 and a 48-wide rail as bounds: the rail snaps once the pointer is under 114.
const bounds = { min: 180, max: 440, rail: 48 };
const open = (width: number) => ({ width, folded: false });
const folded = (width: number) => ({ width, folded: true });

describe("storedListColumn", () => {
  it("draws the first width until dragged and a kept width within the bounds", () => {
    expect(storedListColumn({}, 240, bounds)).toEqual(open(240));
    expect(storedListColumn({ list_width: 200, list_folded: true }, 240, bounds)).toEqual(folded(200));
    expect(storedListColumn({ list_width: 9000 }, 240, bounds)).toEqual(open(440));
  });
});

describe("draggedListColumn", () => {
  it("follows the pointer between the bounds as the sidebar's edge does", () => {
    expect(draggedListColumn(open(240), -40, bounds)).toEqual(open(200));
    expect(draggedListColumn(open(240), 500, bounds)).toEqual(open(440));
  });

  it("stops at the floor, then snaps to the rail past halfway to it, keeping the width it unfolds to", () => {
    expect(draggedListColumn(open(240), -100, bounds)).toEqual(open(180));
    expect(draggedListColumn(open(240), -126, bounds)).toEqual(open(180));
    expect(draggedListColumn(open(240), -127, bounds)).toEqual(folded(240));
  });

  it("unfolds a rail dragged out past the same point to its width, or wider under the pointer", () => {
    expect(draggedListColumn(folded(300), 30, bounds)).toEqual(folded(300));
    expect(draggedListColumn(folded(300), 66, bounds)).toEqual(open(300));
    expect(draggedListColumn(folded(300), 352, bounds)).toEqual(open(400));
  });
});

describe("resetListColumn", () => {
  it("unfolds a rail to its width and returns an open column to the first width", () => {
    expect(resetListColumn(folded(300), 240)).toEqual(open(300));
    expect(resetListColumn(open(320), 240)).toEqual(open(240));
  });
});

describe("listColumnToSend", () => {
  it("sends only what moved, a width and its unfold as one change", () => {
    expect(listColumnToSend(open(240), open(240))).toBeNull();
    expect(listColumnToSend(folded(240), folded(240))).toBeNull();
    expect(listColumnToSend(open(240), folded(240))).toEqual({ list_folded: true });
    expect(listColumnToSend(folded(240), open(400))).toEqual({ list_width: 400, list_folded: false });
    expect(listColumnToSend(open(240), open(200))).toEqual({ list_width: 200 });
  });
});

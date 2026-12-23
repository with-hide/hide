import { expect, it } from "vitest";
import { listOrder, lookPlace, talkOrder } from "./lookPages";
import type { LookRow } from "./protocol";

const row = (id: string, unseen: boolean): LookRow => ({ id, kind: "doc", name: id, unseen, at: 1 });

it("pages in the order the list drew, not seen first, which a View turning seen under the reader does not move", () => {
  const rows = [row("a", false), row("b", true), row("c", true)];
  const order = listOrder(rows);
  expect(order).toEqual(["b", "c", "a"]);
  const seen = rows.map((one) => ({ ...one, unseen: false }));
  expect(lookPlace("b", order, seen)).toMatchObject({ at: 1, total: 3, previous: null, next: { id: "c" } });
  expect(lookPlace("a", order, seen)).toMatchObject({ at: 3, total: 3, previous: { id: "c" }, next: null });
  // Opened before its list came, it stands where it was pressed: among the ones not seen.
  expect(listOrder(seen, { id: "b", unseen: true })).toEqual(["b", "a", "c"]);
});

it("pages from a conversation in the order it draws its rows, each once, then the Views it draws none of as the list has them", () => {
  const rows = [row("new", true), row("second", true), row("first", true), row("old", false)];
  expect(talkOrder(["first", "second", "first"], rows)).toEqual(["first", "second", "new", "old"]);
});

it("passes over a View closed since, and has no pages for one alone or one no list holds", () => {
  const order = ["a", "b", "c"];
  expect(lookPlace("a", order, [row("a", false), row("c", false)])).toMatchObject({ at: 1, total: 2, next: { id: "c" } });
  // The one on screen keeps its place while the computer closes it.
  expect(lookPlace("b", order, [row("a", false), row("c", false)])).toMatchObject({ at: 2, total: 3 });
  expect(lookPlace("a", ["a"], [row("a", false)])).toBeNull();
  expect(lookPlace("a", [], [])).toBeNull();
});

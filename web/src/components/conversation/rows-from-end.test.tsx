// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import type { RowSpan } from "./drawn-rows";
import { useRowsFromEnd } from "./rows-from-end";

vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
const named = (from: number, to: number) => Array.from({ length: to - from }, (_, at) => ({ key: `r${from + at}` }));

function shown() {
  const root = createRoot(document.createElement("div"));
  let now: ReturnType<typeof useRowsFromEnd>;
  let rows: { key: string }[] = [];
  function Rows({ keep, kept }: { keep: readonly RowSpan[]; kept: string | null }) {
    now = useRowsFromEnd(rows, (key) => { const at = rows.findIndex((row) => row.key === key); return at < 0 ? undefined : at; }, keep, kept);
    return null;
  }
  const draw = async (next: { key: string }[], keep: readonly RowSpan[] = [], kept: string | null = null) => {
    rows = next;
    await act(async () => root.render(<Rows keep={keep} kept={kept} />));
    return rows[now.from]?.key;
  };
  const more = async () => {
    let any = false;
    await act(async () => { any = now.more(); });
    return [any, rows[now.from]?.key];
  };
  return { draw, more };
}

it("draws a long conversation's end first, more over it when asked, and none of those a second time as pages and words join", async () => {
  const { draw, more } = shown();
  expect(await draw([])).toBeUndefined();
  expect(await draw(named(100, 200))).toBe("r176");
  expect(await more()).toEqual([true, "r164"]);
  expect(await draw(named(70, 203))).toBe("r164");
  for (let step = 0; step < 7; step += 1) await more();
  expect(await more()).toEqual([true, "r70"]);
  expect(await more()).toEqual([false, "r70"]);
  // Read anew in place of the ones held, it starts from its end again.
  expect(await draw(named(300, 400))).toBe("r376");
});

// A turn cut by a page's edge folds into one line named by the first step held, so the page before gives that line another name.
it("keeps every row drawn as the page before names the first of them anew", async () => {
  const { draw, more } = shown();
  await draw([{ key: "10~trail" }, ...named(14, 60)]);
  while ((await more())[0]) { /* up to the top */ }
  expect(await draw([{ key: "u1" }, { key: "1~trail" }, ...named(14, 60)])).toBe("1~trail");
});

it("keeps every row drawn as the first of them moves down under words that came", async () => {
  const { draw } = shown();
  expect(await draw(named(0, 40))).toBe("r16");
  expect(await draw([...named(0, 16), ...named(17, 40), { key: "r16" }, { key: "r40" }])).toBe("r15"); // r17 was the second: none is lost, one more is drawn.
});

it("draws down from a message brought into view, which stays once it is lit no more, and from the place come back to", async () => {
  const { draw } = shown();
  expect(await draw(named(0, 100), [["r40", "r40"]])).toBe("r40");
  expect(await draw(named(0, 100))).toBe("r40");
  expect(await shown().draw(named(0, 100), [], "r12")).toBe("r12");
});

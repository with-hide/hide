// @vitest-environment jsdom
// The status marks' one language (operator decisions 2026-12-02 and 2026-12-03, docs/status-model/marks-and-lineage.md, The mark):
// every mark is one circle of the same size, filled or a ring, the operator's turn is one look whatever asked, working
// is grey and only it moves, and a change of mark changes that circle rather than drawing another.
import { act, type ReactElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { StatusMark } from "./status-mark";
import type { RowMark } from "../snapshot";

afterEach(() => { vi.unstubAllGlobals(); document.body.replaceChildren(); });

async function mount(mark: ReactElement): Promise<{ host: HTMLElement; root: Root }> {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const host = document.createElement("div"); document.body.append(host);
  const root = createRoot(host);
  await act(async () => root.render(mark));
  return { host, root };
}

async function draw(mark: ReactElement): Promise<HTMLElement> {
  return (await mount(mark)).host.querySelector<HTMLElement>("[data-mark]")!;
}

/** What the eye takes from a mark: for each circle, whether it is filled and its colour classes. */
function shape(element: HTMLElement): string[] {
  return [...element.querySelectorAll("circle")].map((circle) => {
    const colour = (circle.getAttribute("class") ?? "").split(" ").filter((name) => name.startsWith("fill-") || name.startsWith("stroke-"));
    return [circle.getAttribute("fill-opacity") === "1" ? "dot" : "ring", ...colour].join(" ");
  });
}

const outer = (element: HTMLElement) => Math.max(...[...element.querySelectorAll("circle")].map((circle) => Number(circle.getAttribute("r")) + Number(circle.getAttribute("stroke-width") ?? 0) / 2));

it("draws the operator's turn as one warning dot whatever asked, and a View to look at as a dot to read", async () => {
  const turn = shape(await draw(<StatusMark mark="turn" />));
  expect(turn).toEqual(["dot fill-warning stroke-warning"]);
  expect(shape(await draw(<StatusMark mark="going" human />))).toEqual(turn);
  // A View to look at is to read, never the turn (operator decision 2026-12-03).
  expect(shape(await draw(<StatusMark mark="look" />))).toEqual(shape(await draw(<StatusMark mark="unread" />)));
  // A row Hide cannot read says nothing of whose move it is, a person's step included (agentRow.ts, markWords).
  expect(shape(await draw(<StatusMark mark="unknown" human />))).toEqual([]);
  expect(shape(await draw(<StatusMark mark="unread" />))).not.toEqual(turn);
});

it("draws every mark as one circle of the same size, so no mark reads bigger or smaller than another", async () => {
  const marks: RowMark[] = ["turn", "going", "waiting", "done", "unread", "quiet"];
  const sizes: number[] = [];
  for (const mark of marks) {
    const drawn = await draw(<StatusMark mark={mark} />);
    expect(drawn.querySelectorAll("circle")).toHaveLength(1);
    sizes.push(outer(drawn));
  }
  expect(new Set(sizes).size).toBe(1);
});

it("draws working as a grey dot that breathes and a waiting agent as the same grey dot held still and faint", async () => {
  const going = await draw(<StatusMark mark="going" />);
  expect(shape(going)).toEqual(["dot fill-status-working stroke-status-working"]);
  // The dot itself fades and comes back where motion is allowed; nothing is drawn behind it.
  expect(going.querySelector("circle")!.getAttribute("class")).toContain("motion-safe:animate-working-pulse");
  const waiting = await draw(<StatusMark mark="waiting" />);
  expect(shape(waiting)).toEqual(["dot fill-status-working stroke-status-working"]);
  // Still and as faint as the resting ring, so it is not one more bright filled dot beside done and to read.
  expect(waiting.querySelector("circle")!.getAttribute("class")).toContain("opacity-(--opacity-quiet-mark)");
  expect(going.querySelector("circle")!.getAttribute("class")).not.toContain("opacity-(");
  for (const still of ["turn", "waiting", "done", "unread", "quiet"] as const) {
    expect((await draw(<StatusMark mark={still} />)).innerHTML).not.toContain("animate");
  }
});

it("changes the same circle when the mark changes, so its colour and fill move rather than a new shape popping in", async () => {
  const { host, root } = await mount(<StatusMark mark="quiet" />);
  const circle = host.querySelector("circle")!;
  expect(circle.getAttribute("class")).toContain("status-mark-circle");
  for (const next of ["going", "waiting", "turn", "done"] as const) {
    await act(async () => root.render(<StatusMark mark={next} />));
    expect(host.querySelector("circle")).toBe(circle);
    expect(shape(host.querySelector<HTMLElement>("[data-mark]")!)).toEqual(shape(await draw(<StatusMark mark={next} />)));
  }
});

it("dims a read turn and keeps the moon for a sleeping agent and an empty slot for an unknown row", async () => {
  const read = await draw(<StatusMark mark="turn" read />);
  expect(read.className).toContain("opacity-(--opacity-read-turn)");
  expect((await draw(<StatusMark mark="asleep" />)).querySelector(".lucide-moon")).not.toBeNull();
  expect((await draw(<StatusMark mark="unknown" />)).childElementCount).toBe(0);
});

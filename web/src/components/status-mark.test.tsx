// @vitest-environment jsdom
// The status marks' one language (operator decision 2026-12-02, docs/status-model/marks-and-lineage.md, The mark):
// every mark is one dot of the same size, the operator's turn is one shape whatever asked, and only work moves.
import { act, type ReactElement } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { StatusMark } from "./status-mark";
import type { RowMark } from "../snapshot";

afterEach(() => { vi.unstubAllGlobals(); document.body.replaceChildren(); });

async function draw(mark: ReactElement): Promise<HTMLElement> {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const host = document.createElement("div"); document.body.append(host);
  await act(async () => createRoot(host).render(mark));
  return host.querySelector<HTMLElement>("[data-mark]")!;
}

/** What the eye takes from a mark: each circle's radius, whether it is filled, and its colour class. */
function shape(element: HTMLElement): string[] {
  return [...element.querySelectorAll("circle")].map((circle) => `${circle.getAttribute("r")} ${circle.getAttribute("fill") === "none" ? "ring" : "dot"} ${circle.getAttribute("class")}`);
}

const outer = (element: HTMLElement) => Math.max(...[...element.querySelectorAll("circle")].map((circle) => Number(circle.getAttribute("r")) + Number(circle.getAttribute("stroke-width") ?? 0) / 2));

it("draws the operator's turn as one shape whatever asked: a question, a View to look at, a person's step on a working row", async () => {
  const turn = shape(await draw(<StatusMark mark="turn" />));
  expect(turn.some((part) => part.includes("ring"))).toBe(true);
  expect(turn.some((part) => part.includes("dot"))).toBe(true);
  expect(shape(await draw(<StatusMark mark="look" />))).toEqual(turn);
  expect(shape(await draw(<StatusMark mark="going" human />))).toEqual(turn);
  // A row Hide cannot read says nothing of whose move it is, a person's step included (agentRow.ts, markWords).
  expect(shape(await draw(<StatusMark mark="unknown" human />))).toEqual([]);
  expect(shape(await draw(<StatusMark mark="unread" />))).not.toEqual(turn);
});

it("draws every dot and ring at the same size, so no mark reads bigger or smaller than another", async () => {
  const marks: RowMark[] = ["turn", "going", "waiting", "done", "unread", "quiet"];
  const sizes: number[] = [];
  for (const mark of marks) sizes.push(outer(await draw(<StatusMark mark={mark} />)));
  expect(new Set(sizes).size).toBe(1);
});

it("moves only while the agent works: a waiting agent's dot is the working dot standing still", async () => {
  const going = await draw(<StatusMark mark="going" />);
  const waiting = await draw(<StatusMark mark="waiting" />);
  expect(going.querySelector("svg")?.getAttribute("class")).toContain("motion-safe:animate-working-pulse");
  expect(waiting.querySelector("svg")?.getAttribute("class")).not.toContain("animate");
  expect(shape(waiting)).toEqual(shape(going));
  for (const still of ["turn", "done", "unread", "quiet"] as const) {
    expect((await draw(<StatusMark mark={still} />)).querySelector("svg")?.getAttribute("class")).not.toContain("animate");
  }
});

it("dims a read turn and keeps the moon for a sleeping agent and an empty slot for an unknown row", async () => {
  const read = await draw(<StatusMark mark="turn" read />);
  expect(read.className).toContain("opacity-(--opacity-read-status)");
  expect((await draw(<StatusMark mark="asleep" />)).querySelector(".lucide-moon")).not.toBeNull();
  expect((await draw(<StatusMark mark="unknown" />)).childElementCount).toBe(0);
});

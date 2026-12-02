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

it("moves only while the agent works, a light behind a whole dot, and draws a waiting agent as a ring in the working colour", async () => {
  const going = await draw(<StatusMark mark="going" />);
  const moving = going.querySelectorAll('[class*="animate"]');
  expect(moving).toHaveLength(1);
  // The light moves only where motion is allowed and is unseen otherwise; the dot itself never fades.
  expect(moving[0]!.getAttribute("class")).toContain("motion-safe:animate-working-glow");
  expect(moving[0]!.getAttribute("class")).toContain("opacity-0");
  expect(shape(going).filter((part) => !part.includes("animate"))).toEqual([expect.stringMatching(/ dot fill-agent-working$/)]);
  // Waiting is an agent at rest while its work runs: the quiet ring's shape, in the working colour, standing still.
  const waiting = shape(await draw(<StatusMark mark="waiting" />));
  const quiet = shape(await draw(<StatusMark mark="quiet" />));
  expect(waiting).toHaveLength(1);
  expect(waiting[0]).toContain("ring stroke-agent-working");
  expect(waiting[0]!.split(" ")[0]).toBe(quiet[0]!.split(" ")[0]);
  for (const still of ["turn", "waiting", "done", "unread", "quiet"] as const) {
    expect((await draw(<StatusMark mark={still} />)).innerHTML).not.toContain("animate");
  }
});

it("dims a read turn and keeps the moon for a sleeping agent and an empty slot for an unknown row", async () => {
  const read = await draw(<StatusMark mark="turn" read />);
  expect(read.className).toContain("opacity-(--opacity-read-status)");
  expect((await draw(<StatusMark mark="asleep" />)).querySelector(".lucide-moon")).not.toBeNull();
  expect((await draw(<StatusMark mark="unknown" />)).childElementCount).toBe(0);
});

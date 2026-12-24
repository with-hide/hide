// @vitest-environment jsdom
// A mission node's mark is of the status marks' one family (operator decisions 2026-12-02, 2026-12-03): a filled dot for a node
// someone moves, moved or waits on, a hollow ring for one no one works now, one size, and motion only while it is worked.
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { MissionNodeMark } from "./mission-node-mark";
import { TooltipProvider } from "./ui/tooltip";

afterEach(() => { vi.unstubAllGlobals(); document.body.replaceChildren(); });

async function draw(props: Omit<Parameters<typeof MissionNodeMark>[0], "label">): Promise<HTMLElement> {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const host = document.createElement("div"); document.body.append(host);
  await act(async () => createRoot(host).render(<TooltipProvider><MissionNodeMark {...props} label="state" /></TooltipProvider>));
  return host.querySelector<HTMLElement>("[data-node-mark]")!;
}

it("draws every state as one filled dot or one ring of the same size, with no check, cross or dashes", async () => {
  const filled = [await draw({ look: "working" }), await draw({ look: "working", pace: "waiting" }), await draw({ look: "done" }), await draw({ look: "done", failed: true })];
  const hollow = [await draw({ look: "working", pace: "stopped" }), await draw({ look: "waiting" }), await draw({ look: "external" }), await draw({ look: "cancelled" }), await draw({ look: "dropped" })];
  for (const mark of [...filled, ...hollow]) {
    expect(mark.querySelectorAll("svg > *").length).toBe(1);
    expect(mark.querySelector("circle")).not.toBeNull();
    expect(mark.querySelector("[stroke-dasharray]")).toBeNull();
  }
  expect(filled.every((mark) => mark.querySelector("circle")!.getAttribute("fill-opacity") === "1")).toBe(true);
  expect(hollow.every((mark) => mark.querySelector("circle")!.getAttribute("fill-opacity") === "0")).toBe(true);
  const edge = (mark: HTMLElement) => { const circle = mark.querySelector("circle")!; return Number(circle.getAttribute("r")) + Number(circle.getAttribute("stroke-width") ?? 0) / 2; };
  expect(new Set([...filled, ...hollow].map(edge)).size).toBe(1);
});

it("breathes only while a worker moves the node, in the agents' working grey, and draws a node no one moves as the faint resting ring", async () => {
  const breathes = async (pace: "working" | "waiting" | "stopped") => (await draw({ look: "working", pace })).querySelectorAll('[class*="motion-safe:animate-working-pulse"]').length;
  expect([await breathes("working"), await breathes("waiting"), await breathes("stopped")]).toEqual([1, 0, 0]);
  const colour = async (props: Parameters<typeof draw>[0]) => (await draw(props)).querySelector("circle")!.getAttribute("class")!.split(" ").filter((name) => name.startsWith("fill-") || name.startsWith("opacity-"));
  expect(await colour({ look: "working" })).toEqual(["fill-mission-working"]);
  expect(await colour({ look: "working", pace: "waiting" })).toEqual(["fill-mission-working", "opacity-(--opacity-quiet-mark)"]);
  // A grey dot is the working one now, so a node whose worker stopped or is gone rests as an agent at rest does.
  expect(await colour({ look: "working", pace: "stopped" })).toEqual(["fill-muted-foreground", "opacity-(--opacity-quiet-mark)"]);
});

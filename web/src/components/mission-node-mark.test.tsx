// @vitest-environment jsdom
// A mission node's mark is of the status marks' one family (operator decision 2026-12-02): a filled dot for a node someone
// moves or moved, a hollow ring for one no one works now, one size, and motion only while it is worked.
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { MissionNodeMark } from "./mission-node-mark";

afterEach(() => { vi.unstubAllGlobals(); document.body.replaceChildren(); });

async function draw(props: Omit<Parameters<typeof MissionNodeMark>[0], "label" | "hint">): Promise<HTMLElement> {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const host = document.createElement("div"); document.body.append(host);
  await act(async () => createRoot(host).render(<MissionNodeMark {...props} label="state" hint={false} />));
  return host.querySelector<HTMLElement>("[data-node-mark]")!;
}

it("draws every state as one filled dot or one hollow ring of the same size, with no check, cross or dashes", async () => {
  const filled = [await draw({ look: "working", pace: "stopped" }), await draw({ look: "done" }), await draw({ look: "done", failed: true })];
  const hollow = [await draw({ look: "working", pace: "waiting" }), await draw({ look: "waiting" }), await draw({ look: "external" }), await draw({ look: "cancelled" }), await draw({ look: "dropped" })];
  for (const mark of [...filled, ...hollow]) {
    expect(mark.querySelectorAll("svg > *").length).toBe(1);
    expect(mark.querySelector("circle")).not.toBeNull();
    expect(mark.querySelector("[stroke-dasharray]")).toBeNull();
  }
  expect(filled.every((mark) => mark.querySelector("circle")!.getAttribute("fill") !== "none")).toBe(true);
  expect(hollow.every((mark) => mark.querySelector("circle")!.getAttribute("fill") === "none")).toBe(true);
  const edge = (mark: HTMLElement) => { const circle = mark.querySelector("circle")!; return Number(circle.getAttribute("r")) + Number(circle.getAttribute("stroke-width") ?? 0) / 2; };
  expect(new Set([...filled, ...hollow].map(edge)).size).toBe(1);
});

it("spreads a light behind its dot only while a worker moves the node, and draws a resting worker's node as a ring in the working colour", async () => {
  const lit = async (pace: "working" | "waiting" | "stopped") => (await draw({ look: "working", pace })).querySelectorAll('[class*="motion-safe:animate-working-glow"]').length;
  expect([await lit("working"), await lit("waiting"), await lit("stopped")]).toEqual([1, 0, 0]);
  const worked = await draw({ look: "working" });
  expect([...worked.querySelectorAll("circle")].map((circle) => circle.getAttribute("class")?.split(" ").filter((name) => name.startsWith("fill-")))).toEqual([["fill-mission-working"], ["fill-mission-working"]]);
  const resting = (await draw({ look: "working", pace: "waiting" })).querySelector("circle")!;
  expect([resting.getAttribute("fill"), resting.getAttribute("class")]).toEqual(["none", "stroke-mission-working"]);
});

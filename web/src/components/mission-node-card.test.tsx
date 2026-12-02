// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it } from "vitest";
import { initializeInterfaceI18n } from "../i18n/instance";
import type { StepTone } from "../missions";
import type { MissionGate } from "../snapshot";
import { gateWords, StepCells } from "./mission-node-card";

// A gate's 👤 pin on a node's steps bar (StepCells over ProgressCells): it stands after as many cells as the core says
// (`MissionGate.pin`), at either end too, and on a bar long enough to draw a run of one state as one stretch the run is cut at
// the pin, so the cells before it still count what the core counted. Its colour and mark follow the gate's state, and the card's
// name says where it stands.

const i18n = initializeInterfaceI18n("en");

async function bar(tones: StepTone[], at: number | undefined, state: MissionGate["state"] = "open"): Promise<{ pin: string | null; before: number; after: number; tone: string | null; icon: string | null; unmount: () => Promise<void> }> {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  await act(async () => root.render(<StepCells tones={tones} pace={null} pin={{ state, pin: at }} />));
  const cells = host.querySelector("[data-progress-cells]")!;
  const children = Array.from(cells.children) as HTMLElement[];
  const index = children.findIndex((child) => child.hasAttribute("data-step-pin"));
  const grow = (list: HTMLElement[]) => list.reduce((sum, child) => sum + Number(child.style.flexGrow || 0), 0);
  return {
    pin: children[index]?.getAttribute("data-step-pin") ?? null,
    before: grow(children.slice(0, index)),
    after: grow(children.slice(index + 1)),
    tone: children[index]?.className.match(/text-mission-[\w/]+/)?.[0] ?? null,
    icon: children[index]?.querySelector("svg")?.getAttribute("class")?.match(/lucide-(check|user-round)\b/)?.[0] ?? null,
    unmount: async () => {
      await act(async () => root.unmount());
      host.remove();
    },
  };
}

it("puts the pin after as many cells as the core says, before the first, between two and after the last, on a short and a long bar", async () => {
  const short: StepTone[] = ["done", "working", "plan", "plan"];
  // Past the cell limit each run of one state is one stretch; the pin at 15 falls inside the run of 30 planned cells.
  const long: StepTone[] = [...Array<StepTone>(10).fill("done"), "working", ...Array<StepTone>(30).fill("plan")];
  for (const [tones, at] of [[short, 0], [short, 2], [short, 4], [long, 0], [long, 15], [long, long.length]] as const) {
    const view = await bar([...tones], at);
    try {
      expect([view.pin, view.before, view.after], `${tones.length} cells, pin at ${at}`).toEqual(["open", at, tones.length - at]);
    } finally {
      await view.unmount();
    }
  }
});

it("colours the pin by its gate's state, a check once passed, and draws none from a Mac before pins", async () => {
  const tones: StepTone[] = ["done", "working", "plan"];
  const seen: [string | null, string | null, string | null][] = [];
  for (const state of ["ahead", "open", "passed"] as const) {
    const view = await bar(tones, 1, state);
    try {
      seen.push([view.pin, view.tone, view.icon]);
    } finally {
      await view.unmount();
    }
  }
  expect(seen).toEqual([["ahead", "text-mission-hold/50", "lucide-user-round"], ["open", "text-mission-hold", "lucide-user-round"], ["passed", "text-mission-done", "lucide-check"]]);
  const older = await bar(tones, undefined);
  try {
    expect(older.pin).toBeNull();
  } finally {
    await older.unmount();
  }
});

it("says in the card's name where the pin stands: before the first step, after a step, or nothing from a Mac before pins", () => {
  const t = i18n.t.bind(i18n);
  const gate = { state: "ahead" as const, look: "the card" };
  expect([gateWords({ ...gate, pin: 0 }, false, t), gateWords({ ...gate, pin: 2 }, false, t), gateWords(gate, false, t)]).toEqual([
    "To look at · the card · Check before the first step",
    "To look at · the card · Check after step 2",
    "To look at · the card",
  ]);
});

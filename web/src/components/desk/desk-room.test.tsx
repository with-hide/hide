// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "../ui/tooltip";
import { DeskChatHead, DeskRoom } from "./desk-room";

// Review round 1 of mission-141 open-list, R1: in a window too narrow for the left beside the thread, the thread shrinks
// to its strip, and the thread itself stays mounted under it, hidden, since it owns what the left draws of it.

const roots: Root[] = [];
let width = 0;
beforeEach(() => {
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(() => ({ width, height: 800, left: 0, top: 0, right: width, bottom: 800, x: 0, y: 0, toJSON: () => ({}) }));
});
afterEach(async () => {
  await act(async () => roots.splice(0).forEach((root) => root.unmount()));
  document.body.innerHTML = "";
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

async function room(at: number, expanded = false) {
  width = at;
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  roots.push(root);
  await act(async () => root.render(
    <TooltipProvider>
      <DeskRoom chat={<p>chat</p>} side={<p data-side="thread">thread</p>} panel={<p data-panel="left">left</p>} strip={<p data-strip="true">‹</p>} expanded={expanded} widths={{ view_width: null, session_width: null }} onDim={() => undefined} onWidth={() => undefined} />
    </TooltipProvider>,
  ));
  return host;
}

it("keeps the thread mounted, hidden, under its strip in a narrow room, and shows it again in a wide one", async () => {
  const narrow = await room(600);
  expect(narrow.querySelector("[data-strip]")).not.toBeNull();
  expect(narrow.querySelector("[data-side='thread']"), "still mounted").not.toBeNull();
  expect(narrow.querySelector("[data-desk-side-body]")?.getAttribute("data-desk-side-body")).toBe("hidden");
  expect(narrow.querySelector("[data-desk-side-body]")?.className).toContain("hidden");
  const wide = await room(1600);
  expect(wide.querySelector("[data-strip]")).toBeNull();
  expect(wide.querySelector("[data-desk-side-body]")?.getAttribute("data-desk-side-body")).toBe("shown");
});

// Mission-163: the conversation's `⋯` with `Start a new topic` stands in the room's head once the room holds a conversation.
it("puts the conversation's menu in the head only while there is a conversation to start over from", async () => {
  const head = async (onTopic: (() => void) | null) => {
    const host = document.createElement("div");
    document.body.append(host);
    const root = createRoot(host);
    roots.push(root);
    await act(async () => root.render(<TooltipProvider><DeskChatHead onTopic={onTopic} /></TooltipProvider>));
    return host;
  };
  expect((await head(null)).querySelector("[data-desk-room-more]")).toBeNull();
  const shown = await head(() => undefined);
  expect(shown.querySelector("[data-desk-room-more]")?.getAttribute("aria-label")).toBe("Conversation menu");
});

// Doop frame 23 section 2: a thread's left is a card set in over half the scrim, its left border on the edge that drags
// its width, so a press on that border takes the edge and none falls between them through to the dim; covering the
// room, where no edge stands, it is set in on its left too.
it("draws a thread's left as a card over half the scrim, its left border on its width's edge", async () => {
  const host = await room(1600);
  const place = host.querySelector<HTMLElement>("[data-desk-tab-panel='left']")!;
  const edge = host.querySelector<HTMLElement>("[data-desk-edge='view']")!;
  expect(host.querySelector("[data-desk-left-card] [data-panel='left']")).not.toBeNull();
  expect(host.querySelector("[data-desk-dim]")?.className).toContain("bg-scrim/50");
  // The edge is centred on the place's left side, and the card starts there, set in on its other three sides alone.
  const leftSide = Number.parseFloat(place.style.right) + Number.parseFloat(place.style.width);
  const reach = leftSide - Number.parseFloat(edge.style.right);
  expect(reach).toBeGreaterThan(0);
  expect(reach).toBeLessThan(8);
  expect(place.className).toContain("py-sm pr-sm");
  expect(place.className).not.toContain("pl-sm");
  const covering = await room(1600, true);
  expect(covering.querySelector("[data-desk-edge='view']")).toBeNull();
  expect(covering.querySelector("[data-desk-tab-panel='left']")?.className).toContain("pl-sm");
});

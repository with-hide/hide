// @vitest-environment jsdom
// A done node's `문서` with kept page pictures (mission-136): which Views stand
// in the gallery, in what order and how they are named, what each press opens,
// and how a picture that cannot be read turns back into its name row.
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { initializeInterfaceI18n } from "../i18n/instance";
import { StillReaderContext, useFailedStills, type StillReader } from "../pageStills";
import type { LinkedView } from "../snapshot";
import { useShellStore } from "../store";
import { LinkedViewDocuments } from "./linked-view";
import { TooltipProvider } from "./ui/tooltip";

const savedShell = useShellStore.getState();
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  let made = 0;
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: () => `blob:still-${(made += 1)}`, revokeObjectURL: () => {} }));
  initializeInterfaceI18n("en");
  useFailedStills.setState({ failed: new Set() });
  // A picture is read over the shell's socket, so only while it is connected.
  useShellStore.setState({ connection: "live" });
});
afterEach(() => {
  useShellStore.setState(savedShell, true);
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

const name = (n: number) => n.toString(16).padStart(32, "0");

function view(at: number, kind: LinkedView["kind"], label: string, extra: Partial<LinkedView> = {}): LinkedView {
  return { device_id: "mac", checkout_path: "/repo", display_id: `d${at}`, view: `v${at}`, kind, label, by: "worker", ...extra };
}

async function mount(views: LinkedView[], read: StillReader) {
  const opened: string[] = [];
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const draw = (next: LinkedView[]) => root.render(
    <TooltipProvider>
      <StillReaderContext.Provider value={read}>
        <LinkedViewDocuments views={next} onOpen={(one) => opened.push(one.display_id)} data={(one) => ({ "data-panel-document": one.display_id })} />
      </StillReaderContext.Provider>
    </TooltipProvider>,
  );
  await act(async () => draw(views));
  // Let every read settle and its outcome draw.
  await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
  const q = (selector: string) => container.querySelector<HTMLElement>(selector);
  const all = (selector: string) => [...container.querySelectorAll<HTMLElement>(selector)];
  return { container, opened, q, all, unmount: async () => { await act(async () => root.unmount()); } };
}

/** A reader that holds the given names and refuses every other as the daemon does for a name it no longer keeps. */
function keeping(...kept: number[]): StillReader & { asked: string[] } {
  const asked: string[] = [];
  const read = async (still: string) => {
    asked.push(still);
    if (!kept.map(name).includes(still)) throw new Error("not_found");
    return new Blob(["jpeg"], { type: "image/jpeg" });
  };
  return Object.assign(read, { asked });
}

it("draws the pictured pages as a gallery newest first, numbered when names repeat, with `외 N` in the last of four cells, and every other View as its row in order", async () => {
  const views = [
    view(1, "browser", "index.html", { still: name(1) }),
    view(2, "file", "notes.md"),
    view(3, "browser", "index.html", { still: name(3) }),
    view(4, "browser", "index.html", { still: name(4), unseen: true }),
    view(5, "browser", "gone.html", { still: name(5) }),
    view(6, "diff", "screen.diff"),
    view(7, "browser", "compare", { still: name(7) }),
    view(8, "browser", "index.html", { still: name(8) }),
  ];
  const panel = await mount(views, keeping(1, 3, 4, 7, 8));
  try {
    // Five pictures past four cells: the three newest, each named with its place since `index.html` repeats, then `외 2`.
    const gallery = () => panel.all("[data-linked-view-gallery] [data-panel-document]").map((one) => [one.dataset.panelDocument, one.textContent]);
    expect(gallery()).toEqual([["d8", "Attempt 5 · index.html"], ["d7", "Attempt 4 · compare"], ["d4", "Attempt 3 · index.html"]]);
    expect(panel.q("[data-linked-view-gallery] [data-panel-document='d8'] img")?.getAttribute("src")).toMatch(/^blob:still-/);
    // The one not looked at yet carries the turn mark on its picture's line.
    expect(panel.q("[data-panel-document='d4']")?.dataset.linkedViewState).toBe("unseen");
    expect(panel.q("[data-panel-document='d4'] [data-mark='look']")).not.toBeNull();
    expect(panel.q("[data-linked-view-more]")?.textContent).toBe("+2 more");
    // A file, a diff and a page whose picture is no longer kept keep their name rows, in the order the node opened them.
    expect(panel.all("[data-linked-view-rows] [data-panel-document]").map((row) => row.dataset.panelDocument)).toEqual(["d2", "d5", "d6"]);
    // Each picture opens its View as its row does; `외 N` shows the rest in place.
    await act(async () => panel.q("[data-panel-document='d8']")!.click());
    await act(async () => panel.q("[data-panel-document='d4']")!.click());
    expect(panel.opened).toEqual(["d8", "d4"]);
    await act(async () => panel.q("[data-linked-view-more]")!.click());
    expect(gallery().map(([id]) => id)).toEqual(["d8", "d7", "d4", "d3", "d1"]);
    expect(panel.q("[data-linked-view-more]")).toBeNull();
  } finally { await panel.unmount(); }
  // Four pictures fill the four cells with no `외 N`.
  const four = await mount(views.slice(0, 7), keeping(1, 3, 4, 7));
  try {
    expect(four.all("[data-linked-view-gallery] [data-panel-document]").map((one) => one.dataset.panelDocument)).toEqual(["d7", "d4", "d3", "d1"]);
    expect(four.q("[data-linked-view-more]")).toBeNull();
  } finally { await four.unmount(); }
});

it("names the pictures alone when no name repeats, keeps a closed one's state on it, and draws a node with no picture as its rows alone", async () => {
  const panel = await mount([
    view(1, "browser", "gap-compare", { still: name(1), closed: true }),
    view(2, "browser", "cut-compare", { still: name(2) }),
  ], keeping(1, 2));
  try {
    const closed = panel.q("[data-linked-view-gallery] [data-panel-document='d1']")!;
    expect([closed.dataset.linkedViewState, closed.textContent]).toEqual(["closed", "gap-compareClosed Reopen ›"]);
    expect(closed.querySelector("img")?.className).toContain("opacity-(--opacity-dimmed)");
    expect(panel.q("[data-linked-view-attempt]")).toBeNull();
  } finally { await panel.unmount(); }
  const plain = await mount([view(1, "file", "report.md"), view(2, "browser", "phone tab", { closed: true })], keeping());
  try {
    expect(plain.q("[data-linked-view-picture], [data-linked-view-gallery]")).toBeNull();
    expect(plain.all("[data-panel-document]").map((row) => [row.textContent, row.dataset.linkedViewState])).toEqual([["report.mdOpen ›", "seen"], ["phone tabClosedReopen ›", "closed"]]);
  } finally { await plain.unmount(); }
});

it("turns a picture that fails to draw back into its row", async () => {
  const panel = await mount([view(1, "browser", "broken", { still: name(1) })], keeping(1));
  try {
    await act(async () => panel.q("[data-linked-view-gallery] img")!.dispatchEvent(new Event("error")));
    expect(panel.q("[data-linked-view-gallery]")).toBeNull();
    expect(panel.q("[data-linked-view-rows] [data-panel-document='d1']")).not.toBeNull();
  } finally { await panel.unmount(); }
});

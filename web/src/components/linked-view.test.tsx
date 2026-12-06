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
import { LinkedViewDocuments } from "./linked-view";
import { TooltipProvider } from "./ui/tooltip";

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  let made = 0;
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: () => `blob:still-${(made += 1)}`, revokeObjectURL: () => {} }));
  initializeInterfaceI18n("en");
  useFailedStills.setState({ failed: new Set() });
});
afterEach(() => {
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

/** The link that carries a read is always up here; a stable function, as a hook must be. */
const alwaysLive = () => true;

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
      <StillReaderContext.Provider value={{ read, useLive: alwaysLive }}>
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

it("draws the pictured pages as thumbnails newest first, numbered when names repeat, with `외 N` in the last of eight cells, and every other View as its row in order", async () => {
  const views = [
    view(1, "browser", "index.html", { still: name(1) }),
    view(2, "file", "notes.md"),
    view(3, "browser", "index.html", { still: name(3) }),
    view(4, "browser", "index.html", { still: name(4), unseen: true }),
    view(5, "browser", "gone.html", { still: name(5) }),
    view(6, "diff", "screen.diff"),
    ...[7, 8, 9, 10, 11, 12].map((at) => view(at, "browser", `page-${at}`, { still: name(at) })),
    view(13, "browser", "index.html", { still: name(13) }),
  ];
  const panel = await mount(views, keeping(1, 3, 4, 7, 8, 9, 10, 11, 12, 13));
  try {
    // Eleven named pictures past eight cells: the seven newest, each with its place since `index.html` repeats, then `외 4`.
    const gallery = () => panel.all("[data-linked-view-gallery] [data-panel-document]").map((one) => [one.dataset.panelDocument, one.textContent]);
    expect(gallery()).toEqual([
      ["d13", "Attempt 11 · index.html"], ["d12", "Attempt 10 · page-12"], ["d11", "Attempt 9 · page-11"], ["d10", "Attempt 8 · page-10"],
      ["d9", "Attempt 7 · page-9"], ["d8", "Attempt 6 · page-8"], ["d7", "Attempt 5 · page-7"],
    ]);
    expect(panel.q("[data-panel-document='d13'] img")?.getAttribute("src")).toMatch(/^blob:still-/);
    expect(panel.q("[data-linked-view-more]")?.textContent).toBe("+4 more");
    // A file and a diff keep their name rows, in the order the node opened them.
    expect(panel.all("[data-linked-view-rows] [data-panel-document]").map((row) => row.dataset.panelDocument)).toEqual(["d2", "d6"]);
    // Each picture opens its View as its row does; `외 N` shows the rest in place, the one not looked at with its turn mark.
    await act(async () => panel.q("[data-panel-document='d13']")!.click());
    await act(async () => panel.q("[data-panel-document='d8']")!.click());
    expect(panel.opened).toEqual(["d13", "d8"]);
    // Shown, the rest are read: the page whose picture is no longer kept drops to its row in the opened order.
    await act(async () => panel.q("[data-linked-view-more]")!.click());
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
    expect(gallery().slice(7).map(([id]) => id)).toEqual(["d4", "d3", "d1"]);
    expect(panel.all("[data-linked-view-rows] [data-panel-document]").map((row) => row.dataset.panelDocument)).toEqual(["d2", "d5", "d6"]);
    expect(panel.q("[data-panel-document='d4']")?.dataset.linkedViewState).toBe("unseen");
    expect(panel.q("[data-panel-document='d4'] [data-mark='look']")).not.toBeNull();
    expect(panel.q("[data-linked-view-more]")).toBeNull();
  } finally { await panel.unmount(); }
  // Eight pictures fill the eight cells with no `외 N`.
  const eight = await mount(views.filter((one) => one.display_id !== "d5").slice(0, 10), keeping(1, 3, 4, 7, 8, 9, 10, 11));
  try {
    expect(eight.all("[data-linked-view-gallery] [data-panel-document]")).toHaveLength(8);
    expect(eight.q("[data-linked-view-more]")).toBeNull();
  } finally { await eight.unmount(); }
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

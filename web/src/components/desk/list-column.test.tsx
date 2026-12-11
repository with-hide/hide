// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import tokensText from "../../../../design/tokens.json?raw";
import type { DeskOutput } from "../../desk";
import type { ListColumnChange } from "../../listColumn";
import type { DeskLane, Mission, MissionNode } from "../../snapshot";
import { threadList, type ListSession } from "../../threadList";
import { TooltipProvider } from "../ui/tooltip";
import { DeskListColumn } from "./list-column";
import { ThreadList, threadViews, type ThreadListActions } from "./thread-list";
import { ThreadListRail } from "./thread-list-rail";

// A thread's list column folds to its icon rail and unfolds back (operator decision 2026-12-10, thread80 mockup ②, ③).

const TOKENS = ["--size-list-min", "--size-sidebar-max", "--size-rail"];
const roots: Root[] = [];
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  const tokens = (JSON.parse(tokensText) as { tokens: Record<string, { value: number }> }).tokens;
  for (const name of TOKENS) document.documentElement.style.setProperty(name, `${tokens[name]?.value}px`);
});
afterEach(async () => {
  await act(async () => roots.splice(0).forEach((root) => root.unmount()));
  document.body.innerHTML = "";
  for (const name of TOKENS) document.documentElement.style.removeProperty(name);
  vi.unstubAllGlobals();
});

const line = (pane: string, extra: Partial<ListSession> = {}): ListSession => ({ pane, name: `session ${pane}`, mark: "going", read: false, words: "Working", ended: false, agent: "claude", ...extra });
const mission = { id: "mission-141", title: "Open list", conductor: { pane_id: "cond" }, nodes: [{ key: "a", status: "done", pane_id: "w1" }, { key: "b", status: "working", pane_id: null }] } as unknown as Mission & { nodes: MissionNode[] };
const lines = new Map([line("cond", { name: "Conductor" }), line("w1", { name: "worker" }), line("mine", { name: "Windows check", mark: "turn", words: "Needs you" }), line("old", { name: "arrow key", ended: true, mark: null, words: "Ended" })].map((one) => [one.pane, one]));
const output = (id: string, seen: boolean): DeskOutput => ({ id, kind: "doc", label: `${id}.md`, thumb: null, seen, pr_state: null, device_id: "mac", checkout: "/repo", path: `/repo/${id}.md`, url: null });
const model = threadList({ more: false, stamps: new Map(), outputs: [output("report", false), output("notes", true)], missions: [mission], started: ["cond", "mine", "old"], opened: ["w1"], lines, cleared: new Set(), pulls: [], desk: null });

async function draw(lane: DeskLane) {
  const calls: string[] = [];
  const changes: ListColumnChange[] = [];
  const none = () => undefined;
  const actions: ThreadListActions = {
    onView: none, onViewClose: none, onViewsAll: () => calls.push("views"), onClear: none, onWorkspace: none, onEnd: none, onPull: none, onTab: none,
    onMission: (id) => calls.push(`mission:${id}`), onSession: (pane) => calls.push(`session:${pane}`),
  };
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  roots.push(root);
  const picked = { session: "mine", views: false, line: null };
  await act(async () => root.render(
    <TooltipProvider>
      <DeskListColumn tool="list" lane={lane} rail={<ThreadListRail model={model} views={threadViews(model, actions)} picked={picked} actions={actions} />} onChange={(change) => changes.push(change)}>
        <ThreadList model={model} views={threadViews(model, actions)} picked={picked} actions={actions} />
      </DeskListColumn>
    </TooltipProvider>,
  ));
  const doubleClick = () => act(async () => host.querySelector<HTMLElement>("[data-desk-list-edge]")!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true })));
  return { host, calls, changes, doubleClick };
}

it("folded, draws 볼 것 as one item with one 볼 것 dot, each mission's mark and each session's state and agent marks, named by its line's words, pressed as its line", async () => {
  const { host, calls } = await draw({ view_width: null, session_width: null, list_width: 300, list_folded: true });
  expect(host.querySelector("[data-desk-list-column]")?.getAttribute("data-desk-list-column")).toBe("rail");
  expect(host.querySelector("[data-thread-list]"), "the list waits for the column to unfold").toBeNull();
  const items = [...host.querySelectorAll<HTMLElement>("[data-thread-list-rail-mission], [data-thread-list-rail-session]")];
  expect(items.map((item) => item.getAttribute("aria-label"))).toEqual(["M141 · Open list · 1/2", "Conductor · Working", "worker · Working", "Windows check · Needs you", "arrow key · Ended"]);
  const mine = host.querySelector<HTMLElement>("[data-thread-list-rail-session='mine']")!;
  expect(mine.querySelector("[data-mark]")?.getAttribute("data-mark"), "the turn's dot, as its row draws it").toBe("turn");
  expect(mine.getAttribute("aria-current"), "the session the left shows").toBe("true");
  expect(host.querySelector("[data-thread-list-rail-mission] [data-kind-icon='mission']")).not.toBeNull();
  const views = host.querySelector<HTMLElement>("[data-thread-list-rail-views]")!;
  expect([views.getAttribute("aria-label"), views.querySelector("[data-mark]")?.getAttribute("data-mark")], "one dot for the View not looked at").toEqual(["To look at 2 · Not seen yet", "look"]);
  expect(host.querySelectorAll("[data-thread-list-rail-views] [data-mark]")).toHaveLength(1);
  // Each item's number beside its mark, its state's dot on the mark's corner (operator decision 2026-12-12, mission-148).
  const number = (item: Element | null) => item?.querySelector("[data-thread-list-rail-number]")?.textContent ?? null;
  expect(number(views), "the View count").toBe("2");
  expect(views.querySelector("[data-corner-dot] [data-mark='look']"), "the 볼 것 dot on the files mark's corner").not.toBeNull();
  expect(number(host.querySelector("[data-thread-list-rail-mission]")), "the mission's progress").toBe("1/2");
  expect(number(mine), "a session counts nothing").toBeNull();
  expect(mine.querySelector("[data-corner-dot] [data-mark='turn']"), "the session's dot on its agent mark's corner").not.toBeNull();
  const ended = host.querySelector<HTMLElement>("[data-thread-list-rail-session='old']")!;
  expect([ended.querySelector("[data-corner-dot]"), ended.className.includes("opacity-(--opacity-dimmed)")], "an ended session wears no dot, dimmed").toEqual([null, true]);
  await act(async () => views.click());
  await act(async () => host.querySelector<HTMLElement>("[data-thread-list-rail-mission]")!.click());
  await act(async () => mine.click());
  expect(calls).toEqual(["views", "mission:mission-141", "session:mine"]);
});

it("unfolds to its width on a double-click of the rail's edge, and an open column's double-click returns it to the first width", async () => {
  const rail = await draw({ view_width: null, session_width: null, list_width: 300, list_folded: true });
  await rail.doubleClick();
  expect(rail.changes).toEqual([{ list_folded: false }]);

  const open = await draw({ view_width: null, session_width: null, list_width: 300 });
  expect(open.host.querySelector("[data-desk-list-column]")?.getAttribute("data-desk-list-column")).toBe("list");
  expect(open.host.querySelector("[data-thread-list]")).not.toBeNull();
  await open.doubleClick();
  // Its first width is the floor, 165 (operator, 2026-12-11, replacing 240).
  expect(open.changes).toEqual([{ list_width: 165 }]);
});

it("rail's 볼 것 count reads N+ while the list holds more than it counts", async () => {
  const actions = { onViewsAll: () => undefined, onView: () => undefined } as unknown as ThreadListActions;
  const more = { ...threadViews(model, actions)!, more: true };
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  roots.push(root);
  await act(async () => root.render(<TooltipProvider><ThreadListRail model={model} views={more} picked={{ session: null, views: false, line: null }} actions={{ onMission: () => undefined, onSession: () => undefined }} /></TooltipProvider>));
  expect(host.querySelector("[data-thread-list-rail-views] [data-thread-list-rail-number]")?.textContent).toBe("2+");
});

it("its edge moves a guide alone, to the rail's edge past the snap point, and the column lands once on release (operator decision 2026-12-12, mission-148 option 1)", async () => {
  const captured = new Set<number>();
  HTMLElement.prototype.setPointerCapture = function (id: number) { captured.add(id); };
  HTMLElement.prototype.releasePointerCapture = function (id: number) { captured.delete(id); };
  HTMLElement.prototype.hasPointerCapture = function (id: number) { return captured.has(id); };
  // The column draws at its stored 300 in a left 1200 wide.
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    return { width: this.hasAttribute("data-desk-tool-column") ? 300 : 1200 } as DOMRect;
  });
  const pointer = (type: string, clientX: number) => {
    const event = new MouseEvent(type, { bubbles: true, button: 0, clientX });
    Object.defineProperty(event, "pointerId", { value: 1 });
    return event;
  };
  const { host, changes } = await draw({ view_width: null, session_width: null, list_width: 300 });
  const edge = host.querySelector<HTMLElement>("[data-desk-list-edge]")!;
  const fire = (type: string, x: number) => act(async () => { edge.dispatchEvent(pointer(type, x)); });
  const guide = () => host.querySelector("[data-column-guide]")?.getAttribute("data-column-guide") ?? null;
  await fire("pointerdown", 300);
  await fire("pointermove", 360);
  expect(guide()).toBe("360");
  expect(host.querySelector("[data-desk-list-column]")?.getAttribute("data-desk-list-column"), "the column stands as it was").toBe("list");
  // Past halfway from the floor to the rail, the guide stands at the rail's edge.
  await fire("pointermove", 90);
  expect(guide()).toBe("48");
  expect(changes, "nothing lands while the pointer moves").toEqual([]);
  await fire("pointerup", 90);
  expect(guide()).toBeNull();
  expect(changes).toEqual([{ list_folded: true }]);
  vi.restoreAllMocks();
});

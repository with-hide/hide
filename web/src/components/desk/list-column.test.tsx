// @vitest-environment jsdom
import { act, type ReactNode } from "react";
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

const TOKENS = ["--size-list-min", "--size-sidebar-max", "--size-list-rail", "--size-tree-ideal"];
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

const line = (pane: string, extra: Partial<ListSession> = {}): ListSession => ({ pane, name: `session ${pane}`, mark: "going", read: false, words: "Working", ended: false, agent: "claude", rank: 2, ...extra });
const mission = { id: "mission-141", title: "Open list", conductor: { pane_id: "cond" }, nodes: [{ key: "a", status: "done", pane_id: "w1" }, { key: "b", status: "working", pane_id: null }] } as unknown as Mission & { nodes: MissionNode[] };
const lines = new Map([line("cond", { name: "Conductor" }), line("w1", { name: "worker" }), line("mine", { name: "Windows check", mark: "turn", words: "Needs you", rank: 0 }), line("old", { name: "arrow key", ended: true, mark: null, words: "Ended", rank: null })].map((one) => [one.pane, one]));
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
      <DeskListColumn tool="list" lane={lane} rail={<ThreadListRail model={model} views={threadViews(model, actions)} picked={picked} actions={actions} onUnfold={() => calls.push("unfold")} />} onChange={(change) => changes.push(change)}>
        <ThreadList model={model} views={threadViews(model, actions)} picked={picked} actions={actions} />
      </DeskListColumn>
    </TooltipProvider>,
  ));
  const doubleClick = () => act(async () => host.querySelector<HTMLElement>("[data-desk-list-edge]")!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true })));
  return { host, calls, changes, doubleClick };
}

it("folded, draws each group as one line, its number beside its mark and its most urgent session's dot on the corner, 볼 것 and 작업 unfolding the column and a mission opening its map (operator 2026-12-12, mission-148 mockup v2; 2026-12-13)", async () => {
  const { host, calls } = await draw({ view_width: null, session_width: null, list_width: 300, list_folded: true });
  expect(host.querySelector("[data-desk-list-column]")?.getAttribute("data-desk-list-column")).toBe("rail");
  expect(host.querySelector("[data-thread-list]"), "the list waits for the column to unfold").toBeNull();
  const number = (item: Element | null) => item?.querySelector("[data-thread-list-rail-number]")?.textContent ?? null;
  const lines = [...host.querySelectorAll<HTMLElement>("[data-thread-list-rail] button")];
  expect(lines.map((one) => [one.getAttribute("aria-label"), number(one)]), "볼 것, the mission, 작업: one line each, no line per session").toEqual([
    ["To look at 2 · Not seen yet", "2"],
    ["M141 · Open list · 1/2 · Working", "1/2"],
    ["Sessions 2 · Needs you", "2"],
  ]);
  const [views, mission, work] = lines as [HTMLElement, HTMLElement, HTMLElement];
  expect(views.querySelectorAll("[data-mark]"), "one dot for the View not looked at").toHaveLength(1);
  expect(views.querySelector("[data-corner-dot] [data-mark='look']"), "the 볼 것 dot on the files mark's corner").not.toBeNull();
  expect(mission.querySelector("[data-kind-icon='mission']")).not.toBeNull();
  expect(mission.querySelector("[data-corner-dot] [data-mark='going']"), "the mission's sessions' most urgent dot").not.toBeNull();
  // 작업 holds the asking session and an ended one: the asking one's dot, the line not dimmed, picked while the left shows it.
  expect(work.querySelector("[data-corner-dot] [data-mark='turn']"), "the turn outranks the ended session").not.toBeNull();
  expect(work.className.includes("opacity-(--opacity-dimmed)"), "dimmed only once every session ended").toBe(false);
  expect(work.getAttribute("aria-current"), "the session the left shows is among them").toBe("true");
  await act(async () => views.click());
  await act(async () => mission.click());
  await act(async () => work.click());
  // 볼 것 unfolds the column rather than showing them all, so a thread whose rail has no 작업 line still unfolds (2026-12-13).
  expect(calls).toEqual(["unfold", "mission:mission-141", "unfold"]);
});

it("rail's 작업 line overlaps the marks of the two kinds its most urgent sessions run, by the core's rank, and dims once every session ended", async () => {
  const one = (sessions: ListSession[]) => threadList({ more: false, stamps: new Map(), outputs: [], missions: [], started: sessions.map((s) => s.pane), opened: [], lines: new Map(sessions.map((s) => [s.pane, s])), cleared: new Set(), pulls: [], desk: null });
  const drawRail = async (sessions: ListSession[]) => {
    const host = document.createElement("div");
    document.body.append(host);
    const root = createRoot(host);
    roots.push(root);
    await act(async () => root.render(<TooltipProvider><ThreadListRail model={one(sessions)} views={null} picked={{ session: null, views: false, line: null }} actions={{ onMission: () => undefined }} onUnfold={() => undefined} /></TooltipProvider>));
    return host.querySelector<HTMLElement>("[data-thread-list-rail-work]")!;
  };
  const mixed = await drawRail([line("a", { rank: 3, mark: "quiet" }), line("b", { agent: "codex", rank: 1, mark: "waiting" }), line("c", { agent: "grok", rank: 0, mark: "turn" }), line("d", { rank: null, mark: null })]);
  expect(mixed.querySelector("[data-thread-list-rail-agents]")?.getAttribute("data-thread-list-rail-agents"), "the two most urgent kinds, most urgent first").toBe("grok codex");
  expect(mixed.querySelector("[data-corner-dot] [data-mark]")?.getAttribute("data-mark")).toBe("turn");
  expect(mixed.querySelector("[data-thread-list-rail-number]")?.textContent).toBe("4");
  const ended = await drawRail([line("x", { ended: true, mark: null, rank: null, words: "Ended" }), line("y", { ended: true, mark: null, rank: null, words: "Ended" })]);
  expect([ended.className.includes("opacity-(--opacity-dimmed)"), ended.querySelector("[data-corner-dot]")]).toEqual([true, null]);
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
  await act(async () => root.render(<TooltipProvider><ThreadListRail model={model} views={more} picked={{ session: null, views: false, line: null }} actions={{ onMission: () => undefined }} onUnfold={() => undefined} /></TooltipProvider>));
  expect(host.querySelector("[data-thread-list-rail-views] [data-thread-list-rail-number]")?.textContent).toBe("2+");
});

it("its box takes the pointer's width as the edge moves, folds to the rail past the snap point live, and lands once on release (operator decision 2026-12-12, mission-148, Hide Bot thread 105)", async () => {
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
  const box = host.querySelector<HTMLElement>("[data-desk-tool-column]")!;
  const fire = (type: string, x: number) => act(async () => { edge.dispatchEvent(pointer(type, x)); });
  // The box's width in pixels while it is a list, the rail's token once it folds.
  const drawn = () => [box.getAttribute("data-desk-list-column"), box.style.width.startsWith("var(") ? box.style.width : Number.parseFloat(box.style.width)];
  await fire("pointerdown", 300);
  await fire("pointermove", 360);
  expect(drawn(), "the box follows the pointer").toEqual(["list", 360]);
  await fire("pointermove", 250);
  expect(drawn()).toEqual(["list", 250]);
  // Past halfway from the floor to the rail, the box is the rail at once.
  await fire("pointermove", 90);
  expect(drawn()).toEqual(["rail", "var(--size-list-rail)"]);
  expect(changes, "nothing lands while the pointer moves").toEqual([]);
  await fire("pointerup", 90);
  expect(changes).toEqual([{ list_folded: true }]);
  vi.restoreAllMocks();
});

it("puts the box back where it began when the drag is cancelled", async () => {
  const captured = new Set<number>();
  HTMLElement.prototype.setPointerCapture = function (id: number) { captured.add(id); };
  HTMLElement.prototype.releasePointerCapture = function (id: number) { captured.delete(id); };
  HTMLElement.prototype.hasPointerCapture = function (id: number) { return captured.has(id); };
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    return { width: this.hasAttribute("data-desk-tool-column") ? 300 : 1200 } as DOMRect;
  });
  const { host, changes } = await draw({ view_width: null, session_width: null, list_width: 300 });
  const edge = host.querySelector<HTMLElement>("[data-desk-list-edge]")!;
  const box = host.querySelector<HTMLElement>("[data-desk-tool-column]")!;
  const fire = (type: string, x: number) => act(async () => {
    const event = new MouseEvent(type, { bubbles: true, button: 0, clientX: x });
    Object.defineProperty(event, "pointerId", { value: 1 });
    edge.dispatchEvent(event);
  });
  await fire("pointerdown", 300);
  await fire("pointermove", 380);
  expect(Number.parseFloat(box.style.width)).toBe(380);
  await fire("pointercancel", 380);
  expect([Number.parseFloat(box.style.width), changes]).toEqual([300, []]);
  vi.restoreAllMocks();
});

// mission-168 (operator, 2026-12-18): the bot room's 파일 tab's one tree starts at a file tree's ideal width, not the
// list's floor, and a double-click returns it there; a width the operator dragged stays theirs.
it("starts the 파일 tab's tree at a file tree's ideal width and returns it there on a double-click, keeping a dragged width", async () => {
  const draw = async (lane: DeskLane, first?: "tree") => {
    const changes: ListColumnChange[] = [];
    const host = document.createElement("div");
    document.body.append(host);
    const root = createRoot(host);
    roots.push(root);
    await act(async () => root.render(<TooltipProvider><DeskListColumn tool="explorer" first={first} lane={lane} rail={null} onChange={(change) => changes.push(change)}><p>tree</p></DeskListColumn></TooltipProvider>));
    const column = host.querySelector<HTMLElement>("[data-desk-tool-column]")!;
    const doubleClick = () => act(async () => host.querySelector<HTMLElement>("[data-desk-list-edge]")!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true })));
    return { column, changes, doubleClick };
  };
  const unset = { view_width: null, session_width: null, list_width: null };
  expect((await draw(unset, "tree")).column.style.width).toBe("var(--size-tree-ideal)");
  expect((await draw(unset)).column.style.width, "a thread's tree keeps the floor").toBe("var(--size-list-min)");
  const dragged = await draw({ ...unset, list_width: 300 }, "tree");
  expect(Number.parseFloat(dragged.column.style.width), "the dragged width").toBe(300);
  await dragged.doubleClick();
  expect(dragged.changes).toEqual([{ list_width: 240 }]);
});

// Operator, 2026-12-20: the bot room's 파일 explorer folds to its rail as a thread's list does, by the same fold the
// core keeps; a thread's tree, which has no rail, keeps its width whatever that fold says.
it("folds the 파일 explorer to its rail when it has one, and leaves a rail-less tree unfolded", async () => {
  const draw = async (rail: ReactNode) => {
    const host = document.createElement("div");
    document.body.append(host);
    const root = createRoot(host);
    roots.push(root);
    await act(async () => root.render(<TooltipProvider><DeskListColumn tool="explorer" first="tree" lane={{ view_width: null, session_width: null, list_width: null, list_folded: true }} rail={rail} onChange={() => {}}><p>tree</p></DeskListColumn></TooltipProvider>));
    return host.querySelector<HTMLElement>("[data-desk-tool-column]")!;
  };
  const files = await draw(<p>rail</p>);
  expect([files.dataset.deskListColumn, files.style.width, files.textContent]).toEqual(["rail", "var(--size-list-rail)", "rail"]);
  const tree = await draw(null);
  expect([tree.dataset.deskListColumn, tree.textContent]).toEqual(["list", "tree"]);
});

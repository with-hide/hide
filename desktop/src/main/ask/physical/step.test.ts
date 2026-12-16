import { describe, expect, it } from "vitest";
import type { AdNode, AdSnapshot, AdWindow } from "../agentDesktop";
import type { PhysicalAction, PhysicalPoint } from "../act/contract";
import { nodesWhere } from "../act/find";
import { finalOf } from "../act/final";
import { reachOf } from "../act/reach";
import { placeIn, sceneOf, type Scene } from "../act/scene";
import { frontToBack, parseStanding } from "../stack";
import { REFOCUS_LIMIT, runScreenStep, screenStep, type HeadedTool, type ScreenAction } from "./step";

// A desktop the step drives: the windows and which is in front, the pointer, and the target window's page.
type World = {
  windows: AdWindow[];
  /** Whether the place a click was named at in a picture still shows what the picture did, and the pictures asked about. */
  pictured?: boolean;
  held?: string[];
  front: string;
  cursor: PhysicalPoint;
  log: string[];
  /** Another window takes the front after this many of the step's window reads (the operator's own click). */
  stealAfterReads: number | null;
  /** A window the step's focus never brings forward. */
  stuck: boolean;
  /** A stop pressed while this command runs. */
  stopOn: string | null;
  /** A command cut off while it runs (멈추기 ends the headed child): it throws after it may have acted. */
  cutOn: string | null;
  /** The target's controls are gone from the window (new content since the step was asked). */
  gone: boolean;
  /** A second "Search" stands right beside the first. */
  twin: boolean;
  /** The pointer does not go back where it is moved. */
  pointerStuck: boolean;
  /** The page a browser window shows now. */
  address: string | null;
  /** What the window's message box holds: words, nothing, or nothing that can be read (no value and no words). */
  draft: string | null | "unread";
  /** The Search button's description, which may say it sends. */
  description: string | null;
  /** A copy of the page handed before the real one (Windows' Aside): offset to the screen's corner, or inside the window. */
  copy: "outside" | "inside" | null;
  /** Hide wrote into the window in a turn still under way: the act host's write lock. */
  written: boolean;
  /** The Search button is scrolled out of view: the sliver Chrome leaves of it on the window's edge, marked `offscreen` or not. */
  sliver: { height: number; states?: string[] } | null;
  /** Where the fake `avoid` leaves the front: the mini that moved gave it to this window. */
  miniGivesFrontTo: string | null;
  /** The window's parts stand in one group, so a click on the button reaches the message box. */
  reaches: boolean;
  /** Reshapes the target window's tree on each read. */
  change: ((tree: AdNode) => void) | null;
  /** Another app's window that comes up over the point while the pointer moves onto it. */
  popupOnMove?: AdWindow;
  /** What happens right after a read of the target window, before the windows are looked at again. */
  afterRead: ((w: World) => void) | null;
};

const TARGET: AdWindow = { id: "w-kakao", title: "Friends", app_name: "KakaoTalk", pid: 11, bounds: { x: 100, y: 100, width: 400, height: 640 }, is_focused: false };
const OTHER: AdWindow = { id: "w-hide", title: "Hide", app_name: "Hide", pid: 12, bounds: { x: 600, y: 0, width: 800, height: 900 }, is_focused: true };

function world(overrides: Partial<World> = {}): World {
  return { windows: [TARGET, OTHER], front: OTHER.id, cursor: { x: 5, y: 6, unit: "point" }, log: [], stealAfterReads: null, stuck: false, stopOn: null, cutOn: null, gone: false, twin: false, pointerStuck: false, address: null, draft: "", description: null, copy: null, written: false, sliver: null, miniGivesFrontTo: null, reaches: false, change: null, afterRead: null, ...overrides };
}

const message = (w: World, dx: number, dy: number): AdNode => ({ role: "textfield", name: "Message", ref_id: "@s1:e5", ...(w.draft === "unread" ? {} : { value: w.draft ?? "" }), bounds: { x: 120 + dx, y: 700 + dy, width: 300, height: 24 } });

/** The target window's tree where the window stands now: the Search button and a list move with it. */
function tree(w: World): AdNode {
  const at = w.windows.find((window) => window.id === TARGET.id)?.bounds ?? TARGET.bounds!;
  const dx = at.x - TARGET.bounds!.x, dy = at.y - TARGET.bounds!.y;
  const copy: AdNode[] =
    w.copy === "outside"
      ? [{ role: "button", name: "Search", ref_id: "@s1:c2", bounds: { x: 355, y: 15, width: 30, height: 30 } }]
      : w.copy === "inside"
        ? [{ role: "button", name: "Search", ref_id: "@s1:c2", bounds: { x: 155 + dx, y: 415 + dy, width: 30, height: 30 } }]
        : [];
  const nodes: AdNode[] = [
    ...copy,
    ...(w.address ? [{ role: "webarea", value: w.address }] : []),
    { role: "button", name: "Search", ...(w.description ? { description: w.description } : {}), ref_id: "@s1:e2", bounds: { x: 455 + dx, y: 115 + dy, width: 30, height: w.sliver?.height ?? 30 }, states: w.sliver?.states ?? [] },
    // The message box stands in the same part as the button only where a check needs a click to reach it (`reaches`).
    ...(w.reaches ? [] : [message(w, dx, dy)]),
    ...(w.twin ? [{ role: "button", name: "Search", ref_id: "@s1:e3", bounds: { x: 420 + dx, y: 115 + dy, width: 30, height: 30 } }] : []),
    { role: "list", name: "Chats", ref_id: "@s1:e4", bounds: { x: 120 + dx, y: 200 + dy, width: 360, height: 400 } },
  ];
  const root: AdNode = { role: "window", children: w.gone ? [] : w.reaches ? [{ role: "group", bounds: { x: 100 + dx, y: 100 + dy, width: 400, height: 640 }, children: [message(w, dx, dy), ...nodes] }, { role: "group", name: "Status" }] : nodes };
  w.change?.(root);
  return root;
}

function tool(w: World, stop: { stopped: boolean; restoring: boolean }): HeadedTool {
  let reads = 0;
  const step = (name: string) => {
    w.log.push(name);
    if (w.stopOn && name.startsWith(w.stopOn)) stop.stopped = true;
    if (w.cutOn && name.startsWith(w.cutOn)) {
      stop.stopped = true;
      throw new Error("cancelled");
    }
  };
  return {
    async windows() {
      reads += 1;
      if (w.stealAfterReads !== null && reads === w.stealAfterReads) w.front = OTHER.id;
      return w.windows.map((window) => ({ ...window, is_focused: window.id === w.front }));
    },
    async snapshot(): Promise<AdSnapshot> {
      const snapshot = { app: "KakaoTalk", snapshot_id: "s1", complete: true, tree: tree(w) };
      w.afterRead?.(w);
      return snapshot;
    },
    async focusWindow(id) {
      step(`focus ${id}`);
      if (!w.stuck || id !== TARGET.id) w.front = id;
    },
    async click(point) {
      step(`click ${point.x},${point.y}`);
      w.cursor = point;
    },
    async wheel(point, dx, dy) {
      step(`wheel ${point.x},${point.y} ${dx} ${dy}`);
    },
    async value() {
      return null;
    },
    async moveCursor(point) {
      step(`move ${point.x},${point.y}${stop.restoring ? " restoring" : ""}`);
      if (!w.pointerStuck) w.cursor = point;
      if (!stop.restoring && w.popupOnMove) w.windows = [w.popupOnMove, ...w.windows];
    },
  };
}

/** The step the act host would ask about for the one `name` of `role` in `w`, by the same fingerprint. */
function scene(w: World, kind: "click" | "scroll", part: { role: string; name: string } | null): Scene {
  const root = tree(w);
  const window = w.windows.find((one) => one.id === TARGET.id)!;
  const places = part ? [placeIn(root, nodesWhere(root, (node) => node.role === part.role && node.name === part.name)[0]!)!] : [];
  const asked = sceneOf({ window, snapshot: { app: "KakaoTalk", snapshot_id: "s0", complete: true, tree: root } }, kind, places, "point");
  if (typeof asked === "string") throw new Error(`no step to ask about: ${asked}`);
  return asked;
}
const on = { app: "KakaoTalk", windowId: TARGET.id, windowTitle: "Friends" };
const clickIn = (w: World): Extract<ScreenAction, { kind: "click" }> => ({ ...on, kind: "click", ...scene(w, "click", { role: "button", name: "Search" }), ref: "@r1:2", label: "Search" });
const scrollIn = (w: World): Extract<ScreenAction, { kind: "scroll" }> => ({ ...on, kind: "scroll", ...scene(w, "scroll", { role: "list", name: "Chats" }), ref: "@r1:4", label: "Chats", direction: "down", amount: 3 });
const click = clickIn(world());
const scroll = scrollIn(world());

async function run(action: ScreenAction, w: World, stop = { stopped: false, restoring: false }) {
  return runScreenStep(action, tool(w, stop), {
    cursor: () => w.cursor,
    stop,
    hardToUndo: async (window, snapshot, target, _point, ask) =>
      (await finalOf(snapshot.tree, { kind: "click" }, target, false, (node, sending) => reachOf(snapshot, node, w.written && window.id === TARGET.id && window.pid === TARGET.pid ? null : [], ask, sending))) !== null,
    pictured: async (held) => {
      (w.held ??= []).push(held.shot);
      return w.pictured !== false;
    },
    avoid: async () => {
      if (w.miniGivesFrontTo) w.front = w.miniGivesFrontTo;
    },
  });
}
/** What the mouse did. */
const acts = (w: World) => w.log.filter((line) => /^(click|wheel) /.test(line));

describe("a screen step the operator allowed", () => {
  it("moves onto the checked point before clicking it once, then restores the front window and pointer", async () => {
    const w = world();
    const outcome = await run(click, w);
    expect(outcome).toMatchObject({ outcome: "unconfirmed", restored: true, refocused: 0 });
    expect(outcome.did).toContain('clicked "Search" once');
    expect(w.log).toEqual([`focus ${TARGET.id}`, "move 470,130", "click 470,130", `focus ${OTHER.id}`, "move 5,6 restoring"]);
    expect(w.front).toBe(OTHER.id);
  });

  it("clicks a place named in a picture only while it shows what the picture did, whatever else of the page changed", async () => {
    const held = { ...click, pointed: true as const, target: { ...click.target, held: { shot: "shot-1", areas: [{ x: 440, y: 120, width: 60, height: 20 }] } } };
    // A neighbour elsewhere on the page changed: the place, as pictured, is what holds the click.
    const same = world({ change: (root) => void root.children!.push({ role: "statictext", value: "9:42", bounds: { x: 120, y: 110, width: 40, height: 20 } }) });
    expect(await run(held, same)).toMatchObject({ outcome: "unconfirmed" });
    expect(same.held).toEqual(["shot-1"]);
    expect(acts(same)).toEqual(["click 470,130"]);
    const changed = world({ pictured: false });
    expect(await run(held, changed)).toMatchObject({ outcome: "failed", code: "target_changed", check: "picture", restored: true });
    expect(acts(changed)).toEqual([]);
    // What stands over it, and the control itself, are held to as for any click.
    expect(await run(held, world({ change: (root) => void (root.children!.find((node) => node.name === "Search")!.name = "Find") }))).toMatchObject({ outcome: "failed", code: "target_moved", check: "parts" });
  });

  it("clicks nothing when a window comes over the point while the pointer moves onto it", async () => {
    const w = world({ popupOnMove: { id: "w-pop", title: "", app_name: "Notice", pid: 99, bounds: { x: 440, y: 100, width: 100, height: 60 }, is_focused: false } });
    const outcome = await run(click, w);
    expect(outcome).toMatchObject({ outcome: "failed", code: "not_front" });
    expect(acts(w)).toEqual([]);
  });

  // The operator allowed one action on one screen: a window that moved, by however little, is another one.
  it("does nothing once its window moved or changed its size, and says to ask again", async () => {
    for (const bounds of [{ ...TARGET.bounds!, x: 120, y: 90 }, { ...TARGET.bounds!, x: 101 }, { ...TARGET.bounds!, height: 641 }]) {
      const w = world({ windows: [{ ...TARGET, bounds }, OTHER] });
      const outcome = await run(click, w);
      expect(outcome).toMatchObject({ outcome: "failed", code: "target_moved", check: "frame", restored: true });
      expect(outcome.did).toContain("run it again on a fresh read");
      expect(outcome.did).toContain("twice in a row, do not ask again");
      expect(acts(w)).toEqual([]);
    }
  });

  it("scrolls a list with the wheel at its center, without a click", async () => {
    const w = world();
    expect(await run(scroll, w)).toMatchObject({ outcome: "unconfirmed", restored: true });
    expect(w.log).toContain("wheel 300,400 0 -3");
    expect(w.log.filter((line) => line.startsWith("click"))).toEqual([]);
  });

  // Review S9: a whole-window scroll has no element to find; it needs its whole window as it was asked about, on its page.
  it("scrolls a whole window at its center, only on the screen and the page it was asked on", async () => {
    const whole = (w: World): ScreenAction => ({ ...on, ...scene(w, "scroll", null), kind: "scroll", label: "down scroll", direction: "down", amount: 2, whole: true });
    const bare = world({ gone: true });
    expect((await run(whole(bare), bare)).outcome).toBe("unconfirmed");
    expect(acts(bare)).toEqual(["wheel 300,420 0 -2"]);
    const filled = world();
    expect(await run(whole(world({ gone: true })), filled)).toMatchObject({ outcome: "failed", code: "target_moved", check: "around" });
    expect(acts(filled)).toEqual([]);
    const page = world({ address: "https://example.test/b" });
    expect(await run({ ...whole(world({ address: "https://example.test/a" })), address: "https://example.test/a" }, page)).toMatchObject({ outcome: "failed", code: "target_changed", check: "address" });
    expect(acts(page)).toEqual([]);
    // A list's scroll that is no longer there is not taken for the whole window's.
    const list = world({ gone: true });
    expect(await run(scroll, list)).toMatchObject({ code: "target_moved" });
    expect(acts(list)).toEqual([]);
  });

  it("brings the target back when the operator's own click took the front before it acted", async () => {
    const w = world({ stealAfterReads: 2, front: TARGET.id });
    const outcome = await run(click, w);
    expect(outcome.outcome).toBe("unconfirmed");
    expect(w.log.filter((line) => line.startsWith("click"))).toHaveLength(1);
  });

  // The recheck of 2026-12-15: the mini moved aside, another window came forward, and the click landed there.
  it("puts the target in front after the mini moved, never acting on the window the mini gave the front to", async () => {
    const w = world({ front: TARGET.id, miniGivesFrontTo: OTHER.id });
    expect((await run(click, w)).outcome).toBe("unconfirmed");
    expect(w.log.slice(0, 3)).toEqual([`focus ${TARGET.id}`, "move 470,130", "click 470,130"]);
  });

  it("reads the window again when the front was taken during the read, and sees what changed meanwhile", async () => {
    let taken = 0;
    const steal = (w: World) => {
      taken += 1;
      if (taken === 1) w.front = OTHER.id;
    };
    const back = world({ front: TARGET.id, afterRead: steal });
    expect(await run(click, back)).toMatchObject({ outcome: "unconfirmed", refocused: 1 });
    expect([taken, acts(back)]).toEqual([2, ["click 470,130"]]);
    taken = 0;
    const changed = world({
      front: TARGET.id,
      reaches: true,
      afterRead: (w) => {
        steal(w);
        w.draft = "a draft";
      },
    });
    expect(await run(clickIn(world({ reaches: true })), changed)).toMatchObject({ code: "target_moved", check: "around" });
    expect(acts(changed)).toEqual([]);
  });
});

describe("what a screen step never does", () => {
  // Operator decision: the real keyboard is not used in this round.
  it("runs only a click or a wheel scroll; typing and a key are the operator's", () => {
    const base = { app: "KakaoTalk", windowId: TARGET.id, windowTitle: "Friends", label: "Message", point: { x: 1, y: 2, unit: "point" as const } };
    expect(screenStep(click)).toBe(click);
    expect(screenStep(scroll)).toBe(scroll);
    for (const action of [
      { ...base, kind: "fill", text: "hi" },
      { ...base, kind: "type", text: "hi" },
      { ...base, kind: "press", key: "tab" },
    ] as PhysicalAction[]) {
      expect(screenStep(action)).toBeNull();
    }
  });

  // Review O2, S2: an answer given late must not press whatever came under the old point, nor act on another page.
  it("acts on nothing when the target is gone, stands twice, its window now shows another conversation, or a browser another page", async () => {
    for (const [overrides, action, code] of [
      [{ gone: true }, click, "target_moved"],
      [{ twin: true }, click, "target_ambiguous"],
      [{ windows: [{ ...TARGET, title: "Another chat" }, OTHER] }, click, "target_changed"],
      // One that had no title, or no address, when it was asked about.
      [{}, { ...click, windowTitle: "" }, "target_changed"],
      [{ address: "https://example.test/b" }, click, "target_changed"],
      [{ address: "https://example.test/b" }, { ...click, address: "https://example.test/a" }, "target_changed"],
    ] as const) {
      const w = world(overrides as Partial<World>);
      const outcome = await run(action as ScreenAction, w);
      expect(outcome).toMatchObject({ outcome: "failed", code, restored: true });
      expect(w.log.filter((line) => line.startsWith("click"))).toEqual([]);
    }
  });

  // A click goes by the act's own judge on the window as it is right before it: one that is hard to undo is never the real mouse's.
  it("clicks nothing that could send what a box holds, written before the ask, unread, or Hide's own of this turn", async () => {
    for (const box of [{ draft: "a draft" }, { draft: "unread" }, { draft: "", written: true }] as const) {
      const w = world({ ...box, reaches: true, description: "OK" });
      expect(await run(clickIn(w), w), JSON.stringify(box)).toMatchObject({ outcome: "failed", code: "send_by_user", restored: true });
      expect(acts(w)).toEqual([]);
      // A control that says what else it does is pressed beside the same box, and a scroll goes on whatever it holds.
      const named = world({ ...box, reaches: true });
      expect((await run(clickIn(named), named)).outcome, JSON.stringify(box)).toBe("unconfirmed");
      expect((await run(scrollIn(named), world({ ...box, reaches: true }))).outcome).toBe("unconfirmed");
    }
    // A box in a part of the window the click does not reach is no matter to it.
    const apart = world({ draft: "a draft", description: "OK" });
    expect((await run(clickIn(apart), apart)).outcome).toBe("unconfirmed");
  });

  // Measured in Chrome: what is scrolled out of view reads 0 or 1 high on the window's edge, where something else stands.
  it("never presses the sliver Chrome leaves of a control scrolled out of view", async () => {
    for (const sliver of [{ height: 1 }, { height: 0, states: ["offscreen"] }, { height: 30, states: ["offscreen"] }]) {
      const w = world({ sliver });
      expect(await run(click, w), JSON.stringify(sliver)).toMatchObject({ outcome: "failed", code: "target_moved" });
      expect(w.log.filter((line) => line.startsWith("click"))).toEqual([]);
    }
    // Nor does one make the control that shows ambiguous.
    const beside = world({ copy: "inside", change: (root) => void (root.children![0]!.bounds!.height = 1) });
    const real = { ...on, kind: "click" as const, label: "Search", ...sceneOf({ window: TARGET, snapshot: { app: "KakaoTalk", snapshot_id: "s0", complete: true, tree: tree(beside) } }, "click", [[1]], "point") as Scene };
    expect((await run(real, beside)).outcome).toBe("unconfirmed");
    expect(acts(beside)).toEqual(["click 470,130"]);
  });

  it("clicks no control whose description says it sends, whatever its name", async () => {
    const w = world({ description: "Send" });
    expect(await run(click, w)).toMatchObject({ outcome: "failed", code: "send_by_user" });
    expect(w.log.filter((line) => line.startsWith("click"))).toEqual([]);
  });

  // Verify round 3 (W-V1): Windows' Aside hands the page twice; a copy outside the window's frame is never pressed, and
  // two of the name inside it press nothing.
  it("never presses a copy of the page: one outside the window's frame is no target, two inside it are ambiguous", async () => {
    const snapshot = { app: "KakaoTalk", snapshot_id: "s0", complete: true, tree: tree(world({ copy: "outside" })) };
    expect(sceneOf({ window: TARGET, snapshot }, "click", [[0]], "point")).toBe("moved");
    const both = world({ copy: "inside" });
    expect(await run(click, both)).toMatchObject({ outcome: "failed", code: "target_ambiguous" });
    expect(both.log.filter((line) => line.startsWith("click"))).toEqual([]);
    // The real one alone in the frame is pressed where it stands.
    const real = world({ copy: "outside" });
    const asked = { ...on, kind: "click" as const, label: "Search", ...(sceneOf({ window: TARGET, snapshot }, "click", [[1]], "point") as Scene) };
    expect(await run(asked, real)).toMatchObject({ outcome: "unconfirmed" });
    expect(real.log).toContain("click 470,130");
  });

  it("fails without input when the target never comes forward, and restores", async () => {
    const w = world({ stuck: true });
    const outcome = await run(click, w);
    expect(outcome).toMatchObject({ outcome: "failed", code: "not_front", restored: true });
    expect(w.log.filter((line) => line.startsWith("click"))).toEqual([]);
    expect(w.log.filter((line) => line === `focus ${TARGET.id}`)).toHaveLength(REFOCUS_LIMIT);
  });

  it("fails when the target window is gone", async () => {
    const w = world({ windows: [OTHER] });
    expect(await run(click, w)).toMatchObject({ code: "window_gone", did: "failed (window_gone): nothing was done" });
  });

  it("restores without clicking when stopped during the move or as it finishes", async () => {
    for (const w of [world({ cutOn: "move 470,130" }), world({ stopOn: "move 470,130" })]) {
      expect(await run(click, w)).toMatchObject({ outcome: "stopped", did: "stopped by the operator: nothing was done", restored: true });
      expect(w.log).toEqual([`focus ${TARGET.id}`, "move 470,130", `focus ${OTHER.id}`, "move 5,6 restoring"]);
    }
  });

  it("stops before acting on 멈추기, and says a click cut off by it may have gone", async () => {
    const before = world({ stopOn: `focus ${TARGET.id}` });
    expect(await run(click, before)).toMatchObject({ outcome: "stopped", did: "stopped by the operator: nothing was done" });
    expect(before.log.filter((line) => line.startsWith("click"))).toEqual([]);
    const cut = world({ cutOn: "click" });
    const outcome = await run(click, cut);
    expect(outcome.outcome).toBe("stopped");
    expect(outcome.did).toContain("may have been pressed");
  });

  // Review S4: put back is what reads back, not what was asked.
  it("is restored only when the window that was in front and the pointer read back as they were", async () => {
    expect((await run(click, world({ front: TARGET.id }))).restored).toBe(true);
    expect((await run(click, world({ pointerStuck: true }))).restored).toBe(false);
    expect((await run(click, world({ front: "nobody" }))).restored).toBe(false);
  });

  // Review m1: a stop pressed while the window and the pointer are put back leaves that to finish.
  it("marks the restore so a stop no longer cuts it", async () => {
    const stop = { stopped: false, restoring: false };
    await run(click, world(), stop);
    expect(stop.restoring).toBe(true);
  });
});

// What the operator allowed is one action on one screen: whatever is another by the time they answer, however small, ends
// the step with the mouse unused, and the log says which part it was.
describe("a screen that is not the one the operator was asked about", () => {
  const search = (root: AdNode) => root.children!.find((node) => node.name === "Search")!;
  const changes: Record<string, [(root: AdNode) => void, string]> = {
    "a label changed": [(root) => void (search(root).name = "Find"), "parts"],
    "a description changed": [(root) => void (search(root).description = "Magnifier"), "parts"],
    "its state changed": [(root) => void (search(root).states = ["disabled"]), "parts"],
    "it moved by one point": [(root) => void (search(root).bounds!.x += 1), "parts"],
    "a neighbour moved": [(root) => void (root.children!.find((node) => node.name === "Chats")!.bounds!.y += 1), "around"],
    "a neighbour appeared": [(root) => void root.children!.push({ role: "statictext", value: "New", bounds: { x: 120, y: 110, width: 40, height: 20 } }), "around"],
    "a neighbour went": [(root) => void root.children!.pop(), "around"],
    "a dialog stands over it": [(root) => void root.children!.push({ role: "dialog", name: "Sure?", bounds: { x: 400, y: 100, width: 100, height: 100 } }), "covered"],
    "a dialog at a place unknown came up": [(root) => void root.children!.push({ role: "sheet", name: "Sure?" }), "covered"],
    "another control stands on it": [(root) => void root.children!.push({ role: "link", name: "Open", bounds: { x: 460, y: 120, width: 20, height: 20 } }), "covered"],
    "it went out of sight": [(root) => void (search(root).states = ["hidden"]), "shown"],
    "it is not shown": [(root) => void (search(root).states = ["invisible"]), "shown"],
  };
  for (const [what, [change, check]] of Object.entries(changes)) {
    it(`clicks nothing when ${what}`, async () => {
      const w = world({ change });
      expect(await run(click, w)).toMatchObject({ outcome: "failed", code: "target_moved", check, restored: true });
      expect(acts(w)).toEqual([]);
    });
  }

  it("turns no wheel when a row of the list, what holds it, or what stands at the point is another", async () => {
    const list = (root: AdNode) => root.children!.find((node) => node.name === "Chats")!;
    for (const [change, check] of [
      [(root: AdNode) => void (list(root).children = [{ role: "listitem", name: "New", bounds: { x: 120, y: 200, width: 360, height: 40 } }]), "around"],
      [(root: AdNode) => void (root.name = "Archive"), "line"],
      [(root: AdNode) => void root.children!.push({ role: "group", name: "Banner", bounds: { x: 120, y: 380, width: 360, height: 40 } }), "beside"],
    ] as const) {
      const w = world({ change });
      expect(await run(scroll, w)).toMatchObject({ outcome: "failed", code: "target_moved", check });
      expect(acts(w)).toEqual([]);
    }
    // What changed elsewhere in the window is nothing to a wheel.
    expect((await run(scroll, world({ description: "Delete" }))).outcome).toBe("unconfirmed");
  });

  it("clicks nothing while another window stands over the point, and goes on when one stands elsewhere or behind", async () => {
    const over: AdWindow = { id: "w-over", title: "Palette", app_name: "Other", pid: 13, bounds: { x: 460, y: 120, width: 50, height: 50 }, is_focused: false };
    for (const bounds of [over.bounds, undefined]) {
      const covered = world({ windows: [{ ...over, bounds }, TARGET, OTHER] });
      const outcome = await run(click, covered);
      expect(outcome).toMatchObject({ outcome: "failed", code: "not_front", check: "covered", restored: true });
      expect(outcome.did).toContain("stands over the place");
      expect(acts(covered)).toEqual([]);
    }
    for (const windows of [[{ ...over, bounds: { x: 110, y: 600, width: 50, height: 50 } }, TARGET, OTHER], [{ ...over, minimized: true }, TARGET, OTHER], [TARGET, over, OTHER]]) {
      expect((await run(click, world({ windows }))).outcome).toBe("unconfirmed");
    }
  });

  // Review S2 of round 1: macOS tells where a window stands, whose it is and whether it is on the screen apart from
  // agent-desktop's own list, which says the same as ever here.
  describe("by the screen's own order on macOS", () => {
    const display = { x: 0, y: 0, width: 1728, height: 1117 };
    const row = (number: number, layer: number, pid: number, { x, y, width, height }: { x: number; y: number; width: number; height: number }) => [number, layer, pid, 1, x, y, width, height];
    const listed: AdWindow = { ...TARGET, id: "w-100", is_focused: true };
    const target = row(100, 0, listed.pid, listed.bounds!);
    const over = { x: 460, y: 120, width: 50, height: 50 };
    const cases: Record<string, [number[][], AdWindow[], boolean]> = {
      "it alone": [[target], [listed], true],
      "a window behind it": [[target, row(9, 0, 13, over)], [listed], true],
      "a menu over it": [[row(9, 101, 13, over), target], [listed], false],
      "a window no list names over it": [[row(9, 0, 13, over), target], [listed], false],
      "one its list says is minimized over it": [[row(9, 0, 13, over), target], [listed, { ...OTHER, id: "w-9", is_focused: false, minimized: true, visible: false }], false],
      "one listed elsewhere over it": [[row(9, 3, 13, over), target], [listed, { ...OTHER, id: "w-9", is_focused: false }], false],
      "it on another space": [[row(9, 0, 13, { x: 900, y: 0, width: 50, height: 50 })], [listed], false],
      "its number another app's": [[row(100, 0, 99, listed.bounds!)], [listed], false],
      "it moved meanwhile": [[row(100, 0, listed.pid, { ...listed.bounds!, x: 900 })], [listed], false],
    };
    for (const [what, [rows, windows, clicks]] of Object.entries(cases)) {
      it(`${clicks ? "clicks" : "clicks nothing"} with ${what}`, async () => {
        const w = world({ front: "w-100" });
        const stop = { stopped: false, restoring: false };
        let looks = 0;
        // Only the last look before the click differs: the first notes the front, the second starts the read.
        const look = () => frontToBack(windows, parseStanding(JSON.stringify((looks += 1) >= 3 ? rows : [target]))!, [display]);
        await runScreenStep({ ...click, windowId: "w-100" }, { ...tool(w, stop), windows: async () => look() }, { cursor: () => w.cursor, stop, hardToUndo: async () => false, pictured: async () => true });
        expect(acts(w)).toEqual(clicks ? ["click 470,130"] : []);
      });
    }
  });

  it("goes on when only the keyboard focus changed, which bringing the window forward moves", async () => {
    const w = world({ change: (root) => void (search(root).states = ["focused"]) });
    expect((await run(click, w)).outcome).toBe("unconfirmed");
  });
});

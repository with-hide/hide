import { describe, expect, it } from "vitest";
import type { AdNode, AdSnapshot, AdWindow } from "../agentDesktop";
import type { PhysicalAction, PhysicalPoint } from "../act/contract";
import { boxesHold, findTarget, identify } from "../act/ladders";
import { REFOCUS_LIMIT, runScreenStep, screenStep, TARGET_DRIFT, type HeadedTool, type ScreenAction } from "./step";

// A desktop the step drives: the windows and which is in front, the pointer, and the target window's page.
type World = {
  windows: AdWindow[];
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
};

const TARGET: AdWindow = { id: "w-kakao", title: "Friends", app_name: "KakaoTalk", pid: 11, bounds: { x: 100, y: 100, width: 400, height: 640 }, is_focused: false };
const OTHER: AdWindow = { id: "w-hide", title: "Hide", app_name: "Hide", pid: 12, bounds: { x: 600, y: 0, width: 800, height: 900 }, is_focused: true };

function world(overrides: Partial<World> = {}): World {
  return { windows: [TARGET, OTHER], front: OTHER.id, cursor: { x: 5, y: 6, unit: "point" }, log: [], stealAfterReads: null, stuck: false, stopOn: null, cutOn: null, gone: false, twin: false, pointerStuck: false, address: null, draft: "", description: null, copy: null, written: false, sliver: null, ...overrides };
}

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
    { role: "textfield", name: "Message", ref_id: "@s1:e5", ...(w.draft === "unread" ? {} : { value: w.draft ?? "" }), bounds: { x: 120 + dx, y: 700 + dy, width: 300, height: 24 } },
    ...(w.twin ? [{ role: "button", name: "Search", ref_id: "@s1:e3", bounds: { x: 420 + dx, y: 115 + dy, width: 30, height: 30 } }] : []),
    { role: "list", name: "Chats", ref_id: "@s1:e4", bounds: { x: 120 + dx, y: 200 + dy, width: 360, height: 400 } },
  ];
  return { role: "window", children: w.gone ? [] : nodes };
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
      return { app: "KakaoTalk", snapshot_id: "s1", complete: true, tree: tree(w) };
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
    async moveCursor(point) {
      step(`move ${point.x},${point.y}${stop.restoring ? " restoring" : ""}`);
      if (!w.pointerStuck) w.cursor = point;
    },
  };
}

const click: Extract<ScreenAction, { kind: "click" }> = { kind: "click", app: "KakaoTalk", windowId: TARGET.id, windowTitle: "Friends", target: { pid: 11, frame: TARGET.bounds!, parts: [{ role: "button", name: "Search", bounds: { x: 455, y: 115, width: 30, height: 30 } }] }, ref: "@r1:2", label: "Search", point: { x: 470, y: 130, unit: "point" } };
const scroll: Extract<ScreenAction, { kind: "scroll" }> = { kind: "scroll", app: "KakaoTalk", windowId: TARGET.id, windowTitle: "Friends", target: { pid: 11, frame: TARGET.bounds!, parts: [{ role: "list", name: "Chats", bounds: { x: 120, y: 200, width: 360, height: 400 } }] }, ref: "@r1:4", label: "Chats", point: { x: 300, y: 400, unit: "point" }, direction: "down", amount: 3 };

async function run(action: ScreenAction, w: World, stop = { stopped: false, restoring: false }) {
  return runScreenStep(action, tool(w, stop), { cursor: () => w.cursor, stop, holds: (window, snapshot) => (w.written && window.id === TARGET.id && window.pid === TARGET.pid ? "written" : boxesHold(snapshot)) });
}

describe("a screen step the operator allowed", () => {
  it("finds the target again, clicks it once, leaves its effect to a read, and puts the front window and the pointer back", async () => {
    const w = world();
    const outcome = await run(click, w);
    expect(outcome).toMatchObject({ outcome: "unconfirmed", restored: true, refocused: 0 });
    expect(outcome.did).toContain('clicked "Search" once');
    expect(w.log).toEqual([`focus ${TARGET.id}`, "click 470,130", `focus ${OTHER.id}`, "move 5,6 restoring"]);
    expect(w.front).toBe(OTHER.id);
  });

  it("follows the target a little way when its window moved since the step was asked, and acts on nothing past its drift", async () => {
    const near = world({ windows: [{ ...TARGET, bounds: { ...TARGET.bounds!, x: 120, y: 90 } }, OTHER] });
    await run(click, near);
    expect(near.log).toContain("click 490,120");
    const far = world({ windows: [{ ...TARGET, bounds: { ...TARGET.bounds!, x: 100 + TARGET_DRIFT + 30, y: 100 } }, OTHER] });
    expect(await run(click, far)).toMatchObject({ outcome: "failed", code: "target_moved" });
    expect(far.log.filter((line) => line.startsWith("click"))).toEqual([]);
  });

  it("scrolls a list with the wheel at its center, without a click", async () => {
    const w = world();
    expect(await run(scroll, w)).toMatchObject({ outcome: "unconfirmed", restored: true });
    expect(w.log).toContain("wheel 300,400 0 -3");
    expect(w.log.filter((line) => line.startsWith("click"))).toEqual([]);
  });

  // Review S9: a whole-window scroll has no element to find; it needs its window, where it stands now, on its page.
  it("scrolls a whole window at its center where it stands now, only on the page it was asked on", async () => {
    const whole: ScreenAction = { ...scroll, target: { ...scroll.target, parts: [] }, ref: undefined, label: "down scroll", point: { x: 300, y: 420, unit: "point" }, amount: 2, whole: true };
    const moved = world({ gone: true, windows: [{ ...TARGET, bounds: { ...TARGET.bounds!, x: 150 } }, OTHER] });
    expect((await run(whole, moved)).outcome).toBe("unconfirmed");
    expect(moved.log).toContain("wheel 350,420 0 -2");
    const page = world({ address: "https://example.test/b" });
    expect(await run({ ...whole, address: "https://example.test/a" }, page)).toMatchObject({ outcome: "failed", code: "target_changed", check: "address" });
    expect(page.log.filter((line) => line.startsWith("wheel"))).toEqual([]);
    // A list's scroll that is no longer there is not taken for the whole window's.
    const list = world({ gone: true });
    expect(await run(scroll, list)).toMatchObject({ code: "target_moved" });
    expect(list.log.filter((line) => line.startsWith("wheel"))).toEqual([]);
  });

  it("brings the target back when the operator's own click took the front before it acted", async () => {
    const w = world({ stealAfterReads: 2, front: TARGET.id });
    const outcome = await run(click, w);
    expect(outcome.outcome).toBe("unconfirmed");
    expect(w.log.filter((line) => line.startsWith("click"))).toHaveLength(1);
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
      [{ address: "https://example.test/b" }, { ...click, address: "https://example.test/a" }, "target_changed"],
    ] as const) {
      const w = world(overrides as Partial<World>);
      const outcome = await run(action as ScreenAction, w);
      expect(outcome).toMatchObject({ outcome: "failed", code, restored: true });
      expect(w.log.filter((line) => line.startsWith("click"))).toEqual([]);
    }
  });

  // Review round 4 (S1): a click goes by the act's own rules on the window as it is right before it.
  it("clicks nothing while a box holds a draft, written before the ask or while the operator was asked, or one it cannot read", async () => {
    for (const draft of ["a draft", "unread"] as const) {
      const w = world({ draft });
      expect(await run(click, w)).toMatchObject({ outcome: "failed", code: "draft_pending", restored: true });
      expect(w.log.filter((line) => line.startsWith("click"))).toEqual([]);
    }
    // A scroll sends nothing: it goes on whatever the box holds.
    expect((await run(scroll, world({ draft: "a draft" }))).outcome).toBe("unconfirmed");
  });

  // The write lock (act review): a page may still show the box Hide wrote into empty, so the boxes alone cannot tell.
  it("clicks nothing in a window Hide wrote into this turn, whatever its boxes read now", async () => {
    const w = world({ written: true, draft: "" });
    expect(await run(click, w)).toMatchObject({ outcome: "failed", code: "draft_pending", restored: true });
    expect(w.log.filter((line) => line.startsWith("click"))).toEqual([]);
    expect((await run(scroll, world({ written: true }))).outcome).toBe("unconfirmed");
  });

  // Measured in Chrome: what is scrolled out of view reads 0 or 1 high on the window's edge, where something else stands.
  it("never presses the sliver Chrome leaves of a control scrolled out of view", async () => {
    for (const sliver of [{ height: 1 }, { height: 0, states: ["offscreen"] }, { height: 30, states: ["offscreen"] }]) {
      const w = world({ sliver });
      expect(await run({ ...click, point: { x: 470, y: 116, unit: "point" } }, w), JSON.stringify(sliver)).toMatchObject({ outcome: "failed", code: "target_moved" });
      expect(w.log.filter((line) => line.startsWith("click"))).toEqual([]);
    }
    // Nor does one make the control that shows ambiguous.
    const beside = world({ copy: "inside" });
    const shown = tree(beside);
    shown.children![0]!.bounds!.height = 1;
    expect(findTarget(shown, TARGET, click.target)).toMatchObject({ nodes: [{ ref_id: "@s1:e2" }] });
  });

  it("clicks no control whose description says it sends, whatever its name", async () => {
    const w = world({ description: "Send" });
    const sends = { ...click, target: { ...click.target, parts: [{ ...click.target.parts[0]!, description: "Send" }] } };
    expect(await run(sends, w)).toMatchObject({ outcome: "failed", code: "send_by_user" });
    expect(w.log.filter((line) => line.startsWith("click"))).toEqual([]);
  });

  // Verify round 3 (W-V1): Windows' Aside hands the page twice; a copy outside the window's frame is never pressed, and
  // two of the name inside it press nothing.
  it("never presses a copy of the page: one outside the window's frame is no target, two inside it are ambiguous", async () => {
    const fake = world({ copy: "outside" });
    expect(await run({ ...click, point: { x: 370, y: 30, unit: "point" }, target: { ...click.target, parts: [{ ...click.target.parts[0]!, bounds: { x: 355, y: 15, width: 30, height: 30 } }] } }, fake)).toMatchObject({ outcome: "failed", code: "target_moved" });
    expect(fake.log.filter((line) => line.startsWith("click"))).toEqual([]);
    const both = world({ copy: "inside" });
    expect(await run(click, both)).toMatchObject({ outcome: "failed", code: "target_ambiguous" });
    expect(both.log.filter((line) => line.startsWith("click"))).toEqual([]);
    // The real one alone in the frame is pressed where it stands.
    const real = world({ copy: "outside" });
    expect(await run(click, real)).toMatchObject({ outcome: "unconfirmed" });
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

it("finds what was asked about in the window as it is now, by who it was and where, and takes nothing of its name instead", () => {
  const found = (overrides: Partial<World>, target = click.target, window: { pid: number; bounds?: typeof TARGET.bounds } = TARGET) => {
    const answer = findTarget(tree(world(overrides)), window, target);
    return typeof answer === "string" ? answer : answer.nodes.map((node) => node.ref_id);
  };
  expect(found({})).toEqual(["@s1:e2"]);
  expect(found({ copy: "outside" })).toEqual(["@s1:e2"]);
  expect(found({ copy: "inside" })).toBe("ambiguous");
  expect(found({ gone: true })).toBe("moved");
  expect(found({ description: "Delete" })).toBe("moved");
  expect(found({}, click.target, { ...TARGET, pid: 99 })).toBe("moved");
  expect(found({}, click.target, { pid: 11 })).toBe("moved");
  // A part of no known place cannot be told again.
  expect(found({}, { ...click.target, parts: [{ role: "button", name: "Search" }] })).toBe("moved");
  // A list longer than its window shows only in part; its copy beside the window is another.
  const long: AdNode = { role: "list", name: "Long", bounds: { x: 120, y: 50, width: 300, height: 2000 } };
  const page: AdNode = { role: "window", children: [long] };
  expect(findTarget(page, { pid: 11, bounds: TARGET.bounds! }, identify({ pid: 11, bounds: TARGET.bounds! }, [long]))).toMatchObject({ shown: { x: 120, y: 100, width: 300, height: 640 } });
});

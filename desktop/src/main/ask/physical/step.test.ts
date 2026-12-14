import { describe, expect, it } from "vitest";
import type { AdNode, AdSnapshot, AdWindow } from "../agentDesktop";
import type { PhysicalAction, PhysicalPoint } from "../act/contract";
import { chunks, REFOCUS_LIMIT, runScreenStep, TYPE_CHUNK, type HeadedTool } from "./step";

// A desktop the step drives: the windows and which is in front, the pointer, and what reached the target.
type World = {
  windows: AdWindow[];
  front: string;
  cursor: PhysicalPoint;
  log: string[];
  typed: string;
  /** Another window takes the front after this many of the step's reads (the operator's own click). */
  stealAfterReads: number | null;
  /** A window the step's focus never brings forward. */
  stuck: boolean;
  /** A stop pressed while this command runs. */
  stopOn: string | null;
};

const TARGET: AdWindow = { id: "w-kakao", title: "Friends", app_name: "KakaoTalk", pid: 11, bounds: { x: 100, y: 100, width: 400, height: 640 }, is_focused: false };
const OTHER: AdWindow = { id: "w-hide", title: "Hide", app_name: "Hide", pid: 12, bounds: { x: 600, y: 0, width: 800, height: 900 }, is_focused: true };

const field: AdNode = { role: "textfield", ref_id: "@s1:e4", states: ["focused"], bounds: { x: 120, y: 700, width: 300, height: 24 }, children: [] };

function world(overrides: Partial<World> = {}): World {
  return { windows: [TARGET, OTHER], front: OTHER.id, cursor: { x: 5, y: 6, unit: "point" }, log: [], typed: "", stealAfterReads: null, stuck: false, stopOn: null, ...overrides };
}

function tool(w: World, stop: { stopped: boolean }): HeadedTool {
  let reads = 0;
  const step = (name: string) => {
    w.log.push(name);
    if (w.stopOn && name.startsWith(w.stopOn)) stop.stopped = true;
  };
  return {
    async windows() {
      reads += 1;
      if (w.stealAfterReads !== null && reads === w.stealAfterReads) w.front = OTHER.id;
      return w.windows.map((window) => ({ ...window, is_focused: window.id === w.front }));
    },
    async snapshot(): Promise<AdSnapshot> {
      step("snapshot");
      return { app: "KakaoTalk", snapshot_id: "s1", complete: true, tree: { role: "window", children: [field] } };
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
    async type(ref, text) {
      step(`type ${ref} ${[...text].length}`);
      if (w.front !== TARGET.id) throw new Error("typed into the wrong window");
      w.typed += text;
    },
    async press(key, id) {
      step(`press ${key} ${id}`);
    },
    async moveCursor(point) {
      step(`move ${point.x},${point.y}`);
      w.cursor = point;
    },
  };
}

const click: PhysicalAction = { kind: "click", app: "KakaoTalk", windowId: TARGET.id, windowTitle: "Friends", label: "Search", point: { x: 470, y: 130, unit: "point" } };

async function run(action: PhysicalAction, w: World) {
  const stop = { stopped: false };
  const outcome = await runScreenStep(action, tool(w, stop), { cursor: () => w.cursor, selectAll: "cmd+a", stop });
  return outcome;
}

describe("a screen step the operator allowed", () => {
  it("brings the target forward, clicks once, and puts the front window and the pointer back", async () => {
    const w = world();
    const outcome = await run(click, w);
    expect(outcome).toMatchObject({ outcome: "done", did: 'clicked "Search"', restored: true, refocused: 0 });
    expect(w.log).toEqual([`focus ${TARGET.id}`, "click 470,130", `focus ${OTHER.id}`, "move 5,6"]);
    expect(w.front).toBe(OTHER.id);
    expect(w.cursor).toEqual({ x: 5, y: 6, unit: "point" });
  });

  it("follows the target when it moved since the step began", async () => {
    const w = world();
    const moving = tool(w, { stopped: false });
    let reads = 0;
    const windows = moving.windows;
    moving.windows = async () => {
      reads += 1;
      // The operator drags the window between the step's first read and the click.
      if (reads === 2) w.windows = [{ ...TARGET, bounds: { ...TARGET.bounds!, x: 150, y: 90 } }, OTHER];
      return windows();
    };
    await runScreenStep(click, moving, { cursor: () => w.cursor, selectAll: "cmd+a", stop: { stopped: false } });
    expect(w.log).toContain("click 520,120");
  });

  it("types a fill in parts into the field it reads, after selecting what was there", async () => {
    const w = world();
    const text = "가".repeat(TYPE_CHUNK + 5);
    const outcome = await run({ ...click, kind: "fill", label: "Message", point: { x: 200, y: 710, unit: "point" }, text }, w);
    expect(outcome).toMatchObject({ outcome: "done", typed: TYPE_CHUNK + 5, restored: true });
    expect(w.typed).toBe(text);
    expect(w.log.filter((line) => line.startsWith("press"))).toEqual([`press cmd+a ${TARGET.id}`]);
    expect(w.log.filter((line) => line.startsWith("type"))).toEqual([`type @s1:e4 ${TYPE_CHUNK}`, "type @s1:e4 5"]);
  });

  it("goes on when the operator's own click takes the front: it brings the target back, clicks the field again and types the rest", async () => {
    const w = world({ stealAfterReads: 5 });
    const text = "a".repeat(TYPE_CHUNK * 2);
    const outcome = await run({ ...click, kind: "type", label: "Message", point: { x: 200, y: 710, unit: "point" }, text }, w);
    expect(outcome).toMatchObject({ outcome: "done", typed: TYPE_CHUNK * 2, refocused: 1 });
    expect(w.typed).toBe(text);
    expect(w.log.filter((line) => line === "click 200,710")).toHaveLength(2);
  });

  it("stops at once on 멈추기, reports what was done and still restores", async () => {
    const w = world({ stopOn: "type" });
    const outcome = await run({ ...click, kind: "type", label: "Message", point: { x: 200, y: 710, unit: "point" }, text: "b".repeat(TYPE_CHUNK * 3) }, w);
    expect(outcome.outcome).toBe("stopped");
    expect(outcome.did).toBe(`stopped by the operator: typed ${TYPE_CHUNK} of ${TYPE_CHUNK * 3} characters`);
    expect(w.log.filter((line) => line.startsWith("type"))).toHaveLength(1);
    expect(w.log.slice(-2)).toEqual([`focus ${OTHER.id}`, "move 5,6"]);
  });

  it("fails without input when the target never comes forward, and restores", async () => {
    const w = world({ stuck: true });
    const outcome = await run(click, w);
    expect(outcome).toMatchObject({ outcome: "failed", did: "failed (not_front): nothing was done", restored: true });
    expect(w.log.filter((line) => line.startsWith("click"))).toEqual([]);
    expect(w.log.filter((line) => line === `focus ${TARGET.id}`)).toHaveLength(REFOCUS_LIMIT);
  });

  it("fails when the target window is gone", async () => {
    const w = world({ windows: [OTHER] });
    expect((await run(click, w)).did).toBe("failed (window_gone): nothing was done");
  });

  it("scrolls with the wheel and sends a key without a click", async () => {
    const w = world();
    await run({ ...click, kind: "scroll", direction: "down", amount: 3 }, w);
    await run({ kind: "submit", method: "press", app: "Slack", windowId: TARGET.id, windowTitle: "DM", label: "Message", key: "return" }, w);
    expect(w.log).toContain("wheel 470,130 0 -3");
    expect(w.log).toContain(`press return ${TARGET.id}`);
    expect(w.log.filter((line) => line.startsWith("click"))).toEqual([]);
  });
});

it("cuts text into parts without splitting a character", () => {
  expect(chunks("😀".repeat(TYPE_CHUNK + 1)).map((part) => [...part].length)).toEqual([TYPE_CHUNK, 1]);
});

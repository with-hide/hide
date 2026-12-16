import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { type AdNode, type AdSnapshot, type AdWindow } from "../agentDesktop";
import { ActHost, type ActReader } from "./actHost";
import { isActResult, type ActResult, type PhysicalPoint } from "./contract";
import { aimAt, parseHit, type Hit, type HitPart } from "./hit";
import { pointOnScreen, Shots, MAX_SHOTS } from "./shots";
import type { WinBackgroundFallback } from "./winMsaa";
import { sceneOf } from "./scene";

const SLACK: AdWindow = { id: "w-100", title: "general", app_name: "Slack", pid: 500, bounds: { x: 0, y: 0, width: 800, height: 600 }, is_focused: true, visible: true };
const COVER: AdWindow = { id: "w-300", title: "Notes", app_name: "Notes", pid: 700, bounds: { x: 0, y: 0, width: 300, height: 300 }, is_focused: false, visible: true };
const OWN: AdWindow = { id: "w-400", title: "", app_name: "Hide", pid: 1, bounds: { x: 0, y: 0, width: 300, height: 300 }, is_focused: false, visible: true };
const PICKED = { app: "Slack", pid: 500, windowId: "w-100", title: "general" };

/**
 * A chat window as the operator's case has it: a sidebar of channel rows the
 * agent's read gives no ref for (each a row with its name inside), a section
 * of rows that folds, and a drawn button on a canvas that offers no press.
 */
function tree(world: World): AdNode {
  const row = (name: string, y: number, ref: string): AdNode => ({
    ref_id: ref,
    role: "treeitem",
    name,
    available_actions: ["Click", "Select"],
    states: world.opened === ref ? ["selected"] : [],
    bounds: { x: 10, y, width: 180, height: 28 },
    children: [{ role: "statictext", value: name, bounds: { x: 40, y: y + 6, width: 80, height: 16 } }],
  });
  return {
    ref_id: "@s:root",
    role: "window",
    name: "Slack",
    bounds: { x: 0, y: 0, width: 800, height: 600 },
    children: [
      {
        ref_id: "@s:section",
        role: "treeitem",
        name: "Channels",
        available_actions: ["Click"],
        bounds: { x: 0, y: 40, width: 200, height: 400 },
        children: [row("general", 80, "@s:r1"), row("random", 120, "@s:r2")],
      },
      // A canvas that takes clicks, its OK button drawn off its middle (pressing the canvas would miss it), in a box of its very place, as apps nest them.
      { role: "group", name: "", bounds: { x: 200, y: 0, width: 600, height: 600 }, children: [{ role: "image", name: "", bounds: { x: 400, y: 400, width: 200, height: 100 }, children: [{ ref_id: "@s:canvas", role: "image", name: "", available_actions: ["Click"], bounds: { x: 400, y: 400, width: 200, height: 100 } }] }] },
      { ref_id: "@s:send", role: "button", name: "Send", available_actions: ["Click"], bounds: { x: 700, y: 550, width: 60, height: 30 } },
    ],
  };
}

type World = {
  opened: string | null;
  presses: string[];
  posted: PhysicalPoint[];
  hits: PhysicalPoint[];
  /** The window takes a posted click (Chromium's page), and shows nothing of it to accessibility. */
  postTakes?: boolean;
  windows: AdWindow[];
  /** What the app says stands at a place, by the point. */
  at: (point: PhysicalPoint) => Hit;
};

function harness(platform: NodeJS.Platform = "darwin", world: Partial<World> = {}) {
  const w: World = {
    opened: null,
    presses: [],
    posted: [],
    hits: [],
    windows: [SLACK],
    at: (point) => standing(tree(w), point),
    ...world,
  };
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ask-shots-"));
  const store = new Shots(dir);
  const snapshot = (): AdSnapshot => ({ app: "Slack", snapshot_id: "s", complete: true, tree: tree(w) });
  const reader = {
    actFolder: (seq: number) => `/tmp/pointed-${seq}`,
    releaseActFolder: () => undefined,
    actFoldersHeld: () => 0,
    actListWindows: async () => w.windows,
    actSnapshot: async () => snapshot(),
    actClick: async (ref: string) => {
      w.presses.push(ref);
      w.opened = ref;
      return {};
    },
    actValue: async () => null,
    actUnit: async () => {
      throw new Error("no write here");
    },
  } as unknown as ActReader;
  const winFallback: WinBackgroundFallback | null =
    platform === "win32"
      ? {
          postClick: async (_id, point) => {
            w.posted.push({ ...point, unit: "pixel" });
            return w.postTakes ? "sent" : "kind";
          },
          setMsaaValue: async () => "no_match",
          postWheel: async () => false,
          stop: async () => undefined,
        }
      : null;
  const host = new ActHost({
    on: () => true,
    platform,
    ownPid: 1,
    reader,
    stack: { read: async () => w.windows.map((one) => Number(one.id.slice(2))) },
    winFallback,
    displays: () => [{ x: 0, y: 0, width: 1440, height: 900 }],
    log: { event: () => undefined },
    sleep: async () => undefined,
    // The picture is twice the window's size, as a Retina display draws it.
    shots: { store, take: async () => ({ jpeg: Buffer.from([0xff, 0xd8, 0xff, 0xd9]), width: 1600, height: 1200, area: { x: 0, y: 0, width: 800, height: 600 } }) },
    hits: {
      at: async (_window, point) => {
        w.hits.push(point);
        return w.at(point);
      },
      stop: async () => undefined,
    },
  });
  const act = (action: Record<string, unknown>, turn = 1) => host.handle({ conversationId: "thread:1", threadId: 1, turn, picked: PICKED, action });
  const shoot = async (turn = 1) => {
    const result = await act({ kind: "screenshot" }, turn);
    if (result.status !== "screenshot") throw new Error(JSON.stringify(result));
    return result;
  };
  return { host, act, shoot, world: w, dir };
}

/** What an app answers at a place: the deepest part drawn there and each that holds it, as its accessibility does. */
function standing(root: AdNode, point: PhysicalPoint): Hit {
  const line: HitPart[] = [];
  let node: AdNode | undefined = root;
  while (node) {
    line.unshift({ role: node.role, bounds: node.bounds! });
    node = (node.children ?? []).filter((child) => child.bounds && point.x >= child.bounds.x && point.y >= child.bounds.y && point.x < child.bounds.x + child.bounds.width && point.y < child.bounds.y + child.bounds.height).at(-1);
  }
  return { parts: line, window: root.bounds! };
}

const status = (result: ActResult) => (result.status === "refused" ? `refused ${result.code}` : result.status);

describe("a picture of the window and a click at a place in it", () => {
  it("keeps the latest picture of a window for the conversation's turn, and refuses one older or of an earlier turn", async () => {
    const h = harness();
    const first = await h.shoot();
    expect(isActResult(first)).toBe(true);
    expect(first).toMatchObject({ width: 1600, height: 1200, app: "Slack", windowId: "w-100" });
    expect(fs.existsSync(first.path)).toBe(true);
    const second = await h.shoot();
    // The older picture went, its file too.
    expect(fs.existsSync(first.path)).toBe(false);
    expect(await h.act({ kind: "click", xy: { x: 200, y: 190 }, shot: first.id })).toMatchObject({ status: "refused", code: "stale_ref" });
    expect(await h.act({ kind: "click", xy: { x: 200, y: 190 }, shot: second.id }, 2)).toMatchObject({ status: "refused", code: "stale_ref" });
    expect(await h.act({ kind: "click", xy: { x: 1600, y: 10 }, shot: second.id })).toMatchObject({ status: "refused", code: "invalid_request" });
    expect(await h.act({ kind: "click", xy: { x: -1, y: 10 }, shot: second.id })).toMatchObject({ status: "refused", code: "invalid_request" });
    expect(h.world.presses).toEqual([]);
  });

  it("opens a channel row the read gave no ref for, at the place in the picture, with no mouse", async () => {
    const h = harness();
    const shot = await h.shoot();
    // The row's name, at (100, 92) on the screen: (200, 184) in a picture twice as large.
    const result = await h.act({ kind: "click", xy: { x: 200, y: 184 }, shot: shot.id, why: "open #general" });
    expect(h.world.hits).toEqual([{ x: 100, y: 92, unit: "point" }]);
    // The text holds no press of its own: the row it sits in does the same wherever it is pressed.
    expect(h.world.presses).toEqual(["@s:r1"]);
    expect(status(result)).toBe("ok");
  });

  it("never presses a section of rows, which only holds them, nor a part that says nothing about the place", async () => {
    const root = tree({ opened: null } as World);
    // Between two rows, the section is all there is: folding it is not what was pointed at.
    expect(aimAt(root, (standing(root, { x: 100, y: 112, unit: "point" }) as { parts: HitPart[] }).parts, { x: 100, y: 112, unit: "point" })).toMatchObject({ control: false });
    // A row a page draws as a plain clickable group: its words, the very part at the place, are pressed.
    const words: AdNode = { ref_id: "@p:t", role: "statictext", value: "general", available_actions: ["Click"], bounds: { x: 40, y: 86, width: 80, height: 16 } };
    const plain: AdNode = { role: "window", bounds: { x: 0, y: 0, width: 800, height: 600 }, children: [{ role: "group", available_actions: ["Click"], bounds: { x: 10, y: 80, width: 180, height: 28 }, children: [words] }] };
    const at = { x: 60, y: 92, unit: "point" as const };
    expect(aimAt(plain, (standing(plain, at) as { parts: HitPart[] }).parts, at)).toEqual({ node: words, control: true });
    // Windows' MSAA stops at a browser's page: the read goes on down from there; a box of the page's place that holds nothing is no second candidate.
    const text: AdNode = { role: "statictext", value: "# random", bounds: { x: 227, y: 361, width: 95, height: 28 } };
    const row: AdNode = { ref_id: "@w:row", role: "group", available_actions: ["Click"], bounds: { x: 191, y: 354, width: 286, height: 42 }, children: [text] };
    const doc: AdNode = { role: "document", bounds: { x: 191, y: 294, width: 1029, height: 626 }, children: [{ role: "group", bounds: { x: 191, y: 294, width: 286, height: 738 }, children: [row] }] };
    // An empty box drawn over the row (a page's layout) says nothing and is passed over.
    doc.children!.push({ role: "group", bounds: { x: 191, y: 354, width: 286, height: 42 } });
    const browser: AdNode = { role: "window", bounds: { x: 180, y: 210, width: 1050, height: 720 }, children: [{ role: "group", bounds: { x: 191, y: 294, width: 1030, height: 626 }, children: [doc] }, { role: "group", bounds: { x: 191, y: 294, width: 1030, height: 626 } }] };
    const inRow = { x: 275, y: 377, unit: "pixel" as const };
    const msaa = [{ role: "16", bounds: { x: 191, y: 294, width: 1030, height: 626 } }, { role: "16", bounds: { x: 191, y: 255, width: 1030, height: 665 } }];
    expect(aimAt(browser, msaa, inRow)).toEqual({ node: row, control: true });
    // A list that takes clicks for every row inside it is not pressed for one of them: its middle is another row.
    const list: AdNode = { role: "group", available_actions: ["Click"], bounds: { x: 0, y: 0, width: 200, height: 100 }, children: [
      { role: "statictext", value: "general", bounds: { x: 10, y: 10, width: 80, height: 20 } },
      { role: "statictext", value: "random", bounds: { x: 10, y: 60, width: 80, height: 20 } },
    ] };
    const listed: AdNode = { role: "window", bounds: { x: 0, y: 0, width: 800, height: 600 }, children: [list] };
    expect(aimAt(listed, [{ role: "AXGroup", bounds: list.bounds! }], { x: 20, y: 15, unit: "point" })).toMatchObject({ control: false });
    // Nothing of the read stands there: unmatched, never guessed.
    expect(aimAt(root, [{ role: "AXGroup", bounds: { x: 1, y: 1, width: 3, height: 3 } }], { x: 2, y: 2, unit: "point" })).toBe("unmatched");
  });

  it("asks for the real mouse at the very place where a drawn button offers no press, and presses nothing", async () => {
    const h = harness();
    const shot = await h.shoot();
    const result = await h.act({ kind: "click", xy: { x: 1000, y: 900 }, shot: shot.id, why: "the drawn OK" });
    expect(result.status).toBe("needs_physical");
    if (result.status !== "needs_physical") return;
    expect(result.physical).toMatchObject({ kind: "click", label: "the drawn OK", point: { x: 500, y: 450, unit: "point" }, pointed: true });
    expect(h.world.presses).toEqual([]);
  });

  it("posts the click to the window's own queue first on Windows, at the place, and leaves its effect to a new picture", async () => {
    const h = harness("win32");
    const shot = await h.shoot();
    await h.act({ kind: "click", xy: { x: 1000, y: 900 }, shot: shot.id });
    expect(h.world.posted).toEqual([{ x: 500, y: 450, unit: "pixel" }]);
    // The window took it, and a canvas tells accessibility nothing: no question, and nothing pressed again.
    h.world.postTakes = true;
    const taken = await h.act({ kind: "click", xy: { x: 1000, y: 900 }, shot: shot.id });
    expect(taken).toMatchObject({ status: "refused", code: "unconfirmed" });
    expect(taken.status === "refused" && taken.nextAction).toContain("hide app screenshot");
    expect(h.world.posted).toHaveLength(2);
    expect(h.world.presses).toEqual([]);
  });

  it("refuses a place another app's window stands over, but not one under Hide's own small window", async () => {
    const covered = harness("darwin", { windows: [COVER, SLACK] });
    const shot = await covered.shoot();
    expect(await covered.act({ kind: "click", xy: { x: 200, y: 184 }, shot: shot.id })).toMatchObject({ status: "refused", code: "element_not_found" });
    expect(covered.world.hits).toEqual([]);
    const own = harness("darwin", { windows: [OWN, SLACK] });
    const mine = await own.shoot();
    await own.act({ kind: "click", xy: { x: 200, y: 184 }, shot: mine.id });
    expect(own.world.presses).toEqual(["@s:r1"]);
  });

  it("refuses a window that moved since its picture, and an answer from another of the app's windows", async () => {
    const h = harness();
    const shot = await h.shoot();
    h.world.windows = [{ ...SLACK, bounds: { x: 20, y: 0, width: 800, height: 600 } }];
    expect(await h.act({ kind: "click", xy: { x: 200, y: 184 }, shot: shot.id })).toMatchObject({ status: "refused", code: "stale_ref" });
    const other = harness("darwin", { at: () => ({ parts: [{ role: "AXButton", bounds: { x: 90, y: 85, width: 20, height: 20 } }], window: { x: 50, y: 50, width: 300, height: 200 } }) });
    const again = await other.shoot();
    expect(await other.act({ kind: "click", xy: { x: 200, y: 184 }, shot: again.id })).toMatchObject({ status: "refused", code: "element_not_found" });
    expect(other.world.presses).toEqual([]);
  });

  it("asks the operator first for a control that is hard to undo, and leaves a place with no control to them", async () => {
    const h = harness();
    const shot = await h.shoot();
    expect((await h.act({ kind: "click", xy: { x: 1460, y: 1130 }, shot: shot.id })).status).toBe("needs_confirm");
    expect(await h.act({ kind: "click", xy: { x: 1000, y: 900 }, shot: shot.id, final: true })).toMatchObject({ status: "refused", code: "send_by_user" });
    expect(h.world.presses).toEqual([]);
  });

  it("reads what failed to answer as not read, and never presses on it", async () => {
    const h = harness("darwin", { at: () => "failed" });
    const shot = await h.shoot();
    expect(await h.act({ kind: "click", xy: { x: 200, y: 184 }, shot: shot.id })).toMatchObject({ status: "refused", code: "read_failed" });
    expect(h.world.presses).toEqual([]);
  });
});

describe("where a place in a picture is on the screen", () => {
  it("maps a picture's pixels to the part of the screen it shows, inside it", () => {
    const shot = { width: 1600, height: 1200, area: { x: 100, y: 50, width: 800, height: 600 } };
    expect(pointOnScreen(shot, { x: 0, y: 0 }, "point")).toEqual({ x: 100, y: 50, unit: "point" });
    expect(pointOnScreen(shot, { x: 200, y: 184 }, "point")).toEqual({ x: 200, y: 142, unit: "point" });
    expect(pointOnScreen(shot, { x: 1599.9, y: 1199 }, "point")).toEqual({ x: 899, y: 649, unit: "point" });
    expect(pointOnScreen(shot, { x: 1600, y: 0 }, "point")).toBeNull();
  });

  it("keeps at most MAX_SHOTS pictures, the oldest dropped with its file", () => {
    const store = new Shots(fs.mkdtempSync(path.join(os.tmpdir(), "ask-shots-")));
    const picture = { jpeg: Buffer.from([1]), width: 1, height: 1, area: { x: 0, y: 0, width: 1, height: 1 } };
    const kept = Array.from({ length: MAX_SHOTS + 1 }, (_, n) => store.keep(picture, `thread:${n}`, 1, { id: "w-1", pid: 1, bounds: picture.area }));
    expect(fs.existsSync(kept[0]!.path)).toBe(false);
    expect(store.usable(kept[0]!.id, "thread:0", 1, { id: "w-1", pid: 1, bounds: picture.area })).toBe("unknown");
    expect(store.usable(kept[MAX_SHOTS]!.id, `thread:${MAX_SHOTS}`, 1, { id: "w-1", pid: 1, bounds: picture.area })).not.toBe("unknown");
    store.clear();
    expect(fs.existsSync(kept[MAX_SHOTS]!.path)).toBe(false);
  });

  it("reads a helper's answer, and nothing else, as the parts at a place", () => {
    expect(parseHit('{"parts":[["AXStaticText",[40,86,80,16]],["AXRow",[10,80,180,28]],["AXWindow",[0,0,800,600]]],"window":[0,0,800,600]}')).toEqual({
      parts: [
        { role: "AXStaticText", bounds: { x: 40, y: 86, width: 80, height: 16 } },
        { role: "AXRow", bounds: { x: 10, y: 80, width: 180, height: 28 } },
        { role: "AXWindow", bounds: { x: 0, y: 0, width: 800, height: 600 } },
      ],
      window: { x: 0, y: 0, width: 800, height: 600 },
    });
    expect(parseHit("nothing")).toBe("nothing");
    expect(parseHit("failed")).toBe("failed");
    expect(parseHit('{"error":-25204}')).toBe("failed");
  });

  it("takes a screen step's point as the one pointed at, and a twin's place does not make it ambiguous", () => {
    const root: AdNode = { role: "window", bounds: { x: 0, y: 0, width: 800, height: 600 }, children: [
      { role: "group", name: "", bounds: { x: 0, y: 0, width: 400, height: 600 } },
      { role: "group", name: "", bounds: { x: 400, y: 0, width: 400, height: 600 } },
    ] };
    const read = { window: { pid: 5, bounds: root.bounds }, snapshot: { app: "x", snapshot_id: "s", complete: true, tree: root } };
    expect(sceneOf(read, "click", [[1]], "point")).toBe("ambiguous");
    const at = { x: 650, y: 20, unit: "point" as const };
    expect(sceneOf(read, "click", [[1]], "point", at)).toMatchObject({ point: at });
    expect(sceneOf(read, "click", [[0]], "point", at)).toBe("moved");
  });
});

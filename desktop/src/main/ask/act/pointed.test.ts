import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { AgentDesktopError, type AdNode, type AdSnapshot, type AdWindow } from "../agentDesktop";
import { ActHost, type ActReader } from "./actHost";
import { ACT_MAX_WHY_CHARS, isActResult, parseActRequest, type ActResult, type PhysicalPoint } from "./contract";
import { aimAt, parseHit, type Hit, type HitPart } from "./hit";
import { pointOnScreen, Shots, MAX_SHOTS, SHOT_LIFE_MS, type Picture } from "./shots";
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
    children: [
      { role: "statictext", value: name, bounds: { x: 40, y: y + 6, width: 80, height: 16 } },
      // The same button on every row, where a chat list has one.
      ...(world.buttons
        ? [
            ((star: AdNode): AdNode => (world.buttons === "in_link" ? { role: "link", name: "", bounds: star.bounds, children: [star] } : star))({
              ref_id: `${ref}:star`,
              role: "button",
              name: "Star",
              available_actions: ["Click"],
              // Past the row's right edge at 190, where an app draws a button wider than its row.
              bounds: world.buttons === "past_row" ? { x: 170, y: y + 4, width: 28, height: 20 } : { x: 160, y: y + 4, width: 20, height: 20 },
            }),
          ]
        : []),
    ],
  });
  const [first, second] = world.rows ?? ["general", "random"];
  const shift = world.shift ?? 0;
  return {
    ref_id: "@s:root",
    role: "window",
    name: "Slack",
    bounds: { x: 0, y: 0, width: 800, height: 600 },
    children: [
      { role: "statictext", value: world.clock ?? "9:41", bounds: { x: 700, y: 5, width: 60, height: 16 } },
      {
        ref_id: "@s:section",
        role: "treeitem",
        name: "Channels",
        available_actions: ["Click"],
        bounds: { x: 0, y: 40, width: 200, height: 400 },
        children: [row(first, 80 + shift, "@s:r1"), row(second, 120 + shift, "@s:r2")],
      },
      // A canvas that takes clicks, its OK button drawn off its middle (pressing the canvas would miss it), in a box of its very place, as apps nest them.
      { role: "group", name: "", bounds: { x: 200, y: 0, width: 600, height: 600 }, children: [{ role: "image", name: "", bounds: { x: 400, y: 400, width: 200, height: 100 }, children: [{ ref_id: "@s:canvas", role: "image", name: "", available_actions: ["Click"], bounds: { x: 400, y: 400, width: 200, height: 100 } }] }] },
      { ref_id: "@s:send", role: "button", name: "Send", available_actions: ["Click"], bounds: { x: 700, y: 550, width: 60, height: 30 } },
    ],
  };
}

type World = {
  opened: string | null;
  /** The sidebar's two rows, top first. */
  rows?: [string, string];
  /** The clock in the window's corner. */
  clock?: string;
  /** What is drawn on the window apart from its parts' words (a canvas's drawing), in the window's points, each a shade. */
  ink?: { x: number; y: number; width: number; height: number; shade: number }[];
  /** The app's capture gives no picture. */
  noCapture?: boolean;
  /** The list scrolled by this many points. */
  shift?: number;
  /** Each row holds the same small button, by itself or in a link of its own place. */
  buttons?: true | "in_link" | "past_row";
  /** How far the host's clock is ahead of the real one: a screen step allowed long after its act. */
  later?: number;
  presses: string[];
  posted: PhysicalPoint[];
  hits: PhysicalPoint[];
  /** The window takes a posted click (Chromium's page), and shows nothing of it to accessibility. */
  postTakes?: boolean;
  /** The reader refuses its press (a tree row that offers no Invoke on Windows). */
  clickRefused?: boolean;
  /** Reads of the window, counted. */
  reads?: number;
  /** The reader saves a picture of the window: the arguments it was given. */
  readerShots?: string[][];
  /** The reader's picture is held until this lets it go, then fails, as one that ran out of time. */
  readerHeld?: Promise<void>;
  /** The app's capture of every window, counted. */
  takes?: number;
  /** Whether Ask with a hotkey is on. */
  on?: boolean;
  windows: AdWindow[];
  /** What the app says stands at a place, by the point. */
  at: (point: PhysicalPoint) => Hit;
};

/** Each harness's pictures folder, removed after its test. */
const made: string[] = [];
afterEach(() => {
  for (const dir of made.splice(0)) fs.rmSync(dir, { recursive: true, force: true });
});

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
  made.push(dir);
  const snapshot = (): AdSnapshot => ({ app: "Slack", snapshot_id: "s", complete: true, tree: tree(w) });
  // The picture as drawn, twice the window's size, as a Retina display draws it.
  const picture = (): Picture => drawn(w);
  const reader = {
    actFolder: (seq: number) => `/tmp/pointed-${seq}`,
    releaseActFolder: () => undefined,
    actFoldersHeld: () => 0,
    actListWindows: async () => w.windows,
    actSnapshot: async () => {
      w.reads = (w.reads ?? 0) + 1;
      return snapshot();
    },
    actClick: async (ref: string) => {
      if (w.clickRefused) throw new AgentDesktopError("read", "ACTION_NOT_SUPPORTED");
      w.presses.push(ref);
      w.opened = ref;
      return {};
    },
    actValue: async () => null,
    actUnit: async (_home: string, _ms: number, job: (run: (args: readonly string[]) => Promise<unknown>) => Promise<unknown>) =>
      job(async (args) => {
        if (args[0] !== "screenshot" || !w.readerShots) throw new Error("no write here");
        w.readerShots.push([...args]);
        if (w.readerHeld) {
          await w.readerHeld;
          throw new AgentDesktopError("read", "timed_out");
        }
        return {};
      }),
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
    on: () => w.on !== false,
    platform,
    ownPid: 1,
    reader,
    stack: { read: async () => w.windows.map((one) => Number(one.id.slice(2))) },
    winFallback,
    displays: () => [{ x: 0, y: 0, width: 1440, height: 900 }],
    log: { event: () => undefined },
    // The small window lets a background press through; Hide's main window does not.
    seeThrough: (window) => window.id === OWN.id,
    sleep: async () => undefined,
    now: () => Date.now() + (w.later ?? 0),
    shots: {
      store,
      fromFile: () => (w.readerShots ? picture() : null),
      take: async () => {
        w.takes = (w.takes ?? 0) + 1;
        return w.noCapture ? null : picture();
      },
    },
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

/** A shade for a part's words: what the picture shows of them. */
const shadeOf = (words: string): number => [...words].reduce((sum, char) => (sum * 31 + char.codePointAt(0)!) % 251, 7) + 1;

/** The window as a picture twice its size shows it: each part that says words filled with their shade, inner parts over outer ones, then the drawing (`ink`). */
function drawn(w: World): Picture {
  const width = 1600, height = 1200;
  const bitmap = Buffer.alloc(width * height * 4);
  const fill = (r: { x: number; y: number; width: number; height: number }, shade: number) => {
    for (let y = r.y * 2; y < Math.min(height, (r.y + r.height) * 2); y += 1) bitmap.fill(shade, (y * width + r.x * 2) * 4, (y * width + Math.min(width, (r.x + r.width) * 2)) * 4);
  };
  const paint = (node: AdNode) => {
    const words = `${node.name ?? ""}${node.value ?? ""}`;
    // A part and the words in it are drawn in shades of their own, as text stands out from its row.
    if (node.bounds && words) fill(node.bounds, shadeOf(`${node.role} ${words}`));
    (node.children ?? []).forEach(paint);
  };
  paint(tree(w));
  for (const ink of w.ink ?? []) fill(ink, ink.shade);
  return { jpeg: Buffer.from([0xff, 0xd8, 0xff, 0xd9]), width, height, area: { x: 0, y: 0, width: 800, height: 600 }, bitmap };
}

const holdsPoint = (r: { x: number; y: number; width: number; height: number }, point: PhysicalPoint) => point.x >= r.x && point.y >= r.y && point.x < r.x + r.width && point.y < r.y + r.height;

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

/** How a store test's pictures were taken. */
const KEPT = "app";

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
    expect(await h.act({ kind: "click", xy: { x: 1600, y: 10 }, shot: second.id })).toMatchObject({ status: "refused", code: "invalid_request" });
    expect(await h.act({ kind: "click", xy: { x: -1, y: 10 }, shot: second.id })).toMatchObject({ status: "refused", code: "invalid_request" });
    // A later turn: the earlier turn's picture is no longer good, and its file goes.
    expect(await h.act({ kind: "click", xy: { x: 200, y: 190 }, shot: second.id }, 2)).toMatchObject({ status: "refused", code: "stale_ref" });
    expect(fs.existsSync(second.path)).toBe(false);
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

  it("starts no capture of every window once Ask with a hotkey was turned off while the reader took its picture", async () => {
    let free!: () => void;
    const h = harness("darwin", { readerShots: [], readerHeld: new Promise((resolve) => (free = resolve)) });
    const taking = h.act({ kind: "screenshot" });
    await new Promise((resolve) => setTimeout(resolve, 0));
    h.host.off();
    free();
    expect(await taking).toMatchObject({ status: "refused", code: "host_unavailable" });
    expect(h.world.takes ?? 0).toBe(0);
    expect(fs.existsSync(h.dir) ? fs.readdirSync(h.dir) : []).toEqual([]);
  });

  it("lets a conversation's pictures go when it is deleted", async () => {
    const h = harness();
    const shot = await h.shoot();
    h.host.ended("thread:1");
    expect(fs.existsSync(shot.path)).toBe(false);
    expect(await h.act({ kind: "click", xy: { x: 200, y: 184 }, shot: shot.id })).toMatchObject({ status: "refused", code: "stale_ref" });
  });

  it("takes the reader's picture of the one window, and goes on at once from a press the reader refused", async () => {
    const h = harness("win32", { readerShots: [], clickRefused: true });
    const shot = await h.shoot();
    expect(h.world.readerShots).toEqual([["screenshot", "--window-id", "w-100", expect.stringMatching(/window\.png$/)]]);
    h.world.reads = 0;
    await h.act({ kind: "click", xy: { x: 200, y: 184 }, shot: shot.id });
    // The read before, one after the refused press, then the posted click's: no wait for an effect of a press not made.
    expect(h.world.posted).toHaveLength(1);
    expect(h.world.reads).toBeLessThanOrEqual(3);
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

  it("refuses a place another window stands over, Hide's own main window included, but not one under Hide's small window", async () => {
    const covered = harness("darwin", { windows: [COVER, SLACK] });
    const shot = await covered.shoot();
    expect(await covered.act({ kind: "click", xy: { x: 200, y: 184 }, shot: shot.id })).toMatchObject({ status: "refused", code: "element_not_found" });
    expect(covered.world.hits).toEqual([]);
    const own = harness("darwin", { windows: [OWN, SLACK] });
    const mine = await own.shoot();
    await own.act({ kind: "click", xy: { x: 200, y: 184 }, shot: mine.id });
    expect(own.world.presses).toEqual(["@s:r1"]);
    const main = harness("darwin", { windows: [{ ...OWN, id: "w-401" }, SLACK] });
    const under = await main.shoot();
    expect(await main.act({ kind: "click", xy: { x: 200, y: 184 }, shot: under.id })).toMatchObject({ status: "refused", code: "element_not_found" });
    expect(main.world.presses).toEqual([]);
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

describe("what stands at the place, and whether it is the picture's window still", () => {
  it("tells what it pressed, the very part it found at the place, whatever the words say it is for", async () => {
    const h = harness();
    const shot = await h.shoot();
    // The second row's name in the picture; the words, which only say what the press is for, name the first.
    const result = await h.act({ kind: "click", xy: { x: 200, y: 264 }, shot: shot.id, why: "open general" });
    expect(result).toMatchObject({ status: "ok", found: { role: "treeitem", name: "random" } });
    expect(h.world.presses).toEqual(["@s:r2"]);
  });

  it("holds every later look at the window to the picture: one that changed size after the first look is refused", async () => {
    const h = harness();
    const shot = await h.shoot();
    let looks = 0;
    // The first list of windows is as the picture was; every one after it says the window is narrower.
    h.world.windows = new Proxy([SLACK], { get: (target, key) => (key === "find" || key === "filter" || key === "map" || key === Symbol.iterator || key === "length" || typeof key === "string" && /^\d+$/.test(key) ? (looks++ < 1 ? Reflect.get(target, key) : Reflect.get([{ ...SLACK, bounds: { x: 0, y: 0, width: 700, height: 600 } }], key)) : Reflect.get(target, key)) }) as AdWindow[];
    expect(await h.act({ kind: "click", xy: { x: 200, y: 184 }, shot: shot.id })).toMatchObject({ status: "refused", code: "stale_ref" });
    expect(h.world.presses).toEqual([]);
  });

  it("takes the picture's own window when no window is named and none was asked over", async () => {
    const h = harness();
    const result = await h.host.handle({ conversationId: "pane:h1:p1", action: { kind: "screenshot" }, target: { app: "Slack" } });
    if (result.status !== "screenshot") throw new Error(JSON.stringify(result));
    await h.host.handle({ conversationId: "pane:h1:p1", action: { kind: "click", xy: { x: 200, y: 184 }, shot: result.id } });
    expect(h.world.presses).toEqual(["@s:r1"]);
  });
});

describe("what stood at the place in the picture, held to right before the press", () => {
  it("presses the row the picture showed there though the clock and another row changed, by one new picture", async () => {
    const h = harness();
    const shot = await h.shoot();
    const takes = h.world.takes!;
    h.world.clock = "9:42";
    h.world.rows = ["general", "random 3"];
    const result = await h.act({ kind: "click", xy: { x: 200, y: 184 }, shot: shot.id });
    expect(result).toMatchObject({ status: "ok", found: { role: "treeitem", name: "general" } });
    expect(h.world.presses).toEqual(["@s:r1"]);
    expect(h.world.takes).toBe(takes + 1);
  });

  it("presses nothing when another row came to stand where the picture showed the one pointed at", async () => {
    const h = harness();
    const shot = await h.shoot();
    // A new message moves the second conversation to the top: the place now shows it.
    h.world.rows = ["random", "general"];
    const result = await h.act({ kind: "click", xy: { x: 200, y: 184 }, shot: shot.id });
    expect(result).toMatchObject({ status: "refused", code: "changed_since_picture", found: { name: "random" } });
    expect(result.status === "refused" && result.nextAction).toContain("hide app screenshot");
    expect(result.status === "refused" && result.nextAction).toContain("changes again right after a new picture");
    expect(h.world.presses).toEqual([]);
  });

  it("holds a row's button to its row: the same button of another row there is another press", async () => {
    for (const buttons of [true, "in_link"] as const) {
      const h = harness("darwin", { buttons });
      const shot = await h.shoot();
      h.world.rows = ["random", "general"];
      // The first row's button, at (170, 94): the second row's button stands there now, alike in every pixel of its own.
      expect(await h.act({ kind: "click", xy: { x: 340, y: 188 }, shot: shot.id })).toMatchObject({ status: "refused", code: "changed_since_picture", found: { role: "button" } });
      expect(h.world.presses).toEqual([]);
      const same = harness("darwin", { buttons });
      const again = await same.shoot();
      await same.act({ kind: "click", xy: { x: 340, y: 188 }, shot: again.id });
      expect(same.world.presses).toEqual(["@s:r1:star"]);
    }
  });

  it("stops at a change inside the row itself, its unread count included: a named limit, the agent takes a new picture", async () => {
    const h = harness();
    const shot = await h.shoot();
    h.world.rows = ["general 3", "random"];
    expect(await h.act({ kind: "click", xy: { x: 200, y: 184 }, shot: shot.id })).toMatchObject({ status: "refused", code: "changed_since_picture" });
    expect(h.world.presses).toEqual([]);
  });

  it("presses nothing once the list scrolled by a point, or showed another row only while the picture was taken", async () => {
    const scrolled = harness();
    const shot = await scrolled.shoot();
    scrolled.world.shift = 1;
    expect(await scrolled.act({ kind: "click", xy: { x: 200, y: 184 }, shot: shot.id })).toMatchObject({ status: "refused", code: "changed_since_picture" });
    // The list shows the other row first while the picture is taken, and is back as it was before and after.
    const flicked = harness();
    flicked.world.rows = ["random", "general"];
    const picture = await flicked.shoot();
    flicked.world.rows = ["general", "random"];
    expect(await flicked.act({ kind: "click", xy: { x: 200, y: 184 }, shot: picture.id })).toMatchObject({ status: "refused", code: "changed_since_picture" });
    expect([...scrolled.world.presses, ...flicked.world.presses]).toEqual([]);
  });

  it("holds a drawn button by the pixels around the place: a change there stops the press, one elsewhere on the canvas does not", async () => {
    for (const platform of ["darwin", "win32"] as const) {
      const h = harness(platform);
      const shot = await h.shoot();
      // Drawn far from the place pointed at, on the same canvas.
      h.world.ink = [{ x: 410, y: 405, width: 20, height: 10, shade: 9 }];
      const elsewhere = await h.act({ kind: "click", xy: { x: 1000, y: 900 }, shot: shot.id });
      expect(platform === "darwin" ? elsewhere.status : h.world.posted).toEqual(platform === "darwin" ? "needs_physical" : [{ x: 500, y: 450, unit: "pixel" }]);
      // The screen step the real mouse makes is held to the same part of the same picture.
      if (elsewhere.status === "needs_physical") expect(elsewhere.physical).toMatchObject({ pointed: true, target: { held: { shot: shot.id, areas: [{ x: 478, y: 428, width: 44, height: 44 }] } } });
      const changed = harness(platform);
      const before = await changed.shoot();
      // The button at the place redrawn as another.
      changed.world.ink = [{ x: 495, y: 445, width: 10, height: 10, shade: 9 }];
      expect(await changed.act({ kind: "click", xy: { x: 1000, y: 900 }, shot: before.id })).toMatchObject({ status: "refused", code: "changed_since_picture" });
      expect(changed.world.posted).toEqual([]);
      expect(changed.world.presses).toEqual([]);
    }
  });

  it("tells the screen step whether its place still shows what the picture did, though the operator allowed it long after", async () => {
    const h = harness("win32", { readerShots: [] });
    const shot = await h.shoot();
    const held = { shot: shot.id, areas: [{ x: 478, y: 428, width: 44, height: 44 }] };
    // The act that asked is long over: the step takes a new picture the same way, in its own time.
    h.world.later = 15_000;
    // An earlier read that took long is no measure of this one picture.
    h.host["readMs"] = 5_000;
    const taken = h.world.readerShots!.length;
    expect(await h.host.exclusive(() => h.host.pictured(held))).toBe(true);
    expect(h.world.readerShots!.length).toBe(taken + 1);
    h.world.ink = [{ x: 495, y: 445, width: 10, height: 10, shade: 9 }];
    expect(await h.host.exclusive(() => h.host.pictured(held))).toBe(false);
    expect(await h.host.exclusive(() => h.host.pictured({ ...held, shot: "shot-gone" }))).toBe(false);
  });

  it("holds a button that reaches past its row to its own pixels too", async () => {
    const h = harness("darwin", { buttons: "past_row" });
    // The app says the button stands at (194, 94), past its row's right edge at 190.
    h.world.at = (point) => {
      const root = tree(h.world);
      const section = root.children![1]!;
      const row = section.children![0]!;
      const star = row.children![1]!;
      return holdsPoint(star.bounds!, point) ? { parts: [star, row, section, root].map((part) => ({ role: part.role, bounds: part.bounds! })), window: root.bounds! } : standing(root, point);
    };
    const shot = await h.shoot();
    // Only the part of the button past the row is drawn anew.
    h.world.ink = [{ x: 192, y: 88, width: 4, height: 6, shade: 9 }];
    expect(await h.act({ kind: "click", xy: { x: 388, y: 188 }, shot: shot.id })).toMatchObject({ status: "refused", code: "changed_since_picture", found: { role: "button" } });
    expect(h.world.presses).toEqual([]);
  });

  it("presses nothing when no new picture came to compare the place with", async () => {
    const h = harness();
    const shot = await h.shoot();
    h.world.noCapture = true;
    expect(await h.act({ kind: "click", xy: { x: 200, y: 184 }, shot: shot.id })).toMatchObject({ status: "refused", code: "read_failed" });
    expect(h.world.presses).toEqual([]);
  });
});

describe("where a place in a picture is on the screen", () => {
  it("counts what a press is for in characters, as hided does: an emoji is one", () => {
    const why = (text: string) => parseActRequest({ conversationId: "thread:1", action: { kind: "click", xy: { x: 1, y: 1 }, shot: "s", why: text } });
    expect(why(`${"가".repeat(ACT_MAX_WHY_CHARS - 1)}😀`)).not.toBeNull();
    expect(why(`${"가".repeat(ACT_MAX_WHY_CHARS)}😀`)).toBeNull();
  });

  it("puts a pixel on a boundary in the part it shows, at 150% and on a Retina display", () => {
    // Two buttons meeting at x = 100: pixel 99 shows the left one.
    expect(pointOnScreen({ width: 1050, height: 10, area: { x: 0, y: 0, width: 1050, height: 10 } }, { x: 99, y: 1 }, "pixel")!.x).toBe(99);
    expect(pointOnScreen({ width: 1050, height: 10, area: { x: 0, y: 0, width: 1050, height: 10 } }, { x: 100, y: 1 }, "pixel")!.x).toBe(100);
    expect(pointOnScreen({ width: 1400, height: 10, area: { x: 0, y: 0, width: 700, height: 5 } }, { x: 199, y: 1 }, "point")!.x).toBe(99);
    expect(pointOnScreen({ width: 1400, height: 10, area: { x: 0, y: 0, width: 700, height: 5 } }, { x: 200, y: 1 }, "point")!.x).toBe(100);
  });

  it("does not guess which of two parts side by side at the place is drawn over the other", () => {
    const a: AdNode = { ref_id: "@x:a", role: "button", name: "A", available_actions: ["Click"], bounds: { x: 90, y: 80, width: 40, height: 40 } };
    const b: AdNode = { ref_id: "@x:b", role: "button", name: "B", available_actions: ["Click"], bounds: { x: 85, y: 75, width: 60, height: 60 } };
    const page: AdNode = { role: "document", bounds: { x: 0, y: 0, width: 800, height: 600 }, children: [a, b] };
    const root: AdNode = { role: "window", bounds: { x: 0, y: 0, width: 800, height: 600 }, children: [page] };
    expect(aimAt(root, [{ role: "document", bounds: page.bounds! }], { x: 100, y: 92, unit: "pixel" })).toBe("ambiguous");
  });

  it("lets a picture go at its age, so a conversation that ends with no next turn leaves none", () => {
    const clock = { now: 1_000 };
    const store = new Shots(fs.mkdtempSync(path.join(os.tmpdir(), "ask-shots-")), () => clock.now);
    const picture = { jpeg: Buffer.from([1]), width: 1, height: 1, area: { x: 0, y: 0, width: 1, height: 1 }, bitmap: Buffer.alloc(4) };
    const shot = store.keep(picture, "thread:1", 1, { id: "w-1", pid: 1, bounds: picture.area }, KEPT);
    clock.now += SHOT_LIFE_MS;
    expect(store.find(shot.id, "thread:1")).toBeUndefined();
    expect(fs.existsSync(shot.path)).toBe(false);
    store.clear();
  });

  it("keeps counting the files a clear could not remove", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ask-shots-"));
    const store = new Shots(dir);
    const picture = { jpeg: Buffer.from([1]), width: 1, height: 1, area: { x: 0, y: 0, width: 1, height: 1 }, bitmap: Buffer.alloc(4) };
    const first = store.keep(picture, "thread:1", 1, { id: "w-1", pid: 1, bounds: picture.area }, KEPT);
    const rm = fs.rmSync;
    let failing = true;
    (fs as { rmSync: typeof fs.rmSync }).rmSync = ((file: fs.PathLike, options?: fs.RmOptions) => {
      if (failing && (file === dir || file === first.path)) throw Object.assign(new Error("busy"), { code: "EBUSY" });
      return rm(file, options);
    }) as typeof fs.rmSync;
    try {
      store.clear();
      for (let n = 0; n < MAX_SHOTS + 2; n += 1) store.keep(picture, `thread:${n + 2}`, 1, { id: "w-1", pid: 1, bounds: picture.area }, KEPT);
      expect(fs.readdirSync(dir).length).toBeLessThanOrEqual(MAX_SHOTS);
      failing = false;
      store.keep(picture, "thread:99", 1, { id: "w-1", pid: 1, bounds: picture.area }, KEPT);
      expect(fs.existsSync(first.path)).toBe(false);
    } finally {
      (fs as { rmSync: typeof fs.rmSync }).rmSync = rm;
      store.clear();
    }
  });

  it("keeps counting a file it could not remove, and keeps no more than MAX_SHOTS", () => {
    const store = new Shots(fs.mkdtempSync(path.join(os.tmpdir(), "ask-shots-")));
    const picture = { jpeg: Buffer.from([1]), width: 1, height: 1, area: { x: 0, y: 0, width: 1, height: 1 }, bitmap: Buffer.alloc(4) };
    const first = store.keep(picture, "thread:1", 1, { id: "w-1", pid: 1, bounds: picture.area }, KEPT);
    const rm = fs.rmSync;
    (fs as { rmSync: typeof fs.rmSync }).rmSync = ((file: fs.PathLike, options?: fs.RmOptions) => {
      if (file === first.path) throw Object.assign(new Error("busy"), { code: "EBUSY" });
      return rm(file, options);
    }) as typeof fs.rmSync;
    try {
      store.keep(picture, "thread:1", 1, { id: "w-1", pid: 1, bounds: picture.area }, KEPT);
      for (let n = 0; n < MAX_SHOTS + 2; n += 1) store.keep(picture, `thread:${n + 2}`, 1, { id: "w-1", pid: 1, bounds: picture.area }, KEPT);
      const dir = path.dirname(first.path);
      expect(fs.readdirSync(dir).length).toBeLessThanOrEqual(MAX_SHOTS);
    } finally {
      (fs as { rmSync: typeof fs.rmSync }).rmSync = rm;
      store.clear();
    }
  });

  it("maps a picture's pixels to the part of the screen it shows, inside it", () => {
    const shot = { width: 1600, height: 1200, area: { x: 100, y: 50, width: 800, height: 600 } };
    expect(pointOnScreen(shot, { x: 0, y: 0 }, "point")).toEqual({ x: 100, y: 50, unit: "point" });
    expect(pointOnScreen(shot, { x: 200, y: 184 }, "point")).toEqual({ x: 200, y: 142, unit: "point" });
    expect(pointOnScreen(shot, { x: 1599.9, y: 1199 }, "point")).toEqual({ x: 899, y: 649, unit: "point" });
    expect(pointOnScreen(shot, { x: 1600, y: 0 }, "point")).toBeNull();
  });

  it("keeps the packed pixels of its pictures within its byte cap, the oldest dropped first", () => {
    const noisy = () => ({ jpeg: Buffer.from([1]), width: 64, height: 64, area: { x: 0, y: 0, width: 64, height: 64 }, bitmap: crypto.randomBytes(64 * 64 * 4) });
    // About two noisy pictures fit.
    const store = new Shots(fs.mkdtempSync(path.join(os.tmpdir(), "ask-shots-")), Date.now, 2.5 * 64 * 64 * 4);
    const kept = [0, 1, 2].map((n) => store.keep(noisy(), `thread:${n}`, 1, { id: "w-1", pid: 1, bounds: { x: 0, y: 0, width: 64, height: 64 } }, KEPT));
    expect(store.find(kept[0]!.id, "thread:0")).toBeUndefined();
    expect(fs.existsSync(kept[0]!.path)).toBe(false);
    expect(store.find(kept[2]!.id, "thread:2")).toBeDefined();
    store.clear();
  });

  it("keeps at most MAX_SHOTS pictures, the oldest dropped with its file", () => {
    const store = new Shots(fs.mkdtempSync(path.join(os.tmpdir(), "ask-shots-")));
    const picture = { jpeg: Buffer.from([1]), width: 1, height: 1, area: { x: 0, y: 0, width: 1, height: 1 }, bitmap: Buffer.alloc(4) };
    const kept = Array.from({ length: MAX_SHOTS + 1 }, (_, n) => store.keep(picture, `thread:${n}`, 1, { id: "w-1", pid: 1, bounds: picture.area }, KEPT));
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

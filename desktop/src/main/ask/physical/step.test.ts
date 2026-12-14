import { describe, expect, it } from "vitest";
import type { AdNode, AdSnapshot, AdWindow } from "../agentDesktop";
import { valueMark, type PhysicalAction, type PhysicalPoint } from "../act/contract";
import { chunks, findTarget, landed, REFOCUS_LIMIT, runScreenStep, stepRefusal, TARGET_DRIFT, TYPE_CHUNK, type HeadedTool } from "./step";

// A desktop the step drives: the windows and which is in front, the pointer, the Message field and what it holds.
type World = {
  windows: AdWindow[];
  front: string;
  cursor: PhysicalPoint;
  log: string[];
  /** What the Message field holds. */
  value: string;
  /** Whether the Message field holds the keyboard. */
  fieldFocused: boolean;
  /** Another window takes the front after this many of the step's window reads (the operator's own click). */
  stealAfterReads: number | null;
  /** The keyboard leaves the field after this many characters were typed (the operator clicked elsewhere in it). */
  blurAfter: number | null;
  /** A window the step's focus never brings forward. */
  stuck: boolean;
  /** A stop pressed while this command runs. */
  stopOn: string | null;
  /** The target's controls are gone from the window (new content since the step was asked). */
  gone: boolean;
  /** A second "Search" stands right beside the first. */
  twin: boolean;
  /** The field drops every other part typed into it (an app eating keys). */
  drops: boolean;
  /** The pointer does not go back where it is moved. */
  pointerStuck: boolean;
  /** A command cut off while it runs (멈추기 ends the headed child): it throws after it may have acted. */
  cutOn: string | null;
  /** The operator types into the field after this many of the step's characters landed. */
  operatorTypesAfter: number | null;
  /** The page a browser window shows now. */
  address: string | null;
  /** The field's value cannot be read. */
  unreadable: boolean;
  /** A rich editor: no value, its text in a child (`readFieldText`). */
  rich: boolean;
  /** Where the read says the keyboard is once the field holds it: the field, or the page around it (Windows). */
  focusOn: "field" | "page";
  /** The erase key does nothing. */
  eraseIgnored: boolean;
  /** Typing goes elsewhere once the field holds this many characters (the operator clicked another field of the page). */
  stealAfter: number | null;
  /** Characters typed that went elsewhere. */
  leaked: number;
  /** A second field right under the first, holding the keyboard after the click. */
  neighbour: boolean;
};

const TARGET: AdWindow = { id: "w-kakao", title: "Friends", app_name: "KakaoTalk", pid: 11, bounds: { x: 100, y: 100, width: 400, height: 640 }, is_focused: false };
const OTHER: AdWindow = { id: "w-hide", title: "Hide", app_name: "Hide", pid: 12, bounds: { x: 600, y: 0, width: 800, height: 900 }, is_focused: true };

function world(overrides: Partial<World> = {}): World {
  return { windows: [TARGET, OTHER], front: OTHER.id, cursor: { x: 5, y: 6, unit: "point" }, log: [], value: "", fieldFocused: false, stealAfterReads: null, blurAfter: null, stuck: false, stopOn: null, gone: false, twin: false, drops: false, pointerStuck: false, cutOn: null, operatorTypesAfter: null, address: null, unreadable: false, rich: false, focusOn: "field", eraseIgnored: false, stealAfter: null, leaked: 0, neighbour: false, ...overrides };
}

/** The target window's tree where the window stands now: the Search button and the Message field move with it. */
function tree(w: World): AdNode {
  const at = w.windows.find((window) => window.id === TARGET.id)?.bounds ?? TARGET.bounds!;
  const dx = at.x - TARGET.bounds!.x, dy = at.y - TARGET.bounds!.y;
  const nodes: AdNode[] = [
    { role: "button", name: "Search", ref_id: "@s1:e2", bounds: { x: 455 + dx, y: 115 + dy, width: 30, height: 30 } },
    ...(w.twin ? [{ role: "button", name: "Search", ref_id: "@s1:e3", bounds: { x: 488 + dx, y: 115 + dy, width: 30, height: 30 } }] : []),
    ...(w.address ? [{ role: "webarea", value: w.address }] : []),
    {
      role: "textfield",
      name: "Message",
      ref_id: "@s1:e4",
      ...(w.unreadable || w.rich ? {} : { value: w.value }),
      ...(w.rich && w.value ? { children: [{ role: "statictext", name: w.value }] } : {}),
      states: w.fieldFocused && w.focusOn === "field" && !w.neighbour ? ["focused"] : [],
      bounds: { x: 120 + dx, y: 700 + dy, width: 300, height: 24 },
    },
    ...(w.neighbour ? [{ role: "textfield", name: "Second", ref_id: "@s1:e5", states: w.fieldFocused ? ["focused"] : [], bounds: { x: 120 + dx, y: 712 + dy, width: 300, height: 24 } }] : []),
  ];
  const page: AdNode = { role: "group", ref_id: "@s1:e1", states: w.fieldFocused && w.focusOn === "page" ? ["focused"] : [], bounds: { x: 100 + dx, y: 100 + dy, width: 400, height: 640 }, children: w.gone ? [] : nodes };
  return { role: "window", children: [page] };
}

function tool(w: World, stop: { stopped: boolean; restoring: boolean }): HeadedTool {
  let reads = 0;
  let parts = 0;
  let selected = false;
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
      if (point.y > 650) w.fieldFocused = true;
    },
    async wheel(point, dx, dy) {
      step(`wheel ${point.x},${point.y} ${dx} ${dy}`);
    },
    async type(ref, text) {
      step(`type ${ref} ${[...text].length}`);
      if (w.front !== TARGET.id || !w.fieldFocused) throw new Error("typed into the wrong place");
      parts += 1;
      // Typing replaces a selection, as a real field does.
      if (selected) {
        w.value = "";
        selected = false;
      }
      if (w.stealAfter !== null && [...w.value].length >= w.stealAfter) w.leaked += [...text].length;
      else if (!(w.drops && parts % 2 === 0)) w.value += text;
      if (w.operatorTypesAfter !== null && [...w.value].length >= w.operatorTypesAfter) {
        w.value += "!";
        w.operatorTypesAfter = null;
      }
      if (w.blurAfter !== null && [...w.value].length >= w.blurAfter) {
        w.fieldFocused = false;
        w.blurAfter = null;
      }
    },
    async press(key, id) {
      step(`press ${key} ${id}`);
      if (key === "cmd+a") selected = true;
      if (key === "backspace" && selected && !w.eraseIgnored) {
        w.value = "";
        selected = false;
      }
    },
    async moveCursor(point) {
      step(`move ${point.x},${point.y}${stop.restoring ? " restoring" : ""}`);
      if (!w.pointerStuck) w.cursor = point;
    },
  };
}

const click: PhysicalAction = { kind: "click", app: "KakaoTalk", windowId: TARGET.id, windowTitle: "Friends", ref: "@r1:2", label: "Search", point: { x: 470, y: 130, unit: "point" } };
const message = (kind: "fill" | "type", text: string, value = ""): PhysicalAction => ({ kind, app: "KakaoTalk", windowId: TARGET.id, windowTitle: "Friends", ref: "@r1:4", label: "Message", point: { x: 200, y: 710, unit: "point" }, text, valueMark: valueMark(value) });

async function run(action: PhysicalAction, w: World, stop = { stopped: false, restoring: false }) {
  return runScreenStep(action, tool(w, stop), { cursor: () => w.cursor, selectAll: "cmd+a", erase: "backspace", stop });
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

  it("types a fill in parts into the field it checked, after selecting what was there, and counts what it read back", async () => {
    const w = world({ value: "old" });
    const text = "가".repeat(TYPE_CHUNK + 5);
    const outcome = await run(message("fill", text, "old"), w);
    expect(outcome).toMatchObject({ outcome: "done", typed: TYPE_CHUNK + 5, restored: true });
    expect(w.value).toBe(text);
    expect(w.log.filter((line) => line.startsWith("press"))).toEqual([`press cmd+a ${TARGET.id}`]);
  });

  it("empties a field for an empty fill and reads that it is empty", async () => {
    const w = world({ value: "old" });
    const outcome = await run(message("fill", "", "old"), w);
    expect(outcome).toMatchObject({ outcome: "done", typed: 0 });
    expect(w.log.filter((line) => line.startsWith("press"))).toEqual([`press cmd+a ${TARGET.id}`, `press backspace ${TARGET.id}`]);
    expect(w.value).toBe("");
  });

  it("goes on when the operator's own click takes the front: it brings the target back and types the rest", async () => {
    const w = world({ stealAfterReads: 3 });
    const text = "a".repeat(TYPE_CHUNK * 2);
    const outcome = await run(message("type", text), w);
    expect(outcome).toMatchObject({ outcome: "done", typed: TYPE_CHUNK * 2, refocused: 1 });
    expect(w.value).toBe(text);
  });

  it("clicks the field again before typing on when the keyboard left it", async () => {
    const w = world({ blurAfter: TYPE_CHUNK });
    const text = "b".repeat(TYPE_CHUNK * 2);
    const outcome = await run(message("type", text), w);
    expect(outcome).toMatchObject({ outcome: "done", typed: TYPE_CHUNK * 2 });
    expect(w.log.filter((line) => line.startsWith("click"))).toHaveLength(2);
  });

  it("says what it could not read back rather than claiming it typed", async () => {
    const w = world({ drops: true });
    const outcome = await run(message("type", "c".repeat(TYPE_CHUNK * 2)), w);
    expect(outcome).toMatchObject({ outcome: "unconfirmed", typed: TYPE_CHUNK });
  });

  it("stops at once on 멈추기, reports what the field holds and still restores", async () => {
    const w = world({ stopOn: "type" });
    const outcome = await run(message("type", "b".repeat(TYPE_CHUNK * 3)), w);
    expect(outcome.outcome).toBe("stopped");
    expect(outcome.did).toBe(`stopped by the operator: ${TYPE_CHUNK} of ${TYPE_CHUNK * 3} characters read back in the field`);
    expect(w.log.filter((line) => line.startsWith("type"))).toHaveLength(1);
    expect(w.log.slice(-2)).toEqual([`focus ${OTHER.id}`, "move 5,6 restoring"]);
  });

  it("scrolls with the wheel and presses a key at the element holding the keyboard, without a click", async () => {
    const w = world({ fieldFocused: true });
    await run({ ...click, kind: "scroll", direction: "down", amount: 3 }, w);
    await run({ kind: "press", app: "KakaoTalk", windowId: TARGET.id, windowTitle: "Friends", ref: "@r1:4", label: "Message", key: "tab" }, w);
    expect(w.log).toContain("wheel 470,130 0 -3");
    expect(w.log).toContain(`press tab ${TARGET.id}`);
    expect(w.log.filter((line) => line.startsWith("click"))).toEqual([]);
  });

  // Review S9 (astra): a window-wide scroll has no element to find; it needs only its window.
  it("scrolls a whole window at its center where it stands now, without looking for an element", async () => {
    const w = world({ gone: true, windows: [{ ...TARGET, bounds: { ...TARGET.bounds!, x: 150 } }, OTHER] });
    const outcome = await run({ kind: "scroll", app: "KakaoTalk", windowId: TARGET.id, windowTitle: "Friends", label: "down scroll", point: { x: 300, y: 420, unit: "point" }, direction: "down", amount: 2, whole: true }, w);
    expect(outcome.outcome).toBe("unconfirmed");
    expect(w.log).toContain("wheel 350,420 0 -2");
    // A list's scroll that is no longer there is not taken for the whole window's.
    const list = world({ gone: true });
    expect(await run({ kind: "scroll", app: "KakaoTalk", windowId: TARGET.id, windowTitle: "Friends", label: "Search", point: { x: 470, y: 130, unit: "point" }, direction: "down", amount: 2 }, list)).toMatchObject({ code: "target_moved" });
    expect(list.log.filter((line) => line.startsWith("wheel"))).toEqual([]);
  });
});

describe("what a screen step never does", () => {
  // Review S1: Return would send a chat; the operator allowed writing, not sending.
  it("never types a line break with the real keyboard, nor sends, and nothing moves", async () => {
    for (const kind of ["fill", "type"] as const) {
      for (const text of ["line1\nline2", "line1\u2028line2"]) {
        const w = world();
        expect(stepRefusal(message(kind, text))).toBe("line_break");
        const outcome = await run(message(kind, text), w);
        expect(outcome).toMatchObject({ outcome: "failed", code: "line_break", typed: 0 });
        expect(w.log).toEqual([]);
      }
    }
    const send: PhysicalAction = { kind: "submit", method: "click", app: "KakaoTalk", windowId: TARGET.id, windowTitle: "Friends", label: "Send", point: { x: 470, y: 130, unit: "point" } };
    expect(stepRefusal(send)).toBe("send");
    const w = world();
    expect(await run(send, w)).toMatchObject({ outcome: "failed", code: "send" });
    expect(w.log).toEqual([]);
  });

  // Review S2: a draft changed while the operator was asked, or another field with the same name, takes nothing.
  it("types nothing into a field that no longer holds what it held when the step was asked", async () => {
    const w = world({ value: "changed draft" });
    const outcome = await run(message("type", "hi", "draft"), w);
    expect(outcome).toMatchObject({ outcome: "failed", code: "target_changed", typed: 0 });
    expect(w.log.filter((line) => line.startsWith("type") || line.startsWith("press"))).toEqual([]);
  });

  // Review S2: a browser window now on another page, or a field whose text cannot be read, takes nothing.
  it("acts on nothing in a browser window now on another page, and types no further into a field it cannot read back", async () => {
    const page = world({ address: "https://example.test/b" });
    expect(await run({ ...click, address: "https://example.test/a" }, page)).toMatchObject({ outcome: "failed", code: "target_changed" });
    expect(page.log.filter((line) => line.startsWith("click"))).toEqual([]);
    const unread = { ...message("type", "hi") } as Extract<PhysicalAction, { kind: "type" }>;
    delete unread.valueMark;
    expect(stepRefusal(unread)).toBe("value_unreadable");
    // agent-desktop leaves an empty field's value out, so a field that reads none is taken as empty until something
    // was typed; one that still reads none then cannot be read back, and the step stops after its first part.
    const blind = world({ unreadable: true });
    expect(await run(message("type", "a".repeat(TYPE_CHUNK * 2)), blind)).toMatchObject({ outcome: "failed", code: "value_unreadable" });
    expect(blind.log.filter((line) => line.startsWith("type"))).toHaveLength(1);
    const short = world({ unreadable: true });
    expect(await run(message("type", "hi"), short)).toMatchObject({ outcome: "unconfirmed", typed: 0 });
  });

  // Review S2, S3 (round 3): a rich editor's draft is its text, as the act reads it.
  it("takes a rich editor's text for its draft: a draft changed while asked takes nothing, an emptying it cannot read back is not done", async () => {
    const changed = world({ rich: true, value: "new draft" });
    expect(await run(message("type", "hi", "old draft"), changed)).toMatchObject({ outcome: "failed", code: "target_changed", check: "field_value" });
    expect(changed.log.filter((line) => line.startsWith("type") || line.startsWith("press"))).toEqual([]);
    const same = world({ rich: true, value: "draft" });
    expect(await run(message("type", "!", "draft"), same)).toMatchObject({ outcome: "done", typed: 1 });
    const ignored = world({ rich: true, value: "draft", eraseIgnored: true });
    expect(await run(message("fill", "", "draft"), ignored)).toMatchObject({ outcome: "unconfirmed" });
    const emptied = world({ unreadable: true, value: "" });
    expect(await run(message("fill", "", ""), emptied)).toMatchObject({ outcome: "unconfirmed" });
  });

  // Verify round 4: Windows' agent-desktop marks the page focused, not the edit; the typing goes to the field's own ref.
  it("types into the field it clicked when the read marks the page around it focused", async () => {
    const w = world({ focusOn: "page" });
    const outcome = await run(message("type", "a".repeat(TYPE_CHUNK + 3)), w);
    expect(outcome).toMatchObject({ outcome: "done", typed: TYPE_CHUNK + 3 });
    expect(w.log.filter((line) => line.startsWith("type")).every((line) => line.startsWith("type @s1:e4"))).toBe(true);
  });

  // Review S9 (round 3): a whole-window scroll still checks the page it was asked on.
  it("scrolls a whole window only on the page it was asked on", async () => {
    const w = world({ address: "https://example.test/b" });
    const outcome = await run({ kind: "scroll", app: "KakaoTalk", windowId: TARGET.id, windowTitle: "Friends", address: "https://example.test/a", label: "down scroll", point: { x: 300, y: 420, unit: "point" }, direction: "down", amount: 2, whole: true }, w);
    expect(outcome).toMatchObject({ outcome: "failed", code: "target_changed", check: "address" });
    expect(w.log.filter((line) => line.startsWith("wheel"))).toEqual([]);
  });

  // Verify round 4: where only the page reads focused, another field the operator clicked takes at most one part.
  it("stops once a part did not reach the field, when only the page reads focused", async () => {
    const w = world({ focusOn: "page", stealAfter: TYPE_CHUNK });
    const outcome = await run(message("type", "a".repeat(TYPE_CHUNK * 4)), w);
    expect(outcome).toMatchObject({ outcome: "failed", code: "target_changed", check: "field_progress", typed: TYPE_CHUNK });
    expect(w.leaked).toBeLessThanOrEqual(TYPE_CHUNK);
  });

  it("never takes another field for the target, however close", async () => {
    const w = world({ neighbour: true });
    const outcome = await run(message("type", "hi"), w);
    expect(outcome).toMatchObject({ outcome: "failed", code: "target_changed", check: "field_label" });
    expect(w.log.filter((line) => line.startsWith("type"))).toEqual([]);
  });

  it("types no further part once the field holds more than what was typed so far", async () => {
    const w = world({ operatorTypesAfter: TYPE_CHUNK });
    const outcome = await run(message("type", "a".repeat(TYPE_CHUNK * 3)), w);
    expect(outcome).toMatchObject({ outcome: "failed", code: "target_changed", typed: TYPE_CHUNK });
    expect(w.log.filter((line) => line.startsWith("type"))).toHaveLength(1);
  });

  // Review S3: a stop that cut a command off cannot say nothing happened.
  it("says a click cut off by 멈추기 may have gone", async () => {
    const w = world({ cutOn: "click" });
    const outcome = await run(click, w);
    expect(outcome.outcome).toBe("stopped");
    expect(outcome.did).toContain("may have been pressed");
  });

  // Review O2, S2: an answer given late must not press whatever came under the old point, nor act in another conversation.
  it("acts on nothing when the target is gone, stands twice, or its window now shows another conversation", async () => {
    for (const [overrides, code] of [
      [{ gone: true }, "target_moved"],
      [{ twin: true }, "target_ambiguous"],
      [{ windows: [{ ...TARGET, title: "Another chat" }, OTHER] }, "target_changed"],
    ] as const) {
      const w = world(overrides as Partial<World>);
      const outcome = await run(click, w);
      expect(outcome).toMatchObject({ outcome: "failed", code, restored: true });
      expect(w.log.filter((line) => line.startsWith("click"))).toEqual([]);
    }
  });

  it("types nothing, selects nothing, when the click put the keyboard elsewhere", async () => {
    const w = world();
    const outcome = await run({ ...message("fill", "hi"), label: "Search", point: { x: 470, y: 130, unit: "point" } }, w);
    expect(outcome).toMatchObject({ outcome: "failed", code: "target_changed" });
    expect(w.log.filter((line) => line.startsWith("press") || line.startsWith("type"))).toEqual([]);
  });

  it("presses no key when the keyboard is not in the element it was asked for", async () => {
    const w = world({ fieldFocused: false });
    const outcome = await run({ kind: "press", app: "KakaoTalk", windowId: TARGET.id, windowTitle: "Friends", ref: "@r1:4", label: "Message", key: "escape" }, w);
    expect(outcome).toMatchObject({ outcome: "failed", code: "target_changed" });
    expect(w.log.filter((line) => line.startsWith("press"))).toEqual([]);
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

it("finds the target's center where it stands now, alone within its drift", () => {
  expect(findTarget(tree(world()), "Search", { x: 480, y: 140, unit: "point" })).toEqual({ x: 470, y: 130, unit: "point" });
  expect(findTarget(tree(world()), "Search", { x: 470 + TARGET_DRIFT + 20, y: 130, unit: "point" })).toBeNull();
  expect(findTarget(tree(world({ twin: true })), "Search", { x: 480, y: 130, unit: "point" })).toBe("ambiguous");
});

it("counts what a field gained, and for a fill what of its text it holds", () => {
  expect(landed(message("type", "abc"), "x", "xab")).toBe(2);
  expect(landed(message("type", "abc"), "x", "y")).toBe(0);
  expect(landed(message("type", "abc"), "x", "xzz")).toBe(0);
  expect(landed(message("fill", "abcd"), "old", "abx")).toBe(2);
  expect(landed(message("fill", "abcd"), "old", null)).toBe(0);
});

it("cuts text into parts without splitting a character", () => {
  expect(chunks("😀".repeat(TYPE_CHUNK + 1)).map((part) => [...part].length)).toEqual([TYPE_CHUNK, 1]);
});

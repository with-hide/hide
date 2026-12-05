import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { DESK_ROOM_CLOSED } from "./deskRoom";
import { closeCovering, installKeyboard, pressBotTile } from "./keyboard";
import type { AgentRow, DeskSection, SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { workspaceKey } from "./viewLayout";

vi.mock("./host", () => ({ hostKind: () => "electron", keySystem: () => "mac", hostBridge: () => null, browserBridge: () => null }));
vi.mock("./viewFocus", () => ({
  installKeyboardOwner: () => () => {}, subscribeKeyboardOwner: () => () => {},
  keyboardOwner: () => ({ kind: "none" }), keyboardCommandOwner: () => ({ kind: "none" }),
  drawnViews: () => null, noteCommandDelivered: () => {},
}));

const listeners = new Map<string, Set<(event: KeyboardEvent) => void>>();
const pending = new Map<number, { callback: () => void; delay: number }>();
let now: number;
let sequence: number;
let remove: (() => void) | undefined;
const sentEvents: { kind: string; payload: unknown }[] = [];
const actions = createActions((event) => {
  sentEvents.push(event as { kind: string; payload: unknown });
  return true;
});

function emit(type: string, key: string, modifiers: { metaKey?: boolean; altKey?: boolean; ctrlKey?: boolean } = {}, target: unknown = null) {
  const event = { key, code: key === "Alt" ? "AltLeft" : key, metaKey: modifiers.metaKey ?? false, altKey: modifiers.altKey ?? false, ctrlKey: modifiers.ctrlKey ?? false, shiftKey: false, isComposing: false, keyCode: 0, target, preventDefault() {}, stopPropagation() {} } as unknown as KeyboardEvent;
  for (const listener of listeners.get(type) ?? []) listener(event);
}

/** An element of the screen, by the selectors it matches and the element it stands in. */
class Place {
  constructor(readonly matches: readonly string[] = [], readonly parent: Place | null = null) {}
  contains(other: Place | null): boolean {
    for (let at = other; at; at = at.parent) if (at === this) return true;
    return false;
  }
  closest(selectors: string): Place | null {
    const wanted = selectors.split(",").map((one) => one.trim());
    for (let at: Place | null = this; at; at = at.parent) if (at.matches.some((one) => wanted.includes(one))) return at;
    return null;
  }
}

function wake(at: number) {
  expect(pending.size).toBe(1);
  const [id, timer] = [...pending][0]!;
  pending.delete(id);
  now = at;
  timer.callback();
}

beforeEach(() => {
  now = 1000.3;
  sequence = 0;
  listeners.clear();
  pending.clear();
  vi.stubGlobal("performance", { now: () => now });
  vi.stubGlobal("setTimeout", (callback: () => void, delay: number) => {
    const id = ++sequence;
    pending.set(id, { callback, delay });
    return id;
  });
  vi.stubGlobal("clearTimeout", (id: number) => pending.delete(id));
  const events = {
    addEventListener: (type: string, listener: (event: KeyboardEvent) => void) => {
      const set = listeners.get(type) ?? new Set();
      set.add(listener);
      listeners.set(type, set);
    },
    removeEventListener: (type: string, listener: (event: KeyboardEvent) => void) => listeners.get(type)?.delete(listener),
  };
  vi.stubGlobal("window", events);
  // Escape reads whether a text field holding text has the keyboard, and which place on the screen holds it.
  vi.stubGlobal("Element", Place);
  vi.stubGlobal("HTMLInputElement", class extends Place {});
  vi.stubGlobal("HTMLTextAreaElement", class extends Place {});
  vi.stubGlobal("document", { ...events, visibilityState: "visible" });
  useShellStore.setState({ rest: null, desk: { settings: { enabled: true }, lane: {} } as unknown as DeskSection, agents: ["w1:p2", "w1:p3"].map((pane_id) => ({ pane_id })) as unknown as AgentRow[] });
  useUiStore.setState({ hint: null, cycle: null, overlay: "none", escapeLayers: [], escapeStops: [], workspaceDialog: null, pendingClose: null, pendingTrash: null, overviewOpen: false, screen: { kind: "desk" }, deskRoom: { ...DESK_ROOM_CLOSED, session: "w1:p2" } });
  remove = installKeyboard(actions);
});

afterEach(() => {
  remove?.();
  remove = undefined;
  vi.unstubAllGlobals();
});

// Operator decision 2026-12-04: in Hide Bot, Escape never closes or steps back. It is the press of the ■ standing where
// the keyboard is (`escapeStops`, mission-132 focus option 나), and nothing at rest; closing is `‹` and `✕`. The
// session beside the room covers nothing, so ⌥'s keycaps, the Overview and ⌘W act as they do with nothing beside it.
describe("Desk with a session open beside it", () => {
  const room = () => useUiStore.getState().deskRoom;
  const field = (inside: string | null) => Object.assign(new HTMLTextAreaElement(), { value: "words", closest: (selector: string) => (selector === inside ? {} : null) });
  const box = (parent: Place | null = null) => new Place(["[data-desk-composer]"], parent);
  // A text field in `composer` holding words, which the stubbed `HTMLTextAreaElement` (a `Place`) draws.
  const typing = (composer: Place) => Object.assign(new (HTMLTextAreaElement as unknown as typeof Place)([], composer), { value: "words" });
  // A ■ standing in `place`, as `useEscapeStop` holds one.
  const hold = (place: Place, stop: () => void) => useUiStore.getState().holdEscapeStop({ stop, place: () => place as unknown as Element });

  it.each([
    ["a session beside the room", { session: "w1:p2" }],
    ["a thread's replies", { thread: 4 }],
    ["a thread's session tab", { thread: 4, session: "w1:p2" }],
    ["a quick view", { session: "w1:p2", from: 4 }],
  ])("closes and steps back from nothing on Escape: %s", (_, open) => {
    useUiStore.setState({ deskRoom: { ...DESK_ROOM_CLOSED, ...open }, escapeStops: [] });
    const before = room();
    emit("keydown", "Escape");
    emit("keydown", "Escape", {}, field("[data-desk-composer]"));
    expect(room()).toBe(before);
  });

  it("presses the one ■ running, with the keyboard in no place and in its own box holding words, after an open layer", () => {
    const answered: string[] = [];
    const thread = new Place(["[data-escape-place]"]);
    const own = box(thread);
    hold(thread, () => answered.push("stop"));
    const pop = useUiStore.getState().pushEscape(() => {
      answered.push("layer");
      pop();
    });
    emit("keydown", "Escape");
    expect(answered).toEqual(["layer"]);
    emit("keydown", "Escape");
    emit("keydown", "Escape", {}, typing(own));
    expect(answered).toEqual(["layer", "stop", "stop"]);
    expect(room().session).toBe("w1:p2");
  });

  // Operator 2026-12-04: on Hide Bot's screen Escape never closes or steps back, the ⚙ bot settings at the room's right
  // included; `‹ 개요` and a save are their ways out.
  it("leaves the bot settings open on Escape, from a field holding words or from none", () => {
    sentEvents.length = 0;
    useShellStore.setState({ desk: { settings: { enabled: true }, lane: { glance_folded: true } } as unknown as DeskSection });
    useUiStore.setState({ deskRoom: { ...DESK_ROOM_CLOSED, settings: { kind: "edit", id: "hide" } } });
    const field = Object.assign(new HTMLInputElement(), { value: "크리에이터", closest: (selector: string) => (selector === "[data-bot-settings]" ? {} : null) });
    emit("keydown", "Escape", {}, field);
    emit("keydown", "Escape");
    expect(useUiStore.getState().deskRoom.settings).toEqual({ kind: "edit", id: "hide" });
    expect(sentEvents).toEqual([]);
  });

  // Mission-132: the operator pressed Escape in the bot's own box and the thread at the right stopped.
  it("presses only the ■ of the place the keyboard is in, and nothing in a box with no turn running", () => {
    const answered: string[] = [];
    const bot = box();
    const thread = new Place(["[data-escape-place]"]);
    const reply = box(thread);
    // A box in a place answers for the place (`useEscapeStop`).
    hold(thread, () => answered.push("thread"));
    emit("keydown", "Escape", {}, typing(bot));
    expect(answered).toEqual([]);
    // Anywhere in the thread's panel, its words or its tabs, is the thread's place.
    emit("keydown", "Escape", {}, new Place([], thread));
    emit("keydown", "Escape", {}, typing(reply));
    expect(answered).toEqual(["thread", "thread"]);
    // A place whose ■ is not running presses nothing, however many run elsewhere.
    const idle = new Place(["[data-escape-place]"]);
    emit("keydown", "Escape", {}, new Place([], idle));
    expect(answered).toEqual(["thread", "thread"]);
  });

  it("presses nothing with the keyboard in no place while two ■ run, and the one left once the other is gone", () => {
    const answered: string[] = [];
    hold(box(), () => answered.push("first"));
    const release = hold(new Place(["[data-escape-place]"]), () => answered.push("second"));
    emit("keydown", "Escape");
    expect(answered).toEqual([]);
    release();
    emit("keydown", "Escape");
    expect(answered).toEqual(["first"]);
  });

  it("leaves Escape to a terminal and to another text field", () => {
    const stop = vi.fn();
    hold(box(), stop);
    emit("keydown", "Escape", {}, field(".xterm"));
    emit("keydown", "Escape", {}, field(null));
    expect(stop).not.toHaveBeenCalled();
  });

  it("answers a close confirmation before ■", () => {
    const stop = vi.fn();
    hold(box(), stop);
    useUiStore.setState({ pendingClose: { kind: "pane" } as never });
    emit("keydown", "Escape");
    expect(useUiStore.getState().pendingClose).toBeNull();
    expect(stop).not.toHaveBeenCalled();
  });

  it("reveals ⌥'s keycaps, opens the Overview and leaves ⌘W to the pane while it is open", () => {
    emit("keydown", "Alt", { altKey: true });
    wake(1200);
    expect(useUiStore.getState().hint).not.toBeNull();
    emit("keyup", "Alt");
    // ⌘W: nothing covers the session, so the chord reaches the pane in front.
    expect(closeCovering(actions)).toBe(false);
    actions.toggleOverview();
    expect(useUiStore.getState().overviewOpen || useUiStore.getState().screen?.kind === "main").toBe(true);
  });
});

// Operator decision 2026-11-27 (mission-109, replacing 2026-11-25's close and reopen of the session): ⌘E in Desk's room
// opens and folds Desk's desk, as it opens and folds a work tab's right lane; the session beside Desk stays, and
// `‹ 한눈에` closes it.
describe("⌘E in Desk's room", () => {
  const room = () => useUiStore.getState().deskRoom;
  const layout = { root: { area: { id: "a2", active: "d1", displays: [{ id: "d1" }] } }, active_area: "a2", display_count: 1, limits: { areas: 6, depth: 3, displays: 32 } };
  const withTabs = (count: number) => useShellStore.setState({ rest: { desk_view: { device_id: "mac", path: "hide:desk", layout: { ...layout, display_count: count }, opened: 0 } } as unknown as SnapshotRest });

  it("opens Desk's desk with the keyboard in its area in front, folds it on the next ⌘E, and leaves the session beside Desk as it is", () => {
    withTabs(1);
    emit("keydown", "KeyE", { metaKey: true });
    expect([room().desk, room().session]).toEqual([true, "w1:p2"]);
    expect(useUiStore.getState().viewFocusRequest).toEqual({ workspace: workspaceKey({ device_id: "mac", path: "hide:desk" }), areaId: "a2" });
    emit("keydown", "KeyE", { metaKey: true });
    expect([room().desk, room().session]).toEqual([false, "w1:p2"]);
  });

  it("opens Desk's desk with no session beside Desk too, and nothing while the desk holds no tab", () => {
    useUiStore.setState({ deskRoom: DESK_ROOM_CLOSED, viewFocusRequest: null });
    withTabs(0);
    emit("keydown", "KeyE", { metaKey: true });
    expect([room().desk, useUiStore.getState().viewFocusRequest]).toEqual([false, null]);
    withTabs(2);
    emit("keydown", "KeyE", { metaKey: true });
    expect([room().desk, room().session]).toEqual([true, null]);
  });

  it("keeps the session beside Desk when the room is left and entered again, the desk folded", () => {
    withTabs(1);
    emit("keydown", "KeyE", { metaKey: true });
    useUiStore.setState({ screen: { kind: "main" } });
    useUiStore.setState({ screen: { kind: "desk" } });
    expect([room().session, room().desk]).toEqual(["w1:p2", false]);
  });
});

// Feedback 1 D2: a press on the sidebar's Desk row while Desk is in front
// leaves Desk as its head's `나가기 ✕` does, for the place used before it, or
// All projects when there is none. ⌃⇥ in Desk's room walks the recent places,
// Desk among them (issue 301), so its first chord lands on that same place.
describe("leaving Desk", () => {
  it("lands the recent-tab chord pressed in Desk's room on the place used before Desk, and does nothing with none", () => {
    emit("keydown", "Tab", { ctrlKey: true });
    emit("keyup", "Control");
    expect(useUiStore.getState().screen).toEqual({ kind: "desk" });

    const mission = { id: "m1", title: "payments refactor", device_id: "local", workspace_id: "w", project: "/w", checkout_path: "/w", status: "running", nodes: [] };
    useShellStore.setState({ rest: { navigator: { focused_device_id: "local", devices: [{ id: "local", label: "This Mac", kind: "local", state: "local" }], workspaces: [] }, missions: { items: [mission] }, ui_state: { recent_places: [{ kind: "desk", bot: "hide" }, { kind: "mission", mission_id: "m1" }] } } as unknown as SnapshotRest });
    emit("keydown", "Tab", { ctrlKey: true });
    expect(useUiStore.getState().cycle?.items.map((item) => item.key)).toEqual(["desk\u0000hide", "mission\u0000m1"]);
    emit("keyup", "Control");
    expect(useUiStore.getState().screen).toEqual({ kind: "missions" });
    expect(useUiStore.getState().missions.selected).toBe("m1");
  });

  it("opens a bot's room on its tile, moves to another bot's room on its tile, and leaves on the tile in front", () => {
    pressBotTile(actions, "hide");
    expect(useUiStore.getState().screen).toEqual({ kind: "main" });
    pressBotTile(actions, "hide");
    expect(useUiStore.getState().screen?.kind).toBe("desk");
    expect(useUiStore.getState().deskRoom.bot).toBe("hide");
    pressBotTile(actions, "b1");
    expect(useUiStore.getState().screen?.kind).toBe("desk");
    expect(useUiStore.getState().deskRoom.bot).toBe("b1");
    pressBotTile(actions, "b1");
    expect(useUiStore.getState().screen?.kind).not.toBe("desk");
  });
});

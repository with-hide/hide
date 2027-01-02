import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { observeThreadRoom, observeThreadVisit } from "./areaCycle";
import { DESK_ROOM_CLOSED, LEFT_OPENED, type DeskLeft } from "./deskRoom";
import { closeCovering, installKeyboard, pressBotTile, reconcileHeldCycle } from "./keyboard";
import { resetRecent } from "./recent";
import type { AgentRow, DeskJobsSection, DeskSection, DeskThreadsSection, SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { workspaceKey } from "./viewLayout";

vi.mock("./host", () => ({ hostKind: () => "electron", keySystem: () => "mac", hostBridge: () => null, browserBridge: () => null }));
// Whether the keyboard was put last in the room's left, as `viewFocus` records it from the page's focus.
const keyboard = vi.hoisted(() => ({ left: false }));
vi.mock("./viewFocus", () => ({
  installKeyboardOwner: () => () => {}, subscribeKeyboardOwner: () => () => {},
  keyboardOwner: () => ({ kind: "none" }), keyboardCommandOwner: () => ({ kind: "none" }),
  drawnViews: () => null, noteCommandDelivered: () => {},
  keyboardInDeskLeft: () => keyboard.left, moveKeyboardToDeskLeft: () => { keyboard.left = true; },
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
    if (this.matches.some((one) => wanted.includes(one))) return this;
    return this.parent?.closest(selectors) ?? null;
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
  keyboard.left = false;
  resetRecent();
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
  useUiStore.setState({ hint: null, cycle: null, overlay: "none", escapeLayers: [], escapeStops: [], workspaceDialog: null, pendingClose: null, pendingTrash: null, overviewOpen: false, screen: { kind: "desk" }, deskRoom: { ...DESK_ROOM_CLOSED, tab: "files", shown: true, left: { session: { pane: "w1:p2", terminal: false }, tree: null, expanded: false, views: false, opened: [], cleared: [], opener: "content" } } });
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
    expect(room().left?.session?.pane).toBe("w1:p2");
  });

  // Operator 2026-12-04: on Hide Bot's screen Escape never closes or steps back, the ⚙ bot settings at the room's right
  // included; `‹ 개요` and a save are their ways out.
  it("leaves the bot settings open on Escape, from a field holding words or from none", () => {
    sentEvents.length = 0;
    useShellStore.setState({ desk: { settings: { enabled: true }, lane: { glance_folded: true } } as unknown as DeskSection });
    useUiStore.setState({ deskRoom: { ...DESK_ROOM_CLOSED, settings: { id: "hide" } } });
    const field = Object.assign(new HTMLInputElement(), { value: "크리에이터", closest: (selector: string) => (selector === "[data-bot-settings]" ? {} : null) });
    emit("keydown", "Escape", {}, field);
    emit("keydown", "Escape");
    expect(useUiStore.getState().deskRoom.settings).toEqual({ id: "hide" });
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

  it.each([["nothing open", false], ["a place or a filter open inside the screen", true]])("reveals ⌥'s keycaps, opens the Overview and leaves ⌘W to the pane, with %s", (_, inside) => {
    if (inside) useUiStore.getState().pushEscape(() => undefined, false, true);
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
// opens and folds its left, as it opens and folds a work tab's right lane; a session at the left folds with it
// (operator decision 2026-12-09, thread #66).
describe("⌘E in Desk's room", () => {
  const room = () => useUiStore.getState().deskRoom;
  const layout = { root: { area: { id: "a2", active: "d1", displays: [{ id: "d1" }] } }, active_area: "a2", display_count: 1, limits: { areas: 6, depth: 3, displays: 32 } };
  const withTabs = (count: number) => useShellStore.setState({ rest: { desk_view: { device_id: "mac", path: "hide:desk", layout: { ...layout, display_count: count }, opened: 0 } } as unknown as SnapshotRest });

  // mission-168: the room's own desk is the panel's 파일 tab, which ⌘E brings in front and, pressed there, gives back to 개요.
  it("puts 파일 away with the session there, then brings it back as it was with the keyboard in the desk's area", () => {
    const left = room().left;
    withTabs(1);
    emit("keydown", "KeyE", { metaKey: true });
    expect([room().tab, room().left]).toEqual(["overview", null]);
    emit("keydown", "KeyE", { metaKey: true });
    expect([room().tab, room().left]).toEqual(["files", left]);
    expect(useUiStore.getState().viewFocusRequest).toEqual({ workspace: workspaceKey({ device_id: "mac", path: "hide:desk" }), areaId: "a2" });
  });

  it("brings 파일 in front with nothing open in it too, the keyboard going to the desk only once it holds a tab", () => {
    useUiStore.setState({ deskRoom: DESK_ROOM_CLOSED, viewFocusRequest: null });
    withTabs(0);
    emit("keydown", "KeyE", { metaKey: true });
    expect([room().tab, room().left, useUiStore.getState().viewFocusRequest]).toEqual(["files", null, null]);
    emit("keydown", "KeyE", { metaKey: true });
    expect(room().tab).toBe("overview");
  });

  it("folds the left when the room is left and entered again", () => {
    withTabs(1);
    useUiStore.setState({ screen: { kind: "main" } });
    useUiStore.setState({ screen: { kind: "desk" } });
    expect(room().left).toBeNull();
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

// Operator, thread #94, 2026-12-11 (replacing the decision of 2026-12-10, thread #66): with the keyboard in a Hide Bot
// thread's left, drawn beside it, the recent chord walks that left's items alone, the one used last first: the sessions
// opened there and its desk's tabs, as a View area holding the keyboard walks its own tabs; held, each press steps on
// and the release moves once, as everywhere. From the thread's conversation, a folded left or anywhere else in the room
// it walks the places, where the bot's room is one.
describe("the recent chord in a Hide Bot thread", () => {
  const room = () => useUiStore.getState().deskRoom;
  const display = (id: string, kind: "file" | "browser", label: string) => ({ id, kind, label, path: kind === "file" ? `/w/${label}` : null, url: kind === "browser" ? "http://localhost:5173/" : null, state: "open", tab_id: null });
  const desk = (active: string) => ({ device_id: "local", path: "hide:desk/thread/7", thread: 7, opened: 0, in_front_since: 0, layout: { root: { area: { id: "a1", active, displays: [display("f1", "file", "notes.md"), display("p1", "browser", "Preview")] } }, active_area: "a1", display_count: 2, limits: { areas: 6, depth: 5, displays: 64 } } });
  const mission = { id: "m1", title: "payments refactor", device_id: "local", workspace_id: "w", project: "/w", checkout_path: "/w", status: "running", nodes: [] };
  const rest = (active = "f1") => ({
    navigator: {
      focused_device_id: "local",
      devices: [{ id: "local", label: "This Mac", kind: "local", state: "local" }],
      workspaces: [{ id: "w", label: "fixture", device_id: "local", checkouts: [{ id: "c", workspace_id: "w", path: "/w", label: "fixture", active_tab_id: "t1", tabs: [{ id: "t1", label: "t1", panes: [{ id: "s1" }] }] }] }],
      agents: [{ pane_id: "s1", identity_label: "fixer", agent_kind: "claude", mark: "going", status_code: "working" }],
    },
    desk_view: desk(active),
    missions: { items: [mission] },
    ui_state: { recent_places: [{ kind: "desk", bot: "hide" }, { kind: "mission", mission_id: "m1" }] },
  }) as unknown as SnapshotRest;
  const keys = () => useUiStore.getState().cycle?.items.map((item) => item.key);
  const file = "display\u0000hide:desk/thread/7\u0000f1";
  const preview = "display\u0000hide:desk/thread/7\u0000p1";
  /** The operator's own moves in the thread's left, each recorded where the keyboard lands: a session there, the file in front. */
  const use = (left: DeskLeft) => {
    keyboard.left = true;
    useUiStore.setState({ deskRoom: { ...room(), left } });
    observeThreadVisit(useShellStore.getState().rest);
  };
  const session = (pane: string): DeskLeft => ({ ...LEFT_OPENED, session: { pane, terminal: true }, opened: [pane] });

  beforeEach(() => {
    useShellStore.setState({
      rest: rest(),
      deskThreads: { rows: [{ number: 7, title: "Release notes", unread: false, bot: "hide" }], live_rows: [] } as unknown as DeskThreadsSection,
      deskJobs: { jobs: [], workers: [], named: [], moved: [], records: [{ pane_id: "gone", title: "old fixer" }], glance: { sessions: [], files: [] } } as unknown as DeskJobsSection,
    });
    useUiStore.setState({ deskRoom: { ...DESK_ROOM_CLOSED, tab: "threads", thread: 7, shown: true } });
    sentEvents.length = 0;
  });

  it("walks the session and the files of the left, the one used last first, and goes back and forth one chord at a time", () => {
    use(session("s1"));
    use(LEFT_OPENED);
    // From the file: the session used before it is first, then the desk's tab never used; the conversation is no item.
    emit("keydown", "Tab", { ctrlKey: true });
    expect(useUiStore.getState().cycle?.kind).toBe("thread");
    expect(keys()).toEqual([file, "pane\u0000s1", preview]);
    expect(useUiStore.getState().cycle?.items.map((item) => item.title)).toEqual(["notes.md", "fixer", "Preview"]);
    emit("keyup", "Control");
    // The session opens at the left as its row in the thread's list opens it, the thread staying at the right.
    expect(room().thread).toBe(7);
    expect(room().left?.session).toEqual({ pane: "s1", terminal: true });
    expect(sentEvents).toEqual([]);

    // One chord back lands on the file: the desk's tab comes to the front with the keyboard, the session giving way.
    emit("keydown", "Tab", { ctrlKey: true });
    expect(keys()?.slice(0, 2)).toEqual(["pane\u0000s1", file]);
    emit("keyup", "Control");
    expect(room().left?.session).toBeNull();
    expect(sentEvents).toEqual([expect.objectContaining({ kind: "view_layout", payload: expect.objectContaining({ action: "focus", display_id: "f1" }) })]);
    expect(useUiStore.getState().viewFocusRequest).toEqual({ workspace: "local\u0000hide:desk/thread/7", displayId: "f1", from: null });

    // Held, each press steps on and nothing moves until the release: two presses from the file reach the preview,
    // which the release brings to the front of the desk, the thread and its reply box as they were.
    sentEvents.length = 0;
    emit("keydown", "Tab", { ctrlKey: true });
    emit("keydown", "Tab", { ctrlKey: true });
    expect(useUiStore.getState().cycle?.index).toBe(2);
    expect(useUiStore.getState().cycle?.items[2]?.key).toBe(preview);
    expect(sentEvents).toEqual([]);
    emit("keyup", "Control");
    expect(useUiStore.getState().cycle).toBeNull();
    expect(sentEvents).toEqual([expect.objectContaining({ kind: "view_layout", payload: expect.objectContaining({ action: "focus", display_id: "p1" }) })]);
    expect(room().thread).toBe(7);
    expect(room().keyboard).toBeNull();
  });

  it("starts on a tab an agent brought in front, never used yet, and comes back to it after one move away", () => {
    use(session("s1"));
    // The thread's agent put the preview in front of the desk while the operator read the session, then the file opened.
    useShellStore.setState({ rest: rest("p1") });
    useUiStore.setState({ deskRoom: { ...room(), left: LEFT_OPENED } });
    emit("keydown", "Tab", { ctrlKey: true });
    expect(keys()).toEqual([preview, "pane\u0000s1", file]);
    emit("keyup", "Control");
    expect(room().left?.session?.pane).toBe("s1");
    emit("keydown", "Tab", { ctrlKey: true });
    expect(keys()?.slice(0, 2)).toEqual(["pane\u0000s1", preview]);
    emit("keyup", "Control");

    // The left folding while the chord is held ends the cycle, as a View area leaving does, the page reconciling the
    // held cycle on each move of the room (`App.tsx`); nothing moves on the release.
    emit("keydown", "Tab", { ctrlKey: true });
    useUiStore.setState({ deskRoom: { ...room(), left: null } });
    useUiStore.getState().setCycle(reconcileHeldCycle(useUiStore.getState().cycle!, useShellStore.getState().rest));
    expect(useUiStore.getState().cycle).toBeNull();
    emit("keyup", "Control");
    expect(room().left).toBeNull();
  });

  it("takes a session opened at the left for a visit wherever the keyboard is, but not the tab the desk shows while a file it opens is on its way", () => {
    // The session opened from a card in the thread's conversation, the keyboard staying there: the room's move is its visit.
    const before = room();
    useUiStore.setState({ deskRoom: { ...before, left: session("s1") } });
    observeThreadRoom(useShellStore.getState().rest, room(), before);
    // The session opens the preview: the desk shows in its place with the file still in front until the core brings the
    // preview there, and the keyboard lands in it then.
    const shown = room();
    useUiStore.setState({ deskRoom: { ...shown, left: LEFT_OPENED } });
    observeThreadRoom(useShellStore.getState().rest, room(), shown);
    useShellStore.setState({ rest: rest("p1") });
    keyboard.left = true;
    observeThreadVisit(useShellStore.getState().rest);
    emit("keydown", "Tab", { ctrlKey: true });
    expect(keys()).toEqual([preview, "pane\u0000s1", file]);
    emit("keyup", "Control");
  });

  it("keeps an ended session opened at the left by its record until × clears its line, and stays in the left with nowhere else to go", () => {
    useShellStore.setState({ rest: { ...rest(), desk_view: null } as unknown as SnapshotRest });
    use(session("gone"));
    use(session("s1"));
    emit("keydown", "Tab", { ctrlKey: true });
    expect(keys()).toEqual(["pane\u0000s1", "pane\u0000gone"]);
    expect(useUiStore.getState().cycle?.items[1]?.title).toBe("old fixer");
    emit("keyup", "Control");
    expect(room().left?.session?.pane).toBe("gone");

    // Its line cleared from the list, the session in front is all the left holds: the chord does nothing, never the places.
    useUiStore.setState({ deskRoom: { ...room(), left: { ...room().left!, session: { pane: "s1", terminal: true }, cleared: ["session:gone"] } } });
    emit("keydown", "Tab", { ctrlKey: true });
    expect(useUiStore.getState().cycle).toBeNull();
    emit("keyup", "Control");
    expect(useUiStore.getState().screen).toEqual({ kind: "desk" });
  });

  // The thread at the right is a place of its own (operator 2026-12-18): from it the cycle starts on it.
  it("walks the places from the thread's conversation with its left open, a folded left, or the bot settings at the right, landing first on the place before the thread or the room", () => {
    use(session("s1"));
    use(LEFT_OPENED);
    const fromThread = ["desk\u0000hide\u00007", "desk\u0000hide", "mission\u0000m1"];
    for (const [left, deskRoom, places] of [
      [false, { ...room() }, fromThread],
      [true, { ...room(), left: null }, fromThread],
      [false, { ...room(), thread: null, settings: { id: "hide" } }, ["desk\u0000hide", "mission\u0000m1"]],
    ] as const) {
      keyboard.left = left;
      useUiStore.setState({ deskRoom });
      emit("keydown", "Tab", { ctrlKey: true });
      expect(useUiStore.getState().cycle?.kind).toBe("places");
      expect(keys()).toEqual(places);
      expect(useUiStore.getState().cycle?.index).toBe(1);
      emit("keydown", "Escape");
      expect(useUiStore.getState().cycle).toBeNull();
    }
  });
});

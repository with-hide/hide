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
  // Escape reads whether a text field holding text has the keyboard.
  vi.stubGlobal("HTMLInputElement", class {});
  vi.stubGlobal("HTMLTextAreaElement", class {});
  vi.stubGlobal("document", { ...events, visibilityState: "visible" });
  useShellStore.setState({ rest: null, desk: { settings: { enabled: true } } as unknown as DeskSection, agents: ["w1:p2", "w1:p3"].map((pane_id) => ({ pane_id })) as unknown as AgentRow[] });
  useUiStore.setState({ hint: null, cycle: null, overlay: "none", escapeLayers: [], workspaceDialog: null, pendingClose: null, pendingTrash: null, overviewOpen: false, screen: { kind: "desk" }, deskRoom: { ...DESK_ROOM_CLOSED, session: "w1:p2" } });
  remove = installKeyboard(actions);
});

afterEach(() => {
  remove?.();
  remove = undefined;
  vi.unstubAllGlobals();
});

// PRD desk-2-ui B6, review S3: the session open beside Desk covers nothing,
// so it is no Escape layer: Escape closes it only once no layer, close
// confirmation or overlay is open, while ⌥'s keycaps, the Overview and ⌘W act
// as they do with nothing beside Desk.
describe("Desk with a session open beside it", () => {
  it("closes an open layer first and the session on the next Escape", () => {
    const closed: string[] = [];
    const pop = useUiStore.getState().pushEscape(() => {
      closed.push("panel");
      pop();
    });
    emit("keydown", "Escape");
    expect(closed).toEqual(["panel"]);
    expect(useUiStore.getState().deskRoom.session).toBe("w1:p2");
    emit("keydown", "Escape");
    expect(useUiStore.getState().deskRoom.session).toBeNull();
  });

  // Review round 1, S2: Escape in the bot settings is their `‹ 개요`, from any of their fields: they go and 개요 stands
  // there again, unfolded when ⚙ was pressed over a folded 개요.
  it("takes the bot settings back to 개요, unfolded, from a field holding words", () => {
    sentEvents.length = 0;
    useShellStore.setState({ desk: { settings: { enabled: true }, lane: { glance_folded: true } } as unknown as DeskSection });
    useUiStore.setState({ deskRoom: { ...DESK_ROOM_CLOSED, settings: { kind: "edit", id: "hide" } } });
    const field = Object.assign(new HTMLInputElement(), { value: "크리에이터", closest: (selector: string) => (selector === "[data-bot-settings]" ? {} : null) });
    emit("keydown", "Escape", {}, field);
    expect(useUiStore.getState().deskRoom.settings).toBeNull();
    expect(sentEvents).toEqual([expect.objectContaining({ kind: "desk_lane", payload: { glance_folded: false } })]);
  });

  // PRD hide-bot-threads B11, review round 1: in a thread, Escape steps back once: from a session tab to the thread's
  // replies, and from the replies to 한눈에.
  it("goes from a thread's session tab to its replies, and from its replies to 한눈에", () => {
    useUiStore.setState({ deskRoom: { ...DESK_ROOM_CLOSED, thread: 4, session: "w1:p2" } });
    emit("keydown", "Escape");
    expect(useUiStore.getState().deskRoom).toMatchObject({ thread: 4, session: null });
    emit("keydown", "Escape");
    expect(useUiStore.getState().deskRoom).toMatchObject({ thread: null, session: null });
  });

  // PRD Hide Bot 2 B23, B24: a quick view, a session chip of another session pressed in thread 4's replies, steps back to
  // that thread, whose name its head shows, and the thread to 개요.
  it("goes from a quick view back to the thread whose chip opened it, then to 개요", () => {
    useUiStore.setState({ deskRoom: { ...DESK_ROOM_CLOSED, session: "w1:p2", from: 4 } });
    emit("keydown", "Escape");
    expect(useUiStore.getState().deskRoom).toMatchObject({ thread: 4, session: null, from: null });
    emit("keydown", "Escape");
    expect(useUiStore.getState().deskRoom).toMatchObject({ thread: null, session: null });
  });

  // Operator decision 2026-12-01: the session's terminal shown in place of its conversation (`터미널 ⌘J`) keeps
  // Escape, which is the agent's there (Claude's stop); `‹ 한눈에` closes the panel.
  it("leaves Escape to the session's terminal shown in the panel", () => {
    useUiStore.setState({ deskRoom: { ...DESK_ROOM_CLOSED, session: "w1:p2", terminal: true } });
    const terminal = Object.assign(new HTMLTextAreaElement(), { value: "", closest: (selector: string) => (selector === ".xterm" ? {} : null) });
    emit("keydown", "Escape", {}, terminal);
    expect(useUiStore.getState().deskRoom.session).toBe("w1:p2");
    emit("keydown", "Escape");
    expect(useUiStore.getState().deskRoom.session).toBeNull();
  });

  it("answers a close confirmation before it closes the session", () => {
    useUiStore.setState({ pendingClose: { kind: "pane" } as never });
    emit("keydown", "Escape");
    expect(useUiStore.getState().pendingClose).toBeNull();
    expect(useUiStore.getState().deskRoom.session).toBe("w1:p2");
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
// Escape and `‹ 한눈에` close it.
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
    useShellStore.setState({ rest: { navigator: { focused_device_id: "local", devices: [{ id: "local", label: "This Mac", kind: "local", state: "local" }], workspaces: [] }, missions: { items: [mission] }, ui_state: { recent_places: [{ kind: "desk" }, { kind: "mission", mission_id: "m1" }] } } as unknown as SnapshotRest });
    emit("keydown", "Tab", { ctrlKey: true });
    expect(useUiStore.getState().cycle?.items.map((item) => item.key)).toEqual(["desk", "mission\u0000m1"]);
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

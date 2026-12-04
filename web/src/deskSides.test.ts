// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { createActions } from "./actions";
import { DESK_ROOM_CLOSED } from "./deskRoom";
import { installDeskRoom, type DeskRoomSide } from "./deskSides";
import type { DeskBotSide, DeskSection } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

// The expected answers are the operator's 2026-12-04 rule: each bot's room comes back as it was left (its thread and
// that thread's tab, or 개요, folded or not), after another bot's room, another screen and a restart.

/** The core's lane as `desk_front` and `desk_lane` leave it (`hide-core`, `desk_bot_side_keep`), which this window reads back. */
let kept: Record<string, DeskBotSide> = {};
/** The rooms the window named to the core, in order. */
let named: DeskRoomSide[] = [];
let folds: { bot: string; folded: boolean }[] = [];
let stop = () => {};

const section = (): DeskSection => ({
  settings: { enabled: true, default_agent: null, location: "worktree", cap: 3, permission: "ask" },
  selection: { agent: null, model: null, effort: null },
  agents: [],
  bots: [],
  lane: { view_width: null, session_width: null, bot_sides: { ...kept } },
}) as unknown as DeskSection;

const actions = createActions((event) => {
  if (event.kind === "desk_front") {
    const { bot, thread, session, from } = event.payload as DeskRoomSide;
    named.push({ bot, thread, session, from });
    kept[bot] = { ...(kept[bot]?.glance_folded ? { glance_folded: true } : {}), ...(thread === null ? {} : { thread }), ...(session === null ? {} : { session }), ...(from === null ? {} : { from }) };
  } else if (event.kind === "desk_lane") {
    const fold = (event.payload as { glance_fold?: { bot: string; folded: boolean } }).glance_fold;
    if (!fold) return true;
    folds.push(fold);
    kept[fold.bot] = { ...kept[fold.bot], glance_folded: fold.folded };
  } else {
    return true;
  }
  useShellStore.setState({ desk: section() });
  return true;
});

/** A window as it starts: nothing open yet, connected, and the core's first section still to come. */
const start = () => {
  stop();
  useUiStore.setState({ screen: { kind: "main" }, deskRoom: DESK_ROOM_CLOSED });
  useShellStore.setState({ connection: "live", desk: null, deskJobs: null } as never);
  stop = installDeskRoom((room) => actions.noteDeskFront(room));
};
const room = () => {
  const { bot, thread, session, from } = useUiStore.getState().deskRoom;
  return { bot, thread, session, from };
};

beforeEach(() => {
  kept = {};
  named = [];
  folds = [];
  start();
  useShellStore.setState({ desk: section() });
});
afterEach(() => stop());

describe("each bot room's right side", () => {
  it("comes back as it was left after another bot's room and another screen", () => {
    actions.openDeskThread(4, "hide");
    actions.openDeskSession("w1:p2", { thread: 4 });
    actions.openDeskBot("b1");
    expect(room()).toEqual({ bot: "b1", thread: null, session: null, from: null });
    actions.openDeskThread(9, "b1");
    useUiStore.getState().setScreen({ kind: "main" });
    actions.openDeskBot("hide");
    expect(room()).toEqual({ bot: "hide", thread: 4, session: "w1:p2", from: null });
    actions.openDeskBot("b1");
    expect(room()).toEqual({ bot: "b1", thread: 9, session: null, from: null });
    // Closed, it stays closed.
    actions.deskCloseSession();
    actions.openDeskBot("hide");
    actions.openDeskBot("b1");
    expect(room()).toEqual({ bot: "b1", thread: null, session: null, from: null });
  });

  it("comes from the core to a window that starts again, a session resumed since followed to its pane", () => {
    kept = { hide: { thread: 4 }, b1: { session: "w1:p2" } };
    named = [];
    start();
    expect(named).toEqual([]);
    useShellStore.setState({ desk: section(), deskJobs: { moved: [{ pane_id: "w1:p2", live_pane_id: "w1:p7" }], jobs: [] } as never });
    expect(room()).toEqual({ bot: "hide", thread: 4, session: null, from: null });
    // Its first word to the core is the room it took, never an empty one over it.
    expect(named).toEqual([{ bot: "hide", thread: 4, session: null, from: null }]);
    actions.openDeskBot("b1");
    expect(room()).toEqual({ bot: "b1", thread: null, session: "w1:p7", from: null });
    expect(kept.b1).toEqual({ session: "w1:p7" });
  });

  it("names the room again to a new connection, a move made while it was down included", () => {
    actions.openDeskThread(4, "hide");
    useShellStore.setState({ connection: "connecting" } as never);
    actions.openDeskBot("b1");
    actions.openDeskThread(9, "b1");
    expect(named.at(-1)).toEqual({ bot: "hide", thread: 4, session: null, from: null });
    useShellStore.setState({ connection: "live" } as never);
    expect(named.at(-1)).toEqual({ bot: "b1", thread: 9, session: null, from: null });
    expect(kept.b1).toEqual({ thread: 9 });
    // A daemon that started again holds no desk in front: the same room is named again.
    named = [];
    useShellStore.setState({ connection: "connecting" } as never);
    useShellStore.setState({ connection: "live" } as never);
    expect(named).toEqual([{ bot: "b1", thread: 9, session: null, from: null }]);
  });

  it("folds one bot room's 개요 alone", () => {
    actions.openDesk();
    actions.deskGlanceFold(true);
    actions.openDeskBot("b1");
    actions.deskGlanceFold(false);
    expect(folds).toEqual([{ bot: "hide", folded: true }, { bot: "b1", folded: false }]);
  });

  it("names nothing for a move that leaves the room as it was", () => {
    actions.openDeskThread(4, "hide");
    named = [];
    useUiStore.getState().setScreen({ kind: "main" });
    actions.openDeskThread(4, "hide", { reply: true });
    expect(named).toEqual([]);
  });
});

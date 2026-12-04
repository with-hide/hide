// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { createActions } from "./actions";
import { DESK_ROOM_CLOSED } from "./deskRoom";
import { installDeskSides } from "./deskSides";
import type { DeskBotSide, DeskSection } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

// The expected answers are the operator's 2026-12-04 rule: each bot's room comes back as it was left (its thread and
// that thread's tab, or 개요, folded or not), after another bot's room, another screen and a restart.

type Sent = { bot_side?: { bot: string; thread: number | null; session: string | null; from: number | null }; glance_fold?: { bot: string; folded: boolean } };

/** The core's lane as `desk_lane` leaves it (`hide-core`, `DeskLane::change_side`), which this window reads back. */
let kept: Record<string, DeskBotSide> = {};
let sent: Sent[] = [];
let stop = () => {};

const section = (): DeskSection => ({
  settings: { enabled: true, default_agent: null, location: "worktree", cap: 3, permission: "ask" },
  selection: { agent: null, model: null, effort: null },
  agents: [],
  bots: [],
  lane: { view_width: null, session_width: null, bot_sides: { ...kept } },
}) as unknown as DeskSection;

const actions = createActions((event) => {
  if (event.kind !== "desk_lane") return true;
  const payload = event.payload as Sent;
  sent.push(payload);
  if (payload.bot_side) {
    const { bot, thread, session, from } = payload.bot_side;
    kept[bot] = { ...(kept[bot]?.glance_folded ? { glance_folded: true } : {}), ...(thread === null ? {} : { thread }), ...(session === null ? {} : { session }), ...(from === null ? {} : { from }) };
  }
  if (payload.glance_fold) kept[payload.glance_fold.bot] = { ...kept[payload.glance_fold.bot], glance_folded: payload.glance_fold.folded };
  useShellStore.setState({ desk: section() });
  return true;
});

/** A window as it starts: nothing open yet, and the core's first section still to come. */
const start = () => {
  stop();
  useUiStore.setState({ screen: { kind: "main" }, deskRoom: DESK_ROOM_CLOSED });
  useShellStore.setState({ desk: null, deskJobs: null });
  stop = installDeskSides((room) => actions.deskBotSide(room));
};
const room = () => {
  const { bot, thread, session, from } = useUiStore.getState().deskRoom;
  return { bot, thread, session, from };
};

beforeEach(() => {
  kept = {};
  sent = [];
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
    sent = [];
    start();
    useShellStore.setState({ desk: section(), deskJobs: { moved: [{ pane_id: "w1:p2", live_pane_id: "w1:p7" }], jobs: [] } as never });
    expect(room()).toEqual({ bot: "hide", thread: 4, session: null, from: null });
    actions.openDeskBot("b1");
    expect(room()).toEqual({ bot: "b1", thread: null, session: "w1:p7", from: null });
    expect(kept.b1).toEqual({ session: "w1:p7" });
  });

  it("folds one bot room's 개요 alone", () => {
    actions.openDesk();
    actions.deskGlanceFold(true);
    actions.openDeskBot("b1");
    actions.deskGlanceFold(false);
    expect(sent.flatMap((one) => one.glance_fold ?? [])).toEqual([{ bot: "hide", folded: true }, { bot: "b1", folded: false }]);
  });

  it("tells the core nothing for a move that leaves the right side as it was", () => {
    actions.openDeskThread(4, "hide");
    sent = [];
    useUiStore.getState().setScreen({ kind: "main" });
    actions.openDeskThread(4, "hide", { reply: true });
    expect(sent).toEqual([]);
  });
});

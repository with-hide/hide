// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { createActions } from "./actions";
import { foldQuestion } from "./deskBoxes";
import { DESK_ROOM_CLOSED } from "./deskRoom";
import { installDeskRoom, type DeskRoomSide } from "./deskSides";
import type { DeskBotSide, DeskSection, DeskThreadsSection } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

// The expected answers are the operator's 2026-12-04 rule: each bot's room comes back as it was left (its thread and
// that thread's tab, or 개요, folded or not), after another bot's room, another screen and a restart.

/** The core's lane as `desk_front` and `desk_lane` leave it (`hide-core`, `desk_bot_side_keep`), which this window reads back. */
let kept: Record<string, DeskBotSide> = {};
/** The rooms the window named to the core, in order, as `desk_front` carries them. */
let named: (DeskRoomSide & { session: string | null; from: number | null })[] = [];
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
    const { bot, thread, session, from, tab } = event.payload as DeskRoomSide & { session: string | null; from: number | null };
    named.push(event.payload as (typeof named)[number]);
    kept[bot] = { ...(kept[bot]?.glance_folded ? { glance_folded: true } : {}), ...(thread === null ? {} : { thread }), ...(session === null ? {} : { session }), ...(from === null ? {} : { from }), ...(tab === undefined ? {} : { tab }) };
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
  useShellStore.setState({ connection: "live", desk: null, deskThreads: null, deskJobs: null } as never);
  stop = installDeskRoom((room) => actions.noteDeskFront(room));
};
const room = () => {
  const { bot, thread, left } = useUiStore.getState().deskRoom;
  return { bot, thread, session: left?.session?.pane ?? null };
};
const tab = () => useUiStore.getState().deskRoom.tab;

beforeEach(() => {
  kept = {};
  named = [];
  folds = [];
  start();
  useShellStore.setState({ desk: section() });
});
afterEach(() => stop());

describe("each bot room's right side", () => {
  it.each(["tile", "settings"])("names only the first visible room via %s and keeps its desk on the first message", (via) => {
    named = [];
    start();
    const desk = 2 ** 52 + 1;
    const threads = (conversation: { number: number } | null) => ({
      bots: [{ bot: "hide", desk: desk - 1 }, { bot: "b1", desk, conversation }],
    }) as unknown as DeskThreadsSection;
    useShellStore.setState({ desk: section(), deskThreads: threads(null) });
    expect(named).toEqual([]);
    if (via === "tile") actions.openDeskBot("b1");
    else actions.openBotSettings({ id: "b1" });
    useShellStore.setState({ deskThreads: threads({ number: desk }) });
    expect(named).toEqual([{ bot: "b1", desk, thread: null, session: null, from: null }]);
    useUiStore.setState({ remoteScreen: "other" });
    useUiStore.getState().setDeskRoom(() => DESK_ROOM_CLOSED);
    expect(named).toHaveLength(1);
    useUiStore.setState({ remoteScreen: null });
    expect(named.at(-1)).toMatchObject({ bot: "hide", desk: desk - 1 });
  });

  it("comes back as it was left after another bot's room and another screen", () => {
    actions.openDeskThread(4, "hide");
    // A session at the left is no right side (operator decision 2026-12-09, thread #66): the core keeps the thread.
    actions.openDeskSession("w1:p2");
    expect(named.at(-1)).toEqual({ bot: "hide", thread: 4, session: null, from: null });
    actions.openDeskBot("b1");
    expect(room()).toEqual({ bot: "b1", thread: null, session: null });
    actions.openDeskThread(9, "b1");
    useUiStore.getState().setScreen({ kind: "main" });
    actions.openDeskBot("hide");
    // The thread comes back; the left, which another screen folded, does not.
    expect(room()).toEqual({ bot: "hide", thread: 4, session: null });
    actions.openDeskBot("b1");
    expect(room()).toEqual({ bot: "b1", thread: 9, session: null });
    // Closed, it stays closed.
    actions.deskCloseSession();
    actions.openDeskBot("hide");
    actions.openDeskBot("b1");
    expect(room()).toEqual({ bot: "b1", thread: null, session: null });
  });

  it("comes from the core to a window that starts again, a side an older Hide kept on a session coming back on 개요", () => {
    kept = { hide: { thread: 4 }, b1: { session: "w1:p2" } };
    named = [];
    start();
    expect(named).toEqual([]);
    useShellStore.setState({ desk: section() });
    expect(room()).toEqual({ bot: "hide", thread: 4, session: null });
    // Its first word to the core is the room it took, never an empty one over it.
    expect(named).toEqual([{ bot: "hide", thread: 4, session: null, from: null }]);
    actions.openDeskBot("b1");
    expect(room()).toEqual({ bot: "b1", thread: null, session: null });
    expect(kept.b1).toEqual({});
  });

  // mission-168 (frame 20; inventory B12, B13): the panel's tab is kept with the room's side, named only when it is not
  // 개요 so an older core takes the side, and the room comes back on it after another bot's room, another screen and a restart.
  it("comes back on the panel's tab it was left on, after another bot's room, another screen and a restart", () => {
    actions.openDeskBot("hide");
    actions.deskSelectTab("files");
    expect(named.at(-1)).toEqual({ bot: "hide", thread: null, session: null, from: null, tab: "files" });
    actions.openDeskBot("b1");
    expect(named.at(-1), "개요 names no tab").toEqual({ bot: "b1", thread: null, session: null, from: null });
    actions.openDeskThread(9, "b1");
    expect(named.at(-1), "a thread says its tab").toEqual({ bot: "b1", thread: 9, session: null, from: null });
    actions.deskSelectTab("automations");
    expect(kept.b1).toEqual({ tab: "automations" });
    actions.deskSelectTab("threads");
    expect([room(), tab()], "the thread waits in 스레드 while another tab is in front").toEqual([{ bot: "b1", thread: 9, session: null }, "threads"]);
    actions.deskSelectTab("automations");
    actions.openDeskBot("hide");
    expect([room(), tab()]).toEqual([{ bot: "hide", thread: null, session: null }, "files"]);
    useUiStore.getState().setScreen({ kind: "main" });
    actions.openDeskBot("b1");
    expect(tab()).toBe("automations");
    // A window that starts again comes to the default bot's room on the tab the core kept, and to another's too.
    kept.hide = { tab: "files" };
    kept.b1 = { thread: 9 };
    useUiStore.getState().setScreen({ kind: "main" });
    start();
    useShellStore.setState({ desk: section() });
    expect([room(), tab()]).toEqual([{ bot: "hide", thread: null, session: null }, "files"]);
    actions.openDeskBot("b1");
    expect([room(), tab()]).toEqual([{ bot: "b1", thread: 9, session: null }, "threads"]);
  });

  // mission-168 review: the bot settings stand over the panel and change no side the core keeps: another bot's, opened
  // from its tile, come on the tab it was left on, and ⚙ over an open thread keeps that thread.
  it("keeps every side as it was while the bot settings stand over the panel", () => {
    kept = { b1: { tab: "automations" } };
    useShellStore.setState({ desk: section() });
    actions.openDeskThread(4, "hide");
    actions.openBotSettings({ id: "b1" });
    expect(kept).toEqual({ hide: { thread: 4 }, b1: { tab: "automations" } });
    expect(tab(), "the edited bot's room stands under them on its own tab").toBe("automations");
    actions.closeBotSettings(useUiStore.getState().deskRoom.settings!);
    expect(tab()).toBe("automations");
    actions.openDeskBot("hide");
    actions.openBotSettings({ id: "hide" });
    expect(kept.hide).toEqual({ thread: 4 });
    actions.closeBotSettings(useUiStore.getState().deskRoom.settings!);
    expect([room(), tab()]).toEqual([{ bot: "hide", thread: 4, session: null }, "threads"]);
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

  // Mission-156, E4 (review S4): a hotkey message moves the bot's kept side to its conversation; a window whose room is
  // already on that bot opens on it when the bot is opened again, and a side the window itself named never jumps.
  it("opens a bot again on the conversation a hotkey message moved its side to", () => {
    actions.openDeskThread(4, "hide");
    useUiStore.getState().setScreen({ kind: "main" });
    actions.openDeskBot("hide");
    expect(room()).toEqual({ bot: "hide", thread: 4, session: null });
    useUiStore.getState().setScreen({ kind: "main" });
    kept.hide = { thread: 12 };
    useShellStore.setState({ desk: section() });
    actions.openDeskBot("hide");
    expect(room()).toEqual({ bot: "hide", thread: 12, session: null });
    expect(named.at(-1)).toEqual({ bot: "hide", thread: 12, session: null, from: null });
  });

  it("folds one bot room's panel alone", () => {
    actions.openDesk();
    actions.deskPanelFold(true);
    actions.openDeskBot("b1");
    actions.deskPanelFold(false);
    expect(folds).toEqual([{ bot: "hide", folded: true }, { bot: "b1", folded: false }]);
  });

  // A thread opened from the Overview standing over the room (a record line's source chip, a 내 차례 line of its graph)
  // closes the Overview, so the thread is what the operator sees (live check, mission-143).
  it("closes the Overview standing over the room when a thread opens from it", () => {
    actions.openDeskThread(4, "hide");
    useUiStore.getState().setOverviewOpen(true);
    actions.openDeskThread(9, "b1", { item: 3 });
    expect(useUiStore.getState().overviewOpen).toBe(false);
    expect(useUiStore.getState().screen).toEqual({ kind: "desk" });
    expect(useUiStore.getState().deskRoom).toMatchObject({ bot: "b1", thread: 9, seek: { thread: 9, item: 3 } });
  });

  it("names nothing for a move that leaves the room as it was", () => {
    actions.openDeskThread(4, "hide");
    named = [];
    useUiStore.getState().setScreen({ kind: "main" });
    actions.openDeskThread(4, "hide");
    expect(named).toEqual([]);
  });
});

it("keeps a folded card when read or behind another call and releases it on replacement or removal even outside Desk", () => {
  const ask = (thread: number, item: number, kind = "bot") => ({ thread, id: `desk:${thread}:${item}`, ask: { kind, line: "Ready?" } });
  const publish = (asks: ReturnType<typeof ask>[], resting: ReturnType<typeof ask>[] = [], unreadable = false) =>
    useShellStore.setState({ deskThreads: { asks, resting, unreadable } as unknown as DeskThreadsSection });
  for (const thread of [1, 2, 3, 4]) useUiStore.setState(foldQuestion(thread, 8));
  publish([], [], true);
  expect(useUiStore.getState().foldedQuestions).toEqual({ 1: 8, 2: 8, 3: 8, 4: 8 });
  publish([ask(1, 8), ask(3, 12, "approval"), ask(4, 9)], [ask(2, 8)]);
  expect(useUiStore.getState().foldedQuestions).toEqual({ 1: 8, 2: 8, 3: 8 });
  publish([ask(3, 12, "session")], [ask(1, 8)]);
  expect(useUiStore.getState().foldedQuestions).toEqual({ 1: 8, 3: 8 });
  publish([]);
  expect(useUiStore.getState().foldedQuestions).toEqual({});
});

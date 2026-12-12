// Desk's room in this window (PRD desk-2-ui D-01, D-05; PRD desk-own-desk D-02, D-03, D-05, D-16; operator decision
// 2026-12-09, thread #66): what stands at the room's right (a thread, 개요, the bot settings or an automation), and what
// the left shows over the room as one value (`DeskLeft`): the desk of the thread in front (its View tabs, the core's,
// `desk_view`, `deskDesk.ts`) or one session, with a file tree column at its left edge or not. Opening at the left
// never closes the thread at the right, and closing the left never closes the thread. Each thread keeps its left as
// it was left (`kept`), and leaving the room folds every left. The core keeps the right side's and the desk's widths
// and each bot room's right side (`desk.lane`, `deskSides.ts`).

import { livePane } from "./desk";
import type { BotConversation, DeskBotSide, DeskMoved, DeskOutput } from "./snapshot";
import { absolutePathRoot, fileAddressPath, normalize, underFolder } from "./terminalLinks";

/** The session the left shows: its pane, and whether it shows its terminal (`터미널 ⌘J`) in place of its conversation. */
export type DeskLeftSession = { pane: string; terminal: boolean };

/** The file tree column at the left's edge: a project's own folder (its catalog id), or the checkout of a session's pane. */
export type DeskTree = { project: string } | { pane: string };

/**
 * What the left shows over the room while it is not folded (operator decision 2026-12-09, thread #66): in its content
 * one session, or 볼 것 all as picture cards (`views`), or with neither the thread's desk, its View tabs; in its column
 * a file tree, or in a thread with no tree the thread's list (`ThreadList`); and whether it covers the room whole (`⤢`,
 * B40). `opened` holds the sessions opened at this left, newest last, so a mission's worker opened from its node's
 * summary stays under its mission in the list (mission-141 decision D-B); `cleared` the lines the operator took off the
 * list with `×`, an ended session's and a View's (`listKey`), which this left forgets with it (decision D-C). `opener`
 * is what opened it (operator, thread #94, 2026-12-11): the operator, from a thread's head (its panel toggle or ⌘E),
 * so it stands on the list with nothing else in it, or something opened on it (a tab, a mission or PR chip's included,
 * a session, a tree), so it folds once it has nothing left to show (`deskShown`, `closeLastTab`).
 */
export type DeskLeft = { session: DeskLeftSession | null; tree: DeskTree | null; expanded: boolean; views: boolean; opened: readonly string[]; cleared: readonly string[]; opener: LeftOpener };

/** Who opened the left: the operator asking for the left itself, or something opened on it. */
type LeftOpener = "operator" | "content";

/** A left as something opened on it opens it: nothing in it yet, nothing opened from it yet. */
export const LEFT_OPENED: DeskLeft = { session: null, tree: null, expanded: false, views: false, opened: [], cleared: [], opener: "content" };

/** The sessions a left remembers opening; past it the one opened longest ago is let go. */
const OPENED_PANES = 16;

/** The lines a left remembers clearing; past it the one cleared longest ago comes back. */
const CLEARED_LINES = 64;

export type DeskRoomWindow = {
  /**
   * The bot whose room is in front (PRD Hide Bot 2 D-06, B7): its threads alone stand in the list, its box posts to
   * it. Kept while the room is left, so coming back is the same room. `thread` is that room's right side, which the
   * core keeps per bot (`desk.lane.bot_sides`).
   */
  bot: string;
  /** The Hide Bot thread open at the right (PRD hide-bot-threads D-15, B11-B14), its replies and its box; null while no thread is open. */
  thread: number | null;
  /** What the left shows, for the desk of `thread` (the room's own while it is null); null while the left is folded. */
  left: DeskLeft | null;
  /**
   * The pane a `답하기` press, a question pressed in the tray or `직접 쓰기` asked the keyboard for and has not given it
   * yet: where the session is answered takes it (`takeAnswer`), its terminal while the left shows that, else its input
   * box once it stands (operator, thread #94, 2026-12-11), whether the session was open at the press or opened because
   * of it; its pane closing or moving, any other open, a close or leaving Desk lets it go, so a
   * session opened or resumed later takes nothing from it.
   */
  answer: string | null;
  /**
   * The thread whose reply box a press on its row in 내 차례 (the sidebar, the task list, a notice) asked for and has
   * not given the keyboard yet (operator 2026-12-03): its replies take it once the box stands (`takeReply`), a waiting
   * card staying above the box; any other open, a close or leaving Desk lets it go.
   */
  reply: number | null;
  /**
   * The item of `thread` a record line's source chip asked to be gone to and its replies have not shown yet (PRD
   * bot-thread-analysis B10, B15): the thread pages back to it, brings the reply that follows it to the middle and lights
   * it once (`takeSeek`); any other open, a close or leaving the room lets it go.
   */
  seek: { thread: number; item: number } | null;
  /**
   * The lefts of the other desks this window moved away from, each by its thread (null for the room's own), the one
   * left last at the end: a move back shows it again as it was, a session there on its conversation, and a desk not
   * listed comes back folded (operator decisions 2026-12-04, 2026-12-09). Leaving the room folds them all.
   */
  kept: readonly KeptLeft[];
  /**
   * The project each thread's `파일` last opened the tree of, by thread (null for the room's own), the newest last
   * (operator decision 2026-12-12, mission-152): in a thread that touched several projects the next `파일` opens it at
   * once, rather than asking again. Kept with the lefts, so leaving the room forgets them with those.
   */
  picks: readonly KeptPick[];
  /**
   * The bot settings standing at the right, where 개요 or a thread stands (drawing ⑪, operator decision 2026-12-04): a
   * new bot's, or one bot's, its name field taking the keyboard for `이름 바꾸기`. Null otherwise: any other open at
   * the right, `‹ 개요`, Escape and leaving the room close it.
   */
  settings: BotSettingsOpen | null;
  /**
   * 개요's `최근 7일` detail stands in 개요's place (mission-134 decision 11), as the bot settings do: `‹ 개요`, any other
   * open at the right and leaving the room close it.
   */
  week: boolean;
  /**
   * `개요 › 지금` stands in 개요's place (operator decision 2026-12-10, thread #85): the bot's threads in 내 차례, 읽을 것
   * and 작업 중, opened by the head's counts or 개요's first line; `‹ 개요`, any other open at the right and leaving the
   * room close it, as the week's detail.
   */
  now: boolean;
  /**
   * The automation whose detail stands at the right, where 개요 or a thread stands (mission-135 bot-side-automation,
   * operator 2026-12-07): a press on an automation inside the room (a 개요 row, a reply's automation chip) keeps the
   * operator in the bot (`openAutomation` in `actions.ts` decides). `‹ 개요`, any other open at the right, the
   * automation's removal and leaving the room close it; as the bot settings, it is not kept with the room's side.
   */
  automation: string | null;
  /** The automation whose form stands in a dialog over the bot's screen (`편집` inside the room); leaving the room closes it. */
  editing: string | null;
};

/** What the bot settings at the right edit: a new bot, or bot `id`, its name selected for `이름 바꾸기`. */
export type BotSettingsOpen = { id: string; rename?: boolean };

/** A left kept for its desk: the thread whose desk it is (null for the room's own) and what it showed. */
export type KeptLeft = { thread: number | null; left: DeskLeft };

/** The lefts a window keeps; past it the one left longest ago comes back folded. */
const KEPT_DESKS = 32;

/** A thread's remembered project: the thread (null for the room's own) and the project's catalog id. */
export type KeptPick = { thread: number | null; project: string };

/** The default bot's id, Hide (`hide_core::desk::bots::DEFAULT_BOT`). */
export const DEFAULT_BOT = "hide";

export const DESK_ROOM_CLOSED: DeskRoomWindow = { bot: DEFAULT_BOT, thread: null, left: null, answer: null, reply: null, seek: null, kept: [], picks: [], settings: null, week: false, now: false, automation: null, editing: null };

/**
 * The thread whose desk the room shows (operator decision 2026-12-04): the thread at the right; null for the room's
 * own desk, behind 개요. The window names its room to the core, which brings this thread's desk in front
 * (`desk_front`, `deskSides.ts`), and an open in the room lands on it.
 */
export function deskThread(room: Pick<DeskRoomWindow, "thread">): number | null {
  return room.thread;
}

/**
 * `next`, a move of the right side from `room`, with each desk's left as it was left (operator decisions 2026-12-04,
 * 2026-12-09): a move to another thread's desk keeps this one's left whole, a session there on its conversation or its
 * terminal, and shows the other's as this window left it, folded when it never showed; a move that keeps the thread
 * leaves the left as it is.
 */
function withLeft(room: DeskRoomWindow, next: DeskRoomWindow): DeskRoomWindow {
  if (room.thread === next.thread) return next;
  const others = room.kept.filter((kept) => kept.thread !== room.thread && kept.thread !== next.thread);
  const kept = room.left ? [...others, { thread: room.thread, left: room.left }].slice(-KEPT_DESKS) : others;
  const back = room.kept.find((one) => one.thread === next.thread)?.left ?? null;
  return { ...next, left: back, kept };
}

/** Every move of the right side starts from this: nothing at the right asks for a keyboard any more. */
const RIGHT_CLEARED = { answer: null, reply: null, seek: null, settings: null, week: false, now: false, automation: null } as const;

/**
 * A bot's tile pressed (B7): its room, its right side as it was left (`side`, operator 2026-12-04), 개요 where nothing
 * was open, with the left of that side as this window left it. A side an older Hide kept on a session comes back on
 * 개요, since a session no longer stands at the right (operator decision 2026-12-09). The same bot's room stays as it is.
 */
export function openBot(room: DeskRoomWindow, bot: string, side?: DeskBotSide): DeskRoomWindow {
  if (room.bot === bot) return room;
  return withLeft(room, { ...room, ...RIGHT_CLEARED, bot, thread: side?.thread ?? null });
}

/**
 * Whether `left` has something to show with `tabs` on its desk (B6, B18; operator, thread #94, 2026-12-11): a session,
 * a tree, 볼 것 all or a tab, or anything at all when the operator opened it, which then stands on the thread's list.
 */
function leftHolds(left: DeskLeft, tabs: number): boolean {
  return left.opener === "operator" || left.session !== null || left.tree !== null || left.views || tabs > 0;
}

/**
 * Whether the left is drawn: not folded, and holding something (`leftHolds`). A left opened for a tab the core has not
 * put on the desk yet is drawn once the tab comes.
 */
export function deskShown(room: DeskRoomWindow, tabs: number): boolean {
  return room.left !== null && leftHolds(room.left, tabs);
}

/**
 * The last tab of the desk in front closed (B6, B18), as the core's desk of the room's thread says: a left opened for
 * what it showed and showing nothing else now folds, as its `✕` folds it; one the operator opened stays on its list.
 */
export function closeLastTab(room: DeskRoomWindow): DeskRoomWindow {
  return room.left !== null && !leftHolds(room.left, 0) ? hideDesk(room) : room;
}

/** `pane` remembered as opened at `left`, the newest, once. */
function withOpened(opened: readonly string[], pane: string): readonly string[] {
  if (opened[opened.length - 1] === pane) return opened;
  return [...opened.filter((one) => one !== pane), pane].slice(-OPENED_PANES);
}

/** The session the left shows, while it shows one. */
export function leftSession(room: DeskRoomWindow): string | null {
  return room.left?.session?.pane ?? null;
}

/**
 * A session opened in the room (B2, B3, B36; operator decisions 2026-12-09, thread #66, and 2026-12-11, thread #94):
 * it stands at the left, whatever stands at the right staying there, on its terminal whatever way in opened it, unless
 * `terminal` picks (a mission node's `대화` its conversation); the session the left already shows stays as it shows, the
 * operator's `⌘J` kept, unless `terminal` picks. A tree of another session's checkout is not this one's, so that column
 * closes; a project's tree stays. `answer` asks for the keyboard where the session is answered (`DeskRoomWindow.answer`).
 */
export function openSession(room: DeskRoomWindow, pane: string, options: { answer?: boolean; terminal?: boolean } = {}): DeskRoomWindow {
  const answer = options.answer ? pane : null;
  const left = room.left;
  if (left?.session?.pane === pane) {
    const terminal = options.terminal ?? left.session.terminal;
    if (room.answer === answer && left.session.terminal === terminal) return room;
    return { ...room, answer, left: { ...left, session: { pane, terminal } } };
  }
  const tree = left?.tree && "pane" in left.tree ? null : (left?.tree ?? null);
  return { ...room, left: { ...(left ?? LEFT_OPENED), session: { pane, terminal: options.terminal ?? true }, tree, views: false, opened: withOpened(left?.opened ?? [], pane) }, answer, reply: null };
}

/**
 * `⚙` in the room's head, or a tile's `봇 설정` or `이름 바꾸기` (drawing ⑪): the settings stand at the right in the room
 * of the bot they edit, with the left of the room's own desk. A new bot is made in a window over the screen in front
 * (`ui.botCreate`, mission-132), never in a room.
 */
export function openSettings(room: DeskRoomWindow, open: BotSettingsOpen): DeskRoomWindow {
  return withLeft(room, { ...room, ...RIGHT_CLEARED, bot: open.id, thread: null, settings: open });
}

/**
 * A thread opened at the right on its replies (B11, B12, B14, B54), with its desk's left as this window left it; given
 * its bot, that bot's room comes forward (PRD Hide Bot 2 B7, B18).
 */
export function openThread(room: DeskRoomWindow, thread: number, bot: string = room.bot, options: { reply?: boolean; item?: number } = {}): DeskRoomWindow {
  const reply = options.reply ? thread : null;
  // A source chip's press goes to its item each time, so it is a new seek even on the thread already open (B10).
  const seek = options.item === undefined ? null : { thread, item: options.item };
  if (room.thread === thread && room.bot === bot && room.settings === null && room.automation === null) {
    if (seek) return { ...room, seek, ...(reply === null ? {} : { reply }) };
    return reply === null || room.reply === reply ? room : { ...room, reply };
  }
  return withLeft(room, { ...room, ...RIGHT_CLEARED, bot, thread, reply, seek });
}

/** The thread's replies went to the item a source chip asked for (`seek`), or could not: nothing goes there again. */
export function takeSeek(room: DeskRoomWindow, seek: NonNullable<DeskRoomWindow["seek"]>): DeskRoomWindow {
  return room.seek === seek ? { ...room, seek: null } : room;
}

/** The reply box of `thread` took the keyboard a press asked for: nothing takes it again. */
export function takeReply(room: DeskRoomWindow, thread: number): DeskRoomWindow {
  return room.reply === thread ? { ...room, reply: null } : room;
}

/**
 * `터미널 ⌘J` on the session at the left: its terminal in place of its conversation, or the conversation again, whose
 * box then takes the keyboard (`answer`). With no session at the left it does nothing.
 */
export function toggleTerminal(room: DeskRoomWindow): DeskRoomWindow {
  const left = room.left;
  if (!left?.session) return room;
  const { pane, terminal } = left.session;
  return { ...room, left: { ...left, session: { pane, terminal: !terminal } }, answer: terminal ? pane : null };
}

/** The session's terminal can no longer stand at the left (it sleeps, or its pane is gone): the conversation does. */
export function endTerminal(room: DeskRoomWindow): DeskRoomWindow {
  const left = room.left;
  return left?.session?.terminal ? { ...room, left: { ...left, session: { ...left.session, terminal: false } } } : room;
}

/**
 * The press for `pane` ends: its box took the keyboard, or its pane is no longer a live session (closed, or gone
 * before its box stood). Either way nothing takes it again.
 */
export function takeAnswer(room: DeskRoomWindow, pane: string): DeskRoomWindow {
  return room.answer === pane ? { ...room, answer: null } : room;
}

/**
 * What stands at Desk's right: the bot settings, an automation's detail, `개요 › 지금` or the thread open there, else
 * 개요 unless the operator folded this bot room's (`desk.lane.bot_sides`, `▯|`), else nothing and Desk's chat takes the
 * room's width; `지금` stands with 개요 folded too, and its `‹ 개요` unfolds it. A session never stands there: it opens
 * at the left (operator decision 2026-12-09, thread #66).
 */
export type RightSide = "settings" | "automation" | "now" | "thread" | "glance" | null;

export function rightSide(room: DeskRoomWindow, folded: boolean): RightSide {
  if (room.settings !== null) return "settings";
  if (room.automation !== null) return "automation";
  if (room.now) return "now";
  if (room.thread !== null) return "thread";
  return folded ? null : "glance";
}

/**
 * The conversation ⌘F finds in on Hide Bot's screen (mission-132 `find`): with the keyboard in the right side
 * (`focusedPlace`), the thread standing there; with it in the session at the left, that session; anywhere else, and
 * while the bot settings stand at the right, the room's posts.
 */
export type DeskFind = { bot: BotConversation } | { session: string };

export function deskFindPlace(room: DeskRoomWindow, where: "side" | "left" | null): DeskFind {
  if (where === "side" && rightSide(room, true) === "thread" && room.thread !== null) return { bot: { thread: room.thread } };
  const session = leftSession(room);
  if (where === "left" && session !== null) return { session };
  return { bot: { room: room.bot } };
}

/** A find's conversation by name, as its bar's test mark names it: `room:<bot>`, `thread:<n>` or `session:<pane>`. */
export function deskFindName(place: DeskFind): string {
  if ("session" in place) return `session:${place.session}`;
  return "thread" in place.bot ? `thread:${place.bot.thread}` : `room:${place.bot.room}`;
}

/** Whether two finds are over the same conversation. */
export function sameDeskFind(a: DeskFind | null, b: DeskFind | null): boolean {
  return a !== null && b !== null && deskFindName(a) === deskFindName(b);
}

/** Whether the find section is a find over `bot`. */
export function findsIn(find: { bot?: BotConversation } | null | undefined, bot: BotConversation): boolean {
  return find?.bot !== undefined && deskFindName({ bot: find.bot }) === deskFindName({ bot });
}

/**
 * Something opened on the desk in front (B9-B11, B14): the left shows the desk with every tab it holds, in place of a
 * session there, its tree column staying.
 */
export function showDesk(room: DeskRoomWindow): DeskRoomWindow {
  const left = room.left;
  if (left !== null && left.session === null && !left.views) return room;
  return { ...room, left: { ...(left ?? LEFT_OPENED), session: null, views: false }, answer: left?.session && room.answer === left.session.pane ? null : room.answer };
}

/**
 * `볼 것 N` pressed on the thread's list, or its `이전 N개 ›` (operator decision 2026-12-09, thread #66): 볼 것 all, as
 * picture cards, in the content's place, a session there giving way.
 */
export function showViews(room: DeskRoomWindow): DeskRoomWindow {
  const left = room.left ?? LEFT_OPENED;
  if (room.left !== null && left.views) return room;
  return { ...room, left: { ...left, session: null, views: true }, answer: left.session && room.answer === left.session.pane ? null : room.answer };
}

/**
 * ⌘E, or a thread head's panel toggle (operator decisions 2026-11-27 and 2026-12-09, thread #66; operator, thread #94,
 * 2026-12-11): the left drawn folds; else the operator opens it, a thread's standing on its list beside the desk's tabs
 * whether it holds any or not. The room's own desk has no list, so it opens only on the tabs it holds, and with none
 * nothing opens.
 */
export function toggleLeft(room: DeskRoomWindow, tabs: number): DeskRoomWindow {
  if (deskShown(room, tabs)) return hideDesk(room);
  if (room.thread === null) return tabs > 0 ? showDesk(room) : room;
  return { ...room, left: { ...(room.left ?? LEFT_OPENED), opener: "operator" } };
}

/**
 * `×` on a line of the thread's list (decision D-C): an ended session's row, whose record stays where it is, or a 볼 것
 * line, whose View stays open where it stands and whose file stays as it is; the line's key (`listKey` in
 * `threadList.ts`) is kept with the left, so with no left open there is no line to clear.
 */
export function clearFromList(room: DeskRoomWindow, key: string): DeskRoomWindow {
  const left = room.left;
  if (left === null || left.cleared.includes(key)) return room;
  return { ...room, left: { ...left, cleared: [...left.cleared, key].slice(-CLEARED_LINES) } };
}

/** Cleared lines whose View changed since (`staleListKeys`): let go, so that View's line stays on the list. */
export function forgetFromList(room: DeskRoomWindow, keys: readonly string[]): DeskRoomWindow {
  const left = room.left;
  if (left === null || !keys.some((key) => left.cleared.includes(key))) return room;
  return { ...room, left: { ...left, cleared: left.cleared.filter((key) => !keys.includes(key)) } };
}

/**
 * A file the desk's own agent opened while this window shows the room (B35): it shows the desk, unless the operator
 * reads a session at the left, which it does not take away; the tab waits on its desk until something next opens there.
 */
export function agentShowDesk(room: DeskRoomWindow): DeskRoomWindow {
  return room.left?.session ? room : showDesk(room);
}

/** `✕`, Escape or a press on the dimmed outside: the left folds, the desk's tabs staying and the thread at the right (B18). */
export function hideDesk(room: DeskRoomWindow): DeskRoomWindow {
  if (room.left === null) return room;
  const session = room.left.session?.pane ?? null;
  return { ...room, left: null, answer: session !== null && room.answer === session ? null : room.answer };
}

/** `⤢` (B40): the left covers Desk's chat whole, or goes back to its width. */
export function toggleExpanded(room: DeskRoomWindow): DeskRoomWindow {
  return room.left === null ? room : { ...room, left: { ...room.left, expanded: !room.left.expanded } };
}

/**
 * `파일 ⇧⌘E` on the session at the left (B37): the tree column of its checkout at the left's edge, or that column
 * closed when it shows. Only a session's checkout has one, so with no session at the left it does nothing.
 */
export function toggleExplorer(room: DeskRoomWindow): DeskRoomWindow {
  const left = room.left;
  if (!left?.session) return room;
  const pane = left.session.pane;
  const open = left.tree !== null && "pane" in left.tree && left.tree.pane === pane;
  return { ...room, left: { ...left, tree: open ? null : { pane } } };
}

/**
 * A project's `파일` on a thread's head (Doop 12-04 ⑨, 3) or on its row of 개요's `프로젝트` (drawing ⑪ ②): the tree
 * column of `project`'s folder at the left's edge, or that column closed when it already lists that project, a left
 * then holding nothing else folding (`leftHolds`), and a thread's the operator opened giving the column back to its
 * list; another tree switches to this one. With the bot settings or an automation at the right it does nothing.
 */
export function toggleProjectFiles(room: DeskRoomWindow, project: string, tabs: number): DeskRoomWindow {
  if (room.settings !== null || room.automation !== null) return room;
  const left = room.left ?? LEFT_OPENED;
  const open = left.tree !== null && "project" in left.tree && left.tree.project === project;
  if (!open) {
    // The thread remembers the project it opened (mission-152), the newest last.
    const picks = [...room.picks.filter((one) => one.thread !== room.thread), { thread: room.thread, project }].slice(-KEPT_DESKS);
    return { ...room, left: { ...left, tree: { project } }, picks };
  }
  const closed = { ...left, tree: null };
  return leftHolds(closed, tabs) ? { ...room, left: closed } : hideDesk(room);
}

/**
 * What a thread's `파일` does when pressed (operator decision 2026-12-12, mission-152), one rule for every way in: the
 * list column head's folder, its folded rail's, the head row's `파일` and ⇧⌘E. `folders` are the projects the thread
 * touched that the catalog lists, by id. None: nothing to show (`none`, the button dimmed). A project's tree standing
 * in the column: that project, which the press closes. One project, or the one this thread remembers (`picks`) while
 * it is still listed: that project, which the press opens. Several and none remembered: `pick`, the menu to choose.
 */
export type ThreadFilesPress = { kind: "none" } | { kind: "toggle"; project: string } | { kind: "pick" };

export function threadFilesPress(room: Pick<DeskRoomWindow, "thread" | "left" | "picks">, folders: readonly string[]): ThreadFilesPress {
  if (folders.length === 0) return { kind: "none" };
  const tree = room.left?.tree ?? null;
  if (tree !== null && "project" in tree) return { kind: "toggle", project: tree.project };
  const remembered = threadPick(room, folders);
  if (folders.length === 1) return { kind: "toggle", project: folders[0]! };
  return remembered === null ? { kind: "pick" } : { kind: "toggle", project: remembered };
}

/** The project this thread remembers opening, while `folders` still lists it; null for none. */
export function threadPick(room: Pick<DeskRoomWindow, "thread" | "picks">, folders: readonly string[]): string | null {
  const pick = room.picks.find((one) => one.thread === room.thread)?.project ?? null;
  return pick !== null && folders.includes(pick) ? pick : null;
}

/** `left` with its session and its tree following the pane a gone session runs in now; the same value when none moved. */
function leftFollowing(left: DeskLeft, moved: readonly DeskMoved[]): DeskLeft {
  const live = (pane: string) => livePane(moved, pane);
  const session = left.session && live(left.session.pane) !== left.session.pane ? { pane: live(left.session.pane), terminal: false } : left.session;
  const tree = left.tree && "pane" in left.tree && live(left.tree.pane) !== left.tree.pane ? { pane: live(left.tree.pane) } : left.tree;
  const movedOpened = left.opened.some((pane) => live(pane) !== pane);
  const opened = movedOpened ? [...new Set(left.opened.map(live))] : left.opened;
  return session === left.session && tree === left.tree && opened === left.opened ? left : { ...left, session, tree, opened };
}

/**
 * The room once a gone session runs again in another pane (`desk_jobs.moved`, one `이어서 하기` resumed): every left,
 * the one shown and the ones kept for other threads, follows it, its session and its tree's checkout being that pane,
 * so its files, terminal and input reach the live session whenever its thread comes back.
 */
export function followMoved(room: DeskRoomWindow, moved: readonly DeskMoved[]): DeskRoomWindow {
  // A press names a live pane: one whose pane is gone ends there, and the pane the session resumes in takes nothing from it.
  const answer = room.answer !== null && livePane(moved, room.answer) !== room.answer ? null : room.answer;
  const left = room.left === null ? null : leftFollowing(room.left, moved);
  let keptMoved = false;
  const kept = room.kept.map((one) => {
    const followed = leftFollowing(one.left, moved);
    if (followed === one.left) return one;
    keptMoved = true;
    return { ...one, left: followed };
  });
  if (left === room.left && !keptMoved && answer === room.answer) return room;
  return { ...room, answer, left, kept: keptMoved ? kept : room.kept };
}

/** 개요's `최근 7일` line (mission-134 decision 11): the week's detail stands in 개요's place; only while 개요 stands at the right. */
export function openWeek(room: DeskRoomWindow): DeskRoomWindow {
  return room.thread === null && room.settings === null && room.automation === null && !room.week && !room.now ? { ...room, week: true } : room;
}

/**
 * The head's counts or 개요's first line (operator decision 2026-12-10, thread #85): `개요 › 지금` stands at the right in
 * 개요's place, whatever stood there (a thread, the bot settings, an automation, the week's detail, nothing with 개요
 * folded), with the left of the room's own desk, as `‹ 개요` brings it; `‹ 개요` goes back to 개요.
 */
export function openNow(room: DeskRoomWindow): DeskRoomWindow {
  if (room.now) return room;
  return withLeft(room, { ...room, ...RIGHT_CLEARED, thread: null, now: true });
}

/**
 * An automation pressed inside the room (mission-135 bot-side-automation): its detail stands at the right, where 개요 or
 * a thread stood, with the left of the room's own desk, as the bot settings stand; `‹ 개요` goes back.
 */
export function openAutomationSide(room: DeskRoomWindow, automation: string): DeskRoomWindow {
  if (room.automation === automation) return room;
  return withLeft(room, { ...room, ...RIGHT_CLEARED, thread: null, automation });
}

/** `편집` inside the room: the automation's form in a dialog over the bot's screen, or that dialog put away (`null`). */
export function editAutomationOver(room: DeskRoomWindow, automation: string | null): DeskRoomWindow {
  return room.editing === automation ? room : { ...room, editing: automation };
}

/**
 * `‹ 개요` or a thread's `✕` (B6, B11): 개요 stands at the right again, with the left of the room's own desk as it was
 * left (B13). The left never closes a thread, nor a thread closing a session the room's own desk shows.
 */
export function closeSide(room: DeskRoomWindow): DeskRoomWindow {
  if (room.thread === null && room.settings === null && room.automation === null && !room.week && !room.now) return room;
  return withLeft(room, { ...room, ...RIGHT_CLEARED, thread: null });
}

/**
 * The room left for another screen (operator decision 2026-11-27): the right side stays for the operator's return, and
 * every left, which floats over the room, is folded, a session there with it; a `답하기` press its box has not taken
 * yet is let go with the room, and a session's terminal goes back to its tab.
 */
export function leaveRoom(room: DeskRoomWindow): DeskRoomWindow {
  return room.left !== null || room.answer !== null || room.reply !== null || room.seek !== null || room.kept.length > 0 || room.picks.length > 0 || room.settings !== null || room.week || room.now || room.automation !== null || room.editing !== null ? { ...room, left: null, answer: null, reply: null, seek: null, kept: [], picks: [], settings: null, week: false, now: false, automation: null, editing: null } : room;
}

/**
 * Whether `written`, a file as a session's call typed it, names the View
 * `made` opened (B16): only an absolute path, the same file once `.` and
 * `..` are read. A relative spelling names nothing, since the folder the
 * call read it from may not be the pane's (the agent can `cd` first), and a
 * file of the same name elsewhere would be taken for it. A View's path is
 * spelled as the wire spells it, `/` between names on every system, so a
 * Windows device's backslashes are read as `/` and its drive letter in
 * either case (docs/ARCHITECTURE.md, The platform layer).
 */
export function namesView(made: DeskOutput, written: string): boolean {
  if (made.path === null) return false;
  const windows = /^[A-Za-z]:\//u.test(made.path) || made.path.startsWith("//");
  const wire = windows ? written.replaceAll("\\", "/") : written;
  if (!absolutePathRoot(wire)) return false;
  const full = normalize(wire);
  return windows ? full.toLowerCase() === made.path.toLowerCase() : full === made.path;
}

/** An address that names its scheme, so it is the same page whatever folder the call ran in. */
const SCHEMED = /^[a-z][a-z0-9+.-]*:\/\//iu;

/**
 * The output a session's own line names, as its card lists it when it does. A line whose call's answer named its View
 * (`viewId`, the View id `hide browser|file|diff open` printed) is that View and no other. A line with no such answer
 * (a refused open, an older reader) is the card's output only when its words name one alone: the same id, an address
 * with its scheme, or an absolute path; a relative spelling or a host without a scheme stays the words it typed, since
 * reading it again could take another View for it (wrongly linked is worse than not linked).
 * A line the card does not list names a file as the session typed it, read where the session runs (B27): a relative
 * spelling under the session's own folder (`folder`, its pane's folder), and with that session's device and checkout
 * when they are another machine's; read without them it would go to this machine's boundary, which refuses a path of
 * another machine's checkout.
 */
export function outputNamed(listed: readonly DeskOutput[], output: DeskOutput, place: { device: string; checkout: string; folder: string } | null, node: string, viewId: string | null = null): DeskOutput {
  const made = viewId !== null
    ? listed.find((one) => one.id === viewId)
    : listed.find((one) => one.id === output.id || (output.url !== null && SCHEMED.test(output.url) && one.url === output.url) || (output.path !== null && namesView(pageAsFile(one), output.path)));
  if (made) return pageAsFile(made);
  if (!place || output.path === null || output.device_id !== null) return output;
  const path = absolutePathRoot(place.folder) ? underFolder(place.folder, output.path) : output.path;
  if (place.device !== node) return { ...output, path, device_id: place.device, checkout: place.checkout };
  return path === output.path ? output : { ...output, path };
}


/**
 * A listed page that shows a file (its address is `file:`) as that file, so a session's line draws it as a document
 * and reads it where the View's checkout is, as a page typed by its path is (`viewOutput` in `threadView.ts`); its id,
 * label and place stay the View's.
 */
function pageAsFile(made: DeskOutput): DeskOutput {
  const file = made.kind === "page" && made.url !== null ? fileAddressPath(made.url) : null;
  return file === null ? made : { ...made, path: file, url: null };
}

/**
 * The panels' first widths before the operator drags one, and their floors
 * (B24), in CSS pixels. The desk's first width reaches left over the
 * sidebar until `panelMargin` of the window is left (Doop ③-다); `strip` is
 * a thread's width in a narrow room (`--size-rail`).
 */
export const DESK_WIDTHS = { session: 500, panelMargin: 140, sessionMin: 360, viewMin: 360, chatMin: 420, strip: 48 } as const;

/**
 * The widths the room draws (B22-B24): the remembered ones, else the first
 * ones. `available` is the room's own width and `reach` the window's width
 * left of it, the sidebar, which the floating left may cover. The left's
 * width gives way first, down to its floor; while the left shows (`desk`),
 * the right side then gives way down to its own floor so the left's floor
 * fits beside it, over the sidebar too (operator decision 2026-12-09); with no room for both floors the desk
 * covers Desk's place whole, and a side that has a strip (`strip`, a thread's) shrinks to it (`stripped`). A session panel that would leave Desk's chat
 * under its floor floats over the chat.
 */
export function roomWidths(available: number, reach: number, stored: { view_width: number | null; session_width: number | null }, session: boolean, desk = false, strip: number | null = null): { session: number; view: number; viewMax: number; panelCovers: boolean; sessionFloats: boolean; stripped: boolean } {
  const sessionWant = Math.max(DESK_WIDTHS.sessionMin, stored.session_width ?? DESK_WIDTHS.session);
  const yields = desk ? available + reach - DESK_WIDTHS.viewMin : available;
  const sessionWidth = session ? Math.min(sessionWant, Math.max(DESK_WIDTHS.sessionMin, Math.min(available, yields))) : 0;
  const sessionFloats = session && available - sessionWidth < DESK_WIDTHS.chatMin;
  const left = available - sessionWidth;
  const viewMax = Math.max(0, left + reach);
  const viewWant = Math.max(DESK_WIDTHS.viewMin, stored.view_width ?? viewMax - DESK_WIDTHS.panelMargin);
  const panelCovers = viewMax < DESK_WIDTHS.viewMin;
  // Too narrow for both floors, a side that can shrink to its strip does (a thread, `‹` bringing it back), so the left
  // takes the rest of the room's width (operator decision 2026-12-09, thread #66, frame 2 좁은 창).
  // A room not measured yet (0 wide) shrinks nothing. The left reaches over the sidebar too, as it does at its first
  // width, so a narrow window gives it the window's width less the strip.
  if (panelCovers && desk && session && strip !== null && available > strip) return { session: strip, view: Math.max(0, available - strip + reach), viewMax, panelCovers, sessionFloats: false, stripped: true };
  const view = panelCovers ? Math.max(0, left) : Math.min(viewWant, viewMax);
  return { session: sessionWidth, view, viewMax, panelCovers, sessionFloats, stripped: false };
}

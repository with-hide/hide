// Desk's room in this window (PRD desk-2-ui D-01, D-05; PRD desk-own-desk D-02, D-03, D-05, D-16; operator decision
// 2026-12-09, thread #66): what stands at the room's right (a thread, 개요, the bot settings or an automation), and what
// the left shows over the room as one value (`DeskLeft`): the desk of the thread in front (its View tabs, the core's,
// `desk_view`, `deskDesk.ts`) or one session, with a file tree column at its left edge or not. Opening at the left
// never closes the thread at the right, and closing the left never closes the thread. Each thread keeps its left as
// it was left (`kept`), and leaving the room folds every left. The core keeps the right side's and the desk's widths
// and each bot room's right side (`desk.lane`, `deskSides.ts`).

import { livePane } from "./desk";
import type { ThreadStart } from "./deskBoxes";
import type { DeskPicture } from "./deskDesk";
import type { PreviewImage } from "./components/conversation/image-preview";
import type { BotConversation, DeskBotSide, DeskMoved, DeskOutput } from "./snapshot";
import { absolutePathRoot, fileAddressPath, normalize, underFolder, windowsPath, wireKey } from "./terminalLinks";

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
   * The new thread being written at the right, by the message it starts from (contract B6, drawing 07): no number and no
   * session yet, its words its own box's (`startBox`). The first send turns it into `thread` (`sentStart`).
   */
  start: ThreadStart | null;
  /**
   * Which of the room's two boxes the cursor is in, the other dimmed (contract B21): the conversation's in the centre or the
   * right side's. It is the box the cursor was last in, so reading and selecting words leaves it; with no box at the right
   * the centre's stands undimmed whatever it says (`activeBox`). `boxes` keeps each bot's, so a bot comes back to the box it was left in.
   */
  box: TalkSide;
  boxes: Readonly<Record<string, TalkSide>>;
  /**
   * The box a press gave the keyboard to and that has not taken it yet (`takeKeyboard`): a thread's line anywhere, a dimmed
   * box, `✕`, a bot opened; any other open or leaving the room lets it go.
   */
  keyboard: TalkSide | null;
  /**
   * The item of `thread` the right side or the centre was asked to go to and has not shown yet (PRD bot-thread-analysis
   * B10, B15; contract B23): the conversation reads back to it, brings it to the middle and lights it once (`takeSeek`).
   * `exact` is the item itself, as `대화에서 보기` goes to the message a thread started from; without it, as a record line's
   * source chip goes, the reply that answers it. Any other open, a close or leaving the room lets it go.
   */
  seek: { thread: number; item: number; exact?: true } | null;
  /**
   * The lefts of the other desks this window moved away from, each by its thread (null for the room's own), the one
   * left last at the end: a move back shows it again as it was, a session there on its conversation, and a desk not
   * listed comes back folded (operator decisions 2026-12-04, 2026-12-09). Leaving the room folds them all.
   */
  kept: readonly KeptLeft[];
  /**
   * The project each thread's `파일` last opened the tree of, by thread, the newest last (operator decision 2026-12-12,
   * mission-152): in a thread that touched several projects the next `파일` opens it at once, rather than asking again.
   * The room's own entry (null) is the project last folded or unfolded in 파일's explorer, after which the start folder
   * no longer unfolds by itself (`filesProject`). Kept with the lefts, so leaving the room forgets them with those.
   */
  picks: readonly KeptPick[];
  /**
   * The bot settings standing over the right panel, its tabs under them (drawing ⑪, operator decision 2026-12-04; B3): a
   * new bot's, or one bot's, its name field taking the keyboard for `이름 바꾸기`. Null otherwise: any other open in the
   * panel, their `‹`, Escape and leaving the room close them, and the tab in front stands again.
   */
  settings: BotSettingsOpen | null;
  /**
   * The tab in front of the right panel (mission-168, Doop `RoomPanelTabs`, frames 1, 17, 20): 개요, 스레드, 파일 or
   * 자동화. The core keeps it with the room's side (`desk.lane.bot_sides`), so a room comes back on it.
   */
  tab: PanelTab;
  /**
   * The tab an open brought 파일 in front over (design.md, Where a press opens: ✕ returns the side to what it showed),
   * which the 파일 tab's last tab or its session closing brings back; null when the operator chose 파일 or any other tab
   * came in front since.
   */
  back: PanelTab | null;
  /**
   * What the 스레드 tab holds while another tab is in front (frame 20, 탭을 바꿔도 스레드는 그대로): its thread or its new
   * thread being written, which stands again when the tab comes back. `thread` and `start` are only ever what stands at
   * the right now, so a thread's desk is in front only while it shows.
   */
  shelf: { thread: number | null; start: ThreadStart | null } | null;
  /**
   * Where the 스레드 tab's list was left (mission-168 T1, frame 20): its words and its scroll, which it comes back to when
   * `‹` closes a thread over it or its tab comes in front again; another room's starts at its top. What it lists, its
   * filters, the core keeps per bot.
   */
  threadsList: ThreadsListPlace;
  /** The page of 개요 that stands in its tab (`최근 7일`); null for 개요 itself. Its `‹` and leaving the room close it. */
  page: GlancePage | null;
  /** Grows with each press of the head's counts (contract B19), which brings 개요 to its top wherever it was scrolled to. */
  top: number;
  /**
   * The panel opened in this window over its fold (`▯`, the core's per bot) or, in a room too narrow for both, over the
   * conversation (drawing 13): every open in it sets this, and the panel's `▯` or `✕` lets it go (`panelFolded`).
   */
  shown: boolean;
  /** The panel widened over the conversation (`⤢`), or at its width. */
  wide: boolean;
  /**
   * The automation whose detail stands in the 자동화 tab (mission-135 bot-side-automation, operator 2026-12-07; B73): a
   * press on an automation inside the room (a card, a reply's automation chip) keeps the operator in the bot
   * (`openAutomation` in `actions.ts` decides). Its `‹`, its removal and leaving the room close it; it is not kept with
   * the room's side.
   */
  automation: string | null;
  /** The automation whose form stands in a dialog over the bot's screen (`편집` inside the room), with 지침 focused for a card's `고치기` (`task`); leaving the room closes it. */
  editing: { id: string; task: boolean } | null;
  /**
   * The picture open beside where it was pressed (design.md, Where a press opens, rule 1; operator 2026-12-22): one pressed
   * in the conversation in the panel's place, one pressed in a thread at the thread's left; its ✕, Escape and leaving the
   * room close it.
   */
  picture: RoomPicture | null;
};

/** A picture open in the room: a checkout's image file (`file`) or the pictures one message showed (`images`, at `at`), and where it was pressed. */
export type RoomPicture = { from: PressPlace } & ({ file: DeskPicture } | { images: readonly PreviewImage[]; at: number });

/** A page of 개요: `최근 7일` (mission-134 decision 11). */
export type GlancePage = "week";

/** The right panel's tabs (mission-168, Doop `RoomPanelTabs`), in the order its head draws them. */
export const PANEL_TABS = ["overview", "threads", "files", "automations"] as const;
export type PanelTab = (typeof PANEL_TABS)[number];

/** Where the 스레드 tab's list was left: the words it finds and how far it was scrolled. */
export type ThreadsListPlace = { find: string; scroll: number };

/** The 스레드 tab's list at its top, finding nothing. */
export const LIST_TOP: ThreadsListPlace = { find: "", scroll: 0 };

/**
 * What a press opens, by kind (design.md, Where a press opens; frame 13): a thread or a new thread, the talk from outside,
 * a file, page, session, mission map or pull request (`desk`), a picture, an automation, or 개요 itself (the head's
 * counts, `최근 7일`).
 */
export type PanelOpen = "thread" | "start" | "outside" | "desk" | "picture" | "automation" | "overview";

/**
 * Where the press was made: in the bot's conversation or a tab of the panel (`room`: 개요, the 파일 tab's own list, ⌘K
 * too), or in a thread or a new thread standing in the panel (`thread`, `pressPlace`).
 */
export type PressPlace = "room" | "thread";

/** Where an open lands: a tab of the panel, the left over the conversation beside the thread, or the picture viewer where it was pressed. */
export type OpensIn = PanelTab | "left" | "picture";

/**
 * The one rule of where a press opens what it names (design.md, Where a press opens; frame 13): a picture in its own
 * view beside where it was pressed, the panel's place from the room and the thread's left from a thread, no tab moving
 * (rule 1, `showPicture`); a file, page, session, mission
 * map or pull request on the side opposite the one talked in (rule 2), in 파일 from the room, so a row of the 파일
 * tab's list opens inside it too (rule 3), and at the thread's left from a thread, the thread staying; a thread, the
 * talk from outside, an automation or 개요 in its own tab from anywhere.
 */
const OPENS_IN = {
  thread: { room: "threads", thread: "threads" },
  start: { room: "threads", thread: "threads" },
  outside: { room: "threads", thread: "threads" },
  desk: { room: "files", thread: "left" },
  picture: { room: "picture", thread: "picture" },
  automation: { room: "automations", thread: "automations" },
  overview: { room: "overview", thread: "overview" },
} as const satisfies Readonly<Record<PanelOpen, Readonly<Record<PressPlace, OpensIn>>>>;

/** Where `open` pressed `from` opens (`OPENS_IN`): the one place that decides it. */
export function tabFor<O extends PanelOpen, P extends PressPlace>(open: O, from: P): (typeof OPENS_IN)[O][P] {
  const row: Readonly<Record<PressPlace, OpensIn>> = OPENS_IN[open];
  return row[from] as (typeof OPENS_IN)[O][P];
}

/** Where a press in `room` is made: in a thread while a thread or a new thread stands in the panel, else in the room. */
export function pressPlace(room: Pick<DeskRoomWindow, "thread" | "start" | "tab" | "settings">): PressPlace {
  return room.thread !== null || (room.start !== null && room.tab === "threads" && room.settings === null) ? "thread" : "room";
}

/** The centre (a bot's lasting conversation) or the room's right side, each with its one box. */
export type TalkSide = "centre" | "side";

/** What the bot settings at the right edit: a new bot, or bot `id`, its name selected for `이름 바꾸기`. */
export type BotSettingsOpen = { id: string; rename?: boolean };

/** A left kept for its desk: the thread whose desk it is (null for the room's own, which 파일 shows) and what it showed. */
export type KeptLeft = { thread: number | null; left: DeskLeft };

/** The lefts a window keeps; past it the one left longest ago comes back folded. */
const KEPT_DESKS = 32;

/** A thread's remembered project: the thread (null for the room's own) and the project's catalog id. */
export type KeptPick = { thread: number | null; project: string };

/** The default bot's id, Hide (`hide_core::desk::bots::DEFAULT_BOT`). */
export const DEFAULT_BOT = "hide";

/** A bot's room as it starts, or as another bot's room finds it: 개요 in front, nothing set aside, nothing open in a tab. */
const ROOM_FRESH = { tab: "overview", back: null, picture: null, shelf: null, threadsList: LIST_TOP, page: null, automation: null, settings: null, shown: false, wide: false } as const;

export const DESK_ROOM_CLOSED: DeskRoomWindow = { bot: DEFAULT_BOT, thread: null, start: null, left: null, answer: null, box: "centre", boxes: {}, keyboard: "centre", seek: null, kept: [], picks: [], top: 0, editing: null, ...ROOM_FRESH };

/**
 * `next`, a move of the right side from `room`, with each desk's left as it was left (operator decisions 2026-12-04,
 * 2026-12-09): a move to another thread's desk keeps this one's left whole, a session there on its conversation or its
 * terminal, and shows the other's as this window left it, folded when it never showed; a move that keeps the thread
 * leaves the left as it is.
 */
function withLeft(room: DeskRoomWindow, next: DeskRoomWindow): DeskRoomWindow {
  if (room.thread === next.thread) return next;
  const back = room.kept.find((one) => one.thread === next.thread)?.left ?? null;
  const others = room.kept.filter((kept) => kept.thread !== next.thread && (room.left === null || kept.thread !== room.thread));
  const kept = room.left ? [...others, { thread: room.thread, left: room.left }].slice(-KEPT_DESKS) : others;
  return { ...next, left: back, kept };
}

/** Every open in the panel starts from this: nothing in it asks for a keyboard any more, and it shows. */
const RIGHT_CLEARED = { answer: null, keyboard: null, seek: null, start: null, settings: null, shown: true } as const;

/** `room` with box `side` the one the cursor is in, kept for its bot; `keyboard` gives it the cursor too. */
function inBox(room: DeskRoomWindow, side: TalkSide, keyboard: boolean): DeskRoomWindow {
  return { ...room, box: side, boxes: room.boxes[room.bot] === side ? room.boxes : { ...room.boxes, [room.bot]: side }, keyboard: keyboard ? side : null };
}

/** Whether the right side has a box of its own: a thread's, or a new thread's being written, with no settings over it. */
export function sideTalks(room: Pick<DeskRoomWindow, "thread" | "start" | "settings">): boolean {
  return room.settings === null && (room.thread !== null || room.start !== null);
}

/**
 * The dimmed box pressed, reached with Tab or given a dropped file (contract B21): it takes the cursor where its words were
 * left, the other dimming. A box that takes the cursor by itself says so with `keyboard` false.
 */
export function enterBox(room: DeskRoomWindow, side: TalkSide, keyboard = true): DeskRoomWindow {
  if (side === "side" && !sideTalks(room)) return room;
  if (room.box === side && !keyboard) return room;
  return inBox(room, side, keyboard);
}

/** The box `side` took the keyboard a press asked for: nothing takes it again. */
export function takeKeyboard(room: DeskRoomWindow, side: TalkSide): DeskRoomWindow {
  return room.keyboard === side ? { ...room, keyboard: null } : room;
}

/**
 * What the panel draws of the tab in front set aside (frame 20): the 스레드 tab's thread or new thread onto its shelf, its
 * desk's left kept for it, and the conversation's left folded, kept to stand again in 파일.
 */
function vacate(room: DeskRoomWindow): DeskRoomWindow {
  if (room.thread === null && room.start === null) return foldLeft(room);
  return foldLeft(withLeft(room, { ...room, thread: null, start: null, shelf: { thread: room.thread, start: room.start } }));
}

/** Tab `tab` in front with what it holds standing again: the 스레드 tab's shelf, or in 파일 the conversation's left. */
function enter(room: DeskRoomWindow, tab: PanelTab): DeskRoomWindow {
  const next = { ...room, tab };
  if (tab === "files") return unfoldConversation(next);
  if (tab !== "threads" || room.shelf === null) return next;
  return withLeft(next, { ...next, thread: room.shelf.thread, start: room.shelf.start, shelf: null });
}

/**
 * The one move between the panel's tabs (mission-168, frame 20): what the tab in front draws is set aside (`vacate`) and
 * what `tab` holds stands again (`enter`); the bot settings over the panel go. Opens reach it through `tabFor`.
 */
export function toTab(room: DeskRoomWindow, tab: PanelTab): DeskRoomWindow {
  if (room.tab === tab && room.settings === null) return room;
  return enter({ ...vacate(room), settings: null, back: null }, tab);
}

/** A tab pressed in the panel's head: it comes in front, the panel showing. */
export function selectTab(room: DeskRoomWindow, tab: PanelTab): DeskRoomWindow {
  const next = toTab(room, tab);
  return next.shown ? next : { ...next, shown: true };
}

/**
 * A tab pressed in the panel's head. The one already in front goes back to its own first view, as the `‹` of what stands
 * in it does: 스레드 to its list, 자동화 to its cards, 개요 from its page; a picture or the bot settings standing over it
 * are put away first and what is in the tab stays. The keyboard stays on the tab.
 */
export function pressTab(room: DeskRoomWindow, tab: PanelTab): DeskRoomWindow {
  if (room.picture?.from === "room") return selectTab(showPicture(room, null), tab);
  const front = selectTab(room, tab);
  if (room.tab !== tab || room.settings !== null) return front;
  if (tab === "threads") return closeThread(front);
  if (tab === "automations") return closeAutomation(front);
  return tab === "overview" ? closePage(front) : front;
}

/**
 * `room` come to bot `bot`'s room: its tabs start as a room's do (`ROOM_FRESH`), and the conversation's left, the other
 * room's, is let go; a thread's left stays kept by its thread, whose number no other bot's thread takes.
 */
function roomOf(room: DeskRoomWindow, bot: string): DeskRoomWindow {
  if (room.bot === bot) return room;
  return { ...room, ...ROOM_FRESH, bot, left: room.thread === null ? null : room.left, kept: room.kept.filter((one) => one.thread !== null) };
}

/** The tab a side the core keeps comes back on: its own, else 스레드 for a thread an older Hide kept, else 개요. */
function sideTab(side: DeskBotSide | undefined): PanelTab {
  return side?.tab ?? (side?.thread != null ? "threads" : "overview");
}

/** The default bot's room as a window that opened nothing yet finds it kept by the core: on its tab and thread. */
export function keptRoom(room: DeskRoomWindow, side: DeskBotSide): DeskRoomWindow {
  const tab = sideTab(side);
  return { ...room, tab, thread: tab === "threads" ? (side.thread ?? null) : null };
}

/**
 * A bot's tile pressed (B7): its room, on the tab and thread it was left on (`side`, operator 2026-12-04; mission-168),
 * 개요 where nothing was kept, with the left of that side as this window left it. A side an older Hide kept on a session
 * comes back on 개요, since a session no longer stands at the right (operator decision 2026-12-09). The same bot's room
 * stays as it is.
 */
export function openBot(room: DeskRoomWindow, bot: string, side?: DeskBotSide): DeskRoomWindow {
  // The cursor goes to the box the bot was left in, the conversation's the first time (drawing 15).
  if (room.bot === bot) return { ...room, keyboard: sideTalks(room) ? room.box : "centre" };
  const tab = sideTab(side);
  const thread = tab === "threads" ? (side?.thread ?? null) : null;
  const box = thread !== null && room.boxes[bot] === "side" ? "side" : "centre";
  const fresh = roomOf(room, bot);
  return withLeft(fresh, { ...fresh, answer: null, seek: null, start: null, tab, thread, box, keyboard: box });
}

/**
 * A bot's lasting conversation asked for by name (a 내 차례 or 읽을 것 line of it, a source chip's message): its room comes
 * forward with the cursor in the centre's box, whatever stands at the right staying there unless it stands over the
 * conversation (`narrow`), where the panel folds away; `item` is gone to as a source chip's is.
 */
export function openConversation(room: DeskRoomWindow, bot: string, side: DeskBotSide | undefined, narrow: boolean, seek: DeskRoomWindow["seek"] = null): DeskRoomWindow {
  const there = room.bot === bot ? room : openBot(room, bot, side);
  return { ...inBox(narrow ? showPanel(there, false) : there, "centre", true), seek };
}

/**
 * `대화에서 보기` or a thread's title pressed (contract B23, drawing 08): the conversation goes to the message the thread
 * started from and lights it once, the right side and the cursor staying; in a narrow room the panel, which stands over
 * the conversation, folds away, its thread kept.
 */
export function showStart(room: DeskRoomWindow, start: ThreadStart, narrow: boolean): DeskRoomWindow {
  // The press took the keyboard from the box it was in; it goes back there (drawings 08, 15).
  const there = narrow ? showPanel(room, false) : room;
  return { ...there, seek: { thread: start.conversation, item: start.item, exact: true }, keyboard: narrow ? "centre" : there.box };
}

/** `스레드 열기` on a message, or its dashed line (contract B6, drawing 07): the new thread's empty side in 스레드 with the cursor in its box. */
export function openStart(room: DeskRoomWindow, start: ThreadStart): DeskRoomWindow {
  const same = room.start !== null && room.start.conversation === start.conversation && room.start.item === start.item;
  if (same && sideTalks(room)) return inBox(room.shown ? room : { ...room, shown: true }, "side", true);
  const aside = vacate({ ...room, settings: null });
  return inBox({ ...aside, ...RIGHT_CLEARED, tab: tabFor("start", pressPlace(room)), shelf: null, start }, "side", true);
}

/** The new thread's first words taken: thread `thread` stands where they were written, the cursor staying in its box if it was there. */
export function sentStart(room: DeskRoomWindow, start: ThreadStart, thread: number): DeskRoomWindow {
  if (room.start === null || room.start.conversation !== start.conversation || room.start.item !== start.item) {
    // Written, then set aside on the shelf while another tab came in front: the thread takes its place there.
    const shelved = room.shelf?.start;
    if (!shelved || shelved.conversation !== start.conversation || shelved.item !== start.item) return room;
    return { ...room, shelf: { thread, start: null } };
  }
  return inBox(withLeft(room, { ...room, start: null, thread }), room.box, room.box === "side");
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
  if (filesShown(room)) return room.left?.session ? room : filesBack(room);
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
 * operator's `⌘J` kept, unless `terminal` picks. The conversation's session stands in 개요's place (`takeRight`). A tree of another session's checkout is not this one's, so that column
 * closes; a project's tree stays. `answer` asks for the keyboard where the session is answered (`DeskRoomWindow.answer`).
 */
export function openSession(was: DeskRoomWindow, pane: string, options: { answer?: boolean; terminal?: boolean } = {}): DeskRoomWindow {
  const room = takeRight(was);
  const answer = options.answer ? pane : null;
  const left = room.left;
  if (left?.session?.pane === pane) {
    const terminal = options.terminal ?? left.session.terminal;
    if (room.answer === answer && left.session.terminal === terminal) return room;
    return { ...room, answer, left: { ...left, session: { pane, terminal } } };
  }
  const tree = left?.tree && "pane" in left.tree ? null : (left?.tree ?? null);
  return { ...room, left: { ...(left ?? LEFT_OPENED), session: { pane, terminal: options.terminal ?? true }, tree, views: false, opened: withOpened(left?.opened ?? [], pane) }, answer, keyboard: null };
}

/**
 * `⚙` in the room's head, or a tile's `봇 설정` or `이름 바꾸기` (drawing ⑪; B3): the settings stand over the panel in the
 * room of the bot they edit, what its tab in front drew set aside (`vacate`) to stand again when they close. A new bot
 * is made in a window over the screen in front (`ui.botCreate`, mission-132), never in a room.
 */
export function openSettings(room: DeskRoomWindow, open: BotSettingsOpen, side?: DeskBotSide): DeskRoomWindow {
  // Another bot's room comes on the side the core keeps for it (`side`), so the settings over it change none it kept.
  const there = room.bot === open.id ? room : openBot(room, open.id, side);
  return { ...vacate(there), ...RIGHT_CLEARED, settings: open };
}

/**
 * The thread the room's side stands on as the core keeps it (`desk_front`): while the bot settings stand over the panel,
 * the 스레드 tab's thread they set aside, so opening them changes no kept side (mission-168 review).
 */
export function standingThread(room: DeskRoomWindow): number | null {
  return room.settings !== null && room.tab === "threads" ? (room.shelf?.thread ?? null) : room.thread;
}

/** The bot settings' `‹`, Escape in them or a save (drawing ⑪): they go, and the tab under them stands again. */
export function closeSettings(room: DeskRoomWindow): DeskRoomWindow {
  return room.settings === null ? room : enter({ ...room, settings: null }, room.tab);
}

/**
 * A thread opened in the 스레드 tab on its replies (B11, B12, B14, B54), with its desk's left as this window left it; given
 * its bot, that bot's room comes forward (PRD Hide Bot 2 B7, B18). Its line pressed anywhere puts the cursor in its box
 * (contract B21); `reply` false leaves the cursor and the boxes as they are, for a thread brought to the right under
 * something else the press opens.
 */
export function openThread(room: DeskRoomWindow, thread: number, bot: string = room.bot, options: { reply?: boolean; item?: number; exact?: true } = {}): DeskRoomWindow {
  const reply = options.reply ?? true;
  // A source chip's press goes to its item each time, so it is a new seek even on the thread already open (B10);
  // `exact` is a found message itself, as `대화에서 보기` goes to one.
  const seek = options.item === undefined ? null : { thread, item: options.item, ...(options.exact ? { exact: true as const } : {}) };
  const here = room.thread === thread && room.bot === bot && room.settings === null;
  const fresh = roomOf(room, bot);
  const next = here ? { ...room, seek: seek ?? room.seek, shown: true } : withLeft(fresh, { ...fresh, ...RIGHT_CLEARED, tab: tabFor("thread", pressPlace(room)), shelf: null, thread, seek, box: room.bot === bot ? room.box : (room.boxes[bot] ?? "centre") });
  return reply ? inBox(next, "side", true) : next;
}

/** The thread's replies went to the item a source chip asked for (`seek`), or could not: nothing goes there again. */
export function takeSeek(room: DeskRoomWindow, seek: NonNullable<DeskRoomWindow["seek"]>): DeskRoomWindow {
  return room.seek === seek ? { ...room, seek: null } : room;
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
 * What the right panel draws: the bot settings over it, else its tab in front (`tab`): 개요, the 스레드 tab's thread, new
 * thread or list, 파일 (the conversation's own desk) or 자동화; nothing while it is folded, and the conversation takes the
 * room's width. A session never stands there: it opens at the left, or in 파일 (operator decision 2026-12-09, thread #66).
 */
export type RightSide = "settings" | "glance" | "thread" | "start" | "threads" | "files" | "automations" | null;

/**
 * Whether the panel is folded away (mission-168, frames 1, 20): as the core keeps it for the room (`kept`, `▯`) until
 * something opens in it, and in a narrow room until something opens in it over the conversation (drawing 13).
 */
export function panelFolded(room: Pick<DeskRoomWindow, "shown">, kept: boolean, narrow: boolean): boolean {
  return !room.shown && (narrow || kept);
}

export function rightSide(room: DeskRoomWindow, folded: boolean): RightSide {
  if (folded) return null;
  if (room.settings !== null) return "settings";
  switch (room.tab) {
    case "overview":
      return "glance";
    case "threads":
      return room.thread !== null ? "thread" : room.start !== null ? "start" : "threads";
    case "files":
      return "files";
    case "automations":
      return "automations";
  }
}

/**
 * The box the cursor is in (contract B21): the one it was last in, the other drawn at its size and dimmed, so the eye finds one
 * box to write in and nothing moves as the cursor crosses. With no box at the right, or the panel folded, it is the centre's, and in a narrow room,
 * where the right side stands over the conversation, the right's; a box that cannot send (`blocked`, its agent signed out,
 * off or not installed) keeps its own form, undimmed, and the other is the one the cursor is in.
 */
export function activeBox(room: DeskRoomWindow, narrow: boolean, blocked: { centre: boolean; side: boolean }, folded = false): TalkSide {
  if (folded || !sideTalks(room)) return "centre";
  if (narrow) return "side";
  if (blocked.side !== blocked.centre) return blocked.side ? "centre" : "side";
  return room.box;
}

/**
 * The conversation ⌘F finds in on Hide Bot's screen (mission-132 `find`): with the keyboard in the right side
 * (`focusedPlace`), the thread standing there; with it in the session at the left, that session; anywhere else, and
 * while the bot settings stand at the right, the bot's conversation.
 */
export type DeskFind = { bot: BotConversation } | { session: string };

/** `conversation` is the number of the room's bot's lasting conversation, whose words a find in the centre reads; null before its first message. */
export function deskFindPlace(room: DeskRoomWindow, where: "side" | "left" | null, conversation: number | null): DeskFind {
  if (where === "side" && room.settings === null && room.thread !== null) return { bot: { thread: room.thread } };
  const session = leftSession(room);
  if (where === "left" && session !== null) return { session };
  return { bot: conversation === null ? { room: room.bot } : { thread: conversation } };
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
 * session there, its tree column staying. Pressed in the room (`from`) the conversation's desk stands in 파일, a thread
 * there set aside (`takeRight`).
 */
export function showDesk(was: DeskRoomWindow, from: PressPlace = pressPlace(was)): DeskRoomWindow {
  const room = takeRight(was, from);
  const left = room.left;
  return left !== null && left.session === null && !left.views ? room : { ...room, left: { ...(left ?? LEFT_OPENED), session: null, views: false }, answer: left?.session && room.answer === left.session.pane ? null : room.answer };
}

/**
 * Whether the panel draws the conversation's own desk (파일, design.md; operator decisions 2026-12-17 and 2026-12-18):
 * its left, whatever it shows (its tabs, a project's tree, a session), stands in the panel and never covers the
 * conversation being talked in. A thread's left stands beside the thread, over the conversation.
 */
export function filesShown(room: Pick<DeskRoomWindow, "tab" | "settings">): boolean {
  return room.tab === "files" && room.settings === null;
}

/** The conversation's left folded, kept while another tab is in front or a thread stands at the right. */
function folded(room: DeskRoomWindow): KeptLeft | null {
  return room.thread === null ? (room.kept.find((one) => one.thread === null) ?? null) : null;
}

/** `kept` with the conversation's folded left replaced by `left`, or dropped. */
function keepFolded(kept: readonly KeptLeft[], left: KeptLeft | null): readonly KeptLeft[] {
  const others = kept.filter((one) => one.thread !== null);
  return left === null ? (others.length === kept.length ? kept : others) : [...others, left];
}

/** `room` with the conversation's left drawn folded into `kept`, to stand again in 파일 (`unfoldConversation`). */
function foldLeft(room: DeskRoomWindow): DeskRoomWindow {
  const left = room.left;
  // Nothing drawn: what was folded before stays folded.
  if (room.thread !== null || left === null) return room;
  const session = left.session?.pane ?? null;
  return { ...room, left: null, kept: keepFolded(room.kept, { thread: null, left }), answer: session !== null && room.answer === session ? null : room.answer };
}

/** The conversation's left as it was folded, standing again with nothing drawn there. */
function unfoldConversation(room: DeskRoomWindow): DeskRoomWindow {
  const kept = folded(room);
  if (kept === null) return room;
  return { ...room, left: room.left ?? kept.left, kept: keepFolded(room.kept, null) };
}

/**
 * Something the operator opens (a file, a page, a session, a mission map or a pull request) where `tabFor("desk")` puts
 * it from where it was pressed (`from`, by default where the room stands): from the room 파일 comes in front with it,
 * the panel showing, and the tab it came over is kept for its ✕ (`back`); from a thread its left takes it, the panel as
 * it is. A press in the bot's conversation while a thread stands in 스레드 says `room` itself, so 파일 takes it.
 */
export function takeRight(room: DeskRoomWindow, from: PressPlace = pressPlace(room)): DeskRoomWindow {
  const tab = tabFor("desk", from);
  if (tab === "left") return room;
  // One already in 파일 keeps the tab it came over; the tab an open came over is what its ✕ gives back (`filesBack`).
  if (room.tab === tab && room.settings === null) return room.shown ? room : { ...room, shown: true };
  return { ...toTab(room, tab), back: room.tab, shown: true };
}

/**
 * 파일's last tab, or its session, closed (design.md: ✕ returns the side to what it showed): the tab an open brought
 * 파일 in front over stands again; with none, 파일 stays on its explorer.
 */
function filesBack(room: DeskRoomWindow): DeskRoomWindow {
  return room.back === null ? room : toTab(room, room.back);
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
 * 2026-12-11): with a thread at the right, the left drawn folds, else the operator opens it on its list beside the desk's
 * tabs whether it holds any or not. With none, the conversation's desk is 파일 (mission-168): ⌘E brings it in front, and
 * pressed on it 개요 comes back.
 */
export function toggleLeft(room: DeskRoomWindow, tabs: number): DeskRoomWindow {
  if (room.thread === null && (room.start === null || room.tab !== "threads")) return filesShown(room) ? toTab(room, tabFor("overview", "room")) : selectTab(room, tabFor("desk", "room"));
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
 * A file the desk's own agent opened while this window shows the room (B35): it shows the desk, 파일 coming in front of
 * 개요, unless the operator reads a session at the left, which it does not take away, or the bot settings, the 스레드 or
 * 자동화 tab stand in the panel, which the bot's work does not move (operator decision 2026-12-17); the tab waits on its
 * desk until something next opens there. A folded panel stays folded.
 */
export function agentShowDesk(room: DeskRoomWindow): DeskRoomWindow {
  if (room.left?.session) return room;
  if (room.thread === null && (room.settings !== null || (room.tab !== "overview" && room.tab !== "files"))) return room;
  const shown = showDesk(room);
  return shown.shown === room.shown ? shown : { ...shown, shown: room.shown };
}

/**
 * A picture pressed opens beside where it was pressed (rule 1), or its view closes (`null`); one pressed in the conversation
 * shows the panel it stands in, folded or not, and nothing else in the room moves.
 */
export function showPicture(room: DeskRoomWindow, picture: RoomPicture | null): DeskRoomWindow {
  if (room.picture === picture) return room;
  return picture?.from === "room" && !room.shown ? { ...room, picture, shown: true } : { ...room, picture };
}

/** `✕`, Escape or a press on the dimmed outside: the left folds, the desk's tabs staying and the thread at the right (B18). */
export function hideDesk(room: DeskRoomWindow): DeskRoomWindow {
  // In 파일 the explorer stays: only the session goes, and the tab an open came over stands again.
  if (filesShown(room) && room.left !== null) {
    const session = room.left.session?.pane ?? null;
    return filesBack({ ...room, left: { ...room.left, session: null }, answer: session !== null && room.answer === session ? null : room.answer });
  }
  const kept = room.thread === null ? keepFolded(room.kept, null) : room.kept;
  if (room.left === null) return kept === room.kept ? room : { ...room, kept };
  const session = room.left.session?.pane ?? null;
  return { ...room, left: null, kept, answer: session !== null && room.answer === session ? null : room.answer };
}

/** `⤢` on a thread's left (B40): it covers Desk's chat whole, or goes back to its width. */
export function toggleExpanded(room: DeskRoomWindow): DeskRoomWindow {
  return room.left === null ? room : { ...room, left: { ...room.left, expanded: !room.left.expanded } };
}

/** `⤢` on the panel's head (frame 1; B11): the panel widens over the conversation, or goes back to its width. */
export function toggleWide(room: DeskRoomWindow): DeskRoomWindow {
  return { ...room, wide: !room.wide };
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
 * The project 파일's explorer draws unfolded (frame 22, P1): the one the operator last unfolded there, else the bot's
 * start folder `start` until the operator folded or unfolded a project in this room (the room's own entry in `picks`).
 * A session's checkout standing in the column (⇧⌘E) unfolds none.
 */
export function filesProject(room: Pick<DeskRoomWindow, "left" | "picks">, start: string | null): string | null {
  const tree = room.left?.tree ?? null;
  if (tree !== null) return "project" in tree ? tree.project : null;
  return room.picks.some((one) => one.thread === null) ? null : start;
}

/**
 * A project's row pressed in 파일's explorer (frame 22, P1): folded, it unfolds, the one unfolded before folding; unfolded,
 * it folds. One project's tree stands at a time, as the conversation's left's tree, so it stays across the tabs.
 */
export function toggleFilesProject(room: DeskRoomWindow, project: string, start: string | null): DeskRoomWindow {
  const unfold = filesProject(room, start) !== project;
  const picks = [...room.picks.filter((one) => one.thread !== null), { thread: null, project }].slice(-KEPT_DESKS);
  return { ...room, left: { ...(room.left ?? LEFT_OPENED), tree: unfold ? { project } : null }, picks };
}

/**
 * The tree's head's fold (operator, 2026-12-19): the tree at the left's column closes as its list icon closes it, a
 * left then holding nothing else folding (`leftHolds`); the caller folds the list column with it.
 */
export function closeTree(room: DeskRoomWindow, tabs: number): DeskRoomWindow {
  const left = room.left;
  if (!left?.tree) return room;
  const closed = { ...left, tree: null };
  return leftHolds(closed, tabs) ? { ...room, left: closed } : hideDesk(room);
}

/**
 * A project's `파일` on a thread's head (Doop 12-04 ⑨, 3): the tree
 * column of `project`'s folder at the left's edge, or that column closed when it already lists that project, a left
 * then holding nothing else folding (`leftHolds`), and a thread's the operator opened giving the column back to its
 * list; another tree switches to this one. With the bot settings over the panel it does nothing.
 */
export function toggleProjectFiles(was: DeskRoomWindow, project: string, tabs: number): DeskRoomWindow {
  if (was.settings !== null) return was;
  // Only a tree drawn closes: one folded with the conversation's left stands again (`takeRight`).
  const drawn = was.left?.tree ?? null;
  const open = drawn !== null && "project" in drawn && drawn.project === project;
  const room = takeRight(was);
  const left = room.left ?? LEFT_OPENED;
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

/** `최근 7일` pressed at 개요's foot (B31): its page stands in the 개요 tab until its `‹`. */
export function openPage(room: DeskRoomWindow, page: GlancePage): DeskRoomWindow {
  return { ...toTab(room, tabFor("overview", pressPlace(room))), page, shown: true };
}

/** The page's `‹`: 개요 itself stands in its tab again. */
export function closePage(room: DeskRoomWindow): DeskRoomWindow {
  return room.page === null ? room : { ...room, page: null };
}

/** The head's counts pressed (contract B19, B23): the 개요 tab comes in front, at its top, its page closed. */
export function toTop(room: DeskRoomWindow): DeskRoomWindow {
  return { ...toTab(room, tabFor("overview", pressPlace(room))), page: null, top: room.top + 1, shown: true };
}

/**
 * 개요's `바깥에서 온 대화` pressed (design.md settled 4): a place's row, or `모두 n`, lists that talk in the 스레드 tab, a
 * thread open there going back to the list at its top; the filter that picks the talk is the core's (`deskBotOpened`).
 */
export function openOutside(room: DeskRoomWindow): DeskRoomWindow {
  return { ...closeThread(toTab(room, tabFor("outside", pressPlace(room)))), threadsList: LIST_TOP, shown: true };
}

/** Where bot `bot`'s 스레드 tab list is left, as it leaves the screen; a list leaving as another bot's room came in front keeps nothing. */
export function leaveThreadsList(room: DeskRoomWindow, bot: string, place: ThreadsListPlace): DeskRoomWindow {
  if (room.bot !== bot) return room;
  return room.threadsList.find === place.find && room.threadsList.scroll === place.scroll ? room : { ...room, threadsList: place };
}

/**
 * An automation pressed inside the room (mission-135 bot-side-automation; B73): its detail stands in the 자동화 tab, whose
 * `‹` goes back to its cards.
 */
export function openAutomationSide(room: DeskRoomWindow, automation: string): DeskRoomWindow {
  const tab = tabFor("automation", pressPlace(room));
  if (room.tab === tab && room.settings === null && room.automation === automation && room.shown) return room;
  return { ...toTab(room, tab), automation, shown: true };
}

/** The automation's detail `‹`, or its automation gone: the 자동화 tab's cards stand again. */
export function closeAutomation(room: DeskRoomWindow): DeskRoomWindow {
  return room.automation === null ? room : { ...room, automation: null };
}

/** `편집` inside the room: the automation's form in a dialog over the bot's screen, 지침 focused for `고치기` (`task`), or that dialog put away (`null`). */
export function editAutomationOver(room: DeskRoomWindow, automation: string | null, task = false): DeskRoomWindow {
  if (automation === null) return room.editing === null ? room : { ...room, editing: null };
  return room.editing?.id === automation && room.editing.task === task ? room : { ...room, editing: { id: automation, task } };
}

/**
 * A thread's `‹`, its new thread cleared, or a thread no longer kept (B44): it goes from the 스레드 tab, whose list stands
 * again, with the left of its desk kept, and the conversation's box is the one open (contract B21), taking the cursor
 * when the operator closed it (`keyboard`). `thread` names the one that went, which goes from the shelf too while another
 * tab is in front; with none, whatever stands there goes.
 */
export function closeThread(room: DeskRoomWindow, keyboard = false, thread: number | null = null): DeskRoomWindow {
  const shelved = room.shelf !== null && (thread === null || room.shelf.thread === thread);
  const here = (room.thread !== null || room.start !== null) && (thread === null || room.thread === thread);
  if (!shelved && !here) return room;
  const off = shelved ? { ...room, shelf: null } : room;
  if (!here) return off;
  return inBox(foldLeft(withLeft(off, { ...off, answer: null, keyboard: null, seek: null, start: null, thread: null })), "centre", keyboard);
}

/**
 * The panel opened over its fold or over the conversation of a narrow room, or let go again (`▯`, `✕`; drawing 13): what
 * the core keeps of the fold is the action's to send.
 */
export function showPanel(room: DeskRoomWindow, shown: boolean): DeskRoomWindow {
  return room.shown === shown ? room : { ...room, shown };
}

/**
 * The room left for another screen (operator decision 2026-11-27): the panel stays on its tab, shown or folded, for the operator's return,
 * and every left, which floats over the room, is folded, a session there with it; a `답하기` press its box has not taken
 * yet is let go with the room, and a session's terminal goes back to its tab. The bot settings, an automation's detail
 * and a page of 개요 close (B13). The box the cursor was in takes it again when the room stands again (contract B21).
 */
export function leaveRoom(was: DeskRoomWindow): DeskRoomWindow {
  const room = closeSettings(was);
  return { ...room, left: null, answer: null, keyboard: sideTalks(room) ? room.box : "centre", seek: null, kept: [], picks: [], page: null, top: 0, automation: null, editing: null, picture: null, back: null };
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
  const windows = windowsPath(made.path);
  const wire = windows ? written.replaceAll("\\", "/") : written;
  if (!absolutePathRoot(wire)) return false;
  return wireKey(normalize(wire)) === wireKey(made.path);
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
 * The panels' floors (B24), in CSS pixels, and what the left's first width leaves of the window. The right panel's
 * first width is half the room (mission-168, frame 1); the desk's first width reaches left over the sidebar until
 * `panelMargin` of the window is left (Doop ③-다); `strip` is a thread's width in a narrow room (`--size-rail`).
 */
export const DESK_WIDTHS = { panelMargin: 140, sessionMin: 360, viewMin: 360, chatMin: 420, strip: 48 } as const;

/**
 * The widths the room draws (B22-B24): the remembered ones, else the first
 * ones, the right panel's half the room. `available` is the room's own width
 * and `reach` the window's width left of it, the sidebar, which the floating
 * left may cover. The left's width gives way first, down to its floor; while
 * the left shows (`desk`), the right panel then gives way down to its own
 * floor so the left's floor fits beside it, over the sidebar too (operator
 * decision 2026-12-09); with no room for both floors the desk covers Desk's
 * place whole, and a side that has a strip (`strip`, a thread's) shrinks to it
 * (`stripped`). A panel that would leave Desk's chat under its floor floats
 * over the chat.
 */
export function roomWidths(available: number, reach: number, stored: { view_width: number | null; session_width: number | null }, session: boolean, desk = false, strip: number | null = null): { session: number; view: number; viewMax: number; panelCovers: boolean; sessionFloats: boolean; stripped: boolean } {
  const sessionWant = Math.max(DESK_WIDTHS.sessionMin, stored.session_width ?? Math.round(available / 2));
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

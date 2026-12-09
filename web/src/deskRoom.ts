// Desk's room in this window (PRD desk-2-ui D-01, D-05, D-12, D-13; PRD
// desk-own-desk D-02, D-03, D-05, D-16): which session is open beside
// Desk, and whether Desk's own desk shows, floating at that session's left
// edge, or at the window's right edge when none is open. Each thread has its
// own desk and the room one of its own (operator decision 2026-12-04,
// `deskThread`); the desks' tabs are the core's (`desk_view`, `deskDesk.ts`);
// the window keeps only whether the desk shows, whether it covers Desk's
// chat, and its Explorer column, each thread's desk shown or folded as it was
// left (`kept`), all of which fold every time the room is left, and the
// session beside Desk, which stays for the return (`leaveRoom`). The core
// keeps the two panels' widths and each bot room's right side (`desk.lane`,
// `deskSides.ts`).

import { livePane } from "./desk";
import type { BotConversation, DeskBotSide, DeskMoved, DeskOutput } from "./snapshot";
import { absolutePathRoot, fileAddressPath, normalize, underFolder } from "./terminalLinks";

export type DeskRoomWindow = {
  /**
   * The bot whose room is in front (PRD Hide Bot 2 D-06, B7): its threads alone stand in the list, its box posts to
   * it. Kept while the room is left, so coming back is the same room. `thread`, `session` and `from` are that room's
   * right side, which the core keeps per bot (`desk.lane.bot_sides`).
   */
  bot: string;
  /**
   * The Hide Bot thread open at the right (PRD hide-bot-threads D-15, B11-B14), its replies and its box; null while no
   * thread is open. A session it started lives in the Workspace (final.html ⑥), so `session` is null while it is set.
   */
  thread: number | null;
  /** The pane whose session is open beside Hide Bot, null while the right side is closed (B1, B2). */
  session: string | null;
  /**
   * The thread whose replies opened `session` as a quick view (PRD Hide Bot 2 D-28, B23, B24): a session chip there that
   * the thread did not start opens beside the room with `‹ <thread>` leading back to it. Null for any other open.
   */
  from: number | null;
  /** The desk of `deskThread` is shown (B9); with no tab and no Explorer column there is nothing to draw (`deskShown`). */
  desk: boolean;
  /** The desk covers Desk's chat whole (`⤢`, B40). */
  expanded: boolean;
  /** The Explorer's column at the desk's left, the session's checkout (B37), else on a thread's replies tab `folder`'s. */
  explorer: boolean;
  /**
   * The project (its catalog id, one of the thread's `DeskThreadRow.projects`) whose own folder the Explorer's column
   * lists while a thread's replies tab is open and no session is (Doop 12-04 ⑨, 3). Null otherwise: every move that
   * closes the column clears it, so it never outlives the replies tab.
   */
  folder: string | null;
  /**
   * The pane whose input box a `답하기` or `직접 쓰기` press asked for and has not given the keyboard yet: that
   * session's panel takes it once its box stands (`takeAnswer`), whether the session was open at the press or
   * opened because of it; its pane closing or moving, any other open, a close or leaving Desk lets it go, so a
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
   * The session panel shows the session's own terminal in place of its conversation (`터미널 ⌘J`): the pane's one
   * terminal, drawn here while Desk is in front and parked again when it is not. Every open of another session, a
   * `답하기` press, a close and leaving Desk start from the conversation again (operator decision 2026-12-01).
   */
  terminal: boolean;
  /**
   * The other desks this window left shown when its room moved to another thread's desk, each with whether it covered
   * the chat (`⤢`), the one left last at the end: a move back shows it again as it was, and a desk not listed comes
   * back folded (operator decision 2026-12-04). Leaving the room folds them all.
   */
  kept: readonly KeptDesk[];
  /**
   * The bot settings standing at the right, where 개요, a thread or a session stands (drawing ⑪, operator decision
   * 2026-12-04): a new bot's, or one bot's, its name field taking the keyboard for `이름 바꾸기`. Null otherwise: any
   * other open, `‹ 개요`, Escape and leaving the room close it.
   */
  settings: BotSettingsOpen | null;
  /**
   * 개요's `최근 7일` detail stands in 개요's place (mission-134 decision 11), as the bot settings do: `‹ 개요`, any other
   * open and leaving the room close it.
   */
  week: boolean;
  /**
   * The automation whose detail stands at the right, where 개요, a thread or a session stands (mission-135
   * bot-side-automation, operator 2026-12-07): a press on an automation inside the room (a 개요 row, a reply's automation
   * chip) keeps the operator in the bot (`openAutomation` in `actions.ts` decides). `‹ 개요`, any other open, the
   * automation's removal and leaving the room close it; as the bot settings, it is not kept with the room's side.
   */
  automation: string | null;
  /** The automation whose form stands in a dialog over the bot's screen (`편집` inside the room); leaving the room closes it. */
  editing: string | null;
};

/** What the bot settings at the right edit: a new bot, or bot `id`, its name selected for `이름 바꾸기`. */
export type BotSettingsOpen = { id: string; rename?: boolean };

/** A desk left shown: the thread whose desk it is (null for the room's own) and whether it covered the chat. */
export type KeptDesk = { thread: number | null; expanded: boolean };

/** The shown desks a window keeps; past it the one left longest ago comes back folded. */
const KEPT_DESKS = 32;

/** The default bot's id, Hide (`hide_core::desk::bots::DEFAULT_BOT`). */
export const DEFAULT_BOT = "hide";

export const DESK_ROOM_CLOSED: DeskRoomWindow = { bot: DEFAULT_BOT, thread: null, session: null, from: null, desk: false, expanded: false, explorer: false, folder: null, answer: null, reply: null, terminal: false, kept: [], settings: null, week: false, automation: null, editing: null };

/**
 * The thread whose desk the room shows (operator decision 2026-12-04): the thread at the right, or the one a quick
 * view came out of; null for the room's own desk, behind 개요 and a session opened
 * from it. The window names its room to the core, which brings this thread's desk in front (`desk_front`,
 * `deskSides.ts`), and an open in the room lands on it.
 */
export function deskThread(room: Pick<DeskRoomWindow, "thread" | "from">): number | null {
  return room.thread ?? room.from;
}

/**
 * `next`, a move of the room from `room`, with each desk as it was left (operator decision 2026-12-04): a move to
 * another thread's desk keeps whether this one showed and covered the chat, and shows the other as this window left
 * it, folded when it never showed; a move within one desk, such as from a thread to a quick view out of it, leaves it
 * as it is.
 */
function withDesk(room: DeskRoomWindow, next: DeskRoomWindow): DeskRoomWindow {
  const from = deskThread(room);
  const to = deskThread(next);
  if (from === to) return next;
  const others = room.kept.filter((kept) => kept.thread !== from && kept.thread !== to);
  const kept = room.desk ? [...others, { thread: from, expanded: room.expanded }].slice(-KEPT_DESKS) : others;
  const back = room.kept.find((one) => one.thread === to);
  return { ...next, desk: back !== undefined, expanded: back?.expanded ?? false, kept };
}

/**
 * A bot's tile pressed (B7): its room, its right side as it was left (`side`, operator 2026-12-04), 개요 where nothing
 * was open, with the desk of that side as this window left it. A side kept by an older Hide on a thread's session tab
 * comes back on that thread, since a thread's session lives in the Workspace (final.html ⑥). The same bot's room
 * stays as it is.
 */
export function openBot(room: DeskRoomWindow, bot: string, side?: DeskBotSide): DeskRoomWindow {
  if (room.bot === bot) return room;
  const thread = side?.thread ?? null;
  return withDesk(room, { ...room, bot, thread, session: thread === null ? (side?.session ?? null) : null, from: side?.from ?? null, explorer: false, folder: null, answer: null, reply: null, terminal: false, settings: null, week: false, automation: null });
}

/** Where the desk stands: attached to the session panel's left edge, or at the window's right edge with no session open (B16). */
export type DeskPanelPlace = "beside_session" | "window_edge";

export function panelPlace(room: DeskRoomWindow): DeskPanelPlace {
  return room.session !== null ? "beside_session" : "window_edge";
}

/** Whether Desk's desk is drawn: shown, and holding a tab or the Explorer's column (B6). */
export function deskShown(room: DeskRoomWindow, tabs: number): boolean {
  return room.desk && (tabs > 0 || (room.explorer && (room.session !== null || room.folder !== null)));
}

/**
 * A session opened beside Hide Bot (B2, B3, B36): Hide Bot's desk is no
 * session's, so the desk of its thread stays as it was (PRD desk-own-desk
 * D-03, D-14); another session's checkout is not the Explorer's, so that
 * column closes. An open thread closes; with `from` the session is a quick
 * view out of that thread (PRD Hide Bot 2 B23), whose desk it keeps.
 */
export function openSession(room: DeskRoomWindow, pane: string, options: { answer?: boolean; from?: number } = {}): DeskRoomWindow {
  const answer = options.answer ? pane : null;
  const from = options.from ?? null;
  // A `답하기` press asks for the box, which only the conversation has.
  if (room.session === pane && room.thread === null && room.from === from) return room.answer === answer && !(answer && room.terminal) ? room : { ...room, answer, terminal: answer ? false : room.terminal };
  return withDesk(room, { ...room, thread: null, session: pane, from, explorer: false, folder: null, answer, reply: null, terminal: false, settings: null, week: false, automation: null });
}

/**
 * `⚙` in the room's head, or a tile's `봇 설정` or `이름 바꾸기` (drawing ⑪): the settings stand at the right in the room
 * of the bot they edit, with the room's own desk behind them. A new bot is made in a window over the screen in front
 * (`ui.botCreate`, mission-132), never in a room.
 */
export function openSettings(room: DeskRoomWindow, open: BotSettingsOpen): DeskRoomWindow {
  const bot = open.id;
  return withDesk(room, { ...room, bot, thread: null, session: null, from: null, explorer: false, folder: null, answer: null, reply: null, terminal: false, settings: open, week: false, automation: null });
}

/**
 * A thread opened at the right on its replies tab (B11, B12, B14, B54): a session open there gives way, as another
 * session's would; given its bot, that bot's room comes forward (PRD Hide Bot 2 B7, B18).
 */
export function openThread(room: DeskRoomWindow, thread: number, bot: string = room.bot, options: { reply?: boolean } = {}): DeskRoomWindow {
  const reply = options.reply ? thread : null;
  if (room.thread === thread && room.session === null && room.bot === bot) return reply === null || room.reply === reply ? room : { ...room, reply };
  return withDesk(room, { ...room, bot, thread, session: null, from: null, explorer: false, folder: null, answer: null, reply, terminal: false, settings: null, week: false, automation: null });
}

/** The reply box of `thread` took the keyboard a press asked for: nothing takes it again. */
export function takeReply(room: DeskRoomWindow, thread: number): DeskRoomWindow {
  return room.reply === thread ? { ...room, reply: null } : room;
}

/**
 * `터미널 ⌘J` in the session panel: its terminal in place of its conversation, or the conversation again, whose box
 * then takes the keyboard (`answer`). With no session open it does nothing.
 */
export function toggleTerminal(room: DeskRoomWindow): DeskRoomWindow {
  if (room.session === null) return room;
  return room.terminal ? { ...room, terminal: false, answer: room.session } : { ...room, terminal: true, answer: null };
}

/** The session's terminal can no longer stand in the panel (it sleeps, or its pane is gone): the conversation does. */
export function endTerminal(room: DeskRoomWindow): DeskRoomWindow {
  return room.terminal ? { ...room, terminal: false } : room;
}

/**
 * The press for `pane` ends: its box took the keyboard, or its pane is no longer a live session (closed, or gone
 * before its box stood). Either way nothing takes it again.
 */
export function takeAnswer(room: DeskRoomWindow, pane: string): DeskRoomWindow {
  return room.answer === pane ? { ...room, answer: null } : room;
}

/**
 * What stands at Desk's right: the bot settings, an automation's detail, the thread or the session open there, else 개요
 * unless the operator folded this bot room's (`desk.lane.bot_sides`, `▯|`), else nothing and Desk's chat takes the
 * room's width.
 */
export type RightSide = "settings" | "automation" | "thread" | "session" | "glance" | null;

export function rightSide(room: DeskRoomWindow, folded: boolean): RightSide {
  if (room.settings !== null) return "settings";
  if (room.automation !== null) return "automation";
  if (room.thread !== null) return "thread";
  if (room.session !== null) return "session";
  return folded ? null : "glance";
}

/**
 * The conversation ⌘F finds in on Hide Bot's screen (mission-132 `find`): with the keyboard in the room's right side
 * (`focusedPlace`), what `rightSide` stands there, a thread's replies or the session beside the room; anywhere else,
 * and while the bot settings stand at the right, the room's posts.
 */
export type DeskFind = { bot: BotConversation } | { session: string };

export function deskFindPlace(room: DeskRoomWindow, inRightSide: boolean): DeskFind {
  const side = inRightSide ? rightSide(room, true) : null;
  if (side === "thread" && room.thread !== null) return { bot: { thread: room.thread } };
  if (side === "session" && room.session !== null) return { session: room.session };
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

/** Something opened on Desk's desk: the desk shows with every tab it holds (B9-B11, B14). */
export function showDesk(room: DeskRoomWindow): DeskRoomWindow {
  return room.desk ? room : { ...room, desk: true };
}

/** `✕`, Escape or a press on the dimmed outside: the desk hides and its tabs stay (B18). */
export function hideDesk(room: DeskRoomWindow): DeskRoomWindow {
  return room.desk || room.expanded || room.explorer ? { ...room, desk: false, expanded: false, explorer: false, folder: null } : room;
}

/** `⤢` at the tab strip's end (B40): the desk covers Desk's chat whole, or goes back to its width. */
export function toggleExpanded(room: DeskRoomWindow): DeskRoomWindow {
  return { ...room, expanded: !room.expanded };
}

/**
 * `파일 ⇧⌘E` (B37): the desk with the Explorer's column, or that column
 * closed when it shows; a desk left with no tab hides. Only a session's
 * checkout has an Explorer, so with no session it does nothing.
 */
export function toggleExplorer(room: DeskRoomWindow, tabs: number): DeskRoomWindow {
  if (room.session === null) return room;
  if (!room.desk || !room.explorer) return { ...room, desk: true, explorer: true };
  return tabs === 0 ? hideDesk(room) : { ...room, explorer: false, folder: null };
}

/**
 * A project's `파일` on a thread's replies tab (Doop 12-04 ⑨, 3) or on its row of 개요's `프로젝트` (drawing ⑪ ②): the
 * desk in front, the thread's or the room's own, with the Explorer's column of `project`'s folder, or that column
 * closed when it already lists that project, a desk left with no tab hiding; another project's column switches to
 * this one. A session's checkout is its own Explorer's, so with a session open it does nothing.
 */
export function toggleProjectFiles(room: DeskRoomWindow, project: string, tabs: number): DeskRoomWindow {
  if (room.session !== null || room.settings !== null || room.automation !== null) return room;
  if (!room.desk || !room.explorer || room.folder !== project) return { ...room, desk: true, explorer: true, folder: project };
  return tabs === 0 ? hideDesk(room) : { ...room, explorer: false, folder: null };
}

/**
 * The room once a gone session runs again in another pane (`desk_jobs.moved`,
 * one `이어서 하기` resumed): the session open beside Desk is that pane, so the
 * panel's files, terminal and input reach the live session.
 */
export function followMoved(room: DeskRoomWindow, moved: readonly DeskMoved[]): DeskRoomWindow {
  const session = room.session === null ? null : livePane(moved, room.session);
  // A press names a live pane: one whose pane is gone ends there, and the pane the session resumes in takes nothing from it.
  const answer = room.answer !== null && livePane(moved, room.answer) !== room.answer ? null : room.answer;
  return session === room.session && answer === room.answer ? room : { ...room, session, answer, terminal: session === room.session && room.terminal };
}

/** 개요's `최근 7일` line (mission-134 decision 11): the week's detail stands in 개요's place; only while 개요 stands at the right. */
export function openWeek(room: DeskRoomWindow): DeskRoomWindow {
  return room.thread === null && room.session === null && room.settings === null && room.automation === null && !room.week ? { ...room, week: true } : room;
}

/**
 * An automation pressed inside the room (mission-135 bot-side-automation): its detail stands at the right, where 개요, a
 * thread or a session stood, with the room's own desk behind it, as the bot settings stand; `‹ 개요` goes back.
 */
export function openAutomationSide(room: DeskRoomWindow, automation: string): DeskRoomWindow {
  if (room.automation === automation) return room;
  return withDesk(room, { ...room, thread: null, session: null, from: null, explorer: false, folder: null, answer: null, reply: null, terminal: false, settings: null, week: false, automation });
}

/** `편집` inside the room: the automation's form in a dialog over the bot's screen, or that dialog put away (`null`). */
export function editAutomationOver(room: DeskRoomWindow, automation: string | null): DeskRoomWindow {
  return room.editing === automation ? room : { ...room, editing: automation };
}

/** `‹ 개요` or a thread's `✕` (B6, B11): 개요 stands there again, with the room's own desk as it was left (B13). */
export function closeSession(room: DeskRoomWindow): DeskRoomWindow {
  if (!room.session && room.thread === null && room.settings === null && room.automation === null && !room.week) return room;
  return withDesk(room, { ...room, thread: null, session: null, from: null, explorer: false, folder: null, answer: null, reply: null, terminal: false, settings: null, week: false, automation: null });
}

/**
 * The room left for another screen: the session beside Desk stays for the
 * operator's return, as the desks keep their tabs, and every desk, which
 * floats over the room, is folded (operator decision 2026-11-27); a
 * `답하기` press its box has not taken yet is let go with the room, and the
 * session's terminal goes back to its tab, so the return shows the
 * conversation.
 */
export function leaveRoom(room: DeskRoomWindow): DeskRoomWindow {
  return room.desk || room.expanded || room.explorer || room.answer !== null || room.reply !== null || room.terminal || room.kept.length > 0 || room.settings !== null || room.week || room.automation !== null || room.editing !== null ? { ...room, desk: false, expanded: false, explorer: false, folder: null, answer: null, reply: null, terminal: false, kept: [], settings: null, week: false, automation: null, editing: null } : room;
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
 * sidebar until `panelMargin` of the window is left (Doop ③-다).
 */
export const DESK_WIDTHS = { session: 500, panelMargin: 140, sessionMin: 360, viewMin: 360, chatMin: 420 } as const;

/**
 * The widths the room draws (B22-B24): the remembered ones, else the first
 * ones. `available` is the room's own width and `reach` the window's width
 * left of it, the sidebar, which the floating desk may cover. The desk's
 * width gives way first, down to its floor; while the desk shows (`desk`),
 * the session then gives way down to its own floor so the desk's floor fits
 * beside it, over the sidebar too; with no room for both floors the desk
 * covers Desk's place whole. A session panel that would leave Desk's chat
 * under its floor floats over the chat.
 */
export function roomWidths(available: number, reach: number, stored: { view_width: number | null; session_width: number | null }, session: boolean, desk = false): { session: number; view: number; viewMax: number; panelCovers: boolean; sessionFloats: boolean } {
  const sessionWant = Math.max(DESK_WIDTHS.sessionMin, stored.session_width ?? DESK_WIDTHS.session);
  const yields = desk ? available + reach - DESK_WIDTHS.viewMin : available;
  const sessionWidth = session ? Math.min(sessionWant, Math.max(DESK_WIDTHS.sessionMin, Math.min(available, yields))) : 0;
  const sessionFloats = session && available - sessionWidth < DESK_WIDTHS.chatMin;
  const left = available - sessionWidth;
  const viewMax = Math.max(0, left + reach);
  const viewWant = Math.max(DESK_WIDTHS.viewMin, stored.view_width ?? viewMax - DESK_WIDTHS.panelMargin);
  const panelCovers = viewMax < DESK_WIDTHS.viewMin;
  const view = panelCovers ? Math.max(0, left) : Math.min(viewWant, viewMax);
  return { session: sessionWidth, view, viewMax, panelCovers, sessionFloats };
}

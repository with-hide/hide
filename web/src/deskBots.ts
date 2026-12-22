// Many Hide Bots (PRD Hide Bot 2 D-06, D-07, D-14): which bots this
// machine has, which bot a thread is in, and what one bot's room lists. The
// core keeps the bots, their threads' bot and each room's project filter
// (`desk.bots`, `desk_threads.bots`, `desk.lane.bot_filters`); a window
// reads them through these and keeps only which room is in front
// (`deskRoom.bot`).

import type { BotTile } from "./components/sidebar-bots";
import { DEFAULT_BOT } from "./deskRoom";
import { deskOn } from "./desk";
import { directDevice, frontDeviceId, sidebarBody } from "./devices";
import { DIGITS, type Digit } from "./shortcuts";
import type { DeskBotEdit } from "./deskThreadCall";
import { botWorking, type Notices } from "./notices";
import type { SnapshotRest } from "./snapshot";
import type { DeskAgentId, DeskBot, DeskOutsidePlace, DeskBotFilter, DeskBotLook, DeskThreadsOpened, DeskBotPart, DeskBotThreads, DeskJob, DeskJobsSection, DeskSection, DeskThreadProject, DeskThreadRow, DeskThreadsSection } from "./snapshot";

const NO_BOTS: readonly DeskBot[] = [];

/** Hide's face on a core before many bots, whose one room is the default bot's. */
export const HIDE_FACE = { id: DEFAULT_BOT, default: true, name: "Hide", look: null, photo: null };

/** This machine's bots, the default bot first. */
export function botsOf(desk: Pick<DeskSection, "bots"> | null | undefined): readonly DeskBot[] {
  return desk?.bots ?? NO_BOTS;
}

/** A bot by id; the default bot when that one is gone (a room left open on a bot another window deleted). */
export function botOf(desk: Pick<DeskSection, "bots"> | null | undefined, id: string): DeskBot | null {
  const bots = botsOf(desk);
  return bots.find((bot) => bot.id === id) ?? bots.find((bot) => bot.default) ?? null;
}

/** The bot a thread is in; a row from a core before many bots is the default bot's. */
export function rowBot(row: { bot?: string | null }): string {
  return row.bot ?? DEFAULT_BOT;
}

/** A thread's bot as its box's `@` menu, its rows and the sessions it handed work wear it: its own bot, else Hide's. */
export function rowBotFace(row: { bot?: string | null }, desk: Pick<DeskSection, "bots"> | null | undefined): DeskBot | typeof HIDE_FACE {
  return botsOf(desk).find((one) => one.id === rowBot(row)) ?? HIDE_FACE;
}

/**
 * What names the bot whose thread handed a session its task (operator 2026-12-04), one rule for every place its
 * conversation opens, beside Desk and over its pane: its card in the snapshot's newest cards (`desk_jobs.jobs`); else
 * the card the core sends for the open conversation's session (`desk_jobs.named`) when it names the thread that
 * started it, which the core reads from that thread's line past every cap. None when nothing names one, never a bot by
 * default: a named card of an ordinary session names no thread, and a record's card the app draws for an ended session
 * is never asked.
 */
export function handingCard(paneId: string | null, jobs: Pick<DeskJobsSection, "jobs" | "named"> | null | undefined): Pick<DeskJob, "bot" | "thread"> | null {
  if (paneId === null) return null;
  return jobs?.jobs.find((one) => one.pane_id === paneId)
    ?? jobs?.named.find((one) => one.pane_id === paneId && one.thread != null)
    ?? null;
}

/**
 * The bot whose work a card or a View in 개요 is (B21, B50, B51): `null` is no bot's (the operator's own session, a
 * mission's worker, a thread gone with its deleted bot), so no room lists it; one from a core before many bots, which
 * names none, is the default bot's.
 */
export function startedBy(item: { bot?: string | null }): string | null {
  return item.bot === undefined ? DEFAULT_BOT : item.bot;
}

/** One bot's dots and counts (B2, B7). */
export function botThreads(section: Pick<DeskThreadsSection, "bots"> | null | undefined, bot: string): DeskBotThreads | null {
  return section?.bots?.find((one) => one.bot === bot) ?? null;
}

/**
 * The sidebar's tiles: each bot with what its dot reads, its turn and its unread reply as the core's threads section
 * says, and its work as the notice list says (a thread of it thinks or a session it started works, never a wait for a
 * seat); off, Hide Bot calls no one and every dot is out.
 */
export function botTiles<Bot extends { id: string }>(bots: readonly Bot[], section: Pick<DeskThreadsSection, "bots"> | null | undefined, notices: Notices): BotTile<Bot>[] {
  return bots.map((bot) => {
    const own = botThreads(section, bot.id);
    return { bot, unread: own?.unread ?? false, turn: own?.turn ?? false, working: botWorking(notices, bot.id) };
  });
}

/** The one status the tile and palette show for a bot. */
export function botTileDot(tile: Pick<BotTile, "turn" | "unread" | "working">): "turn" | "unread" | "working" | null {
  return tile.turn ? "turn" : tile.unread ? "unread" : tile.working ? "working" : null;
}

/** Whether a row passes a room's project filter (B11): it worked in that project, or in none. */
export function passesFilter(row: Pick<DeskThreadRow, "projects">, filter: DeskBotFilter | null): boolean {
  if (filter === null) return true;
  const projects = row.projects ?? [];
  return filter.kind === "no_project" ? projects.length === 0 : projects.some((project) => project.id === filter.id);
}

/** How many threads the 스레드 tab lists with nothing picked: every one, from a core that counts by where each was opened, else those started in Hide; none before either. */
export function threadCount(own: Pick<DeskBotThreads, "listed" | "opened"> | null): number | null {
  if (own?.opened) return own.opened.room + own.opened.automation + own.opened.outside;
  return own?.listed ?? null;
}

/** A place outside as a pick of `거르기` names it (`DeskThreadsOpened`); none for the room's own conversation, which is no place outside. */
export function placeOpened({ place, id, name }: Pick<DeskOutsidePlace, "place" | "id" | "name">): DeskThreadsOpened | null {
  if (place === "conversation") return null;
  return { kind: "place", place, ...(id === undefined ? {} : { id }), ...(name === undefined ? {} : { name }) };
}

/** Whether `place`, as the core lists it, is the one pick `opened` names: a connection by its id, a program by its name. */
export function samePlace(place: Pick<DeskOutsidePlace, "place" | "id" | "name">, opened: Extract<DeskThreadsOpened, { kind: "place" }>): boolean {
  if (place.place !== opened.place) return false;
  if (opened.place === "connection") return place.id === opened.id;
  return opened.place !== "program" || place.name === opened.name;
}

/**
 * Whether a row was opened as `opened` says (mission-168 T1, `거르기 › 어디서 연 스레드`), as the core's `threads` read
 * judges it (`opened_in` in `hide-core/src/runtime/desk/thread_call.rs`): in the room by the operator or the bot, by an
 * automation, from outside, or in one place outside, a connection by its id and a program by its name; none takes every
 * one.
 */
export function openedIn(row: Pick<DeskThreadRow, "source" | "opener">, opened: DeskThreadsOpened | null): boolean {
  const outside = row.source !== undefined && row.source !== null;
  const automation = row.opener.kind === "automation";
  if (opened === null) return true;
  if (opened.kind === "room") return !outside && !automation;
  if (opened.kind === "automation") return !outside && automation;
  if (opened.kind !== "place") return outside;
  if (row.source !== opened.place) return false;
  if (opened.place === "connection") return row.opener.kind === "connection" && row.opener.id === opened.id;
  if (opened.place === "program") return row.opener.kind === "operator" && row.opener.from === opened.name;
  return true;
}

/**
 * What a thread's row names at its bar's end (drawing ⑫): the projects it worked in other than its bot's working
 * project, `add` (`+ hide-app`) when it worked in that one too, and every one when the bot has no start folder; a
 * thread that worked only where its bot works names none. Each is named and dimmed as the core says (`gone`).
 */
export function rowProjectNames(row: Pick<DeskThreadRow, "projects">, working: string | null): { add: boolean; projects: DeskThreadProject[] } {
  const all = row.projects ?? [];
  const others = all.filter((project) => project.id !== working);
  return { add: working !== null && others.length > 0 && all.some((project) => project.id === working), projects: others };
}

/**
 * One project's row of 개요 (mission-134 decision 2): the project, whether it is the bot's start folder and how many of
 * the bot's threads worked there, as the core composed it.
 */
export type RoomProject = { project: DeskThreadProject; start: boolean; count: number };

/**
 * 개요's projects: the core's parts of the bot (`desk_threads.bots[].parts`, composed from every thread of the bot) in
 * its order, then a project only a file lies in (`lies`), which no thread of the bot recorded yet, by name. Such a
 * project is one Hide lists, since a file's checkout is found only among listed ones, so it is never gone. The threads
 * that worked in no project are no row of it (drawings 01, 09): the 스레드 tab's `거르기` keeps them under `프로젝트 없음`.
 */
export function roomProjects(parts: readonly DeskBotPart[], lies: readonly ({ id: string; label: string } | null)[]): RoomProject[] {
  const rows = new Map(parts.flatMap(({ project, start, threads }) => (project ? [[project.id, { project, start, count: threads }] as const] : [])));
  const more = new Map<string, DeskThreadProject>();
  for (const project of lies) {
    if (project !== null && !rows.has(project.id) && !more.has(project.id)) more.set(project.id, { id: project.id, label: project.label, gone: false });
  }
  for (const project of [...more.values()].sort((a, b) => a.label.localeCompare(b.label))) rows.set(project.id, { project, start: false, count: 0 });
  return [...rows.values()];
}

/** What the bot settings hold while the operator edits them (B4, B6, B8, B9). */
export type BotDraft = {
  name: string;
  /** The look picked; null reads it from the name. */
  look: DeskBotLook | null;
  /** `keep` the picture the bot has (or none), `none` take it away, `new` the picture picked here. */
  photo: { kind: "keep" } | { kind: "none" } | { kind: "new"; url: string };
  agent: DeskAgentId | null;
  model: string | null;
  effort: string | null;
  /** The agent's profile by id; null for its built-in one (mission-132). */
  profile: string | null;
  project: string | null;
  words: string;
  /** How it answers, the operator's own words alone, added to the default (mission-181); null from a core before it, which the window neither shows nor sends. */
  answerStyle: string | null;
  memory: boolean;
  /** How many times bots may call each other in a talk of its room, 0 to 20 (PRD bot-to-bot-talk 3); null from a core before it, which the window neither shows nor sends. */
  talkLimit: number | null;
};

/** The most times bots may call each other in one talk, and a new bot's (PRD bot-to-bot-talk 3, 봇 설정). */
export const TALK_LIMIT_MAX = 20;
export const TALK_LIMIT_DEFAULT = 6;

/** A draft as the window first shows it: the bot's own settings, or a new bot's, which starts from the default bot's agent. */
export function botDraft(bot: DeskBot | null, start: { agent: DeskAgentId | null; model: string | null; effort: string | null; profile?: string | null; /** A new bot's count, where the core takes one (`desk.bot_talk`). */ talkLimit?: number | null; /** A new bot's answer style, empty where the core takes one (the default bot carries its own). */ answerStyle?: string | null }): BotDraft {
  if (!bot) return { name: "", look: null, photo: { kind: "keep" }, ...start, profile: start.profile ?? null, project: null, words: "", answerStyle: start.answerStyle ?? null, memory: true, talkLimit: start.talkLimit ?? null };
  return {
    name: bot.name,
    look: bot.look_picked ? bot.look : null,
    photo: { kind: "keep" },
    agent: bot.agent,
    model: bot.model,
    effort: bot.effort,
    profile: bot.profile ?? null,
    project: bot.project?.id ?? null,
    words: bot.words,
    answerStyle: bot.answer_style ?? null,
    memory: bot.memory,
    talkLimit: bot.talk_limit ?? null,
  };
}

/**
 * What a save sends (`bot_create`, `bot_edit`): a new bot every field the window shows, an edit only what changed, so
 * an edit from another window to a field this one did not touch stays. A picture picked here goes as the stage the
 * window uploaded it under; a look picked, or read from the name again, takes a picture away, as the core does.
 */
export function botEditOf(bot: DeskBot | null, draft: BotDraft, photoStage: string | null): DeskBotEdit {
  const name = draft.name.trim();
  const before = bot ? botDraft(bot, { agent: null, model: null, effort: null }) : null;
  const edit: DeskBotEdit = {};
  if (!before || name !== before.name) edit.name = name;
  const lookChanged = !before || !sameLook(draft.look, before.look);
  if (draft.photo.kind === "new" && photoStage !== null) edit.photo = photoStage;
  else if (draft.photo.kind === "none" || (lookChanged && (draft.look !== null || before !== null))) edit.look = draft.look;
  if (!before || draft.agent !== before.agent) edit.agent = draft.agent;
  if (!before || draft.model !== before.model) edit.model = draft.model;
  if (!before || draft.effort !== before.effort) edit.effort = draft.effort;
  if (!before || draft.profile !== before.profile) edit.profile = draft.profile;
  if (!before || draft.project !== before.project) edit.project = draft.project;
  if (!before || draft.words !== before.words) edit.words = draft.words;
  if (draft.answerStyle !== null && (!before || draft.answerStyle !== before.answerStyle)) edit.answer_style = draft.answerStyle;
  if (!before || draft.memory !== before.memory) edit.memory = draft.memory;
  if (draft.talkLimit !== null && (!before || draft.talkLimit !== before.talkLimit)) edit.talk_limit = draft.talkLimit;
  return edit;
}

function sameLook(a: DeskBotLook | null, b: DeskBotLook | null): boolean {
  return a === b || (a !== null && b !== null && a.animal === b.animal && a.color === b.color);
}

/**
 * The bots ⌥⇧n opens (Ctrl+Alt+Shift+n off macOS), first to ninth in the order of the sidebar's bot tiles, whether the
 * section is folded or not (mission-132): none while Hide Bot is off, while the device in front is not connected, or
 * while it is one reached over SSH or WSL alone, whose tiles are drawn off.
 */
export function numberedBots(state: { rest: SnapshotRest | null; desk: DeskSection | null }): Map<Digit, string> {
  const numbered = new Map<Digit, string>();
  if (!deskOn(state.desk) || sidebarBody(state.rest) === "disconnected" || directDevice(state.rest?.navigator?.devices, frontDeviceId(state.rest))) return numbered;
  (state.desk?.bots ?? []).slice(0, DIGITS.length).forEach((bot, index) => numbered.set(DIGITS[index]!, bot.id));
  return numbered;
}

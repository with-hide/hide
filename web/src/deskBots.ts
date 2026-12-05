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
import type { SnapshotRest } from "./snapshot";
import type { DeskAgentId, DeskBot, DeskBotFilter, DeskBotLook, DeskBotPart, DeskBotThreads, DeskJob, DeskJobsSection, DeskPartThread, DeskSection, DeskThreadProject, DeskThreadRow, DeskThreadsSection } from "./snapshot";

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
 * started it, which the core reads from that thread's line past every cap; else its thread page's card; else, in a
 * thread's session tab, that thread's row. None when nothing names one, never a bot by default: a named card of an
 * ordinary session names no thread, and a record's card the app draws for an ended session is never asked.
 */
export function handingCard(
  paneId: string | null,
  jobs: Pick<DeskJobsSection, "jobs" | "named"> | null | undefined,
  thread: { cards: readonly DeskJob[]; row: Pick<DeskThreadRow, "bot"> | null } | null,
): Pick<DeskJob, "bot"> | null {
  if (paneId === null) return null;
  return jobs?.jobs.find((one) => one.pane_id === paneId)
    ?? jobs?.named.find((one) => one.pane_id === paneId && one.thread != null)
    ?? thread?.cards.find((one) => one.pane_id === paneId)
    ?? thread?.row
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
 * The sidebar's tiles: each bot with what its dot reads. A bot works while a thread of its thinks or a session it
 * started works (the thread's state, whose reply bar draws the second as the still dot of a parent waiting on its
 * child); `counts.active` also counts a wait for a seat. Every such thread is among the core's rows or live rows.
 */
export function botTiles<Bot extends { id: string }>(bots: readonly Bot[], section: Pick<DeskThreadsSection, "bots" | "rows" | "live_rows"> | null | undefined): BotTile<Bot>[] {
  const working = new Set([...(section?.rows ?? []), ...(section?.live_rows ?? [])].filter((row) => row.state === "thinking" || row.state === "working").map(rowBot));
  return bots.map((bot) => {
    const own = botThreads(section, bot.id);
    return { bot, unread: own?.unread ?? false, turn: own?.turn ?? false, working: working.has(bot.id) };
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

/** One bot's rows, by its project filter, in the list's order. */
export function roomRows(rows: readonly DeskThreadRow[], bot: string, filter: DeskBotFilter | null): DeskThreadRow[] {
  return rows.filter((row) => rowBot(row) === bot && passesFilter(row, filter));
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
 * One project's part of 개요 (operator 2026-12-04, drawing `overview-by-project-approved`): the project, null for
 * `프로젝트 없음`, whether it is the bot's start folder, how many of the bot's threads worked there and the newest of
 * them, as the core composed it, then what the room has there: the sessions and missions its threads started and the
 * files they opened.
 */
export type RoomGroup<Card, File> = {
  project: DeskThreadProject | null;
  start: boolean;
  count: number;
  threads: readonly DeskPartThread[];
  sessions: Card[];
  missions: Card[];
  files: File[];
};

/**
 * 개요 by project: the core's parts of the bot (`desk_threads.bots[].parts`, composed from every thread of the bot) in
 * its order, then a project only a session, a mission or a file lies in, which no thread of the bot recorded yet (a
 * session still waiting for its place, a file in a project its bot never opened one in), by name, then `프로젝트
 * 없음`. Such a project is one Hide lists, since a card names only a listed project and `fileProject` finds only a listed
 * checkout, so it is never gone. A session or mission lies where its card says it runs, a file where `fileProject` finds
 * it.
 */
export function roomGroups<Card extends Pick<DeskJob, "project">, File>(
  parts: readonly DeskBotPart[],
  glance: { sessions: readonly Card[]; missions: readonly Card[]; files: readonly File[] },
  fileProject: (file: File) => { id: string; label: string } | null,
): RoomGroup<Card, File>[] {
  const group = (project: DeskThreadProject | null, part?: DeskBotPart): RoomGroup<Card, File> => ({
    project, start: part?.start ?? false, count: part?.threads ?? 0, threads: part?.recent ?? [], sessions: [], missions: [], files: [],
  });
  const groups = new Map<string, RoomGroup<Card, File>>();
  let none: RoomGroup<Card, File> | null = null;
  for (const part of parts) {
    if (part.project) groups.set(part.project.id, group(part.project, part));
    else none = group(null, part);
  }
  const more = new Map<string, DeskThreadProject>();
  const lies = (project: { id: string; label: string } | null) => {
    if (project && !groups.has(project.id) && !more.has(project.id)) more.set(project.id, { id: project.id, label: project.label, gone: false });
  };
  const cardProject = (card: Card) => (card.project.workspace_id ? { id: card.project.workspace_id, label: card.project.label } : null);
  for (const card of [...glance.sessions, ...glance.missions]) lies(cardProject(card));
  for (const file of glance.files) lies(fileProject(file));
  for (const project of [...more.values()].sort((a, b) => a.label.localeCompare(b.label))) groups.set(project.id, group(project));
  const at = (project: { id: string } | null) => {
    if (project) return groups.get(project.id)!;
    none ??= group(null);
    return none;
  };
  for (const card of glance.sessions) at(cardProject(card)).sessions.push(card);
  for (const card of glance.missions) at(cardProject(card)).missions.push(card);
  for (const file of glance.files) at(fileProject(file)).files.push(file);
  // `프로젝트 없음` last, drawn only when something lies in none.
  return none ? [...groups.values(), none] : [...groups.values()];
}

/**
 * The threads of `numbers` (the head's asking or active) that are in `bot`'s room, in their order. Every live thread is
 * among the core's rows or live rows, which name its bot; one read in neither is left out rather than guessed.
 */
export function botNumbers(numbers: readonly number[] | undefined, bot: string, rowOf: (number: number) => DeskThreadRow | null): number[] {
  return (numbers ?? []).filter((number) => {
    const row = rowOf(number);
    return row !== null && rowBot(row) === bot;
  });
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
  memory: boolean;
};

/** A draft as the window first shows it: the bot's own settings, or a new bot's, which starts from the default bot's agent. */
export function botDraft(bot: DeskBot | null, start: { agent: DeskAgentId | null; model: string | null; effort: string | null; profile?: string | null }): BotDraft {
  if (!bot) return { name: "", look: null, photo: { kind: "keep" }, ...start, profile: start.profile ?? null, project: null, words: "", memory: true };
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
    memory: bot.memory,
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
  if (!before || draft.memory !== before.memory) edit.memory = draft.memory;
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

// Many Hide Bots (PRD Hide Bot 2 D-06, D-07, D-14): which bots this
// machine has, which bot a thread is in, and what one bot's room lists. The
// core keeps the bots, their threads' bot and each room's project filter
// (`desk.bots`, `desk_threads.bots`, `desk.lane.bot_filters`); a window
// reads them through these and keeps only which room is in front
// (`deskRoom.bot`).

import type { BotTile } from "./components/sidebar-bots";
import { DEFAULT_BOT } from "./deskRoom";
import type { DeskBotEdit } from "./deskThreadCall";
import type { DeskAgentId, DeskBot, DeskBotFilter, DeskBotLook, DeskBotThreads, DeskJob, DeskJobsSection, DeskSection, DeskThreadRow, DeskThreadsSection } from "./snapshot";
import { catalogWorkspaces, type SnapshotRest } from "./snapshot";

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
 * The sidebar's tiles: each bot with what its dot reads. A bot works while a thread of its wears the core's working
 * mark on its reply bar (thinking, or a session it started at work); `counts.active` also counts a wait for a seat.
 * Every such thread is among the core's rows or live rows.
 */
export function botTiles<Bot extends { id: string }>(bots: readonly Bot[], section: Pick<DeskThreadsSection, "bots" | "rows" | "live_rows"> | null | undefined): BotTile<Bot>[] {
  const working = new Set([...(section?.rows ?? []), ...(section?.live_rows ?? [])].filter((row) => row.mark === "going").map(rowBot));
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

/** The catalog's current name of each project Hide lists, by id: a project a thread recorded that is not here is gone. */
export type ListedProjects = ReadonlyMap<string, string>;

export function listedProjects(rest: SnapshotRest | null): ListedProjects {
  return new Map(catalogWorkspaces(rest).map((workspace) => [workspace.id, workspace.label]));
}

/**
 * A project a thread worked in, as a row and 개요 name it (operator decision 2026-12-04, drawing ⑫): the catalog's name
 * while Hide lists it, else the name it was recorded under, `gone` so it is drawn dimmed.
 */
export type NamedProject = { id: string; label: string; gone: boolean };

function named(project: { id: string; label: string }, listed: ListedProjects): NamedProject {
  const label = listed.get(project.id);
  return label === undefined ? { id: project.id, label: project.label, gone: true } : { id: project.id, label, gone: false };
}

/**
 * What a thread's row names at its bar's end (drawing ⑫): the projects it worked in other than its bot's working
 * project, `add` (`+ hide-app`) when it worked in that one too, and every one when the bot has no start folder; a
 * thread that worked only where its bot works names none.
 */
export function rowProjectNames(row: Pick<DeskThreadRow, "projects">, working: string | null, listed: ListedProjects): { add: boolean; projects: NamedProject[] } {
  const all = row.projects ?? [];
  const others = all.filter((project) => project.id !== working).map((project) => named(project, listed));
  return { add: working !== null && others.length > 0 && all.some((project) => project.id === working), projects: others };
}

/** A project of a bot's room as 개요 lists it, with how many of the room's threads worked in it. */
export type RoomProject = NamedProject & { count: number; working: boolean };

/**
 * 개요's `프로젝트` (drawing ⑪ ②, ⑫): the bot's start folder first, marked, even with no thread, then the other
 * projects its threads worked in by how many, then how many threads worked in none (`none`). The project the room is
 * filtered to stays listed while none of the rows the window holds went there. Counted over the rows the window holds.
 */
export function roomProjects(
  rows: readonly DeskThreadRow[],
  bot: string,
  working: { id: string; name: string; gone: boolean } | null,
  listed: ListedProjects,
  picked: string | null = null,
): { projects: RoomProject[]; none: number } {
  const counts = new Map<string, RoomProject>();
  const add = (project: { id: string; label: string }, count: number) => {
    const known = counts.get(project.id);
    if (known) known.count += count;
    else counts.set(project.id, { ...named(project, listed), count, working: project.id === working?.id });
  };
  // The start folder is gone as the core says, where a new thread starts in no project (review round 3).
  if (working) counts.set(working.id, { ...named({ id: working.id, label: working.name }, listed), gone: working.gone, count: 0, working: true });
  let none = 0;
  for (const row of rows) {
    if (rowBot(row) !== bot) continue;
    const went = row.projects ?? [];
    if (went.length === 0) none += 1;
    for (const project of went) add(project, 1);
  }
  if (picked !== null && !counts.has(picked)) add({ id: picked, label: listed.get(picked) ?? picked }, 0);
  const projects = [...counts.values()].sort(roomOrder);
  return { projects, none };
}

/** 개요's order of a room's projects (operator 2026-12-04): the start folder first, then by threads, then by name. */
function roomOrder(a: RoomProject, b: RoomProject): number {
  return Number(b.working) - Number(a.working) || b.count - a.count || a.label.localeCompare(b.label);
}

/**
 * One project's part of 개요 (operator 2026-12-04, drawing `overview-by-project-approved`): the project, null for
 * `프로젝트 없음`, then what the room has there: the sessions and missions its threads started, the files they opened,
 * and its threads, newest first.
 */
export type RoomGroup<Card, File> = { project: RoomProject | null; threads: DeskThreadRow[]; sessions: Card[]; missions: Card[]; files: File[] };

/**
 * 개요 by project: `roomProjects`' projects in its order, each project a session, a mission or a file lies in added after
 * them in the same order even with no thread the window holds, then `프로젝트 없음` with what lies in none. A session or
 * mission lies where its card says it runs; a file where `fileProject` finds it; a thread in each project it worked in.
 */
export function roomGroups<Card extends Pick<DeskJob, "project">, File>(
  rows: readonly DeskThreadRow[],
  bot: string,
  working: { id: string; name: string; gone: boolean } | null,
  listed: ListedProjects,
  picked: string | null,
  glance: { sessions: readonly Card[]; missions: readonly Card[]; files: readonly File[] },
  fileProject: (file: File) => string | null,
): RoomGroup<Card, File>[] {
  const { projects } = roomProjects(rows, bot, working, listed, picked);
  const known = new Set(projects.map((project) => project.id));
  const more: RoomProject[] = [];
  const add = (id: string, label: string) => {
    if (known.has(id)) return;
    known.add(id);
    more.push({ ...named({ id, label }, listed), count: 0, working: false });
  };
  for (const card of [...glance.sessions, ...glance.missions]) if (card.project.workspace_id) add(card.project.workspace_id, card.project.label);
  for (const file of glance.files) {
    const id = fileProject(file);
    if (id) add(id, listed.get(id) ?? id);
  }
  const groups = new Map<string | null, RoomGroup<Card, File>>();
  const empty = (project: RoomProject | null): RoomGroup<Card, File> => ({ project, threads: [], sessions: [], missions: [], files: [] });
  for (const project of [...projects, ...more.sort(roomOrder)]) groups.set(project.id, empty(project));
  const at = (id: string | null) => {
    const group = groups.get(id) ?? empty(null);
    groups.set(id, group);
    return group;
  };
  const newest = [...rows].filter((row) => rowBot(row) === bot).sort((a, b) => b.last_at_unix_ms - a.last_at_unix_ms);
  for (const row of newest) {
    const went = row.projects ?? [];
    if (went.length === 0) at(null).threads.push(row);
    for (const project of went) at(project.id).threads.push(row);
  }
  for (const card of glance.sessions) at(card.project.workspace_id).sessions.push(card);
  for (const card of glance.missions) at(card.project.workspace_id).missions.push(card);
  for (const file of glance.files) at(fileProject(file)).files.push(file);
  // `프로젝트 없음` last, drawn only when something lies in none.
  const none = groups.get(null);
  groups.delete(null);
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
  project: string | null;
  words: string;
  memory: boolean;
};

/** A draft as the window first shows it: the bot's own settings, or a new bot's, which starts from the default bot's agent. */
export function botDraft(bot: DeskBot | null, start: { agent: DeskAgentId | null; model: string | null; effort: string | null }): BotDraft {
  if (!bot) return { name: "", look: null, photo: { kind: "keep" }, ...start, project: null, words: "", memory: true };
  return {
    name: bot.name,
    look: bot.look_picked ? bot.look : null,
    photo: { kind: "keep" },
    agent: bot.agent,
    model: bot.model,
    effort: bot.effort,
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
  if (!before || draft.project !== before.project) edit.project = draft.project;
  if (!before || draft.words !== before.words) edit.words = draft.words;
  if (!before || draft.memory !== before.memory) edit.memory = draft.memory;
  return edit;
}

function sameLook(a: DeskBotLook | null, b: DeskBotLook | null): boolean {
  return a === b || (a !== null && b !== null && a.animal === b.animal && a.color === b.color);
}

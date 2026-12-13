// A Hide Bot thread's list, the column of its left (operator decision 2026-12-09, thread #66; Doop IU3tK-WzHi page
// rDxwRPDU0I, frames 1, 4, 5; mission-141 decisions D-A, D-B; operator, thread #94, 2026-12-11): what the thread opened,
// in six groups in a fixed order, 볼 것, 미션, 작업, PR, 브라우저, 파일, an empty one not drawn and a dot that lights never
// moving a row. Every value is one the
// core or the window already decided (the thread row's `made`, the missions' records, the sessions' marks and words, the
// thread desk's tabs); this module only places them, once, so the column and the head's toggle count the same lines.

import { byTreeRank } from "./agentRow";
import { samePull } from "./codeHost";
import { repoLabel } from "./missionRepos";
import { namesRepositories, nodeRepo } from "./missions";
import { shelfViews } from "./components/desk/output-shelf";
import type { DeskOutput } from "./desk";
import { outputKey, shownKey } from "./deskThreads";
import { sameDetailItem, type DetailItem, type Mission, type RowMark, type SessionPull, type ViewDisplaySnapshot } from "./snapshot";

/** How many 볼 것 lines the list shows; the rest are one `이전 N개 ›` line (frame 4). */
export const VIEW_LINES = 5;

/** How many lines PR, 브라우저 and 파일 show before their `모두 보기` (frame 2, 많아지면 접기). */
export const FIRST_LINES = 3;

/** One session as the list draws it: its sidebar row's mark and the task list's word for it, or its card's when it ended. */
export type ListSession = {
  pane: string;
  name: string;
  mark: RowMark | null;
  read: boolean;
  words: string;
  /** Its card says it ended (failed, cancelled, closed, archived, moved out): the row is dimmed and `×` clears it. */
  ended: boolean;
  /** Its agent's kind, whose logo stands beside its mark (operator, mission-141 gate d1); null where neither its card nor its row names one. */
  agent: string | null;
  /**
   * Where its sidebar row stands among siblings, most urgent first, as the core ranks a tree's rows (`RowState::tree_rank`:
   * asking or raised, waiting, working, asleep, the rest); null for a session Hide has no row of, which ranks last.
   */
  rank: number | null;
};

/**
 * Sessions most urgent first, by the core's sibling rank (`rank`), the list's order among equals: what a line standing
 * for several sessions draws its dot and marks from (the folded rail's mission and 작업 lines, operator 2026-12-12).
 */
export function urgentSessions(sessions: readonly ListSession[]): ListSession[] {
  return byTreeRank(sessions, (session) => session.rank);
}

export type ListMission = { mission: Mission; sessions: ListSession[] };

export type ThreadListModel = {
  /**
   * The first `VIEW_LINES` of the thread's Views as `shelfViews` splits them (not looked at first, then looked at, each in
   * the core's order), how many more the row holds, and `more` when the core's row left older ones out (it keeps 12).
   */
  views: { lines: DeskOutput[]; older: number; total: number; all: DeskOutput[]; more: boolean } | null;
  /** The key a View's line is cleared by (`listKey`, with the core's stamp of its last open). */
  viewKey: (output: DeskOutput) => string;
  missions: ListMission[];
  work: ListSession[];
  pulls: SessionPull[];
  browser: ViewDisplaySnapshot[];
  /** The document tabs of the desk no View shows, files, changes and outside files: what the operator opened there (`operatorFiles`). */
  files: ViewDisplaySnapshot[];
  /** Every line the list holds, those past `모두 보기` included: the number the head's panel toggle wears. */
  count: number;
};

export type ThreadListInput = {
  /** `row.made.outputs`, which the core keeps one per file or page (`made.rs`, `shown_key`) in its order. */
  outputs: readonly DeskOutput[];
  /** `row.made.more`: the core's row left older Views out. */
  more: boolean;
  /**
   * When an agent last opened each View, by its id, as the core's record of Views says (`desk_jobs.glance.files`
   * `opened_at_unix_ms`), which a fresh open moves; a View the record does not hold has none.
   */
  stamps: ReadonlyMap<string, number>;
  /** The missions the thread records, as the store holds them, in the thread's order. */
  missions: readonly Mission[];
  /** The panes of the sessions the thread started, in the order it started them. */
  started: readonly string[];
  /** The sessions opened at this left, newest last (`DeskLeft.opened`). */
  opened: readonly string[];
  /** Each pane's line; a pane with none is not drawn (its row and its card are both gone). */
  lines: ReadonlyMap<string, ListSession>;
  /** The lines the operator cleared from this list with `×` (`listKey`). */
  cleared: ReadonlySet<string>;
  pulls: readonly SessionPull[];
  /**
   * The thread's desk: the place the core keeps it at, which a View of it names as its device and checkout, and its
   * tabs in the order its areas hold them; null while the thread has none.
   */
  desk: (ListDesk & { displays: readonly ViewDisplaySnapshot[] }) | null;
};

/** The place the core keeps a thread's desk at, which a View of it names as its device and checkout. */
type ListDesk = { device_id: string; path: string };

/**
 * The list of a thread. Under each mission its Conductor, then its workers the thread started or the operator opened at
 * this left (D-A, D-B); a session of a listed mission is never listed in 작업, which holds the rest of the sessions the
 * thread started. Pull requests and the desk's browser and file tabs come newest first: a pull request by its number,
 * which its host gives in the order they were opened, a tab the last one placed leading.
 */
export function threadList(input: ThreadListInput): ThreadListModel {
  const placed = new Set<string>();
  const line = (pane: string | null) => {
    if (pane === null || placed.has(pane)) return null;
    const found = input.lines.get(pane);
    if (!found || (found.ended && input.cleared.has(listKey({ session: pane })))) return null;
    placed.add(pane);
    return found;
  };
  // Which listed mission a session belongs to is decided before any is placed, so a worker the thread started is read
  // under its mission whether or not the operator opened it.
  const belongs = new Set(input.missions.flatMap((mission) => [mission.conductor.pane_id, ...mission.nodes.flatMap((node) => (node.pane_id ? [node.pane_id] : []))]));
  const missions = input.missions.map((mission) => {
    const workers = new Set(mission.nodes.flatMap((node) => (node.pane_id ? [node.pane_id] : [])));
    const shown = [...input.started, ...input.opened].filter((pane) => workers.has(pane));
    const sessions = [line(mission.conductor.pane_id), ...shown.map(line)].filter((one): one is ListSession => one !== null);
    return { mission, sessions };
  });
  const started = input.started.filter((pane) => !belongs.has(pane)).map(line).filter((one): one is ListSession => one !== null);
  // The sessions still standing before the ended ones, each in the order the thread started them, so the first lines 작업
  // shows before its 모두 보기 are those still at work (operator, 2026-12-11).
  const work = [...started.filter((one) => !one.ended), ...started.filter((one) => one.ended)];
  const split = shelfViews(input.outputs);
  const key = (output: DeskOutput) => listKey({ view: output, stamp: input.stamps.get(output.id) ?? null });
  const outputs = [...split.toLook, ...split.seen].filter((output) => !input.cleared.has(key(output)));
  const total = outputs.length;
  const views = total > 0 ? { lines: outputs.slice(0, VIEW_LINES), older: Math.max(0, total - VIEW_LINES), total, all: outputs, more: input.more } : null;
  const tabs = [...(input.desk?.displays ?? [])].reverse();
  const browser = tabs.filter((display) => display.kind === "browser");
  const files = input.desk ? operatorFiles(input.desk, tabs, input.outputs) : [];
  const pulls = [...input.pulls].sort((a, b) => b.number - a.number);
  const count = total + missions.reduce((sum, one) => sum + 1 + one.sessions.length, 0) + work.length + pulls.length + browser.length + files.length;
  return { views, viewKey: key, missions, work, pulls, browser, files, count };
}

/**
 * The document tabs of the desk that no View shows (operator, thread #94, 2026-12-11): what the operator opened there,
 * such as a file name pressed in the conversation, a file's changes from Changes or a file outside every checkout, so
 * none of the operator's own tabs is missing from the list (review of PR 3917, R1). A file stands once however many
 * areas show it; a View shows a file tab when it is that tab, named by its desk's place as a View id is only one desk's
 * (`outputKey`), or names the same file on its machine (`shownKey`), as a session's View of a file in its checkout and
 * the operator's tab of it on the desk do; a View the operator cleared from 볼 것 with `×` still shows it, so clearing
 * it never moves it here. A change tab and an outside file are tabs of their own, each listed as itself. A card tab is
 * left out: it is what a mission's or a pull request's line opens.
 */
function operatorFiles(desk: ListDesk, tabs: readonly ViewDisplaySnapshot[], outputs: readonly DeskOutput[]): ViewDisplaySnapshot[] {
  const views = new Set(outputs.map(outputKey));
  const shown = new Set(outputs.map(shownKey));
  const files = new Map<string, ViewDisplaySnapshot>();
  for (const tab of tabs) {
    if (tab.kind === "diff" || tab.kind === "external") {
      files.set(`tab:${tab.id}`, tab);
      continue;
    }
    if (tab.kind !== "file") continue;
    const names = tabNames(desk, tab);
    if (views.has(names.view) || names.file === null) continue;
    if (!shown.has(names.file) && !files.has(names.file)) files.set(names.file, tab);
  }
  return [...files.values()];
}

/**
 * A tab of the thread's desk as a View of the thread names what it shows: the View it is, named by its desk's place as
 * a View id is only one desk's (`outputKey`), and for a file tab the file on its machine (`shownKey`), which a
 * session's View of that file in its checkout names too.
 */
function tabNames(desk: ListDesk, tab: ViewDisplaySnapshot): { view: string; file: string | null } {
  const view = outputKey({ device_id: desk.device_id, checkout: desk.path, id: tab.id });
  if (tab.kind !== "file") return { view, file: null };
  return { view, file: shownKey({ id: tab.id, device_id: tab.origin?.device_id ?? null, checkout: tab.origin?.path ?? null, path: tab.path, url: null }) };
}

/** A session also holds pulls outside its missions. Match a held pull by its host reference, or by its full address on older records. */
export function listPullRepo(missions: readonly ListMission[], pull: SessionPull): string | null {
  for (const { mission } of missions) {
    if (!namesRepositories(mission.nodes)) continue;
    for (const node of mission.nodes) {
      const held = node.prs.find((pr) => pr.reference && pull.reference
        ? samePull(pr.reference, pull.reference)
        : !!pull.url && (pr.url ?? pr.reference?.url) === pull.url);
      if (held) return repoLabel(mission.repos, held.repo ?? nodeRepo(node));
    }
  }
  return null;
}

/** The key a line of the list is picked by (`shownLine`): a mission's, a pull request's, a desk tab's or a View's. */
export const pickKey = {
  mission: (id: string) => `mission:${id}`,
  pull: (pull: Pick<SessionPull, "url">) => `pull:${pull.url}`,
  tab: (display: Pick<ViewDisplaySnapshot, "id">) => `tab:${display.id}`,
  view: (output: DeskOutput) => `view:${outputKey(output)}`,
};

/**
 * The line of the list whose tab the thread's desk shows in front (`tab`, its active area's), which the list draws
 * picked as every sidebar list draws its pick (operator, thread #94, 2026-12-11): a mission's line for its map, a pull
 * request's for its card (`pullCard`, the card it opens as), a browser or file tab's own line, else the 볼 것 line of the
 * View that is that tab or shows its file; null when no line names it.
 */
export function shownLine(model: ThreadListModel, desk: ListDesk, tab: ViewDisplaySnapshot, pullCard: (pull: SessionPull) => DetailItem | null): string | null {
  const card = tab.card;
  if (card?.kind === "mission") return model.missions.some((one) => one.mission.id === card.mission) ? pickKey.mission(card.mission) : null;
  if (card) {
    const pull = model.pulls.find((one) => sameDetailItem(pullCard(one), card));
    return pull ? pickKey.pull(pull) : null;
  }
  if ([...model.browser, ...model.files].some((one) => one.id === tab.id)) return pickKey.tab(tab);
  const names = tabNames(desk, tab);
  const view = model.views?.lines.find((output) => outputKey(output) === names.view || shownKey(output) === names.file);
  return view ? pickKey.view(view) : null;
}

/**
 * The key a line cleared with `×` is kept by (decision D-C): an ended session's pane; a View's id with when an agent last
 * opened it (`stamp`), which the core moves on every open of it again, so a View an agent opens again comes back on the
 * list however it was looked at. A View the core's record no longer stamps (past its cap) falls back to whether it was
 * looked at, which a fresh open turns to not looked at.
 */
export function listKey(line: { session: string } | { view: Pick<DeskOutput, "id" | "seen">; stamp: number | null }): string {
  if ("session" in line) return `session:${line.session}`;
  return `view:${line.view.id}:${line.stamp ?? (line.view.seen ? "seen" : "new")}`;
}

/**
 * The cleared lines of Views the thread still lists whose key no longer matches (an agent opened it again, or it was
 * looked at since, decision D-E): they are let go, so the line, back on the list, does not leave again once read.
 */
export function staleListKeys(cleared: readonly string[], outputs: readonly DeskOutput[], key: (output: DeskOutput) => string): string[] {
  return cleared.filter((entry) => outputs.some((output) => entry.startsWith(`view:${output.id}:`) && entry !== key(output)));
}

/** Every display of an area tree, in the order the tree holds them. */
export function layoutDisplays<I>(node: { area: { displays: I[] } } | { split: { first: unknown; second: unknown } }): I[] {
  if ("area" in node) return node.area.displays;
  const split = node.split as { first: typeof node; second: typeof node };
  return [...layoutDisplays<I>(split.first), ...layoutDisplays<I>(split.second)];
}

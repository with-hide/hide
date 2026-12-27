// Another machine's work as this window draws it (PRD device-connect-iroh
// D-50, D-74, B10, B49, B68): the panes a paired machine's work runs in on
// this computer (`navigator.guest_panes`), and what a connected machine this
// one opens told of its own Needs You and Done (`navigator.peer_work`). The
// core and hided own every value; this only places and words them, so each
// rule is tested without a browser.
//
// A pane of another machine's work is none of this core's: it has no tab,
// row or state here. A window reads it, types into it, sizes it and closes
// it, and everything else is done on the machine that asked for the work.

import { tileMonogram } from "./tileMonogram";
import type { MessageKey } from "./i18n/catalogs";
import { noticesOf } from "./notices";
import type { PeerWorkLine as ToldLine, PeerWorkRow as ToldRow } from "./generated/snapshot";
import type { PhoneAgent, PhoneMissionOnWire } from "./mobile/protocol";
import { standByTime, type DeskAskWords } from "./ownAsks";
import type { AgentRow, AgentWait, AutomationRun, DeskThreadAsk, DeskThreadRow, GuestPanes, PeerWork, RowMark, RowTurn, SnapshotRest, Workspace } from "./snapshot";
import { standItems } from "./taskList";

/** One pane of another machine's work on this computer, as a row and a tab draw it. */
export type GuestPane = {
  /** Its address here, `guest:<device>:pane:<pane>`: what the terminal is drawn and typed into by. */
  id: string;
  /** The machine that asked for the work. */
  deviceId: string;
  key: string;
  machine: string;
  /** The machine's letters, as its rail tile would draw them (`MB`). */
  mark: string;
  folder: string | null;
  /**
   * What the row is called, as its machine calls it: the name it shows it by
   * (its agent's label or its tab's given name), else for a plain terminal
   * the branch it stands on in this window's words ("터미널 · main"), else
   * the folder's own name, else the pane's id there.
   */
  label: string;
  /** Where the work stands, as its machine draws its row; `null` while that machine has told none (an earlier build, or a machine away). */
  status: RowMark | null;
  /** This computer's project that holds the folder, when one does. */
  projectId: string | null;
  /** That project's name. */
  project: string | null;
  /** That project's checkout that holds the folder, by its longest path: the row the work stands under. */
  checkoutId: string | null;
  /** The agent its machine says runs in it (`claude`, `codex`, ...), for the row's logo; `null` for a plain terminal, or a machine whose build tells none. */
  agent: string | null;
};

const NO_GUESTS: GuestPanes[] = [];
const NO_WORK: PeerWork[] = [];

/** `path` is `root` itself or below it, by whole names. */
function within(path: string, root: string): boolean {
  const trimmed = root.replace(/\/+$/, "");
  return trimmed !== "" && (path === trimmed || path.startsWith(`${trimmed}/`));
}

const MARKS: readonly string[] = ["turn", "look", "going", "waiting", "done", "unread", "quiet", "unknown", "asleep"] satisfies RowMark[];

/** The mark another machine drew its row with, when this build knows it. */
export function markOf(mark: string | null | undefined): RowMark | null {
  return mark && MARKS.includes(mark) ? (mark as RowMark) : null;
}

function folderName(folder: string): string {
  const names = folder.split("/").filter(Boolean);
  return names[names.length - 1] ?? folder;
}

/** The name a paired machine goes by: the one its pairing recorded, else its device id. */
export function peerName(rest: SnapshotRest | null | undefined, deviceId: string): string {
  return rest?.navigator?.peers?.find((peer) => peer.device_id === deviceId)?.name ?? deviceId;
}

/**
 * Every pane of another machine's work on this computer, oldest first within
 * its machine. `projects` are this computer's own: a pane started in a folder
 * one of them holds stands under that project, by the longest checkout path
 * that holds it. `terminal` words a plain terminal by its branch.
 */
export function guestPanes(rest: SnapshotRest | null | undefined, projects: readonly Workspace[], terminal: (branch: string) => string): GuestPane[] {
  const guests = rest?.navigator?.guest_panes ?? NO_GUESTS;
  if (guests.length === 0) return [];
  const placeOf = (folder: string | null): { projectId: string | null; project: string | null; checkoutId: string | null } => {
    let best: { project: Workspace; checkoutId: string; length: number } | null = null;
    if (folder === null) return { projectId: null, project: null, checkoutId: null };
    for (const project of projects) {
      for (const checkout of project.checkouts) {
        if (!within(folder, checkout.path)) continue;
        if (best === null || checkout.path.length > best.length) best = { project, checkoutId: checkout.id, length: checkout.path.length };
      }
    }
    return { projectId: best?.project.id ?? null, project: best?.project.label ?? null, checkoutId: best?.checkoutId ?? null };
  };
  return guests.flatMap((guest) => {
    const machine = peerName(rest, guest.device_id);
    return [...guest.panes]
      .sort((left, right) => left.since_unix_ms - right.since_unix_ms)
      .map((pane) => {
        const folder = pane.folder ?? null;
        const branch = pane.branch?.trim();
        const label = pane.name?.trim() || (branch ? terminal(branch) : null) || (folder ? folderName(folder) : pane.pane);
        return { id: pane.id, deviceId: guest.device_id, key: guest.key, machine, mark: tileMonogram(machine), folder, label, status: markOf(pane.mark), agent: pane.agent?.trim() || null, ...placeOf(folder) };
      });
  });
}

/**
 * How one project's tree is drawn now, for placing other machines' work in
 * it: whether the project is open, the checkouts it draws as rows, and the
 * checkouts a closed fold keeps (다른 체크아웃).
 */
export type GuestLayout = { open: boolean; rows: ReadonlySet<string>; folded: ReadonlySet<string> };

/** A project whose tree is open and draws no checkout as a row, as when every checkout waits under 정리할 것: its panes all stand at its end. */
export const NO_CHECKOUT_ROWS: GuestLayout = { open: true, rows: new Set(), folded: new Set() };

/** The fold of `projectId`'s tree that hides `pane`'s place: the project's own, the 다른 체크아웃 fold its checkout waits in, or none. */
export type GuestFold = "project" | "others" | null;

function foldOf(pane: GuestPane, layout: GuestLayout): GuestFold {
  if (!layout.open) return "project";
  if (pane.checkoutId !== null && !layout.rows.has(pane.checkoutId) && layout.folded.has(pane.checkoutId)) return "others";
  return null;
}

/**
 * Where `projectId`'s panes of other machines' work stand (B10, operator
 * review 2026-11-25): each under the checkout row that holds its folder,
 * after that checkout's own rows; at the project's end, inside it, when its
 * checkout has no row of its own (the project's row stands for it, or it
 * waits under 정리할 것 or is a Hide AI checkout the tree does not draw);
 * and nowhere while a fold hides its place, the project's own or the fold
 * its checkout waits in.
 */
export function guestPlaces(panes: readonly GuestPane[], projectId: string, layout: GuestLayout): { byCheckout: ReadonlyMap<string, GuestPane[]>; atEnd: GuestPane[] } {
  const byCheckout = new Map<string, GuestPane[]>();
  const atEnd: GuestPane[] = [];
  for (const pane of panes) {
    if (pane.projectId !== projectId || foldOf(pane, layout) !== null) continue;
    if (pane.checkoutId !== null && layout.rows.has(pane.checkoutId)) byCheckout.set(pane.checkoutId, [...(byCheckout.get(pane.checkoutId) ?? []), pane]);
    else atEnd.push(pane);
  }
  return { byCheckout, atEnd };
}

/**
 * Which of `projectId`'s folds holds the pane the center shows (`inFront`),
 * when one hides it: that fold is marked as holding it, as for this
 * computer's own checkout in front.
 */
export function guestFoldInFront(panes: readonly GuestPane[], inFront: string | null, projectId: string, layout: GuestLayout): GuestFold {
  const pane = inFront === null ? undefined : panes.find((candidate) => candidate.id === inFront && candidate.projectId === projectId);
  return pane ? foldOf(pane, layout) : null;
}

/** The heads a person folded, as the core keeps them: a machine and the folder of the place the head stands in, `""` outside every project. */
export type GuestHeadFolds = readonly { device_id: string; folder: string }[];

/**
 * Whether `machine`'s head in the place whose folder is `folder` is open,
 * and whether, folded, it holds the pane the center shows and is marked as
 * holding it as the list's other folds are.
 */
export function guestHead(folds: GuestHeadFolds, machine: GuestMachine, folder: string, inFront: string | null): { open: boolean; current: boolean } {
  const open = !folds.some((fold) => fold.device_id === machine.deviceId && fold.folder === folder);
  return { open, current: !open && machine.panes.some((pane) => pane.id === inFront) };
}

/** The panes of other machines' work that stand under no project this list draws a tree for (`projects`): the list's end, one head per machine. */
export function guestsOutside(panes: readonly GuestPane[], projects: ReadonlySet<string>): GuestPane[] {
  return panes.filter((pane) => pane.projectId === null || !projects.has(pane.projectId));
}

/** One machine's panes among `panes`, under the one head a list draws for that machine: its name and letters once, in the order the machines first appear. */
export type GuestMachine = { deviceId: string; machine: string; mark: string; panes: GuestPane[] };

export function byMachine(panes: readonly GuestPane[]): GuestMachine[] {
  const machines = new Map<string, GuestMachine>();
  for (const pane of panes) {
    const machine = machines.get(pane.deviceId) ?? { deviceId: pane.deviceId, machine: pane.machine, mark: pane.mark, panes: [] };
    machine.panes.push(pane);
    machines.set(pane.deviceId, machine);
  }
  return [...machines.values()];
}

/** The panes a tab strip draws beside `pane`: the same machine's in the same place, the project or the machine's own group. */
export function guestTabs(panes: readonly GuestPane[], pane: GuestPane): GuestPane[] {
  return panes.filter((other) => other.deviceId === pane.deviceId && other.projectId === pane.projectId);
}

/**
 * What stands in a closed pane's place (B10): the next tab of that work in
 * the same place, else the one before it, else the project row it stood
 * under, else nothing of that work. Never the Overview.
 */
export type AfterGuestClose = { kind: "pane"; paneId: string } | { kind: "checkout"; projectId: string; checkoutId: string } | { kind: "workspace" };

export function afterGuestClose(panes: readonly GuestPane[], pane: GuestPane): AfterGuestClose {
  const tabs = guestTabs(panes, pane);
  const at = tabs.findIndex((tab) => tab.id === pane.id);
  const next = tabs[at + 1] ?? (at > 0 ? tabs[at - 1] : undefined);
  if (next) return { kind: "pane", paneId: next.id };
  if (pane.projectId !== null && pane.checkoutId !== null) return { kind: "checkout", projectId: pane.projectId, checkoutId: pane.checkoutId };
  return { kind: "workspace" };
}

/** Whether `id` is the address of another machine's pane on this computer. */
export function isGuestPaneId(id: string): boolean {
  return id.startsWith("guest:");
}

/**
 * The address a paired machine gives one of this computer's panes that runs
 * there (`hide_node_link::address::guest_pane_id`): `device` is this
 * computer's own device id, the id that machine names its guest by, and
 * `pane` the id this computer's node there gives the pane, which this core
 * publishes as the row's `device_pane_id`. This computer's
 * `remote:<that machine>:pane:<pane>` and that machine's
 * `guest:<device>:pane:<pane>` are the one pane (`hided/tests/it/pairing/guest_work.rs`).
 */
export function guestPaneAddress(device: string, pane: string): string {
  return `guest:${device}:pane:${pane}`;
}

/**
 * What a window does to another machine's pane (D-74): the closed set. The
 * rest of a pane's menu is drawn dimmed with the machine to do it on, whether
 * or not that machine is connected.
 */
export const GUEST_PANE_OFF = ["split_right", "split_down", "new_tab", "rename_tab", "start_agent"] as const;
export type GuestPaneOff = (typeof GUEST_PANE_OFF)[number];

/** Whether a Workspace command is one a window does not do to another machine's pane. */
export function guestPaneRefuses(command: string): command is GuestPaneOff {
  return (GUEST_PANE_OFF as readonly string[]).includes(command);
}

type ToldText = NonNullable<PhoneAgent["line"]>;

/**
 * A row and a line another machine told, as this build reads them. The core carries the parts whose shape is the telling
 * machine's own phone frames' whole and unread (hide-peer-protocol `told`), so these name what is expected in them; the draw
 * falls back to `withoutToldShapes` when a machine of another build told something else.
 */
export type PeerWorkRow = Omit<ToldRow, "line" | "turn" | "ask" | "wait"> & {
  line?: Omit<ToldText, "tone"> & Partial<Pick<ToldText, "tone">> | null;
  turn?: Pick<RowTurn, "phase" | "left"> | null;
  ask?: AgentRow["state"]["ask"];
  wait?: AgentWait;
};
export type PeerWorkLine = Omit<ToldLine, "mission" | "ask" | "reply" | "run"> & {
  /** The mission as that machine's phone frame carries it, which `missionsOnWire` reads. */
  mission?: PhoneMissionOnWire;
  /** What a Hide Bot line asks, as its own row there reads it, with the name of the bot whose room it is in. */
  ask?: Pick<DeskThreadAsk, "device_bot" | "lost"> & { bot?: string; ask: DeskAskWords };
  /** A thread's last reply as its own row there reads it. */
  reply?: Pick<DeskThreadRow, "summary" | "preview">;
  /** An automation's ended run, which says how it ended as this computer's own row does. */
  run?: Pick<AutomationRun, "state" | "attempt" | "reason" | "started_at_unix_ms" | "ended_at_unix_ms" | "thread">;
};

/** One row another machine told of, with the machine it is on. */
export type PeerRow = { row: PeerWorkRow; deviceId: string; machine: string };

/** One of another machine's own lines, with the group it told it in and the machine it is on. */
export type PeerLine = { line: PeerWorkLine; group: "needs_you" | "done"; deviceId: string; machine: string };

/** What a list draws of other machines: their agent rows and their own lines. */
export type PeerEntry = PeerRow | PeerLine;

/**
 * One machine's own Needs You or Done: `rows` its agent rows and `lines` its own lines as it told them, and `count` how many
 * it counts there itself, which goes past the ones it tells.
 */
export type PeerMachine = { deviceId: string; machine: string; rows: PeerRow[]; lines: PeerLine[]; count: number };

/**
 * Each connected machine's own Needs You or Done, as it told them (D-50, B49,
 * mission-135 peer): its agent rows and its own mission, automation and Hide
 * Bot lines of that group, each named for its machine. Which lines stand there
 * is the core's notice list's (`peer_line` items); their words are the
 * machine's told lines. A machine that is no longer connected tells nothing,
 * so its rows are gone with it.
 */
export function peerMachines(rest: SnapshotRest | null | undefined, group: "needs_you" | "done"): PeerMachine[] {
  const work = rest?.navigator?.peer_work ?? NO_WORK;
  const items = noticesOf(rest).items;
  const told = (peer: PeerWork) => (group === "done" ? peer.done_lines : peer.lines);
  return work.flatMap((peer): PeerMachine[] => {
    const machine = peerName(rest, peer.device_id);
    const rows = (peer.rows ?? []).filter((row) => row.group === group).map((row) => ({ row: row as PeerWorkRow, deviceId: peer.device_id, machine }));
    const lines = items.flatMap((item): PeerLine[] => {
      const place = item.place;
      if (place.kind !== "peer_line" || place.device !== peer.device_id || item.group !== group) return [];
      const line = told(peer)?.find((one) => one.kind === place.line && one.id === place.id);
      return line ? [{ line: line as PeerWorkLine, group, deviceId: peer.device_id, machine }] : [];
    });
    const count = group === "done" ? peer.done + (peer.lines_done ?? 0) : peer.needs_you + (peer.lines_needs_you ?? 0);
    return count > 0 ? [{ deviceId: peer.device_id, machine, rows, lines, count }] : [];
  });
}

/** How many `machines` count in a list's group, which its head says with this computer's own. */
export function peerCount(machines: readonly PeerMachine[]): number {
  return machines.reduce((sum, { count }) => sum + count, 0);
}

/**
 * A machine's rows and lines in the order its own list of that name stands them, by the rules this computer's own lists
 * read: in the 태스크 list its rows by where their tasks stand (`standing`, as the phone mixes two computers' rows) and its
 * lines among them by `standItems`; in the 프로젝트 list its rows as it told them and its lines among them by
 * `standByTime`. A row from a build that tells no `standing` keeps the place it was told in.
 */
export function peerOrder({ rows, lines }: Pick<PeerMachine, "rows" | "lines">, group: "needs_you" | "done", list: "tasks" | "sidebar"): PeerEntry[] {
  const since = ({ row }: PeerRow) => row.request_since_unix_ms ?? row.changed_at_unix_ms;
  const lineSince = ({ line }: PeerLine) => line.changed_at_unix_ms ?? 0;
  const stood = list === "tasks" ? standItems(group, [...rows].sort(byStanding), lines, since, lineSince) : standByTime(rows, lines, since, lineSince);
  return stood.map((one) => ("item" in one ? one.item : one.row));
}

/** By the key each row's core wrote, which compares as text; one with none after them all. */
function byStanding({ row: left }: PeerRow, { row: right }: PeerRow): number {
  if (left.standing === right.standing) return 0;
  return right.standing === undefined || (left.standing !== undefined && left.standing < right.standing) ? -1 : 1;
}

/**
 * An entry with what it told past its words taken off: an agent row's line, turn and ask, a line's mission, ask, reply and run. Those are
 * shaped by the telling machine's phone frames (hide-peer-protocol `told`), which a later build may change; drawn without
 * them, the entry is worded as from a build that told none, by its sentence, its status or its kind.
 */
export function withoutToldShapes(entry: PeerEntry): PeerEntry {
  if ("row" in entry) return { ...entry, row: { ...entry.row, line: undefined, turn: undefined, ask: undefined } };
  return { ...entry, line: { ...entry.line, mission: undefined, ask: undefined, reply: undefined, run: undefined } };
}

/**
 * A connected machine's own Needs You or Done agent rows alone, as it told
 * them (D-50, B49), which ⌘K finds as agents.
 */
export function peerRows(rest: SnapshotRest | null | undefined, group: "needs_you" | "done"): PeerRow[] {
  return peerMachines(rest, group).flatMap(({ rows }) => rows);
}

/**
 * Why another machine's row waits, in this window's words, when that
 * machine's core sent no sentence of its own: the same words this
 * computer's own Needs You row says for the ask (`agentSessions.ask.*`).
 * A Done row, or a code this build does not know, has none.
 */
export function peerReasonKey(row: Pick<PeerWorkRow, "group" | "status_code">): MessageKey | null {
  if (row.group !== "needs_you") return null;
  if (row.status_code === "approval") return "agentSessions.ask.approval";
  if (row.status_code === "question") return "agentSessions.ask.answer";
  return null;
}

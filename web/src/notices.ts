// The one notice list the core builds (hide-core `agent_state::notices`,
// mission-135): each item the operator is shown, what it is, the place it
// belongs to, the group it stands in and how it alerts, with what each
// device's tile on the rail counts. A screen reads here where an item
// stands, and its words from the section that holds them; it never works
// out again from the raw sections whether an item asks, rests or works.

import type { OwnGroup } from "./agentScope";
import type { SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";

/** Where an item belongs, on the device whose list holds it. */
export type NoticePlace =
  | { kind: "pane"; device: string; pane_id: string }
  | { kind: "mission"; device: string; id: string }
  /** `run` is the run a resting line names. */
  | { kind: "automation"; device: string; id: string; run?: number }
  /** `bot` is absent for a thread the section names by number alone. */
  | { kind: "bot"; device: string; bot?: string; thread: number }
  | { kind: "request"; device: string; id: string }
  /** A paired machine's own line, by its kind (`line`) and id there: none of this core's missions, automations or threads. */
  | { kind: "peer_line"; device: string; line: string; id: string }
  /** An update this computer asked of the paired machine `peer` that did not happen, on the core's machine (issue 3786). */
  | { kind: "peer_update"; device: string; peer: string };

/** How an item alerts, as its kind's row of the notice table says (`contracts/notice-surfaces.json`). */
export type NoticeAlerts = { dot: boolean; count: boolean; push: boolean };

/** One item, its `kind` a kind of the notice table. */
export type Notice = { kind: string; place: NoticePlace; group: OwnGroup; alerts: NoticeAlerts };

/** What a device's tile counts: its Needs You number and the unseen Done its dot says. */
export type NoticeTile = { device: string; needs_you: number; done: number };

export type Notices = { items: Notice[]; tiles: NoticeTile[] };

const NONE: Notices = { items: [], tiles: [] };

/** The list as the core last published it; empty before the first snapshot. */
export function noticesOf(rest: SnapshotRest | null | undefined): Notices {
  return rest?.navigator?.notices ?? NONE;
}

/** Whether mission `id` stands in 내 차례: what it asks is the operator's turn, a finished mission's too, a put-away one's not (`docs/status-model/questions.md`). */
export function missionListed(notices: Pick<Notices, "items">, id: string): boolean {
  return notices.items.some((item) => item.place.kind === "mission" && item.place.id === id && item.group === "needs_you");
}

/** Whether Hide Bot thread `thread` stands in 내 차례; never while Hide Bot is off. */
export function threadListed(notices: Notices, thread: number): boolean {
  return notices.items.some((item) => item.place.kind === "bot" && item.place.thread === thread && item.group === "needs_you");
}

/** Whether a thread of bot `bot` is at work, the working dot on its tile. */
export function botWorking(notices: Notices, bot: string): boolean {
  return notices.items.some((item) => item.place.kind === "bot" && item.place.bot === bot && item.group === "working");
}

/** The items resting in the 태스크 list's 쉬는 중 on `device`, in the core's order. */
export function restingOn(notices: Notices, device: string): Notice[] {
  return notices.items.filter((item) => item.group === "seen" && item.place.device === device);
}

/** The Hide Bot threads at work on `device`, each its one row in the 태스크 list's 작업 중, in the core's order. */
export function threadsAtWorkOn(notices: Notices, device: string): Notice[] {
  return notices.items.filter((item) => item.group === "working" && item.place.kind === "bot" && item.place.device === device);
}

/** What `device`'s tile counts; nothing for a device the core lists no tile for. */
export function tileOf(notices: Notices, device: string): { needs_you: number; done: number } {
  const tile = notices.tiles.find((one) => one.device === device);
  return { needs_you: tile?.needs_you ?? 0, done: tile?.done ?? 0 };
}

/** `missionListed` as the store holds the list now, for a chip that draws mission `id`'s `!`. */
export function useMissionListed(id: string): boolean {
  return useShellStore((s) => missionListed(noticesOf(s.rest), id));
}

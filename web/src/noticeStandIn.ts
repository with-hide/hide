// The core's notice list (hide-core `agent_state::notices`) as the core makes
// it, for a world that stands in for the core: a practice chapter, a gallery
// scene or a test, each item made here and laid with the tiles here. A live
// screen never makes an item; it reads the list the core published
// (`notices.ts`).

import table from "../../contracts/notice-surfaces.json";
import type { Notice, NoticePlace, NoticeTile } from "./notices";
import type { SnapshotRest } from "./snapshot";

type Cell = string | null;
const kinds = (table as unknown as { kinds: { kind: string; shows: Record<string, Cell> }[] }).kinds;

/** Item `kind` at `place` in `group`, alerting as its kind's row of the notice table says (`contracts/notice-surfaces.json`). */
export function noticeItem(kind: Notice["kind"], place: NoticePlace, group: Notice["group"]): Notice {
  const row = kinds.find((one) => one.kind === kind);
  if (!row) throw new Error(`no kind ${kind} in the notice table`);
  const shows = row.shows;
  return { kind, place, group, alerts: { dot: shows.row_mark !== null || shows.bot_tile !== null, count: shows.device_tile !== null, push: shows.push !== null } };
}

type Navigator = NonNullable<SnapshotRest["navigator"]>;
type Device = NonNullable<Navigator["devices"]>[number];

/** What `device`'s tile counts as the core counts it: its scope's 내 차례 and 읽을 것, or for a paired machine what that machine told of its own work. */
export function deviceTile(navigator: Navigator, device: Device): NoticeTile {
  if (device.peer_key) {
    const told = navigator.peer_work?.find((work) => work.key === device.peer_key);
    return { device: device.id, needs_you: (told?.needs_you ?? 0) + (told?.lines_needs_you ?? 0), done: (told?.done ?? 0) + (told?.lines_done ?? 0) };
  }
  return { device: device.id, needs_you: device.agent_scope.groups.needs_you, done: device.agent_scope.groups.done };
}

/**
 * `rest` with the core's notice list on its navigator, as the core lays it at every publish (`agent_state::notices`):
 * `items`, what the world's missions and Hide Bot threads stand as (its agent rows the screens read from the scopes), and
 * each device's tile (`tile`, `deviceTile` unless the stand-in says otherwise). The practice player lays it on every
 * snapshot a world draws, and the gallery on every scene, so none goes without.
 */
export function withNotices(rest: SnapshotRest, items: readonly Notice[] = [], tile: (navigator: Navigator, device: Device) => NoticeTile = deviceTile): SnapshotRest {
  const navigator = rest.navigator;
  if (!navigator) throw new Error("a stand-in drew no navigator to lay the notice list on");
  const tiles = (navigator.devices ?? []).map((device) => tile(navigator, device));
  return { ...rest, navigator: { ...navigator, notices: { items: [...items], tiles } } };
}

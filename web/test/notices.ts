// What the core's notice list (hide-core `agent_state::notices`) holds in a
// test's world, written out by the test rather than worked out again from its
// sections: a screen test hands its screen the list the core would publish.
// Never import this in live code.

import table from "../../contracts/notice-surfaces.json";
import type { Notice, NoticePlace, Notices, NoticeTile } from "../src/notices";

type Cell = string | null;
const kinds = (table as unknown as { kinds: { kind: string; shows: Record<string, Cell> }[] }).kinds;

/** One item of the list, alerting as its kind's row of the notice table says. */
export function notice(kind: string, place: NoticePlace, group: Notice["group"]): Notice {
  const row = kinds.find((one) => one.kind === kind);
  if (!row) throw new Error(`no kind ${kind} in the notice table`);
  const shows = row.shows;
  return { kind, place, group, alerts: { dot: shows.row_mark !== null || shows.bot_tile !== null, count: shows.device_tile !== null, push: shows.push !== null } };
}

/** The list holding missions `ids` in 내 차례 on `device`, as the core lists a mission that asks. */
export function missionsAsking(ids: string[], device = "mac"): Notices {
  return { items: ids.map((id) => notice("mission_ask", { kind: "mission", device, id }, "needs_you")), tiles: [] };
}

/** A list of `items` with `tiles`. */
export function noticesOf(items: Notice[], tiles: NoticeTile[] = []): Notices {
  return { items, tiles };
}

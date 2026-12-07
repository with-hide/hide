// One item of the core's notice list (hide-core `agent_state::notices`) as the
// core makes one, for a world that stands in for the core: a practice
// chapter, a gallery scene or a test. A live screen never makes an item; it
// reads the list the core published (`notices.ts`).

import table from "../../contracts/notice-surfaces.json";
import type { Notice, NoticePlace } from "./notices";

type Cell = string | null;
const kinds = (table as unknown as { kinds: { kind: string; shows: Record<string, Cell> }[] }).kinds;

/** Item `kind` at `place` in `group`, alerting as its kind's row of the notice table says (`contracts/notice-surfaces.json`). */
export function noticeItem(kind: string, place: NoticePlace, group: Notice["group"]): Notice {
  const row = kinds.find((one) => one.kind === kind);
  if (!row) throw new Error(`no kind ${kind} in the notice table`);
  const shows = row.shows;
  return { kind, place, group, alerts: { dot: shows.row_mark !== null || shows.bot_tile !== null, count: shows.device_tile !== null, push: shows.push !== null } };
}

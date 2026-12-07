// What the core's notice list (hide-core `agent_state::notices`) holds in a
// test's world, written out by the test rather than worked out again from its
// sections: a screen test hands its screen the list the core would publish.
// Never import this in live code.

import { noticeItem } from "../src/noticeStandIn";
import type { Notice, Notices, NoticeTile } from "../src/notices";

/** One item of the list, alerting as its kind's row of the notice table says. */
export const notice = noticeItem;

/** The list holding missions `ids` in 내 차례 on `device`, as the core lists a mission that asks. */
export function missionsAsking(ids: string[], device = "mac"): Notices {
  return { items: ids.map((id) => notice("mission_ask", { kind: "mission", device, id }, "needs_you")), tiles: [] };
}

/** A list of `items` with `tiles`. */
export function noticesOf(items: Notice[], tiles: NoticeTile[] = []): Notices {
  return { items, tiles };
}

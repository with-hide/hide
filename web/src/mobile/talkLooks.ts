// Which reply of a Hide Bot conversation each View stands under (mission-177): the reply whose turn opened it, by when an agent opened it
// (`LookRow.opened`) and when each reply ended, since a reply names no View. Pure.

import { ownReply } from "../calledAnswers";
import type { LookRow, PhoneItem } from "./protocol";

/**
 * The Views under each reply, by its item, oldest opened first: the first reply that ended at or after the View was opened. One opened
 * since the last reply stands under none yet (the tray and `볼 것 N` hold it), nor does one from before the page's first item while
 * older ones are left to read (`older`), whose reply is not here.
 */
export function looksByReply(items: readonly PhoneItem[], rows: readonly LookRow[], older: boolean): Map<number, LookRow[]> {
  const timed = items.flatMap((item) => ("at_ms" in item ? [item.at_ms] : []));
  const from = older ? (timed[0] ?? Infinity) : 0;
  const replies = items.filter((item) => ownReply(item));
  const under = new Map<number, LookRow[]>();
  for (const row of [...rows].sort((a, b) => (a.opened ?? 0) - (b.opened ?? 0))) {
    const opened = row.opened;
    if (opened === undefined || opened < from) continue;
    const reply = replies.find((one) => one.at_ms >= opened);
    if (reply) under.set(reply.id, [...(under.get(reply.id) ?? []), row]);
  }
  return under;
}

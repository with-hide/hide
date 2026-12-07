// The open computer's part of the app's notification cleanup (`appNotices.ts`): its page's own connection settles it, and every
// other computer is swept each time the app comes to the front.

import { useEffect } from "react";
import { computerTurn, settleComputer, useAppNoticeSweep } from "./appNotices";
import { useConnectableHosts } from "./Gathered";
import type { PhoneBotAsk } from "./protocol";
import { usePhone } from "./store";

const NO_ASKS: readonly PhoneBotAsk[] = [];

/**
 * The app's own notifications on a computer's page: the open computer's once its list came (and again each time the app comes to
 * the front), and every other computer's when the app comes to the front, each closing what left its 내 차례 and setting the icon
 * number to 내 차례's count. `on` is false in the demo, which has no computer.
 */
export function useAppNotices(on: boolean): void {
  const hosts = useConnectableHosts();
  const room = usePhone((s) => s.room);
  const connected = usePhone((s) => s.connected);
  const groups = usePhone((s) => s.groups);
  const omitted = usePhone((s) => s.agentsOmitted);
  const notices = usePhone((s) => s.notices);
  const asks = usePhone((s) => (s.bots ? s.bots.asks ?? NO_ASKS : null));
  const standing = usePhone((s) => s.noticeStanding);
  const fronts = useAppNoticeSweep(on ? hosts : null, room);
  useEffect(() => {
    if (on && groups && connected && room) void settleComputer(room, computerTurn(groups, omitted, notices, asks, standing));
  }, [on, groups, connected, room, omitted, notices, asks, standing, fronts]);
}

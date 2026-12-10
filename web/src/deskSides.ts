// Each bot room's right side, left and found again (operator 2026-12-04): the
// window draws the room in front (`deskRoom`) and names it to the core, which
// keeps each bot's side (`desk.lane.bot_sides`) and brings the desk of the
// room's thread in front (`desk_front`), so a room comes back as it was left
// after another bot's, another screen and a restart.

import { DEFAULT_BOT, DESK_ROOM_CLOSED, openBot, type DeskRoomWindow } from "./deskRoom";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

/** What the window names to the core of its room: the bot and the thread at the room's right. */
export type DeskRoomSide = Pick<DeskRoomWindow, "bot" | "thread">;

/** `bot`'s room come forward with the right side the core keeps for it. */
export function comeToBot(room: DeskRoomWindow, bot: string): DeskRoomWindow {
  return openBot(room, bot, useShellStore.getState().desk?.lane.bot_sides?.[bot]);
}

/**
 * Names this window's room to the core (`desk_front`): sent when its bot or right side changes, whatever screen is in
 * front, and again on each new connection, for which the core holds nothing of this window; with two windows the last
 * one that moved decides. A window whose room nothing has opened yet first takes the side the core keeps for that
 * room's bot, once the core's first desk section is here, so it never names an empty room over a kept one. Returns
 * what stops it.
 */
export function installDeskRoom(send: (room: DeskRoomSide) => void): () => void {
  let sent: string | undefined;
  let found = false;
  const report = () => {
    const { connection, desk } = useShellStore.getState();
    if (connection !== "live") {
      sent = undefined;
      return;
    }
    if (!desk) return;
    if (!found) {
      found = true;
      const kept = desk.lane.bot_sides?.[DEFAULT_BOT];
      // The change names the room through the subscription below.
      useUiStore.getState().setDeskRoom((room) => (room === DESK_ROOM_CLOSED && kept ? { ...room, thread: kept.thread ?? null } : room));
    }
    const { bot, thread } = useUiStore.getState().deskRoom;
    const key = JSON.stringify([bot, thread]);
    if (key === sent) return;
    sent = key;
    send({ bot, thread });
  };
  const unsubscribeShell = useShellStore.subscribe((state, previous) => {
    if (state.connection !== previous.connection || (!found && state.desk !== previous.desk)) report();
  });
  const unsubscribeUi = useUiStore.subscribe((state, previous) => {
    if (state.deskRoom !== previous.deskRoom) report();
  });
  report();
  return () => {
    unsubscribeShell();
    unsubscribeUi();
  };
}

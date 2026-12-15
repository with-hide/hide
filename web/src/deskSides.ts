// Each bot room's right side, left and found again (operator 2026-12-04): the
// window draws the room in front (`deskRoom`) and names it to the core, which
// keeps each bot's side (`desk.lane.bot_sides`) and brings the desk of the
// room's thread in front (`desk_front`), so a room comes back as it was left
// after another bot's, another screen and a restart.

import { deskThreadNow } from "./deskFront";
import { DEFAULT_BOT, DESK_ROOM_CLOSED, openBot, openThread, type DeskRoomWindow } from "./deskRoom";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

/** What the window names to the core of its room: the bot and the thread at the room's right. */
export type DeskRoomSide = Pick<DeskRoomWindow, "bot" | "thread">;

/** The thread each bot's room was last named with by this window (`installDeskRoom`), so a side the core moved since reads as moved. */
const named = new Map<string, number | null>();

/**
 * `bot`'s room come forward with the right side the core keeps for it. A room already on `bot` keeps what this window
 * left, unless the core's side moved to another thread since this window last named it: a hotkey message went to that
 * bot's conversation, or another window moved it, and the conversation used last is the one the bot opens on (mission-156,
 * E4; review S4).
 */
export function comeToBot(room: DeskRoomWindow, bot: string): DeskRoomWindow {
  const side = useShellStore.getState().desk?.lane.bot_sides?.[bot];
  const moved = side?.thread ?? null;
  if (room.bot === bot && moved !== null && moved !== room.thread && named.has(bot) && named.get(bot) !== moved) return openThread(room, moved, bot);
  return openBot(room, bot, side);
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
    // A conversation's first message gives it a desk, which the core brings in front when the room is named again.
    const key = JSON.stringify([bot, thread, deskThreadNow()]);
    if (key === sent) return;
    sent = key;
    named.set(bot, thread);
    send({ bot, thread });
  };
  const unsubscribeShell = useShellStore.subscribe((state, previous) => {
    if (state.connection !== previous.connection || (!found && state.desk !== previous.desk) || state.deskThreads !== previous.deskThreads) report();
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

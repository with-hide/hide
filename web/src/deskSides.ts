// Each bot room's right side, left and found again (operator 2026-12-04): the
// core keeps it per bot (`desk.lane.bot_sides`), so a room comes back as it
// was left after another bot's, another screen and a restart. The window
// draws the room in front (`deskRoom`) and tells the core each change of it.

import { DEFAULT_BOT, DESK_ROOM_CLOSED, followMoved, openBot, type DeskRoomWindow } from "./deskRoom";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

/** `bot`'s room come forward with the right side the core keeps for it, a session resumed elsewhere since followed. */
export function comeToBot(room: DeskRoomWindow, bot: string): DeskRoomWindow {
  const { desk, deskJobs } = useShellStore.getState();
  return followMoved(openBot(room, bot, desk?.lane.bot_sides?.[bot]), deskJobs?.moved ?? []);
}

/**
 * Tells the core each right side this window's room comes to show, and gives
 * a room nothing has opened in yet the one kept for it, once the core's first
 * section is here. Returns what stops it.
 */
export function installDeskSides(report: (room: DeskRoomWindow) => void): () => void {
  let found = false;
  const find = () => {
    const desk = useShellStore.getState().desk;
    if (found || !desk) return;
    found = true;
    useUiStore.getState().setDeskRoom((room) => {
      const kept = desk.lane.bot_sides?.[DEFAULT_BOT];
      if (room !== DESK_ROOM_CLOSED || !kept) return room;
      return { ...room, thread: kept.thread ?? null, session: kept.session ?? null, from: kept.from ?? null };
    });
  };
  const unsubscribeShell = useShellStore.subscribe(find);
  const unsubscribeUi = useUiStore.subscribe((state, previous) => {
    const now = state.deskRoom;
    const was = previous.deskRoom;
    if (now.bot === was.bot && now.thread === was.thread && now.session === was.session && now.from === was.from) return;
    // A core before many bots keeps no sides; with no section there is nothing yet to change.
    if (!useShellStore.getState().desk?.bots) return;
    report(now);
  });
  find();
  return () => {
    unsubscribeShell();
    unsubscribeUi();
  };
}

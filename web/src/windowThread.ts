// Which Hide Bot thread's replies this window draws: the thread open at a bot
// room's right, on its replies tab. The core reads it as it reads a pane
// looked at (`docs/status-model.md`, Hide owns the read axis), as it opens and
// as each reply lands, so the daemon hears it whether or not the window holds
// the keyboard. It is sent only when it changes, and again on each new
// connection, for which the daemon holds nothing yet; the daemon lets go of it
// with the connection. Another machine's page of this one says it the same way.

import { rightSide } from "./deskRoom";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

/** The thread whose replies this window shows now, or null: a session tab, the bot's settings, another screen or another computer's shows none. */
export function shownThread(): number | null {
  const { screen, remoteScreen, deskRoom } = useUiStore.getState();
  if (remoteScreen !== null || screen?.kind !== "desk") return null;
  return rightSide(deskRoom, false) === "thread" && deskRoom.session === null ? deskRoom.thread : null;
}

export function installShownThread(send: (thread: number | null) => void): () => void {
  let sent: number | null | undefined;
  const report = () => {
    if (useShellStore.getState().connection !== "live") {
      sent = undefined;
      return;
    }
    const thread = shownThread();
    if (thread === sent) return;
    sent = thread;
    send(thread);
  };
  const unsubscribeShell = useShellStore.subscribe((state, previous) => { if (state.connection !== previous.connection) report(); });
  const unsubscribeUi = useUiStore.subscribe((state, previous) => { if (state.screen?.kind !== previous.screen?.kind || state.deskRoom !== previous.deskRoom || state.remoteScreen !== previous.remoteScreen) report(); });
  report();
  return () => {
    unsubscribeShell();
    unsubscribeUi();
  };
}

// Which of Hide Bot's conversations this window draws: the bot's lasting one in the centre, and the thread open at its
// right. The core reads both as it reads a pane looked at (`docs/status-model.md`, Hide owns the read axis), as they open
// and as each reply lands, so the daemon hears them whether or not the window holds the keyboard. The centre is named
// only while nothing stands over it: a right side in a room too narrow for both or widened over it (⤢), or the left over
// it, which dims it. They are sent only when they change, and again on each new connection, for which the daemon holds
// nothing yet; the daemon lets go of them with the connection. Another machine's page of this one says them the same way.

import { deskTabCount, deskViewOf } from "./deskDesk";
import { conversationRow } from "./talkLines";
import { deskThreadNow } from "./deskFront";
import { deskShown, panelFolded, rightSide } from "./deskRoom";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

/** What the window says it shows: a thread's number and the bot's conversation's, each null where none is drawn. */
export type ShownTalk = { thread: number | null; conversation: number | null };

const NONE: ShownTalk = { thread: null, conversation: null };

/** What this window draws now; another screen's or another computer's draws neither. */
export function shownTalk(): ShownTalk {
  const { screen, remoteScreen, overviewOpen, deskRoom, deskNarrow } = useUiStore.getState();
  if (remoteScreen !== null || screen?.kind !== "desk") return NONE;
  const shell = useShellStore.getState();
  const kept = shell.desk?.lane.bot_sides?.[deskRoom.bot]?.glance_folded ?? false;
  const side = rightSide(deskRoom, panelFolded(deskRoom, kept, deskNarrow));
  // A narrow room's panel and one widened with ⤢ stand over the conversation, and so does a thread's left; 파일, the
  // conversation's own desk, stands beside it in the panel.
  const covered = overviewOpen || ((deskNarrow || deskRoom.wide) && side !== null) || (deskRoom.thread !== null && deskShown(deskRoom, deskTabCount(deskViewOf(shell.rest, deskThreadNow()))));
  return { thread: side === "thread" ? deskRoom.thread : null, conversation: covered ? null : (conversationRow(shell.deskThreads, deskRoom.bot)?.number ?? null) };
}

export function installShownTalk(send: (shown: ShownTalk) => void): () => void {
  let sent: ShownTalk | undefined;
  const report = () => {
    if (useShellStore.getState().connection !== "live") {
      sent = undefined;
      return;
    }
    const shown = shownTalk();
    if (sent && shown.thread === sent.thread && shown.conversation === sent.conversation) return;
    sent = shown;
    send(shown);
  };
  const unsubscribeShell = useShellStore.subscribe((state, previous) => { if (state.connection !== previous.connection || state.deskThreads !== previous.deskThreads || state.rest !== previous.rest || state.desk !== previous.desk) report(); });
  const unsubscribeUi = useUiStore.subscribe((state, previous) => { if (state.screen?.kind !== previous.screen?.kind || state.deskRoom !== previous.deskRoom || state.deskNarrow !== previous.deskNarrow || state.overviewOpen !== previous.overviewOpen || state.remoteScreen !== previous.remoteScreen) report(); });
  report();
  return () => {
    unsubscribeShell();
    unsubscribeUi();
  };
}

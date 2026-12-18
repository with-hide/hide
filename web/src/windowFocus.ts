// Whether this window holds the operator's keyboard, and on which screen: the
// Workspace screen, or Desk's room with Desk's desk drawn. The core reads what
// is in front of such a window as seen (PRD unseen-agent-views D-07; 한눈에 for
// Desk's desk). A window showing another computer's screen draws neither of
// this machine's. It is sent only when it changes, and again on each new
// connection, for which the daemon holds nothing yet. Another machine's page
// of this one says it too, as that view's keyboard, never this machine's
// windows' (`docs/adr/0063-a-paired-view-is-the-operator.md`).
//
// `keyboardScreen` is the one rule the page reads for "the operator looks at
// this", so what the page decides by itself (a mission's first plan,
// `missionReveal.ts`) never disagrees with what the core is told.

import { deskViewOf } from "./deskDesk";
import { deskThreadNow } from "./deskFront";
import { deskShown, panelFolded, rightSide } from "./deskRoom";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { pageLooked, subscribeKeyboardOwner } from "./viewFocus";

/** The screen a window holding the keyboard draws, whose View in front is seen, or null. */
export type FocusScreen = "workspace" | "desk" | null;

/**
 * The screen of this machine this window draws while it holds the keyboard, or null: the Workspace screen, or Desk's
 * desk while Desk's room shows it, in a window that is shown and focused. Another computer's screen in this window
 * draws nothing of this machine's (`windowScreen.ts`).
 */
export function keyboardScreen(): FocusScreen {
  const ui = useUiStore.getState();
  if (!pageLooked() || ui.remoteScreen !== null) return null;
  if (ui.screen?.kind === "workspace") return "workspace";
  // 파일 draws the conversation's desk whenever the panel shows it, its explorer beside it (mission-168); folded, it draws none.
  const kept = useShellStore.getState().desk?.lane.bot_sides?.[ui.deskRoom.bot]?.glance_folded ?? false;
  const inFiles = rightSide(ui.deskRoom, panelFolded(ui.deskRoom, kept, ui.deskNarrow)) === "files";
  const shown = inFiles || deskShown(ui.deskRoom, deskViewOf(useShellStore.getState().rest, deskThreadNow())?.layout.display_count ?? 0);
  return ui.screen?.kind === "desk" && shown ? "desk" : null;
}

export function installWindowFocus(send: (screen: FocusScreen) => void): () => void {
  let sent: FocusScreen | undefined;
  const report = () => {
    if (useShellStore.getState().connection !== "live") {
      sent = undefined;
      return;
    }
    const screen = keyboardScreen();
    if (screen === sent) return;
    sent = screen;
    send(screen);
  };
  // The keyboard owner's listeners also hear the window gain and lose focus.
  const unsubscribeOwner = subscribeKeyboardOwner(report);
  // A snapshot can add Desk's first tab or take its last, which shows or hides the desk.
  const unsubscribeShell = useShellStore.subscribe((state, previous) => { if (state.connection !== previous.connection || state.rest !== previous.rest) report(); });
  const unsubscribeUi = useUiStore.subscribe((state, previous) => { if (state.screen?.kind !== previous.screen?.kind || state.deskRoom !== previous.deskRoom || state.remoteScreen !== previous.remoteScreen) report(); });
  document.addEventListener("visibilitychange", report);
  report();
  return () => {
    unsubscribeOwner();
    unsubscribeShell();
    unsubscribeUi();
    document.removeEventListener("visibilitychange", report);
  };
}

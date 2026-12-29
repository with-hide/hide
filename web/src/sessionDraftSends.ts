// What happens to a session's draft beside Desk as the snapshot moves, whether or not its panel is drawn: a send's
// words and files wait for the pane's answer (`sending` in `sessionDrafts.ts`), and a gone pane's words and files go
// with it. A panel can close before the pane answers, so the answer is read here, once for the window, rather than
// in the panel.
//
// Each input has its own completion frame. Display snapshots can coalesce
// another window's refusal and a sent input, so they never settle a draft.

import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { dropTrayFiles, letGoTrays, sessionTrayKey, sessionTrayPane } from "./deskComposer";
import { loseAnswers, settleAnswers, takeBackAnswers, uncertainTakeBack, type TakeBack } from "./paneAnswers";
import { agentsByPane, allAgents } from "./paneAgents";
import { sessionPaneLeft, uncertainSessionSends } from "./sessionDrafts";
import type { SessionThreadSection } from "./snapshot";

/**
 * The pane answered `request`: taken, its words and the tray files it carried go, so neither goes twice; refused,
 * both stay for the box, the words by the draft (`settleSessionSend`) and the files because they never left the tray.
 */
function settle(request: string, taken: boolean): void {
  const ui = useUiStore.getState();
  const sent = ui.sessionDrafts.find((draft) => draft.sending?.request === request);
  ui.settleSessionSend(request, taken);
  if (taken && sent?.sending?.files.length) dropTrayFiles(sessionTrayKey(sent.pane), sent.sending.files);
}

/** A pane's sheet sends its answers as an input of its own, whose answer comes the same way (`paneAnswers.ts`). */
function settleSheet(request: string, refused: string | null): void {
  useUiStore.setState((local) => ({ paneAnswers: settleAnswers(local.paneAnswers, request, refused) }));
}

/** The answers a granted `취소` took out of a pane's line are the sheet's again, beside the questions still asked there. */
function giveBack(backs: readonly TakeBack[]): void {
  const agents = agentsByPane(allAgents(useShellStore.getState().agents, useShellStore.getState().rest?.status?.remote));
  useUiStore.setState((local) => ({
    paneAnswers: backs.reduce((book, back) => takeBackAnswers(book, back, agents.get(back.pane)?.open_asks), local.paneAnswers),
    answersTakenBack: { pending: local.answersTakenBack.pending.filter((one) => !backs.some((back) => back.request === one.request)), granted: backs.length > 0 ? backs.map(({ request }) => request) : local.answersTakenBack.granted },
  }));
}

/** The core answered the `취소` `request`; one it refused took nothing out, so the line keeps the words. */
function settleTakeBack(request: string, granted: boolean): void {
  const pending = useUiStore.getState().answersTakenBack.pending.filter((one) => one.request === request);
  if (pending.length === 0) return;
  if (granted) giveBack(pending);
  else useUiStore.setState((local) => ({ answersTakenBack: { ...local.answersTakenBack, pending: local.answersTakenBack.pending.filter((one) => one.request !== request) } }));
}

export function receiveThreadInputResult(input: NonNullable<SessionThreadSection["input"]>): void {
  useShellStore.setState({ threadInputResult: input });
}

/** A socket can close before its first snapshot made the connection live. */
export function loseThreadInputConnection(): void {
  useUiStore.setState((local) => ({ sessionDrafts: uncertainSessionSends(local.sessionDrafts), paneAnswers: loseAnswers(local.paneAnswers) }));
  giveBack(useUiStore.getState().answersTakenBack.pending.map(uncertainTakeBack));
}

useShellStore.subscribe((state, previous) => {
  const input = state.threadInputResult;
  if (input && input !== previous.threadInputResult && input.state !== "sending") {
    settleTakeBack(input.request_id, input.state === "taken_back");
    settleSheet(input.request_id, input.state === "refused" ? input.reason ?? "unavailable" : null);
    if (input.state === "refused" && input.reason === "uncertain") {
      useUiStore.setState((local) => ({ sessionDrafts: uncertainSessionSends(local.sessionDrafts, input.request_id) }));
    } else settle(input.request_id, input.state === "sent" || input.state === "queued");
  }
  // A refusal hided makes before the core (a file it never staged) names the input's request too.
  const refusal = state.composerRefusal;
  if (refusal && refusal !== previous.composerRefusal) {
    settle(refusal.request_id, false);
    settleSheet(refusal.request_id, refusal.reason);
    settleTakeBack(refusal.request_id, false);
  }
  if (state.connection !== "live" && previous.connection === "live") {
    loseThreadInputConnection();
  }
  // A pane's words go once the pane's own machine, connected, no longer lists it (`sessionDraftsLeft`).
  if (state.connection === "live" && (state.agents !== previous.agents || state.rest?.status?.remote !== previous.rest?.status?.remote || state.connection !== previous.connection)) {
    useUiStore.getState().keepSessionDraftsOf(state.agents, state.rest?.status?.remote);
    // The files in a pane's box go with the pane, as its words do, though a box with files and no words has no draft.
    letGoTrays((key, device) => {
      const pane = sessionTrayPane(key);
      return pane !== null && sessionPaneLeft({ pane, device }, state.agents, state.rest?.status?.remote);
    });
  }
});

import { useCallback, useMemo, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import type { Actions } from "./actions";
import { answerPlace } from "./answerPaths";
import { laneCards } from "./desk";
import { handingCard } from "./deskBots";
import { outputNamed } from "./deskRoom";
import { allAgents } from "./paneAgents";
import { askingSession } from "./sessionWork";
import { checkoutOfPane, localDeviceId } from "./snapshot";
import { useShellStore } from "./store";
import { SessionChipProvider } from "./components/desk/session-chip";
import { ThreadPanel } from "./components/desk/thread-panel";
import { trayViews } from "./components/desk/output-shelf";
import { usePaneViewLines } from "./ViewComments";
import type { DeskSessionRef } from "./desk";
import { useSessionChipSource } from "./sessionChipSource";
import { LinkOpenContext, type LinkOpener } from "./linkOpen";
import { holdsCommandKey } from "./host";

/** The same session panel Desk uses, over a pane's still-mounted terminal. */
export function PaneConversation({ paneId, actions }: { paneId: string; actions: Actions }) {
  const row = useShellStore((s) => allAgents(s.agents, s.rest?.status?.remote).find((row) => row.pane_id === paneId) ?? null);
  const place = useShellStore(useShallow((s) => answerPlace(s.rest, paneId)));
  const checkout = useShellStore((s) => checkoutOfPane(s.rest, paneId)?.checkout.path ?? null);
  // Its card as beside Desk: a job, a worker or a session Desk named; what its agent does is its row's (`ThreadPanel`).
  const job = useShellStore((s) => (s.deskJobs ? laneCards(s.deskJobs).find((one) => one.pane_id === paneId) ?? null : null));
  // A session a Hide Bot thread started reads as beside Desk: the bot writes the task it handed (operator 2026-12-04).
  const handedBy = useShellStore((s) => handingCard(paneId, s.deskJobs));
  const location = useMemo(() => place && checkout ? { device: place.device, checkout, folder: place.cwd ?? checkout } : null, [place, checkout]);
  // Opening the conversation over the pane is its press: the box takes the keyboard once it stands, and once only.
  const [answer, setAnswer] = useState(true);
  const onSession = useCallback((session: DeskSessionRef) => { if (session.pane_id) actions.openSessionBeside(paneId, session.pane_id); }, [actions, paneId]);
  // A name in the conversation shows the same card on a rest as in Desk's, Desk on or off.
  const chips = useSessionChipSource(onSession);
  // 볼 것 over the box lists the pane head's `뷰 N` menu's Views not looked at yet, opening each as that menu does.
  const lines = usePaneViewLines(paneId, actions);
  const views = useMemo(() => trayViews(lines), [lines]);
  // A link in the conversation is this pane's, as one its terminal prints.
  const linkOpener = useMemo<LinkOpener>(() => ({ open: (url, modifier) => actions.openClickedLink(url, modifier, paneId), modifier: holdsCommandKey }), [actions, paneId]);
  return <LinkOpenContext.Provider value={linkOpener}><SessionChipProvider source={chips}><ThreadPanel
    job={job} paneId={paneId} actions={actions} paneConversation handedBy={handedBy} focused answer={answer} onAnswered={() => setAnswer(false)}
    asks={row?.open_asks?.items}
    views={views}
    onAsk={(id, status) => { const session = row ? askingSession(row) : null; if (session) actions.setMissedStatus(session, id, status); }}
    onTerminal={() => actions.togglePaneConversation(paneId)}
    outputOf={(output, viewId) => outputNamed(job?.outputs ?? [], output, location, localDeviceId(useShellStore.getState().rest), viewId)}
    onOutput={(output) => {
      // A page still open is that View; one closed opens what it showed, a file as a terminal's click on it does.
      const holder = location ? { device_id: output.device_id ?? location.device, path: output.checkout ?? location.checkout } : null;
      if (output.kind === "page" && holder && actions.openPageView(paneId, output.id, holder)) return;
      if (output.url) actions.openLink(output.url, false, paneId);
      else if (output.path && location) actions.openFileLink({ kind: "project", path: output.path, device: output.device_id ?? location.device, root: output.checkout ?? location.checkout }, false, paneId);
    }}
    onMission={(id) => actions.openMission(id)}
    onSession={onSession}
    onCopy={(text, what) => actions.copyText(text, what)}
    onFile={(file, external) => actions.openFileLink(file, external, paneId)} place={place}
  /></SessionChipProvider></LinkOpenContext.Provider>;
}

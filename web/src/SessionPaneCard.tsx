// A session's tab on a desk (operator decision 2026-12-15): the pane as its own tab draws it (`PaneView`), its terminal
// moved here while the tab is in front, so what is typed and scrolled is the session's own and the session beside it
// stays where it is. Links, records and sessions pressed inside it open on this desk too.

import { useContext, useMemo } from "react";
import type { Actions } from "./actions";
import { withActions } from "./actionOverrides";
import { AreaEmpty } from "./AreaEmpty";
import { Button } from "./components/ui/button";
import { SleepCard } from "./components/sleep-card";
import { useInterfaceTranslation } from "./i18n/client";
import { agentProps } from "./PaneGrid";
import { agentsByPane, allAgents } from "./paneAgents";
import { PaneView } from "./PaneView";
import { DeskOutOfSight } from "./deskFront";
import { deviceConnected } from "./devices";
import { paneInShownTab, sessionPane, type SessionItem } from "./sessionCard";
import { conversationSleep } from "./sleep";
import { localDeviceId, type PaneRow } from "./snapshot";
import { useShellStore } from "./store";

/** The app's actions as a session's tab runs them: what it opens comes to the desk it is on, and the keyboard pane stays the one beside it. */
function besideActions(actions: Actions): Actions {
  return withActions(actions, {
    focusPane: () => undefined,
    followRelation: (source, target) => actions.openSessionBeside(source, target, "here"),
    openSessionBeside: (source, target) => actions.openSessionBeside(source, target, "here"),
    openMission: (mission) => actions.openMission(mission, "here"),
    openPlan: (session) => actions.openPlan(session, "here"),
    openSessionPullRequest: (pull) => actions.openSessionPullRequest(pull, "here"),
    togglePaneRecord: (session) => actions.openChildRecord(session),
  });
}

export function SessionCard({ item, actions }: { item: SessionItem; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const pane = useShellStore((s) => sessionPane(s.rest, item));
  const here = useShellStore((s) => pane !== null && paneInShownTab(s.rest, pane.id));
  // Out of sight its terminal parks, as a tab's behind another does, and the core is told nobody looks at it.
  if (useContext(DeskOutOfSight)) return null;
  if (!pane) return <SessionAway item={item} actions={actions} />;
  if (here) {
    return (
      <AreaEmpty state="session-in-tab" text={t("detail.session.inTab")}>
        <Button variant="secondary" onClick={() => actions.openAgent(pane.id)} data-session-card-go={pane.id}>{t("detail.session.goToTab")}</Button>
      </AreaEmpty>
    );
  }
  return <SessionPane key={pane.id} pane={pane} actions={actions} />;
}

function SessionPane({ pane, actions }: { pane: PaneRow; actions: Actions }) {
  const beside = useMemo(() => besideActions(actions), [actions]);
  const transport = useShellStore((s) => s.rest?.terminal?.panes?.find((row) => row.pane_id === pane.id));
  const scale = useShellStore((s) => s.rest?.ui_state?.pane_text_scales?.[pane.id] ?? 1);
  const agent = useShellStore((s) => agentsByPane(allAgents(s.agents, s.rest?.status?.remote)).get(pane.id));
  const local = useShellStore((s) => pane.device_id === localDeviceId(s.rest));
  const offline = useShellStore((s) => !deviceConnected(s.rest, pane.device_id));
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col" data-session-card={pane.id}>
      <PaneView pane={pane} transport={transport} focused={false} scale={scale} actions={beside} {...agentProps(agent)} paneCount={1} zoomed={false} local={local} offline={offline} beside={{ onOwnTab: () => actions.openAgent(pane.id) }} />
    </div>
  );
}

/** A session with no pane to draw: asleep, to wake from here, or on a machine whose panes are not listed yet. */
function SessionAway({ item, actions }: { item: SessionItem; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const asleep = useShellStore((s) => s.rest?.navigator?.sleeping_sessions?.find((one) => one.node_id === item.session?.device_id && one.session_id === item.session?.session_id) ?? null);
  const view = asleep ? conversationSleep(asleep.sleep_id, { row: null, session: asleep }, actions) : null;
  if (asleep && view) return <div className="flex min-h-0 flex-1 items-center justify-center bg-card px-lg" data-session-card-asleep="true"><SleepCard paneId={asleep.sleep_id} view={view} className="max-w-full" /></div>;
  return <AreaEmpty state="session-away" text={t("detail.session.away")} />;
}

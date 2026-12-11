// The list column beside the front Workspace's desk, on the usual screen and in focus mode alike (operator decision
// 2026-12-11, mockup ⑤): `paneList` places what each pane of the desk's Agent tab made, and the column is a Hide Bot
// thread's (`DeskListColumn`), at the width and fold the core keeps for every list of its kind (`desk.lane.list_width`,
// `list_folded`). Each press is the one the same thing takes elsewhere: a pane's head its sidebar row's, a child its
// children chip's, a View its `뷰 N` menu's, a mission its chip's, a pull request its PR mark's.

import { useMemo, type ReactNode } from "react";
import type { Actions } from "./actions";
import { taskListWord } from "./agentRow";
import { DeskListColumn } from "./components/desk/list-column";
import { PaneList, PaneListRail, type PaneListActions } from "./components/pane-list";
import { useInterfaceTranslation } from "./i18n/client";
import { missionOfPane } from "./missions";
import { allAgents, agentsByPane } from "./paneAgents";
import { drawnPair } from "./pairView";
import { paneList, type PaneListModel } from "./paneList";
import { checkoutOfPane, focusedCheckout, type DeskLane, type SnapshotRest, type Tab } from "./snapshot";
import { useShellStore } from "./store";
import { layoutDisplays } from "./threadList";
import { openedLines } from "./ViewComments";
import { workspaceViewOf } from "./workspace";

const NO_LANE: DeskLane = { view_width: null, session_width: null };

/** The desk's View areas with the list column at their left while the list holds a line. */
export function DeskPaneList({ actions, children }: { actions: Actions; children: ReactNode }) {
  const model = useDeskPaneList();
  const lane = useShellStore((s) => s.desk?.lane ?? NO_LANE);
  const rest = useShellStore((s) => s.rest);
  const list = useMemo((): PaneListActions => ({
    onPane: (pane) => actions.openAgent(pane),
    onChild: (parent, child, name) => actions.followRelation(parent, child, name),
    views: (section) => openedLines(section.views, checkoutOfPane(rest, section.pane)?.checkout.path ?? null, actions),
    onMission: (mission) => actions.openMission(mission),
    onPull: (pane, pull) => actions.openSessionPullRequest({ workspace_id: null, url: pull.url, number: pull.number, reference: pull.reference }, { pane }),
    onTab: (display) => actions.focusView(display.id),
  }), [actions, rest]);
  return (
    <div className="flex min-h-0 min-w-0 flex-1">
      {model.count > 0 ? (
        <DeskListColumn tool="list" lane={lane} rail={<PaneListRail model={model} onPane={list.onPane} />} onChange={actions.deskListColumn}>
          <PaneList model={model} actions={list} />
        </DeskListColumn>
      ) : null}
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">{children}</div>
    </div>
  );
}

/** The tab the desk in front belongs to, on this machine or a connected device, as focus mode's canvas finds its pane's. */
function deskTab(rest: SnapshotRest | null, tabId: string | null): Tab | null {
  if (!tabId) return null;
  return [focusedCheckout(rest), ...(rest?.status?.remote ?? []).flatMap((row) => row.session?.workspaces.flatMap((workspace) => workspace.checkouts) ?? [])]
    .flatMap((checkout) => checkout?.tabs ?? [])
    .find((tab) => tab.id === tabId) ?? null;
}

function useDeskPaneList(): PaneListModel {
  const { t } = useInterfaceTranslation();
  const rest = useShellStore((s) => s.rest);
  const agents = useShellStore((s) => s.agents);
  const focused = useShellStore((s) => s.focusedPaneId);
  return useMemo(() => {
    const view = workspaceViewOf(rest);
    const tab = deskTab(rest, view?.tray.tab_id ?? null);
    const all = allAgents(agents, rest?.status?.remote);
    const panes = (tab?.panes ?? []).map((pane) => ({ id: pane.id, title: pane.terminal_title || pane.engine_label || t("agentSessions.shell") }));
    // Focus mode's left pane is the open one; on the usual screen the pane the keyboard was last on, when it is the tab's.
    const open = drawnPair(view)?.pane_id ?? (panes.some((pane) => pane.id === focused) ? focused : null);
    return paneList({
      panes,
      open,
      rows: agentsByPane(all),
      views: view?.feedback?.opened ?? [],
      mission: (pane) => missionOfPane(rest, all, pane),
      words: (mark) => taskListWord(t, mark, false) ?? "",
      displays: view?.layout ? layoutDisplays(view.layout.root) : [],
    });
  }, [rest, agents, focused, t]);
}

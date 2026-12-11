// The list column beside the front Workspace's desk, on the usual screen and in focus mode alike (operator decision
// 2026-12-11, mockup ②-b): a Hide Bot thread's list (`ThreadList`, its rail `ThreadListRail`) for the session in use,
// under a head naming it, at the width and fold the core keeps for every list of its kind (`desk.lane.list_width`,
// `list_folded`). It follows the session: pressing another pane, the sidebar or ⌃⇥ moves it, and it has no switcher of
// its own. Each press is the one the same thing takes elsewhere: a View its `뷰 N` menu's, a child its children chip's,
// a mission its chip's, a pull request its PR mark's.

import { useMemo, type ReactNode } from "react";
import type { Actions } from "./actions";
import { taskListWord } from "./agentRow";
import { DeskListColumn } from "./components/desk/list-column";
import { ThreadList, type ListActions, type ListViews } from "./components/desk/thread-list";
import { SessionMark, ThreadListRail } from "./components/desk/thread-list-rail";
import { useInterfaceTranslation } from "./i18n/client";
import { cn } from "./lib/utils";
import { missionOfPane } from "./missions";
import { allAgents, agentsByPane } from "./paneAgents";
import { drawnPair } from "./pairView";
import { paneList, type PaneList } from "./paneList";
import { checkoutOfPane, frontTabs, type DeskLane } from "./snapshot";
import { useShellStore } from "./store";
import { layoutDisplays, VIEW_LINES } from "./threadList";
import { openedLines } from "./ViewComments";
import { workspaceViewOf } from "./workspace";

const NO_LANE: DeskLane = { view_width: null, session_width: null };
const NO_PICK = { session: null, views: false, line: null };

/** The desk's View areas with the session's list at their left while it holds a line. */
export function DeskPaneList({ actions, children }: { actions: Actions; children: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const list = useDeskPaneList();
  const lane = useShellStore((s) => s.desk?.lane ?? NO_LANE);
  const checkout = useShellStore((s) => (list ? checkoutOfPane(s.rest, list.pane)?.checkout.path ?? null : null));
  const listActions = useMemo((): ListActions | null => {
    if (!list) return null;
    const sessions = [...list.model.work, ...list.model.missions.flatMap((one) => one.sessions)];
    return {
      onMission: (mission) => actions.openMission(mission),
      onSession: (child) => actions.followRelation(list.pane, child, sessions.find((one) => one.pane === child)?.name ?? child),
      onPull: (pull) => actions.openSessionPullRequest({ workspace_id: null, url: pull.url, number: pull.number, reference: pull.reference }, { pane: list.pane }),
      onTab: (display) => actions.focusView(display.id),
    };
  }, [list, actions]);
  // Its Views as the pane's `뷰 N` menu draws them, the first five and then the rest in place, with no `×`: a tab's `✕` closes a View.
  const views = useMemo((): ListViews | null => {
    if (!list || list.views.length === 0) return null;
    const lines = openedLines(list.views, checkout, actions);
    return { lines: lines.slice(0, VIEW_LINES), rest: lines.slice(VIEW_LINES), total: lines.length, older: Math.max(0, lines.length - VIEW_LINES), more: false, unseen: lines.some((line) => line.unseen) };
  }, [list, checkout, actions]);
  return (
    <div className="flex min-h-0 min-w-0 flex-1">
      {list && listActions ? (
        <DeskListColumn
          tool="list"
          lane={lane}
          rail={
            <>
              <ListHead list={list} compact />
              <ThreadListRail model={list.model} views={views} picked={NO_PICK} actions={listActions} onUnfold={() => actions.deskListColumn({ list_folded: false })} label={t("panes.lane.opened")} />
            </>
          }
          onChange={actions.deskListColumn}
        >
          <ListHead list={list} />
          <ThreadList model={list.model} views={views} picked={NO_PICK} actions={listActions} label={t("panes.lane.opened")} />
        </DeskListColumn>
      ) : null}
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">{children}</div>
    </div>
  );
}

/**
 * Whose list it is, in the tab strip's height beside it: the session's agent logo, or a shell's mark, and its name;
 * `compact`, on the folded rail, the mark alone, centred as the rail's lines are, so the rail lines up with the tab strip and
 * with the head it unfolds to (operator decision 2026-12-12, mission-148).
 */
function ListHead({ list, compact = false }: { list: PaneList; compact?: boolean }) {
  return (
    <p className={cn("flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border text-caption font-medium text-foreground", compact ? "justify-center px-none" : "px-md")} data-pane-list-head={list.pane} data-pane-list-head-compact={compact ? "true" : undefined}>
      <span className={cn("flex shrink-0", compact && "w-(--size-agent-badge-compact) justify-center")}><SessionMark agent={list.agent} /></span>
      {compact ? <span className="sr-only">{list.name}</span> : <span className="min-w-0 truncate">{list.name}</span>}
    </p>
  );
}

function useDeskPaneList(): PaneList | null {
  const { t } = useInterfaceTranslation();
  const rest = useShellStore((s) => s.rest);
  const agents = useShellStore((s) => s.agents);
  const focused = useShellStore((s) => s.focusedPaneId);
  return useMemo(() => {
    const view = workspaceViewOf(rest);
    // The desk's Agent tab, on this machine or a connected device, found where focus mode finds its left pane's.
    const tab = frontTabs(rest).find((one) => one.id === view?.tray.tab_id) ?? null;
    // Focus mode's left pane, else the pane of the tab the keyboard was last on.
    const id = drawnPair(view)?.pane_id ?? focused;
    const pane = tab?.panes.find((one) => one.id === id) ?? null;
    const all = allAgents(agents, rest?.status?.remote);
    return paneList({
      pane: pane ? { id: pane.id, title: pane.terminal_title || pane.engine_label || t("agentSessions.shell") } : null,
      rows: agentsByPane(all),
      views: view?.feedback?.opened ?? [],
      mission: pane ? missionOfPane(rest, all, pane.id) : null,
      words: (mark) => taskListWord(t, mark, false) ?? "",
      desk: view?.layout ? { device_id: view.device_id, path: view.path, displays: layoutDisplays(view.layout.root) } : null,
    });
  }, [rest, agents, focused, t]);
}

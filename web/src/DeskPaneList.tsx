// The list column beside the front Workspace's desk, on the usual screen and in focus mode alike (operator decision
// 2026-12-11, mockup ②-b): a Hide Bot thread's list (`ThreadList`, its rail `ThreadListRail`) for the session in use,
// under a head naming it, at the width and fold the core keeps for every list of its kind (`desk.lane.list_width`,
// `list_folded`). It follows the session: pressing another pane, the sidebar or ⌃⇥ moves it, and it has no switcher of
// its own. Each press is the one the same thing takes elsewhere: a View its `뷰 N` menu's, a child its children chip's
// (a tab of this desk, the session in use staying; operator decision 2026-12-15), a mission its chip's, a pull request its PR mark's. The same column holds the front checkout's file tree while it is
// on (operator decision 2026-12-12, mission-152): the head's folder, the rail's folder, the folded rail's folder and
// ⇧⌘E turn it on and off together (`toggleExplorer`), and with nothing open yet its desk shows where a file opens.
// Beside the folder the head's fold puts the column away, to its rail, whatever it holds (operator, 2026-12-19).

import { FolderOpenIcon } from "lucide-react";
import { useMemo, type ReactNode } from "react";
import { useShallow } from "zustand/react/shallow";
import type { Actions } from "./actions";
import { taskListWord } from "./agentRow";
import { findArea } from "./areaLayout";
import { FilesButton } from "./components/desk/desk-session";
import { DeskListColumn } from "./components/desk/list-column";
import { ListFoldButton, ListHead } from "./components/desk/list-head";
import { ThreadList, type ListActions, type ListViews } from "./components/desk/thread-list";
import { SessionMark, ThreadListRail } from "./components/desk/thread-list-rail";
import { Hint } from "./components/ui/tooltip";
import { pullRequestCard } from "./deskDesk";
import { ExplorerTree } from "./ExplorerTree";
import { openedFiles } from "./explorerOpened";
import { useInterfaceTranslation } from "./i18n/client";
import { missionOfPane } from "./missions";
import { allAgents, agentsByPane } from "./paneAgents";
import { drawnPair } from "./pairView";
import { paneList, type PaneList } from "./paneList";
import { commandLabel } from "./shortcutLabels";
import { catalogWorkspaces, checkoutOfPane, explorerContext, frontTabs, type DeskLane } from "./snapshot";
import { useShellStore } from "./store";
import { sessionPane } from "./sessionCard";
import { layoutDisplays, shownLine, VIEW_LINES } from "./threadList";
import { openedLines } from "./ViewComments";
import { workspaceViewOf } from "./workspace";

const NO_LANE: DeskLane = { view_width: null, session_width: null };
const NO_PICK = { session: null, views: false, line: null };
/** The key a View's line is picked by here, where a line is a View of this desk by its id. */
const viewKey = (id: string) => `view:${id}`;

/** The desk's View areas with the session's list at their left while it holds a line, or the file tree while it is on. */
export function DeskPaneList({ actions, children }: { actions: Actions; children: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const list = useDeskPaneList();
  const lane = useShellStore((s) => s.desk?.lane ?? NO_LANE);
  const tree = useShellStore((s) => workspaceViewOf(s.rest)?.explorer === true);
  const place = useTreePlace();
  const chord = useShellStore((s) => commandLabel("toggle_lane_explorer", s.rest?.ui_state)) || undefined;
  const view = useShellStore((s) => workspaceViewOf(s.rest));
  const opened = useMemo(() => openedFiles(view, place ? { device: place.device, root: place.root } : null), [view, place]);
  const checkout = useShellStore((s) => (list ? checkoutOfPane(s.rest, list.pane)?.checkout.path ?? null : null));
  const listActions = useMemo((): ListActions | null => {
    if (!list) return null;
    return {
      onMission: (mission) => actions.openMission(mission),
      onSession: (child) => actions.openSessionBeside(list.pane, child),
      onPull: (pull) => actions.openSessionPullRequest({ workspace_id: null, url: pull.url, number: pull.number, reference: pull.reference }, { pane: list.pane }),
      onTab: (display) => actions.focusView(display.id),
    };
  }, [list, actions]);
  // Its Views as the pane's `뷰 N` menu draws them, the first five and then the rest in place, with no `×`: a tab's `✕` closes a View.
  const views = useMemo((): ListViews | null => {
    if (!list || list.views.length === 0) return null;
    const lines = openedLines(list.views, checkout, actions);
    return { lines: lines.slice(0, VIEW_LINES), rest: lines.slice(VIEW_LINES), total: lines.length, older: Math.max(0, lines.length - VIEW_LINES), more: false, unseen: lines.some((line) => line.unseen), pick: viewKey };
  }, [list, checkout, actions]);
  // The line of the tab in front reads as picked, as in a thread's list (`shownLine`): a session's for its tab.
  const picked = useShellStore(useShallow((s) => {
    const layout = workspaceViewOf(s.rest)?.layout;
    const area = layout ? findArea(layout.root, layout.active_area) : null;
    const front = area?.displays.find((display) => display.id === area.active);
    if (!list || !view || !layout || !front) return NO_PICK;
    if (front.card?.kind === "session") return { ...NO_PICK, session: sessionPane(s.rest, front.card)?.id ?? null };
    if (list.views.some((one) => one.view_id === front.id)) return { ...NO_PICK, line: viewKey(front.id) };
    return { ...NO_PICK, line: shownLine(list.model, { device_id: view.device_id, path: view.path }, front, (pull) => pullRequestCard(s.rest, pull.url, null)) };
  }));
  // The head's folder, `파일 · <project>` in its hint, and while the tree shows the list icon that turns the column back.
  const files = (
    <Hint label={tree ? t("panes.lane.toList") : place ? `${t("desk.room.files")} · ${place.project}` : t("desk.room.files")} shortcut={chord}>
      <FilesButton back open={tree} data-pane-list-files="true" onClick={() => actions.toggleExplorer()} />
    </Hint>
  );
  return (
    <div className="flex min-h-0 min-w-0 flex-1">
      {tree ? (
        // The tree takes the list column's width, and a folded list's column shows it at that width; closing it folds back.
        <DeskListColumn tool="explorer" lane={lane} rail={null} onChange={actions.deskListColumn}>
          {/* The tree keeps the keyboard as a lane's tool did (`viewFocus.ts`): a View's chords do not reach past it. */}
          <div className="contents" data-lane="tree">
            <ListHead mark={<FolderOpenIcon aria-hidden="true" className="size-(--size-icon) text-muted-foreground" />} name={place?.project ?? t("desk.room.files")} label={place ? `${place.project} · ${place.branch} · ${place.root}` : t("desk.room.files")} files={files} fold={<ListFoldButton folded={false} onClick={() => actions.foldTree()} />} data-pane-list-head="tree" />
            <ExplorerTree actions={actions} opened={opened} />
          </div>
        </DeskListColumn>
      ) : list && listActions ? (
        <DeskListColumn
          tool="list"
          lane={lane}
          rail={
            <>
              <ListHead compact name={list.name} label={list.name} files={files} fold={<ListFoldButton folded onClick={() => actions.deskListColumn({ list_folded: false })} />} data-pane-list-head={list.pane} data-pane-list-head-compact="true" />
              <ThreadListRail model={list.model} views={views} picked={picked} actions={listActions} onUnfold={() => actions.deskListColumn({ list_folded: false })} label={t("panes.lane.opened")} />
            </>
          }
          onChange={actions.deskListColumn}
        >
          <ListHead mark={<SessionMark agent={list.agent} />} name={list.name} label={list.name} files={files} fold={<ListFoldButton folded={false} onClick={() => actions.deskListColumn({ list_folded: true })} />} data-pane-list-head={list.pane} />
          <ThreadList model={list.model} views={views} picked={picked} actions={listActions} label={t("panes.lane.opened")} />
        </DeskListColumn>
      ) : null}
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">{children}</div>
    </div>
  );
}

/** The front checkout the tree lists, on this machine or a connected device: its machine, root, branch and its project's name. */
type TreePlace = { device: string; root: string; branch: string; project: string };

function useTreePlace(): TreePlace | null {
  const rest = useShellStore((s) => s.rest);
  return useMemo(() => {
    const context = explorerContext(rest);
    const checkout = context.checkout;
    if (!checkout) return null;
    const branch = checkout.branch ?? checkout.label;
    const project = catalogWorkspaces(rest).find((row) => row.checkouts.some((candidate) => candidate.id === checkout.id))?.label ?? branch;
    return { device: context.device, root: checkout.path, branch, project };
  }, [rest]);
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

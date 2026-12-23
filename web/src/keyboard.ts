// Window-level interception of registry chords, ahead of xterm.
//
// The listener runs in the capture phase on `window`, so a chord is answered
// before xterm's textarea sees it and before Chrome's default (bookmark,
// find, zoom) runs (PRD S2 B12). A keydown during IME composition is never a
// chord: Korean input composes through the same keys.
//
// In the desktop app the same table runs its Electron column, and the app
// menu's commands arrive through the host bridge into the same `run`: a
// chord the listener answers is consumed here, so the menu's own
// accelerator for it never fires as well.
//
// The same listener watches the modifiers for the hold hint (PRD
// electron-digit-shortcuts-hints D-03, D-04): every keydown and keyup feeds
// the pure state in `hints.ts`, one timer advances its deadline, and only
// the family it reveals (`agents`, `devices` or none) is published to the ui
// store, so an unrevealed hold renders nothing. Losing the window, a page
// going hidden, a layer opening or any key pressed during the hold ends it.

import { agentOrigin, areaCycle, focusedCycleScope, focusedSurface, observeThreadVisit, placeCycle, placeOrigin, scopedSurfaces, threadCycle, threadMembers, threadPage, threadScope, type ThreadScope } from "./areaCycle";
import type { Actions } from "./actions";
import { focusBrowserDisplay } from "./browserViews";
import { advanceHint, clearHint, holdModifiers, idleHint, modifiersOf, NO_MODIFIERS, revealedFamily, type HintState } from "./hints";
import { browserBridge, CHECK_UPDATES_COMMAND, COPY_DIAGNOSTICS_COMMAND, hostBridge, keySystem, OPEN_HIDE_BOT_COMMAND, SETUP_COMMAND } from "./host";
import { readViewer, remoteCommands, subscribeViewer } from "./remoteView";
import { useSetupWalk } from "./FirstRunWizard";
import { DEFAULT_BOT } from "./deskRoom";
import { numberedTabs, sidebarNumbers, type NumberedState } from "./numbering";
import { numberedBots } from "./deskBots";
import { frontDeviceId } from "./devices";
import { ownAskRowId, pressOwnAsk } from "./ownAsks";
import { frontOwnAsks } from "./useSidebarAsks";
import { computerTiles, numberedComputers } from "./computers";
import { areaFrame } from "./areaFrames";
import { adjacentDisplay } from "./areaLayout";
import { drawnPair, stripDisplays } from "./pairView";
import { workspaceViewOf } from "./workspace";
import { adjacentPane } from "./paneNavigation";
import { availableEntries, botItem, botKey, currentEntry, expectPlace, expectSurface, observeEntries, observePlace, observeProject, observeThreadItem, paneKey, panelItem, placeItem, placeOfItem, projectItem, reconcileCycle, recentEntries, recentPlaces, recentProjectOrder, type CycleItem } from "./recent";
import { remoteContext } from "./remote";
import { hostChord, isNumberedCommand, isPaneFocusCommand, pageKeepsKeyboard, releaseModifier, matchHost, numberedCommand, REGISTRY, storedBindings, type CommandId, type Digit, type NumberedFamily } from "./shortcuts";
import { editorFor, listedWorkspaces, type DeskBot, type DeskSection, type SnapshotRest, type Workspace } from "./snapshot";
import { useShellStore } from "./store";
import { screenShortcuts } from "./shortcutLabels";
import { coveringLayer, useUiStore, type Cycle } from "./ui";
import { guestPaneRefuses } from "./guestWork";
import { installWindowFocus } from "./windowFocus";
import { installDeskRoom } from "./deskSides";
import { installShownTalk } from "./windowThread";
import { drawnViews, installKeyboardOwner, keyboardCommandOwner, moveKeyboardToDeskLeft, noteCommandDelivered, subscribeKeyboardOwner } from "./viewFocus";
import { composingKey } from "./keys";
import { deskOn } from "./desk";
import { escapeStopFor } from "./escapeStops";

/**
 * Recent Panels: every surface the shell holds on every connected device and
 * every screen of the page's own the operator has been on, most recent first,
 * so index 0 is the one in use and one chord lands on the one before it
 * (PRD home-device-rail D-16). A row on a device other than the one in front
 * carries that device's chip.
 */
export function panelCycle(rest: SnapshotRest | null): Cycle | null {
  const items = recentEntries()
    .map((entry) => panelItem(rest, entry))
    .filter((item): item is CycleItem => item !== null);
  return items.length > 1 ? { kind: "panels", items, index: 0 } : null;
}

/** The projects of every connected device, this machine's first. */
function allProjects(rest: SnapshotRest | null): Workspace[] {
  return [
    ...listedWorkspaces(rest?.navigator?.workspaces ?? []),
    ...(rest?.status?.remote ?? []).filter((status) => status.state === "connected").flatMap((status) => listedWorkspaces(status.session?.workspaces ?? [])),
  ];
}

/** The bots whose rooms Recent Projects lists beside the projects; none while Hide Bot is off. */
function roomBots(): readonly DeskBot[] {
  const { desk } = useShellStore.getState();
  return deskOn(desk) ? desk?.bots ?? [] : [];
}

/**
 * Recent Projects across every connected device, each row naming the surface it restores, and every bot's room among
 * them in the one order they were used in (operator 2026-12-22).
 */
export function projectCycle(rest: SnapshotRest | null): Cycle | null {
  const rows = new Map<string, CycleItem>();
  for (const item of [...allProjects(rest).map((workspace) => projectItem(workspace, rest)), ...roomBots().map(botItem)]) if (item) rows.set(item.key, item);
  const items = recentProjectOrder([...rows.keys()]).map((key) => rows.get(key)!);
  return items.length > 1 ? { kind: "projects", items, index: 0 } : null;
}

/**
 * Brings the recent order up to date with the session, and records what the
 * operator is using now when `moved` says the surface in use may have
 * changed: the Workspace surface or page screen on whichever device is in
 * front.
 */
export function observeRecent(rest: SnapshotRest | null, moved: boolean) {
  const owner = keyboardCommandOwner();
  const surface = focusedSurface(rest, focusedCycleScope(rest, owner));
  observeEntries(rest, moved ? surface ?? currentEntry(useUiStore.getState().screen, rest, owner.kind === "view") : null);
  observePlace(rest, moved ? placeOrigin(rest, owner) : null);
  if (!moved) return;
  const { screen, deskRoom } = useUiStore.getState();
  observeProject(screen?.kind === "desk" ? botKey(deskRoom.bot) : remoteContext(rest)?.session?.focused_workspace_id ?? rest?.navigator?.focused_workspace_id);
}

/** The held cycle once the session changed under it: see `reconcileCycle`. */
export function reconcileHeldCycle(cycle: Cycle, rest: SnapshotRest | null): Cycle | null {
  const membership = cycle.scope ? scopedSurfaces(rest, cycle.scope) : null;
  if (cycle.kind === "area" && !membership) return null;
  // A thread cycle ends with its thread: another thread at the right, or the room left, is no thread it walked.
  const members = cycle.kind === "thread" && cycle.thread ? threadMembers(rest, cycle.thread) : null;
  if (cycle.kind === "thread" && !members) return null;
  const alive = cycle.kind === "area" ? new Set(membership!.surfaces.map((surface) => surface.key)) :
    cycle.kind === "thread" ? members! :
    cycle.kind === "places"
      ? new Set(cycle.items.filter((item) => { const place = placeOfItem(item); return place !== null && placeItem(rest, place) !== null; }).map((item) => item.key))
      : cycle.kind === "projects"
        ? new Set([...allProjects(rest).map((workspace) => workspace.id), ...roomBots().map((bot) => botKey(bot.id))])
        : new Set(availableEntries(rest, recentEntries()).map((entry) => entry.key));
  const kept = reconcileCycle(cycle.items, cycle.index, (item) => alive.has(item.key));
  if (!kept) return null;
  // A place cycle whose origin is not, or is no longer, a row may hold one: that row is still somewhere to go.
  const fewest = (cycle.kind === "places" || cycle.kind === "thread") && !kept.items.some((item) => item.key === cycle.originKey) ? 1 : 2;
  return kept.items.length >= fewest ? { ...cycle, ...kept } : null;
}

/** What ⌘n, ⌥n, ⌥⌘n or ⌥⇧n selects now, or null when nothing holds that number. */
export function numberedTarget(family: NumberedFamily, number: Digit, state: NumberedState & { desk?: DeskSection | null }): string | null {
  if (family === "tabs") {
    const frame = areaFrame("agent");
    return frame ? numberedTabs(frame.layout).get(number) ?? null : null;
  }
  if (family === "devices") return numberedComputers(computerTiles(state.rest)).get(number) ?? null;
  if (family === "bots") return numberedBots({ rest: state.rest, desk: state.desk ?? null }).get(number) ?? null;
  return sidebarNumbers(state, useUiStore.getState()).get(number) ?? null;
}

/**
 * ⌥n on a numbered line does what pressing it does: a session row opens its pane, and a mission's, an automation's or
 * a Hide Bot thread's own line in 내 차례 or 읽을 것 goes where its row goes (`pressOwnAsk`).
 */
function openNumberedLine(actions: Actions, target: string, state: NumberedState): void {
  const own = frontOwnAsks({ rest: state.rest, automations: state.automations ?? null, deskThreads: state.deskThreads ?? null }, frontDeviceId(state.rest)).find((item) => ownAskRowId(item) === target);
  if (own) pressOwnAsk(actions, own);
  else actions.openListedAgent(target);
}

/**
 * Releasing the held modifier: one move to the row the operator stopped on,
 * none when they stopped where they started. A Workspace surface comes
 * forward in its own checkout and the Workspace shows once it is in front
 * (`openSurface`); All projects or an Overview is the page's own screen and
 * shows at once. A project with no surface to restore comes forward as its
 * checkout does from the sidebar, which is also how a device's project comes
 * forward.
 */
/** Commits the chosen item; false when nothing moved: the cycle chose its origin, or a target that left its scope. */
export function commitCycle(cycle: Cycle, actions: Actions): boolean {
  const chosen = cycle.items[cycle.index];
  const atOrigin = cycle.kind === "panels" || cycle.kind === "projects" ? cycle.index === 0 : chosen?.key === cycle.originKey;
  if (!chosen || atOrigin) return false;
  if (cycle.kind === "thread") return cycle.thread ? commitThreadItem(chosen, cycle.thread, cycle.originKey ?? null, actions) : false;
  if (cycle.scope) {
    const membership = scopedSurfaces(useShellStore.getState().rest, cycle.scope);
    if (chosen.target.kind !== "surface" || !membership?.surfaces.some((surface) => surface.key === chosen.key)) return false;
    actions.focusView(chosen.target.surface.id, true);
    return true;
  }
  return goToItem(chosen, actions);
}

/**
 * A thread cycle's commit (operator, thread #94, 2026-12-11): the thread's own move to the chosen item of its left, the
 * keyboard going with it. A session opens at the left as its row in the thread's list opens it, on its terminal, or
 * takes the keyboard where it already stands; a tab comes to the front of the thread's desk as its browser line brings
 * it. The item left and the item chosen are the two newest of the thread's order. False when the thread or the item is
 * no longer there.
 */
function commitThreadItem(chosen: CycleItem, scope: ThreadScope, originKey: string | null, actions: Actions): boolean {
  const rest = useShellStore.getState().rest;
  const target = chosen.target;
  if (target.kind !== "thread" || !threadMembers(rest, scope)?.has(chosen.key)) return false;
  if (originKey) observeThreadItem(scope.thread, originKey);
  observeThreadItem(scope.thread, chosen.key);
  switch (target.item.kind) {
    case "session": {
      // The session takes the keyboard where it is answered, its terminal or its box (`DeskRoomWindow.answer`).
      moveKeyboardToDeskLeft();
      actions.openDeskSession(target.item.pane, { answer: true });
      return true;
    }
    case "view":
      moveKeyboardToDeskLeft();
      actions.deskFocusTab(target.item.displayId);
      return true;
  }
}

/**
 * Where leaving Desk goes: the mission or automation used just before it
 * while it is still a row, which is where the recent place cycle's first
 * chord from Desk lands; otherwise the tab or screen used before it, the
 * head of Recent Panels, so a terminal running no agent, or a Workspace the
 * keyboard never went into, is still where Desk goes back to. None when
 * neither is left.
 */
export function deskReturn(rest: SnapshotRest | null): CycleItem | null {
  const before = recentPlaces(rest).find((place) => place.kind !== "desk");
  const place = before && before.kind !== "pane" ? placeItem(rest, before) : null;
  return place ?? recentEntries().map((entry) => panelItem(rest, entry)).find((item) => item !== null) ?? null;
}

/** Where `deskReturn` goes, in words: its project and checkout, then its title (`herdr-ide › 집중 모드 뷰 탭`); none when there is nowhere. */
export function deskReturnWords(item: CycleItem | null): string | null {
  if (!item) return null;
  const place = item.detail.kind === "surface" ? item.detail.place : item.detail.kind === "mission" ? item.detail.project : null;
  return [place, item.title].filter(Boolean).join(" › ") || null;
}

/**
 * Leaving Desk (PRD session-docs-and-assistant B41, feedback 1 D2): its head's
 * `나가기 ✕`, a press on the sidebar's bot tile in front, and
 * Desk switched off while its room is in front all go back to where the
 * operator was before it (`deskReturn`), or All projects when nothing is left.
 */
export function leaveDesk(actions: Actions): void {
  const before = deskReturn(useShellStore.getState().rest);
  if (!before || !goToItem(before, actions)) useUiStore.getState().setScreen({ kind: "main" });
}

/** A bot's tile in the sidebar (PRD Hide Bot 2 B7): its room, or, pressed while that room is in front, the place before Hide Bot, as the one Hide Bot row did. */
export function pressBotTile(actions: Actions, bot: string): void {
  const ui = useUiStore.getState();
  if (!ui.overviewOpen && ui.screen?.kind === "desk" && ui.deskRoom.bot === bot) leaveDesk(actions);
  else actions.openDeskBot(bot);
}

function goToItem(chosen: CycleItem, actions: Actions): boolean {
  const target = chosen.target;
  switch (target.kind) {
    case "surface":
      actions.openSurface(target.surface);
      return true;
    case "pane":
      // The tab and the pane both wait for the keyboard to land, so the frames on the way are not visits.
      expectSurface(target.surface.key);
      expectPlace(paneKey(target.paneId));
      // As an agent chosen from the Agents list: its Workspace, device and pane in one event.
      actions.openAgent(target.paneId);
      return true;
    case "mission":
      expectPlace(chosen.key);
      // As a row of the mission screen: its detail beside the list, on the mission's device.
      actions.showMissionOnScreen(target.missionId);
      return true;
    case "automation":
      expectPlace(chosen.key);
      actions.openAutomation(target.automationId);
      return true;
    case "desk":
      expectPlace(chosen.key);
      // A thread comes to its room's right with its reply box taking the keyboard; the room, with nothing at its right.
      if (target.thread === null) actions.openDeskConversation(target.bot);
      else actions.openDeskThread(target.thread, target.bot);
      return true;
    case "bot":
      actions.openDeskBot(target.bot);
      return true;
    case "screen":
      // Expected like any commit, so an earlier commit still on its way cannot keep this from being the visit.
      expectSurface(chosen.key);
      // The rail and the sidebar follow the device first; the page's screen shows at once.
      actions.focusDevice(target.deviceId);
      useUiStore.getState().restoreScreen(target.screen);
      return true;
    case "checkout":
      actions.openWorkspace(target.deviceId, target.workspaceId, target.checkoutId);
      return true;
    case "thread":
      // A thread's item is committed in its thread's cycle alone (`commitThreadItem`); outside it there is no thread to go into.
      return false;
  }
}

/**
 * The close chords (⌘W and ⇧⌘W, Ctrl+Shift+W and Alt+Shift+W off macOS, and
 * a browser's ⌥ forms) close what covers the screen before anything under
 * it, as a window's close does on every system: the innermost menu, popover,
 * dialog or sheet (Settings, the Overview over a Workspace), a close's
 * confirmation (kept open, as Escape keeps it), an overlay, or the Overview
 * screen. The pane or view under a cover is out of sight, so a chord never
 * reaches it. An inline layer (a filter, the pane's find bar) covers nothing
 * and the chord passes it. Returns whether the chord was spent here.
 */
export function closeCovering(actions: Pick<Actions, "keepOpen" | "closeOverview">): boolean {
  const state = useUiStore.getState();
  const layer = coveringLayer(state.escapeLayers);
  if (layer) {
    layer();
    return true;
  }
  if (state.pendingClose) {
    actions.keepOpen();
    return true;
  }
  if (state.overlay !== "none" && state.overlay !== "find") {
    state.closeOverlay();
    return true;
  }
  if (state.screen?.kind === "main") {
    actions.closeOverview();
    return true;
  }
  return false;
}

function advance(cycle: Cycle, backward: boolean): Cycle {
  const count = cycle.items.length;
  if (cycle.index < 0) return { ...cycle, index: backward ? count - 1 : 0 };
  return { ...cycle, index: (cycle.index + (backward ? -1 : 1) + count) % count };
}

export function installKeyboard(actions: Actions): () => void {
  const ui = () => useUiStore.getState();
  const system = keySystem();
  const removeKeyboardOwner = installKeyboardOwner();
  const removeWindowFocus = installWindowFocus((screen) => actions.noteWindowFocus(screen));
  const removeDeskRoom = installDeskRoom((room) => actions.noteDeskFront(room));
  const removeShownTalk = installShownTalk((shown) => actions.noteShownTalk(shown));
  const unsubscribeOwner = subscribeKeyboardOwner(() => {
    const rest = useShellStore.getState().rest;
    const owner = keyboardCommandOwner();
    if (focusedCycleScope(rest, owner) || agentOrigin(rest, owner)) observeRecent(rest, true);
    // A page of a thread's desk taking the keyboard is a visit of that tab in the thread's order.
    observeThreadVisit(rest, owner);
  });
  // The modifier whose release commits the running cycle: ⌥ for the ⌥ family,
  // ⌃ for the desktop app's ⌃Tab.
  let cycleRelease = "Alt";
  let nativeCycle: { cycleId: number; workspace: string; id: string } | null = null;
  const endNativeCycle = () => {
    if (!nativeCycle) return;
    browserBridge()?.endCycle(nativeCycle.cycleId);
    nativeCycle = null;
  };

  const paneFocusOwner = () => {
    const owner = keyboardCommandOwner();
    const state = ui();
    return owner.kind === "pane" && state.screen?.kind === "workspace" && !state.overviewOpen && !layerOpen(state) ? owner : null;
  };

  const run = (id: CommandId, event: KeyboardEvent | null) => {
    if (isNumberedCommand(id)) {
      // An empty number is nothing, not a diagnostic: the hold hint shows
      // which numbers exist, and pressing past them is an ordinary miss.
      // The guard narrows `id` for the switch below; the second lookup is the family and number.
      const numbered = numberedCommand(id)!;
      const target = numberedTarget(numbered.family, numbered.number, useShellStore.getState());
      if (!target) return;
      if (numbered.family === "tabs") actions.selectAgentTab(target);
      else if (numbered.family === "devices") actions.selectComputer(target);
      else if (numbered.family === "bots") actions.openDeskBot(target);
      else openNumberedLine(actions, target, useShellStore.getState());
      return;
    }
    // Over another machine's pane a window reads, types, sizes and closes
    // (PRD device-connect-iroh D-74): the Workspace commands that would
    // change its place say where they are done, and closing asks first.
    const guest = ui().screen;
    if (guest?.kind === "guest") {
      if (guestPaneRefuses(id)) return actions.refuseOnGuestPane(guest.paneId);
      if (id === "close_tab" || id === "close_pane") return actions.askCloseGuestPane(guest.paneId);
    }
    switch (id) {
      case "new_tab":
        return actions.newTabFocused();
      case "close_tab":
        if (closeCovering(actions)) return;
        return actions.closeFocused();
      case "reopen_closed_tab":
        return actions.reopenClosed();
      case "new_workspace":
        return actions.openAddProject();
      case "start_agent":
        return actions.openStartPanel();
      case "recent_area_tab":
      case "previous_recent_area_tab":
      case "recent_panel":
      case "previous_recent_panel":
      case "recent_project":
      case "previous_recent_project": {
        const backward = id.startsWith("previous");
        const rest = useShellStore.getState().rest;
        const family = id.endsWith("area_tab") ? "area" : id.endsWith("panel") ? "panels" : "projects";
        const current = ui().cycle;
        const held = current && (current.kind === "places" || current.kind === "thread" ? "area" : current.kind) === family;
        if (event && current && !held) return;
        const owner = keyboardCommandOwner();
        // A View area holding the keyboard is the one place the place cycle steps aside, so at most one of these is a
        // cycle; in a Hide Bot thread's left that left's own items take its place, never widened to the places.
        const thread = family === "area" ? threadScope(rest) : null;
        const fresh = () => thread ? threadCycle(rest, thread, owner) : family === "area" ? (placeCycle(rest, owner) ?? areaCycle(rest, owner)) : family === "panels" ? panelCycle(rest) : projectCycle(rest);
        const cycle = event && held ? reconcileHeldCycle(current, rest) : fresh();
        if (!cycle) return;
        const next = advance(cycle, backward);
        if (!event) { endNativeCycle(); ui().setCycle(null); commitCycle(next, actions); return; }
        const { host, registry } = screenShortcuts(rest?.ui_state, system);
        const command = registry.find((row) => row.id === id);
        const chord = command && hostChord(command, host);
        const release = chord && releaseModifier(chord);
        if (!release) return;
        if (!current) cycleRelease = release;
        ui().setCycle(next);
        return;
      }
      case "next_tab":
      case "previous_tab": {
        // The tab beside the one in use: a View area's while it holds the
        // keyboard, else the Agent area in use's, the strip ⌘1-9 numbers.
        const step = id === "next_tab" ? 1 : -1;
        const scope = focusedCycleScope(useShellStore.getState().rest, keyboardCommandOwner());
        const view = scope?.kind === "view" ? areaFrame("view") : null;
        if (view && scope) {
          const pair = drawnPair(workspaceViewOf(useShellStore.getState().rest));
          const display = adjacentDisplay(view.layout.root, scope.areaId, step, (area) => stripDisplays(pair, area));
          if (display) actions.focusView(display.id, true);
          return;
        }
        const agent = areaFrame("agent");
        const tab = agent && adjacentDisplay(agent.layout.root, agent.layout.active_area, step);
        if (tab) actions.selectAgentTab(tab.id);
        return;
      }
      case "search":
        return actions.openSearch();
      case "open_file":
        return actions.openFilePalette();
      case "toggle_left_sidebar":
        return actions.toggleLeftSidebar();
      case "overview":
        return actions.toggleOverview();
      case "open_missions":
        return actions.openMissions();
      case "sidebar_projects":
        return actions.focusSidebar();
      case "add_backlog":
        return actions.openQuickAdd();
      case "toggle_device_rail":
        return actions.toggleDeviceRail();
      case "toggle_lane":
        return actions.toggleLane();
      case "toggle_sidebar_lens":
        return actions.toggleSidebarLens();
      case "toggle_lane_project":
        return actions.toggleTool("project");
      case "toggle_lane_memory":
        return actions.toggleTool("memory");
      case "toggle_lane_explorer":
        // In Desk's room ⇧⌘E is the session panel's `파일`: the Explorer column of Desk's desk (PRD desk-2-ui B35).
        if (useUiStore.getState().screen?.kind === "desk") return actions.deskToggleExplorer();
        return actions.toggleExplorer();
      case "toggle_lane_changes":
        return actions.toggleTool("changes");
      case "open_project_memory":
        return actions.openFrontProjectMemory();
      case "open_sidebar_prs":
        return actions.openOverviewPrs();
      case "desk_terminal":
        return actions.deskTerminal();
      case "toggle_lane_documents":
        return actions.toggleDocuments();
      case "find_in_pane": {
        // One chord, two surfaces, chosen by where the operator works: the
        // View area they are in finds in its document, anywhere else the
        // focused terminal pane's find bar opens, even with an editor open
        // beside it.
        const { editor } = useShellStore.getState();
        if (editorFor(editor) && drawnViews() && keyboardCommandOwner().kind === "view") return actions.requestEditorFind();
        return actions.openFind();
      }
      case "save_file": {
        // The document whose editor has the keyboard, wherever it is drawn (a View area or Desk's desk, PRD
        // desk-2-ui B19); with none focused, the active one.
        const focused = (document.activeElement as Element | null)?.closest?.("[data-editor]")?.getAttribute("data-editor") ?? null;
        return actions.saveFile(focused ?? undefined);
      }
      case "keep_open":
        // The same chord answers a pending close and the active preview
        // display: the confirmation is showing first, so it wins when it is.
        if (ui().pendingClose) return actions.keepOpen();
        return actions.keepViewOpen();
      case "split_right":
        return actions.split("right");
      case "split_down":
        return actions.split("down");
      case "focus_pane_left":
      case "focus_pane_right":
      case "focus_pane_up":
      case "focus_pane_down": {
        const owner = paneFocusOwner();
        if (!owner) return;
        const target = adjacentPane(owner.paneId, id.slice("focus_pane_".length) as "left" | "right" | "up" | "down");
        if (target) actions.focusPane(target);
        return;
      }
      case "toggle_zoom": {
        // One chord for "this, full size", chosen by where the operator
        // works: in the right lane it expands the lane and back, anywhere
        // else it zooms the focused terminal pane.
        const owner = keyboardCommandOwner();
        const lane = ui().drawnLane.mode;
        if ((owner.kind === "view" || owner.kind === "tool") && lane !== "closed") return ui().setLaneExpanded(!ui().laneExpanded);
        return actions.toggleZoom();
      }
      case "pair_view":
        return actions.pairViewKey();
      case "toggle_plan":
        return actions.togglePlanChip();
      case "close_pane":
        if (closeCovering(actions)) return;
        return actions.closePane();
      case "text_larger":
        return actions.textScale("in");
      case "text_smaller":
        return actions.textScale("out");
      case "text_reset":
        return actions.textScale("reset");
      case "focus_next_agent_area":
        return actions.runAgentCommand("focus_next");
      case "focus_previous_agent_area":
        return actions.runAgentCommand("focus_previous");
      case "grow_agent_area":
        return actions.runAgentCommand("grow");
      case "shrink_agent_area":
        return actions.runAgentCommand("shrink");
      case "focus_next_view_area":
        return actions.runViewArea("focus_next");
      case "focus_previous_view_area":
        return actions.runViewArea("focus_previous");
      case "grow_view_area":
        return actions.runViewArea("grow");
      case "shrink_view_area":
        return actions.runViewArea("shrink");
      case "shortcuts":
        return actions.openShortcuts();
      case "settings":
        return actions.openSettings();
      case "move_to_trash":
      case "copy_path":
      case "copy_relative_path":
      case "explorer_cut":
      case "explorer_copy":
      case "explorer_paste":
        // The Explorer's own chords: the tree answers them while it holds the keyboard.
        return;
      case "voice_input":
        // The message box that holds the keyboard answers it (`useVoiceBox`).
        return;
      default: {
        const never: never = id;
        useShellStore.getState().noteDiagnostic(`shortcut without an action: ${String(never)} (${event?.code ?? "menu"})`);
      }
    }
  };

  // The hold hint. `hint` is the pure state; `timer` wakes `advance` at its
  // deadline; `publish` hands the ui store the family the state reveals and
  // nothing else, so a hold that never reveals costs no render.
  let hint: HintState = idleHint();
  let timer: ReturnType<typeof setTimeout> | null = null;
  const publish = () => {
    const { host, registry } = screenShortcuts(useShellStore.getState().rest?.ui_state, system);
    ui().setHint(revealedFamily(hint, registry, host));
  };
  const setHint = (next: HintState) => {
    const changed = next !== hint;
    // A timer may wake before the fractional deadline. Keep one wake pending
    // without publishing until the pure state actually advances.
    if (!changed && (timer !== null || hint.deadline === null)) return;
    hint = next;
    if (timer) {
      clearTimeout(timer);
      timer = null;
    }
    if (hint.deadline !== null) {
      timer = setTimeout(() => {
        timer = null;
        setHint(advanceHint(hint, performance.now()));
      }, Math.max(1, Math.ceil(hint.deadline - performance.now())));
    }
    if (changed) publish();
  };
  // A blur or a layer with no hold in progress changes nothing and publishes nothing.
  const endHold = () => {
    if (hint.deadline !== null || hint.revealed || hint.modifiers !== NO_MODIFIERS) setHint(clearHint());
  };
  const MODIFIER_KEYS = new Set(["Meta", "Alt", "Shift", "Control"]);
  const onVisibility = () => {
    if (document.visibilityState === "hidden") endHold();
  };
  // A layer opening over the page ends the hold (B6): the keycaps name
  // what a chord would select, and a sheet, a menu, a dialog or a cycle
  // is what the keyboard now belongs to.
  const layerOpen = (state: ReturnType<typeof ui>) =>
    state.overlay !== "none" || state.escapeLayers.length > 0 || state.workspaceDialog !== null || state.pendingClose !== null || state.pendingTrash !== null || state.cycle !== null;
  // On another computer's screen the keys are the showing window's set
  // (`screenShortcuts`), heard from the start; a new set redraws the keycaps
  // a hold reveals, since they name its chords.
  // A set the window sent that this page cannot read leaves the screen on its own chords; say why once per change.
  let refusedSet: string | null = null;
  const unsubscribeViewer = subscribeViewer(heardViewer);
  // The preload replays what the window said before this listener existed, so the first value is read here.
  heardViewer();
  function heardViewer(): void {
    const refused = readViewer()?.refused ?? null;
    if (refused !== null && refused !== refusedSet) useShellStore.getState().noteDiagnostic(`the showing window's shortcut set was refused, this screen keeps its own: ${refused}`);
    refusedSet = refused;
    publish();
  }
  const unsubscribeLayers = useUiStore.subscribe((state, previous) => {
    if (layerOpen(state) && !layerOpen(previous)) endHold();
    // Release, Escape and blur settle a native hold themselves. One that
    // ends any other way (its scope shrank to one tab, the daemon went away)
    // moved nothing, so the page that started it takes the keyboard back.
    if (previous.cycle && !state.cycle && nativeCycle) {
      const originalPage = nativeCycle;
      endNativeCycle();
      focusBrowserDisplay(originalPage.workspace, originalPage.id);
    }
  });

  const onKeyDown = (event: KeyboardEvent) => {
    if (MODIFIER_KEYS.has(event.key)) {
      if (!layerOpen(ui())) setHint(holdModifiers(hint, modifiersOf(event), performance.now()));
    } else if (hint.deadline !== null || hint.revealed) {
      // A key during the hold is the chord itself (⌘2, ⌘C): the hint ends
      // now and comes back only with a fresh hold (B6, B8).
      endHold();
    }
    if (composingKey(event)) {
      // An Escape while an input method composes belongs to the input method,
      // which has already answered it; Radix's own Escape listener does not
      // ask, and would close the dialog the operator is typing Hangul in. A
      // terminal's textarea keeps it: xterm decides what a composing key does.
      const terminal = event.target instanceof Element && event.target.closest(".xterm");
      if (event.key === "Escape" && !terminal) event.stopPropagation();
      return;
    }
    // AltGr types a character on Windows and Linux layouts, and Windows
    // reports it as Ctrl+Alt: a Polish Ń is AltGr+Shift+N, which would
    // otherwise read as a Ctrl+Alt+Shift chord.
    if (system === "pc" && event.getModifierState?.("AltGraph")) return;
    // A Shortcuts row that is recording owns the next chord, Escape included:
    // no command runs while the operator is showing the recorder a key.
    if (ui().recordingShortcut) return;
    if (event.key === "Escape") {
      // An Escape the shell answers is consumed here: the pane's textarea is
      // still the focused element under the sheet or a cycle, and xterm
      // would send the same press to the program as an ESC byte. A tooltip
      // open on hover is not a layer and closes through its own dismiss,
      // which never sees a consumed press, so consuming closes it here.
      const consume = () => {
        event.preventDefault();
        event.stopPropagation();
        for (const close of ui().tooltips) close();
      };
      if (ui().cycle) {
        const originalPage = nativeCycle;
        endNativeCycle();
        ui().setCycle(null);
        if (originalPage) focusBrowserDisplay(originalPage.workspace, originalPage.id);
        consume();
        return;
      }
      const innermost = ui().escapeLayers.at(-1);
      if (innermost) {
        innermost();
        consume();
        return;
      }
      if (ui().pendingClose) {
        actions.keepOpen();
        consume();
        return;
      }
      if (ui().overlay !== "none") {
        ui().closeOverlay();
        consume();
        return;
      }
      // With no layer open, Escape leaves a Project's Overview for the
      // Workspace in front, or All projects when there is none
      // (web-project-overview B1). Every dialog, menu and popover is an escape
      // layer, answered above, and a tooltip is closed by `consume`; a text field
      // holding text answers it itself, so the Sessions search clears before a
      // second Escape leaves.
      const field = event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement ? event.target : null;
      if (ui().screen?.kind === "main" && !field?.value) {
        actions.closeOverview();
        consume();
      }
      // On Hide Bot's screen Escape never closes or steps back (operator decision 2026-12-04): with no layer open it is
      // the press of the ■ standing where the keyboard is, or of the one ■ running when the keyboard is in no place
      // (`escapeStopFor`), and nothing at rest. A terminal keeps its Escape, as does a field other than a composer box,
      // which answers its own.
      if (!field || field.closest("[data-desk-composer]")) {
        const at = event.target instanceof Element && event.target !== document.body ? event.target : null;
        const stop = escapeStopFor(ui().escapeStops, at);
        if (stop) {
          stop();
          consume();
        }
      }
      return;
    }
    const { host, registry } = screenShortcuts(useShellStore.getState().rest?.ui_state, system);
    const command = matchHost(event, registry, host);
    if (!command) return;
    // Text fields keep their own selection keys, including Ctrl+Shift+arrows.
    if (isPaneFocusCommand(command.id) && !paneFocusOwner()) return;
    event.preventDefault();
    event.stopPropagation();
    run(command.id, event);
  };

  // Releasing the held modifier commits the cycle (`commitCycle`).
  const onKeyUp = (event: KeyboardEvent) => {
    if (MODIFIER_KEYS.has(event.key)) setHint(holdModifiers(hint, modifiersOf(event), performance.now()));
    if (event.key !== cycleRelease) return;
    const cycle = ui().cycle;
    if (!cycle) return;
    const originalPage = nativeCycle;
    endNativeCycle();
    ui().setCycle(null);
    // A release that moved nothing returns the keyboard to the page that
    // started the hold; a commit hands it to the chosen destination instead.
    if (!commitCycle(cycle, actions) && originalPage) focusBrowserDisplay(originalPage.workspace, originalPage.id);
  };

  // Losing the window mid-cycle (⌥-Tab switching apps) cancels it; nothing
  // is committed for a chord the operator did not finish here.
  const onBlur = () => {
    // The host gives the page back its keyboard when the window returns.
    endNativeCycle();
    if (ui().cycle) ui().setCycle(null);
    endHold();
  };

  // A menu item names a command id; one this registry does not know is a
  // host/shell version mismatch, recorded rather than guessed at.
  const bridge = hostBridge();
  // Another machine's view takes the app menu's commands from its own
  // bridge and builds no menu (PRD device-connect-iroh D-67).
  const menu = bridge ?? remoteCommands();
  const unsubscribeBrowser = browserBridge()?.onEvent((input) => {
    if (input.kind === "cycle-cancel") {
      if (nativeCycle?.cycleId === input.cycleId) onBlur();
      return;
    }
    if (input.kind !== "cycle-input") return;
    const firstStart = !nativeCycle && !ui().cycle && input.type === "keyDown";
    nativeCycle = { cycleId: input.cycleId, workspace: input.workspace, id: input.id };
    const cycle = ui().cycle;
    const scope = focusedCycleScope(useShellStore.getState().rest);
    const frame = drawnViews();
    const viewPage = scope?.kind === "view" && frame !== null && `${frame.workspace.device_id}\u0000${frame.workspace.path}` === input.workspace && focusedSurface(useShellStore.getState().rest, scope)?.id === input.id;
    // A page of the desk of the thread the keyboard is in walks that thread (`threadPage`).
    if (!cycle && !viewPage && !threadPage(useShellStore.getState().rest, input.workspace, input.id)) {
      if (firstStart) focusBrowserDisplay(input.workspace, input.id);
      endNativeCycle();
      return;
    }
    const event = new KeyboardEvent(input.type === "keyDown" ? "keydown" : "keyup", { code: input.code, key: input.key, ctrlKey: input.control, altKey: input.alt, metaKey: input.meta, shiftKey: input.shift });
    if (input.type === "keyDown") onKeyDown(event); else onKeyUp(event);
    if (!ui().cycle) {
      // A rejected or zero/one-item start borrowed the shell's responder,
      // but selected nothing. A completed cycle follows its chosen page instead.
      if (firstStart) focusBrowserDisplay(input.workspace, input.id);
      endNativeCycle();
    }
  });
  const unsubscribeMenu = menu?.onCommand((id) => {
    // Help > Set up Hide, the host's own item outside the registry (PRD first-run-onboarding B45).
    if (id === SETUP_COMMAND) {
      useSetupWalk.getState().open();
      return;
    }
    // Check for Updates…: the host has started the check; its outcome shows in About (PRD auto-update D-20).
    if (id === CHECK_UPDATES_COMMAND) {
      ui().openSettings("about");
      return;
    }
    // Ask with a hotkey's small window asked for Hide: its conversation is kept in Hide Bot's room, on the side
    // the core moved to it, whatever the room showed before.
    if (id === OPEN_HIDE_BOT_COMMAND) {
      actions.openDeskBot(DEFAULT_BOT);
      return;
    }
    // The `?` of the window that shows this page as another machine's screen asks for this machine's diagnostics (issue 3786).
    if (id === COPY_DIAGNOSTICS_COMMAND) {
      void actions.copyDiagnostics();
      return;
    }
    const command = REGISTRY.find((row) => row.id === id);
    if (command) {
      run(command.id, null);
      // The host left a page that holds the keyboard holding it, so the page stays its owner.
      if (!pageKeepsKeyboard(command.id)) noteCommandDelivered();
    } else useShellStore.getState().noteDiagnostic(`menu command the shell does not know: ${id}`);
  });
  // The app menu's accelerators follow the stored macOS set: the host gets
  // it once now and again whenever its contents change, and resolves it with
  // the same rules this listener runs.
  // The store notifies per snapshot; an unchanged set is the same object, so
  // most notifications end at the reference check.
  let seen: Record<string, string> | undefined | null = null;
  let reported: string | null = null;
  const report = () => {
    const stored = storedBindings(useShellStore.getState().rest?.ui_state, "electron");
    if (stored === seen) return;
    seen = stored;
    const text = JSON.stringify(stored ?? {});
    if (text === reported) return;
    reported = text;
    bridge?.reportBindings(stored ?? {});
  };
  // The native menu and status page follow the core's explicit language
  // choice, which only a confirmed snapshot carries; null means the system's.
  let languageReported: string | null | undefined;
  const reportLanguage = () => {
    const rest = useShellStore.getState().rest;
    if (!rest) return;
    const choice = rest.ui_state?.interface_language ?? null;
    if (choice === languageReported) return;
    languageReported = choice;
    bridge?.reportLanguage(choice);
  };
  // The app menu carries Desk's command only while Desk is on (D-76). The
  // host starts with it off, so nothing is reported until a snapshot carries
  // Desk's section: a reload does not take the item away for a moment.
  let deskReported: boolean | null = null;
  const reportDesk = () => {
    const desk = useShellStore.getState().desk;
    if (!desk) return;
    const on = deskOn(desk);
    if (on === deskReported) return;
    deskReported = on;
    bridge?.reportDesk?.(on);
  };
  const unsubscribeBindings = bridge ? useShellStore.subscribe(() => {
    report();
    reportLanguage();
    reportDesk();
  }) : null;
  if (bridge) {
    report();
    reportLanguage();
    reportDesk();
  }

  window.addEventListener("keydown", onKeyDown, true);
  window.addEventListener("keyup", onKeyUp, true);
  window.addEventListener("blur", onBlur);
  document.addEventListener("visibilitychange", onVisibility);
  return () => {
    onBlur();
    endNativeCycle();
    removeKeyboardOwner();
    removeWindowFocus();
    removeDeskRoom();
    removeShownTalk();
    unsubscribeBrowser?.();
    unsubscribeOwner();
    unsubscribeMenu?.();
    unsubscribeBindings?.();
    unsubscribeLayers();
    unsubscribeViewer();
    if (timer) clearTimeout(timer);
    ui().setHint(null);
    window.removeEventListener("keydown", onKeyDown, true);
    window.removeEventListener("keyup", onKeyUp, true);
    window.removeEventListener("blur", onBlur);
    document.removeEventListener("visibilitychange", onVisibility);
  };
}

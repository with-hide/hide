import { InterfaceLanguageBoundary, translate, useInterfaceTranslation } from "./i18n/client";
import { agentCapacityNotice } from "./agentLayout";
import { storeAskNotice, storeAskNoticeChanges } from "./storeAskNotice";
import { useEffect, useMemo, useRef, type ReactNode } from "react";
import { createActions, type Actions } from "./actions";
import { identity, moveBuffer, tabBufferKey, type BufferKey } from "./buffers";
import { BrowserHost } from "./BrowserDisplay";
import { freshError, watchErrorNotices } from "./errorNotice";
import { DraftRecoveryLine, refreshRecoveryDrafts } from "./DraftRecovery";
import { pruneDrafts, settleDraft } from "./editor/draft";
import { ConnectionBadge } from "./badge";
import { configureFileBytes } from "./fileBytes";
import { installKeyboard, observeRecent, reconcileHeldCycle } from "./keyboard";
import { observeThreadRoom, observeThreadVisit } from "./areaCycle";
import { installWindowScreen } from "./windowScreen";
import { noteOperatorPointer, observeInputRequests } from "./keyTarget";
import { OverviewModal, OverviewPage } from "./Overview";
import { AgentCloseNotice, ConfirmClose, ConfirmTrash, ConfirmViewsClose, CycleOverlay, NoticeToasts } from "./Overlays";
import { BotWindows } from "./BotWindows";
import { ConfirmGuestPaneClose, GuestPaneScreen } from "./GuestPaneScreen";
import { ToastStack } from "./components/ui/toast";
import { ConfirmArchive, ConfirmArchiveDelete } from "./ArchiveDialogs";
import { QuickAdd } from "./QuickAdd";
import { Palette } from "./Palette";
import { usePracticeChannel } from "./practice/channel";
import { installProbe, probeEnabled } from "./probe";
import { configurePlaceVisits, expectPlace, expectSurface, focusSignature, observePaletteVisit } from "./recent";
import { FirstRunWizard } from "./FirstRunWizard";
import { WhatsNewHost } from "./components/whats-new";
import { useAgentNotifications } from "./agentNotices";
import { useFetchLook, useGithubLook } from "./githubLook";
import { PairingDialogs } from "./PairingDialogs";
import { PeerUpdateNotice } from "./PeerUpdateNotice";
import { DeviceMoveWatch } from "./settings/DeviceSwitch";
import { SettingsGate } from "./SettingsSheet";
import { StartPanelHost } from "./StartPanel";
import { GroupNameDialog } from "./AgentGroupControls";
import { InlineStartHost } from "./AgentTabStart";
import { FONT_SIZE_BASE, usableAccent, usableFontSize, usableTerminalFontFamily, usableTerminalFontSize } from "./settings";
import { ShortcutSheet } from "./ShortcutSheet";
import { Sidebar } from "./sidebar";
import { RemoteStage } from "./RemoteStage";
import { TitleRow } from "./TitleRow";
import { holdsCommandKey, hostBridge, readEditorAvailability } from "./host";
import { RegionFailed, RenderBoundary, ShellFailed, SidebarFailed, TitleRowFailed } from "./RenderBoundary";
import { focusedRemoteDevice, frontCheckout } from "./snapshot";
import { OPEN_ANSWER_TIMEOUT_MS, openingProgress, startupScreen, waitingForSavedWorkspace } from "./navigation";
import { START_ANSWER_TIMEOUT_MS } from "./startAnswer";
import { useShellStore } from "./store";
import { remoteBridge } from "./remoteView";
import { shownGuestPane, takeComputerWork } from "./computerWork";
import { takeProgramCopy } from "./clipboard";
import { AddProjectDialog } from "./AddProjectDialog";
import { WorkspaceDialogs, WorkspaceNotices } from "./WorkspaceDialogs";
import { applyEditorTheme } from "./editor/theme";
import { applyTerminalFontFamily, applyTerminalFontSize, applyTerminalLineHeight, applyTerminalTheme, attachedPaneIds, feedChunks, liveTerminalIds, resetAllTerminals, retainTerminals, terminalFor, terminalSelectionText, terminalShown } from "./terminals";
import { PALETTE_HIDE_CLASS, primaryValue, readColorTheme, readTheme, resolveTheme } from "./theme";
import { TERMINAL_LINE_HEIGHT_DEFAULT, applyCustomAppearance, useCustomAppearance } from "./customAppearance";
import { TooltipProvider } from "./components/ui/tooltip";
import { useUsageWindowHint } from "./components/usage";
import { useUiStore } from "./ui";
import { WorkspaceScreen } from "./WorkspaceScreen";
import { DeskScreen } from "./DeskScreen";
import { MissionScreen } from "./MissionScreen";
import { AutomationScreen } from "./AutomationScreen";
import { configureAccessCalls } from "./accessCall";
import { configureAutomationCalls } from "./automationCall";
import { configureDeskThreadCalls } from "./deskThreadCall";
import { configureGuestCloseCalls } from "./guestCloseCall";
import { OpeningStatus } from "./OpeningStatus";
import { LinkOpenContext, type LinkOpener } from "./linkOpen";
import { connectShell, type DispatchFn } from "./ws";

const noop: DispatchFn = () => {};

export function App() {
  const dispatchRef = useRef<DispatchFn>(noop);
  const socketOpenRef = useRef<() => boolean>(() => false);
  const actions: Actions = useMemo(() => createActions((event) => dispatchRef.current(event)), []);
  // Every link a text draws opens through the one link rule (`linkWhere`).
  const linkOpener = useMemo<LinkOpener>(() => ({ open: (url, modifier) => actions.openClickedLink(url, modifier), modifier: holdsCommandKey }), [actions]);
  useUsageWindowHint(actions);
  useAgentNotifications(actions);
  useGithubLook(actions);
  useFetchLook(actions);
  usePracticeChannel(actions);
  // Another computer's view takes the work its own window's operator asked of it (PRD device-connect-iroh D-73, D-78).
  useEffect(() => {
    const bridge = remoteBridge();
    if (!bridge) return;
    return takeComputerWork(bridge, {
      actions,
      rest: () => useShellStore.getState().rest,
      subscribe: (listener) => useShellStore.subscribe(listener),
      connected: () => useShellStore.getState().connection === "live",
      open: () => socketOpenRef.current(),
      note: (message) => useShellStore.getState().noteDiagnostic(message),
    });
  }, [actions]);
  // Another computer's view tells the window that shows it which pane of another machine's work it shows (D-55),
  // and a window hears it from each screen it shows, so its own work shown there counts as looked at.
  useEffect(() => {
    const bridge = remoteBridge();
    const showing = bridge?.showing;
    if (showing) {
      let told: string | null = null;
      const tell = () => {
        const shown = shownGuestPane(useShellStore.getState().rest, useUiStore.getState().screen);
        const key = JSON.stringify(shown);
        if (key === told) return;
        told = key;
        showing(shown);
      };
      tell();
      const unsubscribeRest = useShellStore.subscribe((state, previous) => state.rest !== previous.rest && tell());
      const unsubscribeScreen = useUiStore.subscribe((state, previous) => state.screen !== previous.screen && tell());
      return () => {
        unsubscribeRest();
        unsubscribeScreen();
      };
    }
    return hostBridge()?.remoteScreens?.onShowing?.(({ device, shown }) => actions.noteRemoteShowing(device, shown));
  }, [actions]);
  // Open in VS Code is offered only where the desktop app found it (D-14).
  useEffect(() => readEditorAvailability(), []);

  useEffect(() => {
    const session = connectShell({
      onChunks: (chunks, full) => {
        if (full) resetAllTerminals();
        feedChunks(chunks);
      },
      onCopy: (copy) => void takeProgramCopy(copy, { inFront: document.hasFocus(), shows: terminalShown }, actions.copyText, (message) => useShellStore.getState().noteDiagnostic(message)),
      onThreadCalled: (thread, bot) => actions.openDeskThread(thread, bot ?? undefined),
    });
    dispatchRef.current = session.dispatch;
    socketOpenRef.current = session.open;
    configureFileBytes(session.dispatch);
    configureAutomationCalls(session.dispatch);
    configureDeskThreadCalls(session.dispatch);
    configureAccessCalls(session.dispatch);
    configureGuestCloseCalls(session.dispatch);
    configurePlaceVisits(actions.placeVisit);
    const keyboard = installKeyboard(actions);
    // Which machine's screen this window shows, told to each new connection;
    // an action that changes it tells it after its own events.
    const windowScreen = installWindowScreen(() => actions.noteWindowScreen(), () => actions.followWindowScreen());
    if (probeEnabled()) {
      installProbe(
        () => terminalFor(useShellStore.getState().focusedPaneId),
        () => useShellStore.getState().focusedPaneId,
        session.drop,
        attachedPaneIds,
        liveTerminalIds,
        (paneId) => terminalFor(paneId),
        terminalSelectionText,
      );
    }
    // Recent Panels and Recent Projects follow what the operator uses: the
    // core's focus, whichever side moved it, and where the keyboard is, since
    // moving between a checkout's terminal and its View area changes no core
    // state. The operator's next press or click ends a commit's wait.
    // Focus that lands outside both areas (the sidebar, a palette) is not a
    // move between surfaces.
    // In a Hide Bot thread's left, the keyboard going into one of its items (the session there, a tab of its desk) is
    // that item's visit in the thread's order; its list and file tree are where one is picked, never one.
    const observeFocus = (event: FocusEvent) => {
      if (event.target instanceof Element && event.target.closest("[data-agent-area], [data-view-area]")) observeRecent(useShellStore.getState().rest, true);
      if (event.target instanceof Element && !event.target.closest("[data-desk-tool-column]")) observeThreadVisit(useShellStore.getState().rest);
    };
    // A chord the shell answered (the next cycle) and a bare modifier are
    // not the operator acting on the surface a commit is bringing forward.
    const endCommit = (event: Event) => {
      if (event.defaultPrevented) return;
      if (event instanceof KeyboardEvent && ["Control", "Alt", "Shift", "Meta"].includes(event.key)) return;
      expectSurface(null);
      expectPlace(null);
    };
    window.addEventListener("focusin", observeFocus);
    window.addEventListener("pointerdown", endCommit, true);
    // Pointing anywhere is the operator choosing where they are, so keys stop
    // following a pending new tab or split (`keyTarget.ts`).
    window.addEventListener("pointerdown", noteOperatorPointer, true);
    window.addEventListener("keydown", endCommit, true);
    // All projects and an Overview are visits of their own, and leaving one
    // for the Workspace makes the surface there the one in use; a mission's
    // or an automation's detail is a place of its own, and an automation the
    // core has just made becomes one when it arrives. None of it changes core
    // state, so the page's screen and where it stands are watched here.
    const unsubscribeScreen = useUiStore.subscribe((state, previous) => {
      const moved = state.screen !== previous.screen
        // Each bot's room is a place of its own; a move to another one while Desk is in front is a visit.
        || (state.screen?.kind === "desk" && state.deskRoom.bot !== previous.deskRoom.bot)
        || state.missions.selected !== previous.missions.selected
        || state.automations.selected !== previous.automations.selected
        || state.automations.form !== previous.automations.form
        || state.automations.arriving !== previous.automations.arriving;
      if (moved) observeRecent(useShellStore.getState().rest, true);
      if (state.deskRoom !== previous.deskRoom) observeThreadRoom(useShellStore.getState().rest, state.deskRoom, previous.deskRoom);
      // A held thread cycle ends with its thread at the right, and a session it holds leaves with its line.
      if (state.cycle?.kind === "thread" && (state.deskRoom !== previous.deskRoom || state.screen !== previous.screen)) state.setCycle(reconcileHeldCycle(state.cycle, useShellStore.getState().rest));
      if (state.screen !== previous.screen || state.deskRoom.thread !== previous.deskRoom.thread || state.deskRoom.left?.session?.pane !== previous.deskRoom.left?.session?.pane) {
        observePaletteVisit(useShellStore.getState().rest, state.screen, state.deskRoom);
      }
    });
    // A failure the operator can act on is a notice rather than only a diagnostic (design 13); it is raised
    // before the rest of this subscriber runs, as it always was.
    const unsubscribeNotices = watchErrorNotices();
    const unsubscribe = useShellStore.subscribe((state, previous) => {
      if (state.rest === previous.rest) return;
      // A terminal lives as long as the core streams its pane; released or
      // vanished panes lose theirs here, never on a tab switch (D-05).
      if (state.rest?.terminal?.panes !== previous.rest?.terminal?.panes) {
        retainTerminals();
      }
      if (state.rest?.terminal?.input_requests !== previous.rest?.terminal?.input_requests) observeInputRequests(state.rest?.terminal?.input_requests);
      const fresh = freshError(state, previous);
      const waiting = state.rest?.workspace_view?.agent_layout?.waiting ?? 0;
      const previouslyWaiting = previous.rest?.workspace_view?.agent_layout?.waiting ?? 0;
      if (waiting !== previouslyWaiting || state.rest?.workspace_view?.path !== previous.rest?.workspace_view?.path) {
        if (waiting > 0) useUiStore.getState().showNotice({ level: "important", key: "agent_capacity", text: agentCapacityNotice(waiting), refreshable: false });
        else if (previouslyWaiting > 0) useUiStore.getState().dismissNotices((notice) => notice.key === "agent_capacity");
      }
      // An agent's skill or MCP ask waits on the operator, so it stands in the corner until it is answered.
      if (state.rest?.status?.store_asks !== previous.rest?.status?.store_asks) {
        const { raise, gone } = storeAskNoticeChanges(state.rest?.status?.store_asks, previous.rest?.status?.store_asks);
        for (const ask of raise) useUiStore.getState().showNotice(storeAskNotice(ask, translate));
        if (gone.length > 0) useUiStore.getState().dismissNotices((notice) => notice.storeAsk !== undefined && gone.includes(notice.storeAsk));
      }
      // A refused commit brings nothing forward, so the next surface in use is a visit again.
      if (fresh) {
        expectSurface(null);
        expectPlace(null);
      }
      // A tab that leaves the desk of the thread a held cycle walks leaves its candidates too.
      const held = useUiStore.getState().cycle;
      if (held?.kind === "thread" && state.rest?.desk_view !== previous.rest?.desk_view) useUiStore.getState().setCycle(reconcileHeldCycle(held, state.rest));
      if (state.rest?.navigator === previous.rest?.navigator && state.rest?.workspace_view === previous.rest?.workspace_view && state.rest?.focused === previous.rest?.focused) return;
      const moved = focusSignature(state.rest) !== focusSignature(previous.rest);
      if (moved) {
        const { screen, deskRoom } = useUiStore.getState();
        observePaletteVisit(state.rest, screen, deskRoom);
      }
      observeRecent(state.rest, moved);
      const cycle = useUiStore.getState().cycle;
      if (cycle) useUiStore.getState().setCycle(reconcileHeldCycle(cycle, state.rest));
    });
    // A mission or an automation that leaves while the cycle is held leaves its frozen candidates too; the
    // automations arrive beside the snapshot, so the subscriber above, keyed on `rest`, cannot see them go.
    const unsubscribeHeldPlaces = useShellStore.subscribe((state, previous) => {
      if (state.rest?.missions === previous.rest?.missions && state.automations === previous.automations) return;
      const cycle = useUiStore.getState().cycle;
      if (cycle?.kind === "places") useUiStore.getState().setCycle(reconcileHeldCycle(cycle, state.rest));
    });
    return () => {
      window.removeEventListener("focusin", observeFocus);
      window.removeEventListener("pointerdown", endCommit, true);
      window.removeEventListener("pointerdown", noteOperatorPointer, true);
      window.removeEventListener("keydown", endCommit, true);
      unsubscribeScreen();
      unsubscribeNotices();
      unsubscribe();
      unsubscribeHeldPlaces();
      keyboard();
      windowScreen();
      configurePlaceVisits(() => {});
      socketOpenRef.current = () => false;
      session.close();
    };
  }, [actions]);

  // Appearance is the core's: the stored accent drives the primary token and
  // the stored interface size scales the interface text tokens, so a reload
  // restores both from the snapshot (B4). A value outside what the sheet
  // offers leaves the token default rather than drawing a guess.
  const accentHex = useShellStore((s) => usableAccent(s.rest?.ui_state?.accent_hex));
  const fontSize = useShellStore((s) => usableFontSize(s.rest?.ui_state?.font_size));
  useEffect(() => {
    const root = document.documentElement.style;
    const primary = primaryValue(accentHex);
    if (primary) root.setProperty("--primary", primary);
    else root.removeProperty("--primary");
    if (fontSize) root.setProperty("--interface-scale", String(fontSize / FONT_SIZE_BASE));
    else root.removeProperty("--interface-scale");
  }, [accentHex, fontSize]);
  const terminalFontSize = useShellStore((s) => usableTerminalFontSize(s.rest?.ui_state?.terminal_font_size));
  useEffect(() => applyTerminalFontSize(terminalFontSize), [terminalFontSize]);
  const terminalFontFamily = useShellStore((s) => usableTerminalFontFamily(s.rest?.ui_state?.terminal_font_family));
  useEffect(() => applyTerminalFontFamily(terminalFontFamily), [terminalFontFamily]);

  // The theme is the core's too (D-14, D-15): System follows the OS
  // appearance while it changes, and the terminals are re-colored in place.
  // The color theme rides on the same root as one more class
  // (hide-color-theme D-10), so a change of either re-colors once.
  const storedTheme = useShellStore((s) => s.rest?.ui_state?.theme);
  const storedColorTheme = useShellStore((s) => s.rest?.ui_state?.color_theme);
  const customAppearance = useCustomAppearance();
  const terminalLineHeight = customAppearance.terminal.lineHeight ?? TERMINAL_LINE_HEIGHT_DEFAULT;
  useEffect(() => applyTerminalLineHeight(terminalLineHeight), [terminalLineHeight]);
  useEffect(() => {
    const { choice, unknown } = readTheme(storedTheme);
    if (unknown) useShellStore.getState().noteDiagnostic("ui_state.theme is not one this page knows; Dark is shown");
    const palette = readColorTheme(storedColorTheme);
    if (palette.unknown) useShellStore.getState().noteDiagnostic("ui_state.color_theme is not one this page knows; Hide is shown");
    const query = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const theme = resolveTheme(choice, query.matches);
      const root = document.documentElement.classList;
      root.toggle("dark", theme === "dark");
      root.toggle("light", theme === "light");
      root.toggle(PALETTE_HIDE_CLASS, palette.choice === "hide");
      applyCustomAppearance(customAppearance);
      applyTerminalTheme();
      applyEditorTheme();
    };
    apply();
    if (choice !== "system") return;
    query.addEventListener("change", apply);
    return () => query.removeEventListener("change", apply);
  }, [storedTheme, storedColorTheme, customAppearance]);

  // A reconnect cancels an in-flight drag or cycle; the registration text
  // stays because its component is not remounted (PRD S2 B14).
  const connection = useShellStore((s) => s.connection);
  useEffect(() => {
    if (connection !== "live") useUiStore.getState().setCycle(null);
  }, [connection]);

  // A save mark belongs to a tab that is still unsaved: once the core reports
  // the tab clean, the mark comes off whichever tab is showing (D-10).
  const editorTabs = useShellStore((s) => s.editor?.tabs);
  const identities = useRef(new Map<string, BufferKey>());
  const host = useShellStore((s) => s.daemon?.host_id ?? null);
  useEffect(() => {
    if (!editorTabs) return;
    const rest = useShellStore.getState().rest;
    const open = new Set<string>();
    for (const tab of editorTabs) {
      if (tab.kind !== "file") continue;
      open.add(tab.id);
      const key = tabBufferKey(host, rest, tab);
      if (!key) continue;
      const before = identities.current.get(tab.id);
      identities.current.set(tab.id, key);
      // A rename, a move, or a device checkout confirmed at its repository
      // root retargets the stored draft to the new identity, showing tab or
      // background tab alike (D-14).
      if (before && identity(before) !== identity(key)) {
        void moveBuffer(before, key).then((outcome) => {
          if (outcome === "failed" && tab.dirty) useShellStore.getState().noteBufferWarning(tab.id, true);
        });
      }
    }
    for (const tabId of [...identities.current.keys()]) {
      if (!open.has(tabId)) identities.current.delete(tabId);
    }
    // A tab id names a path, so a buffer for a tab that is gone would be
    // applied to whatever opens at that path next (B5, D-14).
    pruneDrafts(open);
    for (const tab of editorTabs) if (!tab.dirty) settleDraft(tab.id);
    const state = useShellStore.getState();
    if (state.savingTabs.size === 0) return;
    const dirty = new Set(editorTabs.filter((tab) => tab.dirty).map((tab) => tab.id));
    for (const tabId of state.savingTabs) if (!dirty.has(tabId)) state.noteSaving(tabId, false);
  }, [editorTabs, host]);

  // Drafts no open tab stands for are recovery items: a daemon restart that
  // lost its tabs, another device's or host's documents, or drafts from
  // before drafts named their device. None is discarded on its own (B10-B12).
  const openDocuments = useShellStore((s) => (s.editor?.tabs ?? []).filter((tab) => tab.kind === "file").map((tab) => tab.id).join("\n"));
  useEffect(() => {
    if (connection !== "live") return;
    void refreshRecoveryDrafts();
  }, [connection, openDocuments, host]);

  // Each part fails on its own and this component, which owns the socket,
  // stays mounted (`RenderBoundary`). A notice, an overlay or the browser
  // displays' bridge that cannot draw is left out on its own, since nothing
  // in its place would be something to act on. The connection badge runs the
  // window's width under the top row, because while it shows the whole window
  // waits on the core; every other notice stands in the window's corner,
  // newest nearest the corner.
  const remoteScreen = useUiStore((s) => s.remoteScreen);
  const noticeFloor = useUiStore((s) => s.noticeFloor);
  const notices: [string, ReactNode][] = [
    ["agent_close_notice", <AgentCloseNotice actions={actions} />],
    ["draft_recovery", <DraftRecoveryLine actions={actions} />],
    ["workspace_notices", <WorkspaceNotices actions={actions} />],
    ["notice", <NoticeToasts actions={actions} />],
    ["peer_update", <PeerUpdateNotice actions={actions} />],
  ];
  const overlays: [string, ReactNode][] = [
    ["overview", <OverviewModal actions={actions} />],
    ["cycle", <CycleOverlay />],
    ["confirm_close", <ConfirmClose actions={actions} />],
    ["confirm_views_close", <ConfirmViewsClose actions={actions} />],
    ["confirm_guest_close", <ConfirmGuestPaneClose actions={actions} />],
    ["confirm_trash", <ConfirmTrash actions={actions} />],
    ["bot_windows", <BotWindows actions={actions} />],
    ["confirm_archive", <ConfirmArchive actions={actions} />],
    ["confirm_archive_delete", <ConfirmArchiveDelete actions={actions} />],
    ["palette", <Palette actions={actions} />],
    ["quick_add", <QuickAdd actions={actions} />],
    ["start_panel", <StartPanelHost actions={actions} />],
    ["group_name", <GroupNameDialog actions={actions} />],
    ["inline_starts", <InlineStartHost />],
    ["shortcuts", <ShortcutSheetGate actions={actions} />],
    ["settings", <SettingsGate actions={actions} />],
    ["pairing", <PairingDialogs actions={actions} />],
    ["device_move_watch", <DeviceMoveWatch />],
    ["first_run", <FirstRunWizard actions={actions} />],
    ["whats_new", <WhatsNewHost actions={actions} />],
    ["workspace_dialogs", <WorkspaceDialogs actions={actions} />],
    ["add_project", <AddProjectDialog actions={actions} />],
    ["browser", <BrowserHost actions={actions} />],
  ];
  const leftOut = ([region, node]: [string, ReactNode]) => (
    <RenderBoundary key={region} region={region} fallback={null}>
      {node}
    </RenderBoundary>
  );
  return (
    <LinkOpenContext.Provider value={linkOpener}>
      <TooltipProvider>
        <InterfaceLanguageBoundary />
        <RenderBoundary region="shell" fallback={<ShellFailed />}>
          <div className="relative flex h-full flex-col bg-background text-foreground">
            <RenderBoundary region="title" fallback={<TitleRowFailed />}>
              <TitleRow actions={actions} />
            </RenderBoundary>
            {leftOut(["connection", <ConnectionBadge actions={actions} />])}
            <div className="flex min-h-0 flex-1">
              {/* A paired machine's own screen takes the sidebar's and the center's place, beside the rail (PRD device-connect-iroh B17). */}
              {remoteScreen !== null ? (
                <RenderBoundary region="remote_screen" fallback={<RegionFailed />}>
                  <RemoteStage actions={actions} />
                </RenderBoundary>
              ) : (
                <>
                  <RenderBoundary region="sidebar" fallback={<SidebarFailed />}>
                    <Sidebar actions={actions} />
                  </RenderBoundary>
                  <main className="flex min-h-0 min-w-0 flex-1 flex-col">
                    <RenderBoundary region="screen" fallback={<RegionFailed />}>
                      <CenterScreen actions={actions} />
                    </RenderBoundary>
                  </main>
                </>
              )}
            </div>
            <ToastStack floor={noticeFloor}>{notices.map(leftOut)}</ToastStack>
            {overlays.map(leftOut)}
          </div>
        </RenderBoundary>
      </TooltipProvider>
    </LinkOpenContext.Provider>
  );
}

function ShortcutSheetGate({ actions }: { actions: Actions }) {
  const open = useUiStore((s) => s.overlay === "shortcuts");
  return open ? <ShortcutSheet actions={actions} /> : null;
}

/**
 * All projects, a Project's Overview, or the front Workspace (PRD S6 D-02, D-11). The
 * page starts on the Workspace the core kept in front when it is the one used
 * last and still in the catalog, and on All projects on a first run or when it is
 * gone; while the device in front is still being reached the choice waits,
 * so a Workspace that is about to appear does not first flash All projects. A
 * Workspace that goes away while it is shown gives way to All projects.
 */
function CenterScreen({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const screen = useUiStore((s) => s.screen);
  const front = useShellStore((s) => frontCheckout(s.rest)?.id ?? null);
  const hasView = useShellStore((s) => Boolean(s.rest?.workspace_view));
  const first = useShellStore((s) => startupScreen(s.rest, front !== null));
  const restoring = useShellStore((s) => waitingForSavedWorkspace(s.rest) && s.rest?.status?.engine?.state === "connected");
  const loaded = useShellStore((s) => s.rest !== null);
  const remoteFront = useShellStore((s) => focusedRemoteDevice(s.rest) !== null);
  const opening = useUiStore((s) => s.opening);
  const progress = useShellStore((s) => (opening && !opening.failure ? openingProgress(s.rest, opening) : null));
  // An open from All projects, an Overview or the Agents list shows its Workspace
  // once the core has moved there; a refusal or no answer stays put and says
  // why on All projects or the Overview. On a Workspace the core's error notice
  // already says it, so nothing is kept for later (B2, B21).
  useEffect(() => {
    if (!opening || opening.failure || progress === null) return;
    const store = useUiStore.getState();
    if (progress === "cancelled") {
      store.setOpening(null);
      return;
    }
    if (progress === "landed") {
      // A Workspace already in front keeps an Overview the operator opened
      // over it while the core was still answering: the layer is theirs, not
      // the open's. From All projects or an Overview screen the Workspace
      // comes forward in its place.
      if (store.screen?.kind === "workspace") store.setOpening(null);
      else store.setScreen({ kind: "workspace" });
      return;
    }
    store.setOpening(store.screen?.kind === "workspace" ? null : { ...opening, failure: progress });
  }, [opening, progress]);
  useEffect(() => {
    if (!opening || opening.failure) return undefined;
    const timer = window.setTimeout(() => {
      const store = useUiStore.getState();
      if (store.opening !== opening) return;
      // The start panel owns a missing answer. Presentation may also have
      // been superseded by a core visit, which needs no second notice.
      if ("startRequestId" in opening.target) return store.setOpening(null);
      const failure = translate("shell.openTimeout");
      if (store.screen?.kind !== "workspace") return store.setOpening({ ...opening, failure });
      store.setOpening(null);
      store.showNotice({ level: "info", text: translate("shell.notOpened", { reason: failure }), refreshable: false });
    }, "startRequestId" in opening.target ? START_ANSWER_TIMEOUT_MS : OPEN_ANSWER_TIMEOUT_MS);
    return () => window.clearTimeout(timer);
  }, [opening]);
  useEffect(() => {
    if (screen !== null || !loaded) return undefined;
    if (first) {
      useUiStore.getState().setScreen({ kind: first });
      return undefined;
    }
    // A connected engine's saved choice is still being restored, rather than
    // an unanswered connection. Its catalog/View decides when it settles.
    if (restoring) return undefined;
    // An engine or a device that never answers must not hold the page on a
    // blank screen; a device gets longer, since it is reached over SSH.
    const timer = window.setTimeout(() => {
      if (useUiStore.getState().screen === null) useUiStore.getState().setScreen({ kind: "main" });
    }, remoteFront ? 15_000 : 3000);
    return () => window.clearTimeout(timer);
  }, [screen, loaded, first, remoteFront, restoring]);
  if (screen === null) {
    return (
      <div className="flex flex-1 items-center justify-center text-caption text-muted-foreground" data-center-screen="starting">
        {t("shell.openingLastWorkspace")}
      </div>
    );
  }
  if (screen.kind === "workspace" && front && hasView) return <WorkspaceScreen actions={actions} />;
  if (screen.kind === "guest") return <GuestPaneScreen paneId={screen.paneId} actions={actions} />;
  // An open pressed on any other screen says here that it is on its way, or
  // why it did not come (B2, B21; issue 2505).
  return (
    <>
      <OpeningStatus actions={actions} />
      {screen.kind === "desk" ? <DeskScreen actions={actions} /> : screen.kind === "missions" ? <MissionScreen actions={actions} /> : screen.kind === "automations" ? <AutomationScreen actions={actions} /> : <OverviewPage actions={actions} />}
    </>
  );
}

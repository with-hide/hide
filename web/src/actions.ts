import { checkoutAtRoot } from "./snapshot";
import { callDeskThreads } from "./deskThreadCall";
import { projectCheckout, projectPlace } from "./projects";
import type { PhoneAsk } from "./mobile/protocol";
import { deviceConnected, readsHere } from "./devices";
import { samePull } from "./codeHost";
import { useGroupFeedback } from "./groupTabs";
import { areaFrame } from "./areaFrames";
import { AGENT_WORDS, agentAreaStepUnavailable, agentMenu, type AgentAreaStep, type AgentCommand } from "./agentLayout";
import { findArea as findAgentArea, activeDisplay as activeAgentDisplay, adjacentInOrder as adjacentAgentArea, locateDisplay as locateAgentTab, neighbourArea as neighbourAgentArea, resizeTarget as resizeAgentTarget, type Edge as AgentEdge } from "./areaLayout";
// Every shell command in one place, so a shortcut, a button and a menu run
// the same code against the same snapshot. Each action is one core event
// (dispatch is fire-and-forget; a sequence would arrive as several frames).

import type { AgentLogoMode, AgentLogoModeSetPayload, DesktopActivityPayload, HumanTurnDonePayload, PaneTurnRowMode, PaneTurnRowModeSetPayload, ColorThemeSetPayload, HtmlForm, LinkOpenSetPayload, ViewShowAsPayload, FocusCheckoutPayload, InterfaceLanguageSetPayload, UiStateUsageHints, UsagePinSetPayload, UsageHiddenSetPayload } from "./generated/hided-ws";
import type { MessageKey } from "./i18n/catalogs";
import type { AddProjectOpener } from "./addProject";
import { translate } from "./i18n/client";
import type { InterfaceLanguage } from "./i18n/locale";
import type { ThemeChoice } from "./theme";
import { hostBridge, type HostKind } from "./host";
import { computerTiles, pairedComputer, screenState } from "./computers";
import { followShow, ownWorkThere } from "./computerWork";
import { keyboardSession, paneInShownTab, sessionItemOf } from "./sessionCard";
import {
  closeWithSaveOutcome,
  deleteBuffer,
  documentCloseCarries,
  flushBuffer,
  settledBuffer,
  storedDraftOnClose,
  tabBufferKey,
  type BufferKey,
  type CloseWatch,
  type CloseWatchFrame,
} from "./buffers";
import { projectAt, startCatalog } from "./agentProfiles";
import { createCatalogObserver, launchToSend, selectKind, type AgentKind, type Launch, type ProviderKind } from "./agentPicker";
import { closeScope, closeDecision, statusUnknownNotice, subtreeOf } from "./close";
import { diagnosticsInputOf, diagnosticsText, draftExported, unstoredDeviceDrafts, type SettingsTab } from "./settings";
import { latestDraft, noteClosing, noteSent } from "./editor/draft";
import { RELATION_ANSWER_TIMEOUT_MS } from "./lineage";
import { failRelation, RELATION_NOTICE } from "./relationAnswer";
import { directDevice, frontDeviceId, localDeviceId, missionHome, railShown } from "./devices";
import { machineName, windowDeviceId } from "./screenMachine";
import { allAgents, boardProjects } from "./navigation";
import { cardOfItem, overviewDeviceOf } from "./overviewTasks";
import { missionOfPane, takeOverPrompt, takeOverProvider } from "./missions";
import { planOfPane } from "./plans";
import { backlogIntent } from "./overviewBacklog";
import { MISSED_FOLD, sessionOfAgent, workKey } from "./sessionWork";
import { expectSurface, recentPanes, type Surface } from "./recent";
import { callGuestClose, guestCloseFailure } from "./guestCloseCall";
import { afterGuestClose, guestPanes } from "./guestWork";
import { useStartPanel, useInlineStarts, type StartPreset } from "./startDraft";
import { contextAgents, remoteConnected, remoteContext, remoteControl, remoteRequestId, remoteTargetOfPane, remoteView, withDeviceForward, type RemoteAction, type RemoteView } from "./remote";
import { armKeyTarget } from "./keyTarget";
import {
  catalogWorkspaces,
  deviceOfCheckout,
  editorFor,
  editorTabFor,
  explorerContext,
  focusedCheckout,
  frontCheckout,
  checkoutOfPane,
  nextSidebarLens,
  sameDetailItem,
  sidebarLensOf,
  visibleTab,
  type AgentRow,
  type BotConversation,
  type ChangeRequestRef,
  type Checkout,
  type DeskAgentId,
  type DeskBotFilter,
  type DeskThreadsOpened,
  type DeskLocation,
  type EditorDocumentSnapshot,
  type EditorTabSnapshot,
  type ForkPlacement,
  type GraphProjectKey,
  type GraphScope,
  type GraphSessionKey,
  type IssueSettings,
  type KitComponentId,
  type MemoryAction,
  type OverviewGraphFocus,
  type ScreenIntro,
  type Tab,
  type Workspace,
  type LinkTarget,
  type PrMergeMethod,
  type LookAt,
  type RecentPlace,
  type SuggestionApplyMode,
  type SuggestionQuantity,
} from "./snapshot";
import { focusBrowserDisplay } from "./browserViews";
import { requestLine } from "./editor/lineRequest";
import { paneContext, terminalPathOwner, type FoundPath } from "./terminalLinkProvider";
import { clickAsksSystem, isMailAddress, linkWhere, type LinkPlace, type LinkPressed, type LinkWhere } from "./linkOpen";
import { externalBridge, externalLineKey, notePendingGrant, useExternalStore } from "./externalFiles";
import type { AiItemRef } from "./hideAi";
import { automationOpening, homeOpening } from "./hideAiOrigin";
import { agentsByPane, allAgents as allPaneAgents } from "./paneAgents";
import { archiveWorking } from "./archive";
import { beginOpening } from "./opening";
import { deskOn, laneCards } from "./desk";
import { rowBot } from "./deskBots";
import { threadRow } from "./deskThreads";
import { botBox, boxOf, conversationBot, EMPTY_BOX, givenBack, stoppedBox, threadBox, withStopped, type ThreadStart } from "./deskBoxes";
import { moveTray } from "./deskComposer";
import { conversationRow } from "./talkLines";
import { deskThread, deskThreadNow } from "./deskFront";
import { DEFAULT_BOT, clearFromList, forgetFromList, showViews, toggleLeft, closeThread, closeSettings, closePage, closeAutomation, leaveThreadsList, leftSession, hideDesk, openConversation, openSession as openDeskSession, openStart, openThread as openDeskThread, openOutside, showPanel, showStart, enterBox, type TalkSide, showDesk, toggleExpanded as toggleDeskExpanded, toggleWide, toggleExplorer as toggleDeskExplorer, toggleTerminal as toggleDeskTerminal, toggleProjectFiles, closeTree as closeDeskTree, filesProject, filesShown, toggleFilesProject, pressPlace, showPicture, takeRight, type PressPlace, openSettings as openDeskSettings, openPage, pressTab, toTop, type GlancePage, type PanelTab, type ThreadsListPlace, openAutomationSide, editAutomationOver, deskFindPlace, sameDeskFind, type BotSettingsOpen, type DeskFind } from "./deskRoom";
import { focusedPlace } from "./escapeStops";
import { deskOpenSend, deskTabCount, deskViewAt, deskViewOf, deskWorkspaceOf, DESK_SCREEN, isDeskWorkspace, type DeskOpen, type DeskOpenOptions } from "./deskDesk";
import { useShellStore } from "./store";
import { stripToClose } from "./stripClose";
import { ALL_CARDS } from "./boardModel";
import { sidebarProjectOf } from "./frontTasks";
import { AUTOMATION_ENTRY, BOARD_ENTRY, MISSION_ENTRY, coveringLayer, useUiStore, type MainView, type OverviewPlace, type ExplorerTarget, type PendingClose, type PendingViewsClose } from "./ui";
import { submitPaneAnswers, submitTakeBack } from "./attachments";
import { type AnswersOwner, dropReturned, refuseAnswers, sendAnswers, visitAnswersTerminal, type WaitingAnswers } from "./paneAnswers";
import { visitSessionTerminal } from "./sessionDrafts";
import { comeToBot, type DeskRoomSide } from "./deskSides";
import type { ShownTalk } from "./windowThread";
import { sameWindowScreen, windowScreen, type WindowScreenReport } from "./windowScreen";
import { browserClipboard, type Clipboard, type ClipboardContent } from "./clipboard";
import { isRemoteView, remoteBridge, remoteClipboard, type OwnLine, type RemoteWork, type ShownGuestPane } from "./remoteView";
import { isLocalNetworkHost } from "./loopbackHost";
import type { PairingVerb } from "./pairing";
import type { DispatchFn } from "./ws";
import { closeShortcutPolicy, drawnViews, keyboardCommandOwner, keyboardInputRevision, keyboardOwner, newTabPolicy } from "./viewFocus";
import { focusTerminal, terminalShownBeside } from "./terminals";
import { zoomViewer } from "./viewers/viewerZoom";
import { submitDrop, type CapturedDrop } from "./explorerDrop";
import {
  activeDisplay,
  adjacentInOrder,
  areasOf,
  displaysOfDocument,
  findArea,
  isFixedDisplay,
  locateDisplay,
  menuEdge,
  neighbourArea,
  resizeTarget,
  viewAreaStepUnavailable,
  viewLayoutPayload,
  workspaceKey,
  type Edge,
  type ViewAreaStep,
  type ViewFrame,
  type ViewMenuId,
  type ViewWorkspace,
} from "./viewLayout";
import { frontCard, workspaceViewOf, type LaneView, type Tool } from "./workspace";
import { drawnPair, pairBesideDesk, pairModeOn } from "./pairView";
import { startRequestId } from "./startAnswer";
import type { ListColumnChange } from "./listColumn";

/** One operator action on the map, sent as one `overview_graph_change` event (D-10). */
export type OverviewGraphChange =
  /** A field left out keeps its value. */
  | { kind: "focus"; focus?: OverviewGraphFocus; include_resting?: boolean }
  | { kind: "project_hidden"; project: GraphProjectKey; hidden: boolean }
  | { kind: "project_folded"; project: GraphProjectKey; folded: boolean }
  | { kind: "fold_all"; projects: GraphProjectKey[] }
  | { kind: "unfold_all"; projects: GraphProjectKey[]; teams: GraphSessionKey[] }
  | { kind: "team_folded"; session: GraphSessionKey; folded: boolean }
  | { kind: "place"; scope: GraphScope; projects: { key: GraphProjectKey; x: number; y: number }[]; sessions: { key: GraphSessionKey; x: number; y: number }[] }
  | { kind: "reset_places"; scope: GraphScope };

/** The `device_id` an event carries: none for the core's own node, which the core takes as the default. */
function deviceField(device: string, node: string): { device_id?: string } {
  return device === node || device === "" ? {} : { device_id: device };
}

/** The model and effort a start event carries: a field left out is the agent CLI's own default. */
function launchFields(launch: Launch | null): { model?: string; effort?: string } {
  return { ...(launch?.model ? { model: launch.model } : {}), ...(launch?.effort ? { effort: launch.effort } : {}) };
}

/** What the operator does to one row (`suggestion_action`). */
export type SuggestionAction = "apply" | "dismiss" | "restore" | "retry" | "revert" | "merge" | "merge_push" | "open_pr" | "discard" | "rebase" | "sync_base";

/** Where ⚙'s 읽을 곳 reads (D-52): the session records' four signals or GitHub's two; one switch turns its group. */
export type SuggestionSignalGroup = "session" | "github";

/** One ⚙ change (`suggestion_settings`); the fields left out stay as they are. */
export type SuggestionSettingsPatch = { suggestions_enabled?: boolean; quantity?: SuggestionQuantity; apply_mode?: SuggestionApplyMode; signal_group?: { group: SuggestionSignalGroup; enabled: boolean } };

/** A move on a waiting line: ✕ and `보내기` take a line's id; `▶ 이어 보내기`, `모두 지우기` and `되돌리기` the whole line. */
export type QueueAction = "remove" | "send" | "resume" | "clear" | "restore";

export type Actions = ReturnType<typeof createActions>;

/**
 * Whether an event calls the front Workspace's lane up (PRD right-lane B15,
 * B16): a tool, a reveal, the desk, an open or a linked folder. Read here,
 * where every operator event passes, so no path can forget to draw the
 * column the call is for in a stacked lane. Choosing an agent or a tab leaves the lane as it
 * is: only the operator closes it. An open, a History selection or a Recent
 * Panels display calls the lane through the core's call number instead
 * (`laneCalls.ts`), the one way a call from the CLI or another page arrives too.
 */
/**
 * The bot a thread is in, as far as this window knows (PRD Hide Bot 2 B7): its row, its Needs You row, or the `@`
 * menu's newest threads of each bot; null for an older thread none of them holds, whose room then stays.
 */
function knownThreadBot(thread: number): string | null {
  const shell = useShellStore.getState();
  const section = shell.deskThreads;
  const row = section ? threadRow(thread, section) : null;
  if (row) return rowBot(row);
  const ask = section?.asks.find((one) => one.thread === thread);
  if (ask) return rowBot(ask);
  const mention = shell.deskMentions?.threads?.find((one) => one.number === thread);
  return mention ? rowBot(mention) : null;
}

/** Where a press on an automation came from: anywhere in the app, or inside a bot's room (mission-135 bot-side-automation). */
export type AutomationPress = "app" | "bot";

/**
 * Whether automation `id`, pressed inside a bot's room, stays in that bot: Hide Bot's screen is in front, not under the
 * Overview, and the automation writes to the room's bot. Any other press opens the automation screen.
 */
function inRoomOf(id: string): boolean {
  const state = useUiStore.getState();
  if (state.screen?.kind !== "desk" || state.overviewOpen) return false;
  const automation = useShellStore.getState().automations?.items.find((one) => one.id === id);
  return automation?.bot?.id === state.deskRoom.bot;
}

export function laneCalled(event: Parameters<DispatchFn>[0]): boolean {
  const payload = event.payload;
  switch (event.kind) {
    case "workspace_view":
      return typeof payload.tool === "string" || payload.reveal !== undefined || payload.documents === true || payload.open === true;
    case "reveal_path":
      // A folder a terminal link names shows in the Explorer.
      return payload.is_directory === true;
    default:
      return false;
  }
}

/**
 * The operator's actions, sending each event through `send`. Every copy and
 * paste goes through `clipboard`, the system one unless the screen gives its
 * own (the practice window keeps its copies off the operator's clipboard).
 */
export function createActions(send: DispatchFn, clipboard?: Clipboard) {
  const dispatch: DispatchFn = (event) => {
    if (laneCalled(event)) {
      // A stacked lane draws the column the call is for (PRD lane-two-columns B19).
      const tool = event.kind === "workspace_view" && (typeof event.payload.tool === "string" || event.payload.reveal !== undefined);
      useUiStore.getState().setStackFront(tool || event.kind === "reveal_path" ? "tool" : "view");
    }
    return send(event);
  };
  const rest = () => useShellStore.getState().rest;
  const catalogObserver = createCatalogObserver((observing) => dispatch({ schema_version: 2, kind: "ai_settings", payload: { start_observing: observing } }));
  const diagnostic = (message: string) => useShellStore.getState().noteDiagnostic(message);
  const remote = remoteBridge();
  const board = clipboard ?? (remote ? remoteClipboard(remote, diagnostic) : browserClipboard(diagnostic));
  const ui = () => useUiStore.getState();
  /** What this page's live connection was last told of the screen it shows, null before it was told anything. */
  let toldScreen: WindowScreenReport | null = null;
  /**
   * Tells the daemon which machine's screen this window shows: `again` to a
   * new connection (`installWindowScreen`), then each change, which an
   * action tells after its own events, so the core never reads a look the
   * action passes through (`windowScreen.ts`). Another machine's view is no
   * window of this machine (D-60, D-67).
   */
  const tellWindowScreen = (again = false) => {
    if (remote) return;
    if (useShellStore.getState().connection !== "live") {
      toldScreen = null;
      return;
    }
    const screen = windowScreen();
    if (!again && (toldScreen === null || sameWindowScreen(screen, toldScreen))) return;
    toldScreen = screen;
    dispatch({ schema_version: 2, kind: "window_screen", payload: screen });
  };
  /** The show handed to a paired machine's screen that has not answered yet (D-55); a move of the screen stops following it. */
  let stopShow: (() => void) | null = null;

  /**
   * The one way this window enters another computer's screen, `device`'s,
   * or leaves it for its own with null (PRD device-connect-iroh B17): it
   * shows that screen, runs `then`, the action's own events, and tells the
   * daemon the screen it then shows after them, whichever way `then` ends,
   * so the core never reads a look the action passes through
   * (`windowScreen.ts`).
   */
  const showScreen = (device: string | null, then?: () => void) => {
    // A show handed to a paired machine is followed only while the screen it was handed on stays (D-55): any move of the screen ends it.
    stopShow?.();
    stopShow = null;
    ui().setRemoteScreen(device);
    try {
      then?.();
    } finally {
      tellWindowScreen();
    }
  };



  const current = (): { checkout: Checkout; tab: Tab | null } | null => {
    const checkout = focusedCheckout(rest());
    return checkout ? { checkout, tab: visibleTab(checkout) } : null;
  };

  /**
   * The pane a pane command acts on when the operator pointed at none: the
   * pane this page's keyboard is on, which a click moves at once, while it is
   * in the tab on screen; else the core's focused pane. The core's answer to
   * the click reaches the page a round trip later, and reading it alone
   * zoomed, split or closed the pane the operator had just left.
   */
  const keyboardPane = (): string | null => {
    const owner = keyboardCommandOwner();
    const focused = useShellStore.getState().focusedPaneId;
    if (owner.kind !== "pane") return focused;
    const context = remoteContext(rest());
    const tab = context ? remoteView(context.session, rest()?.workspace_view)?.tab : current()?.tab;
    return tab?.panes.some((pane) => pane.id === owner.paneId) ? owner.paneId : focused;
  };

  /**
   * The checkout an Explorer change is made in: the one in front on the
   * selected device, named with that device so the core refuses the change
   * once another device's tree is on screen (S5.5 B16, B34).
   */
  const explorerTarget = (): ExplorerTarget | null => {
    const context = explorerContext(rest());
    if (!context.checkout) return null;
    return { root: context.checkout.path, ...deviceField(context.device, localDeviceId(rest())) };
  };

  /**
   * The Explorer's own calls over one target: the checkout it lists, its
   * device's expanded folders and the changes it asks for (create, rename,
   * move, copy, import, trash). The app's Explorer targets the checkout in
   * front; Desk's its session's (`explorerIn`).
   */
  const explorerOps = (target: () => ExplorerTarget | null, device: () => string) => ({
    /** One checkout folder's children, answered by hided as a `directory_list`. */
    listChildren(root: string, path: string) {
      dispatch({ schema_version: 2, kind: "file_list", payload: { root, path, ...deviceField(device(), localDeviceId(rest())) } });
    },

    /** The core owns which folders the tree has expanded, per device; this replaces that device's set. */
    setExpandedPaths(paths: string[]) {
      updateUiState(expandedPatch(device(), paths));
    },

    /** A new file or folder in `parent`; the core opens a created file (B9). */
    createEntry(parent: string, name: string, isDirectory: boolean) {
      const here = target();
      if (!here) return diagnostic("explorer create: no focused checkout");
      dispatch({
        schema_version: 2,
        kind: isDirectory ? "dir_create" : "file_create",
        payload: { ...here, parent, name },
      });
    },

    renameEntry(path: string, name: string) {
      const here = target();
      if (!here) return diagnostic("path_rename: no focused checkout");
      dispatch({ schema_version: 2, kind: "path_rename", payload: { ...here, path, name } });
    },

    /** A drag that landed: one `path_move` into the folder it was dropped on. */
    moveEntry(path: string, destination: string) {
      const here = target();
      if (!here) return diagnostic("path_move: no focused checkout");
      dispatch({ schema_version: 2, kind: "path_move", payload: { ...here, path, destination } });
    },

    /** A paste of a copy, or Duplicate: one `path_copy` of `path` into the folder `destination`; the host names the copy when the name is taken. */
    copyEntry(path: string, destination: string) {
      const here = target();
      if (!here) return diagnostic("path_copy: no focused checkout");
      ui().setExplorerNotice(null);
      dispatch({ schema_version: 2, kind: "path_copy", payload: { ...here, path, destination } });
    },

    /** Files and folders dropped from the file manager into the folder `destination` (docs/UI_BEHAVIOR.md, Explorer). */
    importDropped(destination: string, dropped: CapturedDrop) {
      const here = target();
      if (!here) return diagnostic("path_import: no focused checkout");
      void submitDrop(here, destination, dropped);
    },

    /** Opens the trash confirmation; nothing is dispatched until it is confirmed. */
    requestTrash(path: string, name: string, isDirectory: boolean, selectAfter: string, inode: string | null) {
      const held = target();
      if (!held) return diagnostic("path_trash: no focused checkout");
      ui().setPendingTrash({ path, name, isDirectory, selectAfter, inode, target: held });
    },

  });

  const setLeftSidebarVisible = (visible: boolean) => {
    const state = rest()?.ui_state;
    if (!state || state.left_sidebar_visible === visible) return;
    updateUiState({ left_sidebar_visible: visible });
  };

  const setDeviceRailVisible = (visible: boolean) => {
    const state = rest()?.ui_state;
    if (!state || railShown(rest()) === visible) return;
    updateUiState({ device_rail_visible: visible });
  };

  /**
   * The core's ui state with one patch applied. The event replaces the whole
   * state rather than merging it, so every field the snapshot carries rides
   * along; a field the web omits would fall back to the core's default and
   * erase a value another surface owns. The two registration lists are the
   * exception: their own events (`register_device`, `workspace_pin_set`, …)
   * own them and the core keeps them when they are absent, so an echo of an
   * older snapshot can never undo a registration that landed after it.
   * Sidebar width is also patch-only: echoing it could undo a completed drag
   * while its snapshot is still in flight, and so are the two text sizes:
   * moving one slider right after the other would send the first one's older
   * value back. The folds (`collapsed_workspace_ids`,
   * `expanded_checkout_ids`, `expanded_agent_pane_ids`,
   * `sessions_expanded_agent_pane_ids`, `folded_guest_work`) are left out for
   * the same reason: the core owns them through `project_checkouts_fold`,
   * `checkout_agents_toggle`, `agent_tree_toggle`, `session_tree_toggle` and
   * `guest_work_fold_toggle`. The recent lists
   * (`recent_checkouts`, `recent_places`) ride along and the core ignores
   * them, keeping its own. The keyboard's pane, checkout and device are left
   * out too: the core moves them on their own events, and this copy can be
   * older than a click it has not echoed yet (issue 672).
   */
  const updateUiState = (patch: Record<string, unknown>) => {
    const state = rest()?.ui_state;
    if (!state) return;
    const {
      workspace_registrations: _workspaces,
      device_registrations: _devices,
      sidebar_width: _width,
      font_size: _fontSize,
      terminal_font_size: _terminalFontSize,
      terminal_font_family: _terminalFontFamily,
      interface_language: _language,
      collapsed_workspace_ids: _projectFolds,
      expanded_checkout_ids: _checkoutFolds,
      expanded_agent_pane_ids: _lineageFolds,
      sessions_expanded_agent_pane_ids: _sessionFolds,
      folded_guest_work: _guestFolds,
      sidebar_sections: _sidebarSections,
      selected_pane_id: _pane,
      focused_checkout_id: _checkout,
      focused_device_id: _device,
      ...owned
    } = state;
    void _workspaces;
    void _devices;
    void _width;
    void _fontSize;
    void _terminalFontSize;
    void _terminalFontFamily;
    void _language;
    void _projectFolds;
    void _guestFolds;
    void _sidebarSections;
    void _checkoutFolds;
    void _lineageFolds;
    void _sessionFolds;
    void _pane;
    void _checkout;
    void _device;
    dispatch({ schema_version: 2, kind: "ui_state_update", payload: { ...owned, ...patch } });
  };

  /**
   * The core applies the fold against its own set, so two folds sent before
   * the first one's snapshot arrives still land one after the other.
   * `expanded` absent flips it.
   */
  const foldProject = (workspace: Workspace, expanded?: boolean) => {
    dispatch({ schema_version: 2, kind: "project_checkouts_fold", payload: { workspace_id: workspace.id, ...(expanded === undefined ? {} : { expanded }) } });
  };

  /**
   * The selected host, when a pane or tab command can go to it now. A device
   * that is not connected gets a notice and nothing is sent; the core would
   * refuse it too (`remote.control.not_connected`), but only in its log.
   */
  const remoteHost = (command: MessageKey): { targetId: string; view: RemoteView | null; agents: AgentRow[] } | null => {
    const context = remoteContext(rest());
    if (!context) return null;
    if (!remoteConnected(context)) {
      ui().showNotice({ level: "info", text: translate("shell.deviceNotConnected", { device: machineName(rest()?.navigator?.devices, context.device.id, translate), command: translate(command) }), refreshable: false });
      return null;
    }
    return { targetId: context.device.id, view: remoteView(context.session, rest()?.workspace_view), agents: context.session?.agents ?? [] };
  };

  const sendRemote = (targetId: string, request: RemoteAction) => dispatch(remoteControl(targetId, request));

  /**
   * The one event that opens a pane for the operator, wherever it lives: this
   * machine's `focus_pane`, or the device's `remote_control` focus_pane. It
   * also brings the pane's device forward when that device is not in front, so
   * a row, a chip or a relationship Open that reaches a pane on another device
   * (or back to this one) shows it, rather than focusing it out of sight. Every
   * way of opening an agent pane builds its event here (docs/UI_BEHAVIOR.md,
   * "Agent panes and the Agents explorer": a parent row opens a device child).
   */
  const openPaneEvent = (paneId: string, options: { requestId?: string; report?: boolean; revealUnseen?: boolean } = {}) => {
    const node = localDeviceId(rest());
    const target = remoteTargetOfPane(rest(), paneId) ?? node;
    const forward = frontDeviceId(rest()) !== target;
    if (target !== node) {
      const event = remoteControl(target, { action: "focus_pane", pane_id: paneId }, options.requestId);
      const reported = options.report ? { ...event, payload: { ...event.payload, report_pane_focus_outcome: true } } : event;
      return { event: forward ? withDeviceForward(reported) : reported, remote: true };
    }
    return {
      event: {
        schema_version: 2,
        kind: "focus_pane",
        payload: { pane_id: paneId, origin: "operator", focus_device: forward, ...(options.requestId ? { request_id: options.requestId } : {}), ...(options.revealUnseen ? { reveal_unseen: true } : {}) },
      },
      remote: false,
    };
  };

  /**
   * A child chip, a Return or a relationship Open (S6 B15, B16): one
   * focus_pane carrying a request id, so the core's receipt says whether this
   * click landed. A second click on the same target while the first is in
   * flight is dropped. A pane on another device is asked for there, and the
   * device's answer comes back as the same receipt.
   */
  const followRelation = (sourcePaneId: string, targetPaneId: string, label: string) => {
    // This computer's work on a paired machine opens in that machine's tile, as every open of it does (D-55).
    if (showOwnWorkThere(targetPaneId)) return;
    if (ui().relation?.targetPaneId === targetPaneId) return;
    const requestId = remoteRequestId();
    // A new ask makes an earlier one's failure in the corner moot.
    ui().dismissNotices((notice) => notice.key === RELATION_NOTICE);
    ui().setRelation({ requestId, sourcePaneId, targetPaneId, label });
    setTimeout(() => {
      const asked = ui().relation;
      if (asked?.requestId === requestId) failRelation(asked, translate("agents.relation.timeout", { name: label }), true);
    }, RELATION_ANSWER_TIMEOUT_MS);
    ui().setScreen({ kind: "workspace" });
    dispatch(openPaneEvent(targetPaneId, { requestId, report: true }).event);
  };

  /** The id of the core's task slot now, so a request can tell its own answer from an older one. */
  const taskIdNow = () => rest()?.task_operation?.id ?? 0;

  /**
   * One close through the consequence flow. `targetId` names the SSH device the
   * pane or tab lives on, and the close goes there as `remote_control`; a
   * local close is the core's own `close_pane`/`close_tab`.
   */
  const requestClose = (kind: "pane" | "tab", id: string, panes: Tab["panes"], targetId: string | null) => {
    const consequence = closeScope(rest(), panes.map((p) => p.id));
    const decision = closeDecision(consequence);
    if (decision.action === "status_unknown") {
      ui().showNotice({ level: "important", text: statusUnknownNotice(decision.label, translate), refreshable: true });
      return;
    }
    // An agent with live descendants outside what closes asks the subtree
    // sheet instead of the Stop-work one (PRD close-agent-subtree B2); which
    // of the two shows is re-derived while it is open (B28).
    if (decision.action === "confirm" || subtreeOf(consequence, everyAgent())) {
      ui().setPendingClose({ kind, id, targetId });
      return;
    }
    sendClose(kind, id, targetId, false);
  };

  /**
   * What an open close sheet is about, as the snapshot has it now: the
   * target's panes and the agent rows of its host, or null once the pane or
   * tab is gone or its device is no longer connected, which is the one thing
   * that closes the sheet by itself (B28, D-40).
   */
  const closeTarget = (pending: PendingClose): { panes: Tab["panes"]; agents: AgentRow[] } | null => {
    const status = pending.targetId ? rest()?.status?.remote?.find((row) => row.target_id === pending.targetId) : null;
    if (pending.targetId && status?.state !== "connected") return null;
    const workspaces = pending.targetId ? status?.session?.workspaces : rest()?.navigator?.workspaces;
    const tabs = (workspaces ?? []).flatMap((row) => row.checkouts).flatMap((row) => row.tabs);
    const panes = pending.kind === "tab" ? (tabs.find((tab) => tab.id === pending.id)?.panes ?? []) : tabs.flatMap((tab) => tab.panes).filter((pane) => pane.id === pending.id);
    if (panes.length === 0) return null;
    return { panes, agents: pending.targetId ? (status?.session?.agents ?? []) : useShellStore.getState().agents };
  };

  /** Every current agent row, this machine's and each connected device's, as the lists draw them. */
  const everyAgent = (): AgentRow[] => allAgents(rest()?.status?.remote, useShellStore.getState().agents, rest()?.navigator?.agent_scope, rest()?.navigator?.devices).map((row) => row.agent);

  /**
   * The session Views of unsaved documents a close of `paneIds` would close
   * with them, as the core listed them for the Workspace in front (PRD
   * session-files D-14); null when there are none.
   */
  const draftsClosingWith = (paneIds: string[]) => {
    const view = workspaceViewOf(rest());
    const views = (view?.session_drafts ?? []).filter((row) => paneIds.includes(row.pane_id)).flatMap((row) => row.views);
    return view && views.length > 0 ? { workspace: { device_id: view.device_id, path: view.path }, views } : null;
  };

  /** Sends a close now, or first asks about the unsaved documents of the session Views it closes. */
  const closeAfterDrafts = (paneIds: string[], then: PendingViewsClose["then"]) => {
    const drafts = draftsClosingWith(paneIds);
    if (drafts) return ui().setPendingViewsClose({ ...drafts, then });
    runClose(then);
  };

  const runClose = (then: PendingViewsClose["then"]) => {
    if (then.kind === "close") return sendCloseNow(then.close.kind, then.close.id, then.close.targetId, then.confirmed);
    if (then.kind === "archive") return void dispatch({ schema_version: 2, kind: "archive_session", payload: { pane_id: then.paneId, confirmed: then.confirmed } });
    dispatch({
      schema_version: 2,
      kind: "close_tree",
      payload: {
        target: then.close.kind === "pane" ? { kind: "pane", pane_id: then.close.id } : { kind: "tab", tab_id: then.close.id },
        pane_ids: then.ids,
        confirmed: true,
      },
    });
  };

  const sendClose = (kind: "pane" | "tab", id: string, targetId: string | null, confirmed: boolean) => {
    const panes = closeTarget({ kind, id, targetId })?.panes.map((pane) => pane.id) ?? [];
    closeAfterDrafts(panes, { kind: "close", close: { kind, id, targetId }, confirmed });
  };

  const sendCloseNow = (kind: "pane" | "tab", id: string, targetId: string | null, confirmed: boolean) => {
    if (targetId) {
      sendRemote(targetId, kind === "pane" ? { action: "close_pane", pane_id: id, confirmed } : { action: "close_tab", tab_id: id, confirmed });
      return;
    }
    dispatch({
      schema_version: 2,
      kind: kind === "pane" ? "close_pane" : "close_tab",
      payload: kind === "pane" ? { pane_id: id, confirmed } : { tab_id: id, confirmed },
    });
  };

  /**
   * A project or checkout row. On a selected SSH device a project can hold
   * several engine workspaces, and the checkout names the one to focus.
   */
  const focusCheckout = (workspaceId: string, checkoutId: string, expanded?: FocusCheckoutPayload["expanded"], projectExpanded?: boolean) => {
    const context = remoteContext(rest());
    if (context) {
      const host = remoteHost("shell.command.switchWorkspace");
      if (!host) return;
      const project = context.session?.workspaces.find((row) => row.id === workspaceId);
      const checkout = project?.checkouts.find((row) => row.id === checkoutId);
      if (!checkout) {
        return diagnostic(`focus_workspace: ${checkoutId} is not on ${context.device.id}`);
      }
      sendRemote(host.targetId, { action: "focus_workspace", workspace_id: workspaceId, checkout_id: checkoutId });
      return;
    }
    dispatch({ schema_version: 2, kind: "focus_checkout", payload: { workspace_id: workspaceId, checkout_id: checkoutId, ...(expanded === undefined ? {} : { expanded }), ...(projectExpanded === undefined ? {} : { project_expanded: projectExpanded }) } });
  };

  /**
   * Keyboard focus to one pane. The pane's own id says which host it is on,
   * so a remote pane is focused there and a local one here, whatever the
   * context was when the click started.
   */
  const focusPane = (paneId: string) => {
    const targetId = remoteTargetOfPane(rest(), paneId);
    if (targetId) {
      sendRemote(targetId, { action: "focus_pane", pane_id: paneId });
      return;
    }
    if (remoteContext(rest())) return diagnostic(`focus_pane: ${paneId} is not on the selected device`);
    dispatch({ schema_version: 2, kind: "focus_pane", payload: { pane_id: paneId, origin: "operator" } });
  };

  /**
   * The front Workspace's lane (PRD right-lane D-11, D-12; lane-two-columns
   * D-01): one `workspace_view` event naming only what changes, each field
   * the value it should end at, so the same event sent twice lands where it
   * did once. The core keeps the lane per Workspace, so another Workspace is
   * never touched.
   */
  const setWorkspaceView = (patch: { open?: boolean; documents?: boolean; explorer?: boolean; list_folded?: boolean; tool?: Tool | null; document_width?: number; panel_width?: number; width_request_id?: string; reveal?: string; pair_ratio?: number }) => {
    if (!workspaceViewOf(rest())) return diagnostic("workspace_view: no Workspace in front");
    return dispatch({ schema_version: 2, kind: "workspace_view", payload: patch });
  };

  /** Whether the lane is on screen now, as the Workspace screen draws it. */
  const laneUp = () => {
    return ui().drawnLane.mode !== "closed";
  };

  /** Whether the tool column draws `tool` now, a stacked lane's back column not counted. */
  const toolUp = (tool: Tool) => laneUp() && ui().drawnLane.tool === tool;

  /** Whether the viewing column draws `view` now. */
  const viewUp = (view: LaneView) => laneUp() && ui().drawnLane.view === view;

  /**
   * Shows one tool in the tool column (B3, B14): a stacked lane draws the
   * tool, and nothing is sent when the column already holds it. An open lane's viewing column is left as it is; a
   * closed one the core opens on the tool alone (B15).
   */
  const showTool = (tool: Tool) => {
    const view = workspaceViewOf(rest());
    if (!view) return diagnostic("workspace_view: no Workspace in front");
    ui().setStackFront("tool");
    if (view.tool !== tool || !view.open) setWorkspaceView({ tool });
  };

  /**
   * Puts `item` as a card tab on a desk (PRD sidebar-task-lens B14, B15;
   * lane-two-columns B9) where it was pressed (operator decision
   * 2026-11-09): `here` the slot in front, the Workspace, its Agent tab and
   * the keyboard staying; `{ pane }` or `owner` the slot of that agent, whose
   * pane the core brings forward in the same event.
   */
  /** The `at` an open event carries; `here` is the core's default and goes unsaid. */
  const placeOf = (at: import("./snapshot").DetailPlace) => (at === "here" ? {} : { at });

  /**
   * Every card the operator opens (`detail_open`, `pr_open`) goes out here,
   * so the keyboard follows each kind the same way: once the snapshot that
   * includes the open shows the card in front of the drawn desk, on whichever
   * tab or checkout the core brought forward for the card's owner, the card
   * takes the keyboard, as an open from the Explorer or ⌘P does (B20), so
   * the close chord closes the card rather than the agent pane the core
   * focused with it (`ViewAreas.tsx`). `keyboard: false` is a press that
   * keeps the keys where they are (an agent pane's head, whose title keeps
   * them in its terminal, and a Hide AI branch's card) and drops a card's
   * earlier pending claim.
   */
  const sendCardOpen = (item: import("./snapshot").DetailItem, event: Parameters<DispatchFn>[0], keyboard = true) => {
    ui().setViewFocusRequest(keyboard ? { card: item } : null);
    dispatch(event);
  };

  const openDetail = (item: import("./snapshot").DetailItem, at: import("./snapshot").DetailPlace = "here", keyboard = true) => {
    if (!workspaceViewOf(rest())) return diagnostic("detail_open: no Workspace in front");
    ui().setStackFront("view");
    sendCardOpen(item, { schema_version: 2, kind: "detail_open", payload: { item, ...placeOf(at) } }, keyboard);
  };

  /** Whether a Workspace is in front to draw the lane, rather than Home (B17). */
  const workspaceInFront = () => ui().screen?.kind === "workspace" && Boolean(frontCheckout(rest()) && workspaceViewOf(rest()));

  /**
   * An agent's pane, wherever it lives. With `look`, the pane head's own 볼 것 mark
   * (`LookButton`): its newest unseen View comes forward with the pane (PRD
   * unseen-agent-views B3), the core doing both in the pane's focus; a
   * device's pane is focused on its device, and its View, which this core
   * holds, follows in the checkout's focus. A row in a list never passes
   * one: it goes to the agent only, and its View's chip opens the View in
   * focus mode (`openLook`, operator decision 2026-11-23).
   */
  const openAgent = (paneId: string, look?: LookAt) => {
    // This computer's work that runs on a paired machine opens in that
    // machine's tile, where its screen reads and types into it (PRD
    // device-connect-iroh D-55); its Views stay in this computer's tile, so
    // the head's 볼 것 mark opens here.
    if (!look && showOwnWorkThere(paneId)) return;
    // A pane of this machine or of its devices shows on this machine's own
    // screen: from another computer's screen (an overlay such as the palette
    // drawn over it, or a key), the window shows its own again, told after
    // the open (`showScreen`).
    if (ui().remoteScreen !== null) return showScreen(null, () => openAgentHere(paneId, look));
    openAgentHere(paneId, look);
  };

  /**
   * Hands `paneId` to the paired machine it runs on, when it is this
   * computer's own work there and this window draws that machine's screen
   * with a desktop that carries the answer; false leaves the open to this
   * computer's tile; so does a screen that cannot show now (not connected,
   * paused, confirming, waiting for an update). A screen that answers
   * anything but `shown`, or nothing in time (an older build there), leaves
   * the pane to this computer's tile too, unless the screen moved meanwhile,
   * which ends the follow (`showScreen`).
   */
  const showOwnWorkThere = (paneId: string): boolean => {
    const there = ownWorkThere(rest(), paneId);
    const remote = hostBridge()?.remoteScreens;
    if (!there || !remote?.showAnswers || !remote.onWorkResult) return false;
    const screen = pairedComputer(rest(), there.deviceId)?.screen;
    if (!screen || screenState(screen) !== "ready") return false;
    const request = remoteRequestId();
    if (handComputerWork(there.deviceId, { op: "show", pane: there.pane, request }) !== "handed") return false;
    stopShow = followShow({ onWorkResult: remote.onWorkResult }, request, (why) => {
      stopShow = null;
      diagnostic(`show on ${there.deviceId}: ${why}; opened in this computer's tile`);
      showScreen(null, () => openAgentHere(paneId));
    });
    return true;
  };

  /**
   * A paired computer's work on that computer's own screen (PRD
   * device-connect-iroh D-73, D-78, D-81): its tile comes forward and its
   * page shows the work its core knows by that pane, or makes the start,
   * which is then that computer's own work and the page moves to it.
   * `not_paired`: `deviceId` is no paired computer, and the caller does
   * what it did before; `no_screen`: it is one, but no screen of it can be
   * drawn here (a browser tab, an older desktop app, a pairing this
   * window does not open), so nothing was handed.
   */
  const handComputerWork = (deviceId: string, work: RemoteWork): "handed" | "no_screen" | "not_paired" => {
    const computer = pairedComputer(rest(), deviceId);
    if (!computer) return "not_paired";
    const remote = hostBridge()?.remoteScreens;
    const screen = computer.screen;
    if (!screen || !remote?.go || !remote.onWorkResult) return "no_screen";
    const go = remote.go;
    showScreen(screen.device_id, () => go({ device: screen.device_id, key: screen.key, work }));
    return "handed";
  };
  const openAgentHere = (paneId: string, look?: LookAt) => {
    beginOpening({ paneId });
    // A request id makes the core answer this click, a pane that is gone
    // or a device's refusal included, so the opening says why at once
    // rather than waiting out its bound in silence (issue 2505).
    const { event, remote } = openPaneEvent(paneId, { requestId: remoteRequestId(), report: true, revealUnseen: Boolean(look) });
    dispatch(event);
    if (remote) {
      if (look?.workspace_id && look.checkout_id) dispatch({ schema_version: 2, kind: "focus_checkout", payload: { workspace_id: look.workspace_id, checkout_id: look.checkout_id, display_id: look.view_id } });
      return;
    }
    // The core's answer moves the keys only when it moves the focus, so a
    // pane already focused would leave them on the row, link or mark that
    // was pressed. The operator asked for the pane, so the open takes the
    // keys itself while the pane is on screen; the terminal reports no
    // click for a focus it is given (`focusTerminal`).
    if (ui().screen?.kind === "workspace" && useShellStore.getState().focusedPaneId === paneId) focusTerminal(paneId);
    // From the mission screen's `← <pane>` the pane is often the focused one
    // already, so the core moves nothing: the Workspace comes back at once
    // and the terminal takes the keys once it is drawn (PRD mission-screen B14).
    // The task board's 터미널로 is the same way back.
    else if ((ui().screen?.kind === "missions" || ui().screen?.kind === "board") && useShellStore.getState().focusedPaneId === paneId) {
      ui().setScreen({ kind: "workspace" });
      requestAnimationFrame(() => focusTerminal(paneId));
    }
  };

  /**
   * A device's tile pressed while a screen the device has no part in is in
   * front: the device's Workspace as the core holds it; else that device's
   * pane the keyboard was in last; else its Overview. True when the pane's
   * own open brings the device forward, so nothing more is sent.
   */
  const showDeviceWork = (deviceId: string): boolean => {
    const now = rest();
    ui().setOverview({ deviceId: null, projectId: null, panel: null });
    if (frontDeviceId(now) === deviceId && frontCheckout(now) && workspaceViewOf(now)) {
      ui().setScreen({ kind: "workspace" });
      return false;
    }
    const agents = allPaneAgents(useShellStore.getState().agents, now?.status?.remote);
    const pane = recentPanes(now).find((id) => agents.some((row) => row.pane_id === id && (row.device_id ?? localDeviceId(now)) === deviceId));
    if (pane) {
      openAgent(pane);
      return true;
    }
    ui().setScreen({ kind: "main", deviceId });
    return false;
  };

  /**
   * What a mission's detail opens as a card tab on a desk (a node's plan, a worker's
   * or checker's record) is drawn by the Workspace in front, not on the
   * mission screen, so the screen gives way to it first (PRD mission-screen
   * D-09); with no Workspace in front the screen stays.
   */
  const leaveMissionsForSlot = () => {
    if (ui().screen?.kind === "missions" && frontCheckout(rest()) && workspaceViewOf(rest())) ui().setScreen({ kind: "workspace" });
  };

  /** Hide Bot, the mission screen and automations are the core's machine's: opened by a chord, ⌘K or a notice while a device reached over SSH or WSL alone is in front, they bring that machine's tile with them. */
  const leaveDirectDevice = () => {
    if (directDevice(rest()?.navigator?.devices, frontDeviceId(rest()))) dispatch({ schema_version: 2, kind: "focus_device", payload: { device_id: localDeviceId(rest()) } });
  };

  /** Closes the lane (B15): ⌘E, the path's menu and Escape in the lane; both columns keep their shape for ⌘E's reopen. */
  const closeLane = () => setWorkspaceView({ open: false });

  /** The tool column's ×, a pressed tool icon or its chord (B14): the tool column alone closes; the documents stay. */
  const closeTool = () => setWorkspaceView({ tool: null });

  /** A rail icon or its chord (B14): the tool it shows closes the tool column, otherwise the column shows it. */
  const toggleTool = (tool: Tool) => (toolUp(tool) ? closeTool() : showTool(tool));

  /**
   * The file tree in the viewing column's list column (operator decision 2026-12-12, mission-152): the list column
   * head's folder, the rail's folder, the folded rail's folder and ⇧⌘E, one state. It goes while it is drawn, and
   * otherwise comes with the front tab's desk beside it, an empty desk at the desk's width, the tool column left as it
   * is; in focus mode it stands the desk beside the pane.
   */
  const toggleExplorer = () => {
    const view = workspaceViewOf(rest());
    if (!view) return diagnostic("workspace_view: no Workspace in front");
    if (laneUp() && ui().drawnLane.view === "documents" && ui().drawnLane.explorer) return setWorkspaceView({ explorer: false });
    ui().setStackFront("view");
    setWorkspaceView({ explorer: true });
  };

  /**
   * The tree's head's fold (operator, 2026-12-19): the tree leaves the viewing column's list column and the column
   * folds to its rail, in one event, so the press puts the column away whatever it held.
   */
  const foldTree = () => setWorkspaceView({ explorer: false, list_folded: true });

  /**
   * Brings the desk in front of the viewing column (B6, B11): the lane comes
   * up, a stacked lane draws them, and the keyboard goes
   * into the active area, so typing and ⌘W act on the document the operator
   * brought back rather than on the terminal behind it. From the rail's desk
   * button it stops on the area's front tab instead: a click or Tab enters
   * the editor, and Escape there closes the lane (PRD lane-desk-pair-view B30).
   */
  const showDocuments = (onTab = false) => {
    const view = workspaceViewOf(rest());
    if (!view) return diagnostic("workspace_view: no Workspace in front");
    ui().setStackFront("view");
    if (!view.open || !view.tray.shown) setWorkspaceView({ documents: true });
    if (view.layout && (view.layout.display_count ?? 0) > 0) {
      const workspace = { device_id: view.device_id, path: view.path };
      if (onTab) ui().setViewFocusRequest({ workspace: workspaceKey(workspace), areaId: view.layout.active_area, tab: true });
      else followFocus({ workspace, layout: view.layout }, { areaId: view.layout.active_area });
    }
  };

  /**
   * The documents' own ✕ (B12): the viewing column closes, every view kept on the documents button; the tool column stays.
   * In focus mode it is ⌘E's fold of the desk beside the pane, the same event, not a lane close (D-57, D-63, D-46).
   */
  const closeDocuments = () => {
    const view = workspaceViewOf(rest());
    if (pairBesideDesk(view)) return showPairDesk(false);
    setWorkspaceView({ documents: false });
  };

  /** The rail's documents button or its command (B2, B11): the documents fold while they show, else they come in front; with no document nothing happens but a diagnostic. */
  const toggleDocuments = () => {
    const view = workspaceViewOf(rest());
    if (!view) return diagnostic("workspace_view: no Workspace in front");
    // In focus mode the desk button is ⌘E: it folds the desk beside the pane and stands it again (D-57, D-63).
    if (drawnPair(view)) return showPairDesk(pairBesideDesk(view) === null);
    if (viewUp("documents")) return setWorkspaceView({ documents: false });
    if ((view.layout?.display_count ?? 0) === 0) return diagnostic("toggle documents: no document is open");
    showDocuments(true);
  };

  /**
   * One `pair_view` event; asking for a pane notes the keyboard's input count
   * first, so the pane arriving with the core's answer takes the keys only if
   * the operator has not moved them since (`pairEntryInput`).
   */
  const askPairView = (payload: { pane_id?: string; display_id?: string; bring_forward?: true }, keys: "pane" | "desk" = "pane") => {
    if (payload.pane_id) useUiStore.setState({ pairEntry: { input: keyboardInputRevision(), keys } });
    dispatch({ schema_version: 2, kind: "pair_view", payload });
  };

  /**
   * Focus mode's desk beside the pane, shown or folded (D-57): one event, the
   * core's to decide, and a desk shown takes the keyboard into its active
   * area. A desk with no tab the strip shows stands for nobody: the core's
   * `shown` count says so, and only the log records the ask (D-60, D-63).
   */
  const showPairDesk = (shown: boolean) => {
    const view = workspaceViewOf(rest());
    if (!view) return diagnostic("workspace_view: no Workspace in front");
    if (shown && !view.explorer && (drawnPair(view)?.shown ?? 0) === 0) return diagnostic("pair_view_desk: no tab the strip shows to stand beside the pane");
    dispatch({ schema_version: 2, kind: "pair_view_desk", payload: { shown } });
    if (shown && view.layout) followFocus({ workspace: { device_id: view.device_id, path: view.path }, layout: view.layout }, { areaId: view.layout.active_area });
  };

  /**
   * ⌘E and the path's menu (B15): the lane closes while it shows, and
   * otherwise comes back in the shape it had, the documents when it had no
   * column and there are some, else the file tree beside the empty desk. Documents coming back take
   * the keyboard into their active area.
   */
  const toggleLane = () => {
    // In focus mode ⌘E folds the desk beside the pane and stands it again; folded, the pane is drawn alone,
    // (D-57). Only ⌘., ◧ and the band's way back end the mode (D-46, D-65).
    const pairView = workspaceViewOf(rest());
    if (drawnPair(pairView)) return showPairDesk(pairBesideDesk(pairView) === null);
    if (laneUp()) return closeLane();
    const view = workspaceViewOf(rest());
    if (!view) return diagnostic("workspace_view: no Workspace in front");
    setWorkspaceView({ open: true });
    const documents = view.layout && (view.layout.display_count ?? 0) > 0 && (view.tray.shown || view.tool === null);
    if (documents && view.layout) {
      followFocus({ workspace: { device_id: view.device_id, path: view.path }, layout: view.layout }, { areaId: view.layout.active_area });
    }
  };

  /**
   * The folder chain to an opened file under the focused checkout, so the
   * Explorer shows and highlights the row without the core's `reveal_path`,
   * which would open a pinned tab (B3).
   */
  const revealAncestors = (path: string) => {
    // The file tree is the Workspace's to show or hide (B10); opening a
    // file only unfolds its folders, so the row is highlighted whenever the
    // tree is open.
    const state = rest()?.ui_state;
    const context = explorerContext(rest());
    const root = context.checkout?.path;
    if (!state || !root || !path.startsWith(`${root}/`)) return;
    const parts = path.slice(root.length + 1).split("/");
    parts.pop();
    const expanded = new Set(context.expanded);
    for (let depth = 1; depth <= parts.length; depth += 1) {
      const ancestor = `${root}/${parts.slice(0, depth).join("/")}`;
      expanded.add(ancestor);
    }
    updateUiState(expandedPatch(context.device, [...expanded]));
  };

  /** The ui_state field that holds one device's expanded folders. */
  const expandedPatch = (device: string, paths: string[]) =>
    device === localDeviceId(rest())
      ? { expanded_paths: paths }
      : { device_expanded_paths: { ...(rest()?.ui_state?.device_expanded_paths ?? {}), [device]: paths } };

  /** The checkout the Explorer and the palette act on, on the selected device. */
  const explorerHere = () => {
    const context = explorerContext(rest());
    return context.checkout ? { checkout: context.checkout, device: context.device } : null;
  };

  /**
   * `file_open` for a path in the checkout in front, naming its device.
   * `beside` asks for a pinned display in the area next to the active one,
   * or a new area to its right (S7 B4); the core places it.
   */
  /** `source` asks for an HTML file's text; any other open of one is its page, which the core decides (`view_layout::page_of_file`). */
  const openInFront = (path: string, preview: boolean, what: string, beside = false, source = false) => {
    const here = explorerHere();
    if (!here) return diagnostic(`${what}: no focused checkout`);
    revealAncestors(path);
    followOpen(path, "file");
    dispatch({
      schema_version: 2,
      kind: "file_open",
      payload: {
        path,
        workspace_id: here.checkout.workspace_id,
        checkout_id: here.checkout.id,
        preview: beside ? false : preview,
        ...(beside ? { beside: true } : {}),
        ...(source ? { source: true } : {}),
        ...deviceField(here.device, localDeviceId(rest())),
      },
    });
  };

  /**
   * The keyboard follows what the operator opened into the view that shows
   * it once the core places it (B20), so ⌘W, ⌘S and typing act on that file
   * rather than on the tree, row, palette or terminal it was opened from.
   * `workspace` names where the open lands when it is not the front one.
   */
  const followOpen = (path: string, kind: "file" | "diff", committed: boolean | null = null, workspace = frontViewWorkspace()) => {
    if (workspace) ui().setViewFocusRequest({ workspace: workspaceKey(workspace), opened: { path, kind, committed } });
  };

  /**
   * A page the operator opened takes the keyboard the same way (B20): the
   * open names itself, and the core's answer names the display it shows.
   * Returns the `request_id` the `browser_open` carries.
   */
  const followBrowserOpen = (workspace: ViewWorkspace): string => {
    const requestId = `follow:${remoteRequestId()}`;
    ui().setViewFocusRequest({ workspace: workspaceKey(workspace), browserOpen: requestId });
    return requestId;
  };


  /**
   * The View areas the operator acted on (contract 4.1): the frame the page
   * has drawn, else the front Workspace's as the store holds it, for a chord
   * while the Views are hidden. Every View action names this frame's
   * Workspace and reads its ids from this frame's layout.
   */
  const frameNow = (): ViewFrame | null => {
    const drawn = drawnViews();
    if (drawn) return { workspace: drawn.workspace, layout: drawn.layout };
    const view = workspaceViewOf(rest());
    return view?.layout ? { workspace: { device_id: view.device_id, path: view.path }, layout: view.layout } : null;
  };

  /** The Workspace in front, whose View areas an open lands in; in Desk's room, Desk's own desk (PRD desk-own-desk D-03). */
  const frontViewWorkspace = (): ViewWorkspace | null => {
    const desk = deskWorkspaceOf(rest(), deskThreadNow());
    if (ui().screen?.kind === "desk" && desk) return desk;
    const view = workspaceViewOf(rest());
    return view ? { device_id: view.device_id, path: view.path } : null;
  };

  /**
   * Where a link is pressed now: the screen and its Views; in a bot's room the desk the press lands on (`tabFor`), the
   * conversation's for one pressed in the room (`from`), whatever thread stands in 스레드. Beside the task board, where
   * an agent's conversation stands with no Views, they are the ones its pane has (`conversation`).
   */
  const linkPlace = (from?: PressPlace, conversation?: string): LinkPlace => {
    const beside = ui().screen?.kind === "board" && conversation !== undefined ? checkoutOfPane(rest(), conversation) : null;
    if (beside) return { screen: { kind: "workspace" }, front: { device_id: beside.device, path: beside.checkout.path }, desk: null };
    const view = workspaceViewOf(rest());
    const front = view ? { device_id: view.device_id, path: view.path } : null;
    const thread = from === "room" ? deskThread({ ...ui().deskRoom, thread: null }, useShellStore.getState().deskThreads) : deskThreadNow();
    return { screen: ui().screen, front, desk: deskWorkspaceOf(rest(), thread) };
  };

  /** Where a link pressed now opens (`linkWhere`): the one decision every link open asks. */
  const linkHere = (pressed: LinkPressed, external: boolean, from?: PressPlace, conversation?: string): LinkWhere => linkWhere(pressed, external, linkPlace(from, conversation));

  /** The frame an action acts on, or null with a diagnostic naming the action. */
  const frameFor = (action: string): ViewFrame | null => {
    const frame = frameNow();
    if (!frame) diagnostic(`view_layout ${action}: no View areas in front`);
    return frame;
  };

  /**
   * One `view_layout` action (S7 contract 4.1): one operator action is one
   * event, naming the Workspace of the frame it was taken on, and the core
   * applies it whole or refuses it.
   */
  const viewLayout = (frame: ViewFrame, action: { action: string } & Record<string, unknown>) =>
    dispatch({ schema_version: 2, kind: "view_layout", payload: viewLayoutPayload(frame.workspace, action) });

  /**
   * Moves the keyboard to a display or an area once the core shows it there
   * (S7 B20). A display is asked for from where it stands in this frame, so
   * a move or split of the active view waits for the frame that lands it.
   */
  const followFocus = (frame: ViewFrame, target: { displayId: string } | { areaId: string }) => {
    const workspace = workspaceKey(frame.workspace);
    if ("areaId" in target) return ui().setViewFocusRequest({ workspace, areaId: target.areaId });
    const located = locateDisplay(frame.layout.root, target.displayId);
    ui().setViewFocusRequest({ workspace, displayId: target.displayId, from: located ? { areaId: located.area.id, index: located.index } : null });
  };

  const focusView = (displayId: string, moveKeyboard = false) => {
    const frame = frameFor("focus");
    if (!frame) return;
    if (moveKeyboard) ui().setViewFocusRequest({ workspace: workspaceKey(frame.workspace), displayId, from: null });
    viewLayout(frame, { action: "focus", display_id: displayId });
  };

  const focusViewArea = (areaId: string) => {
    const frame = frameFor("focus_area");
    if (!frame) return;
    followFocus(frame, { areaId });
    viewLayout(frame, { action: "focus_area", area_id: areaId });
  };

  /** A display into `areaId` at `index`, its final position there; a reorder when it is already there. */
  const moveView = (displayId: string, areaId: string, index: number) => {
    const frame = frameFor("move");
    if (!frame) return;
    followFocus(frame, { displayId });
    viewLayout(frame, { action: "move", display_id: displayId, area_id: areaId, index });
  };

  /** A new area at `edge` of `areaId`, taking half of it, with the display moved in (S7 B7, B9). */
  const splitView = (displayId: string, areaId: string, edge: Edge) => {
    const frame = frameFor("split");
    if (!frame) return;
    followFocus(frame, { displayId });
    // A repeated request id is a no-op in the core, so a split that arrives
    // twice splits once (S7 B18).
    viewLayout(frame, { action: "split", display_id: displayId, area_id: areaId, edge, request_id: remoteRequestId() });
  };

  /** A split's ratio after a divider drag or a keyboard step; one event per landing (S7 B9). */
  const resizeViewSplit = (splitId: string, ratio: number) => {
    const frame = frameFor("resize");
    if (frame) viewLayout(frame, { action: "resize", split_id: splitId, ratio });
  };

  /** The active View area's active display, which a chord acts on. */
  const activeDisplayNow = () => {
    const frame = frameNow();
    return frame ? activeDisplay(frame.layout) : null;
  };

  /**
   * The contents a save or a close would send for one document, or null: the
   * newest keystroke, else the document a display shows (the `documents`
   * section carries only the documents on screen).
   */
  const draftFor = (tabId: string): string | null =>
    latestDraft(tabId) ?? useShellStore.getState().documents[tabId]?.contents_utf8 ?? null;

  /** Saves the document of the active display, or the named document when one is given. */
  const saveFile = (tabId?: string) => {
    const state = useShellStore.getState();
    const tab = editorTabFor(state.editor, tabId ?? state.editor?.active_tab_id ?? null);
    if (!tab || tab.kind !== "file") {
      diagnostic("file_save: no showing document");
      return false;
    }
    // A read-only or preview-only document has nothing the core would accept:
    // a save of it is refused, and the refusal would mark it dirty.
    const document = state.documents[tab.id] ?? null;
    if (document && (document.readonly_reason !== null || document.contents_utf8 === null)) {
      diagnostic(`file_save: ${tab.path} is not editable here`);
      return false;
    }
    const contents = draftFor(tab.id);
    if (contents === null) {
      diagnostic(`file_save: no contents for ${tab.path}`);
      return false;
    }
    // A device file's path means nothing to this machine's checkout roots,
    // so the save names the device and the daemon hands it to the core,
    // which writes only to the place the tab was opened from.
    const device = deviceOfCheckout(state.rest, tab.checkout_id);
    const sent = dispatch({
      schema_version: 2,
      kind: "file_save",
      payload: {
        tab_id: tab.id,
        path: tab.path,
        // The core checks the save against the revision it read when it
        // opened the file; the shell sends only the draft.
        contents_utf8: contents,
        ...deviceField(device, localDeviceId(rest())),
      },
    });
    if (sent === false) return false;
    noteSent(tab.id, contents);
    return true;
  };

  /**
   * `changes_select` for a History row of the checkout in front (S4, S7
   * contract 4.2): the core places a diff by the rules a file open follows,
   * so the lane opens on the files tool to show it (PRD right-lane B16).
   */
  const selectChangeIn = (path: string, committed: boolean, preview: boolean, beside: boolean) => {
    const here = explorerContext(rest()).checkout;
    const changes = useShellStore.getState().changes;
    const scope = rest()?.navigator?.changes_root_path;
    if (!here || !scope || changes?.root_path !== scope || (scope !== here.path && !scope.startsWith(`${here.path}/`))) {
      return diagnostic("changes_select: checkout is unavailable");
    }
    const group = committed ? changes.committed : changes.entries;
    if (!group.some((entry) => entry.path === path)) return diagnostic("changes_select: row is no longer available");
    followOpen(path, "diff", committed);
    dispatch({ schema_version: 2, kind: "changes_select", payload: { path, committed, preview, ...(beside ? { beside: true } : {}) } });
  };

  /** What one frame says about a watched close (`closeWithSaveOutcome`). */
  const closeWatchFrame = (state: ReturnType<typeof useShellStore.getState>, tabId: string): CloseWatchFrame => {
    const document = state.documents[tabId];
    const save = document?.save?.state;
    const view = workspaceViewOf(state.rest);
    const layout = view?.layout;
    return {
      connection: state.connection,
      hostId: state.daemon?.host_id,
      tabIds: (state.editor?.tabs ?? []).map((row) => row.id),
      deviceIds: (state.rest?.navigator?.devices ?? []).map((row) => row.id),
      node: localDeviceId(state.rest),
      workspace: view ? workspaceKey(view) : null,
      displayIds: layout ? areasOf(layout.root).flatMap((area) => area.displays.map((display) => display.id)) : [],
      error: state.rest?.status?.last_error ?? null,
      draft: latestDraft(tabId),
      save: !document ? "hidden" : save === "saving" || save === "waiting" || save === "checking" ? "in_flight" : "settled",
    };
  };

  /**
   * Settles the stored draft of a document whose last display this frame
   * closes (D-14). A close that carries a save is watched until it lands,
   * or until nothing more can come of it, and meanwhile the document is not
   * autosaved or saved on leaving, since the close carries that save. A
   * close with nothing to carry deletes a stored draft only when it matches
   * what the core holds, once this tab's queued write has landed.
   */
  const watchDocumentClose = (
    tab: EditorTabSnapshot,
    target: { workspace: ViewWorkspace; displayId: string },
    pending: { tab_id: string; path: string; contents_utf8: string } | null,
    document: EditorDocumentSnapshot | null,
  ) => {
    const state = useShellStore.getState();
    const draftKey = tabBufferKey(state.daemon?.host_id, state.rest, tab);
    if (!pending) {
      if (!draftKey) return;
      const known = document ? { contents_utf8: document.contents_utf8, dirty: document.dirty } : null;
      void settledBuffer(draftKey).then((stored) => {
        const decision = storedDraftOnClose(stored, known);
        if (decision === "delete") void deleteBuffer(draftKey);
        else if (decision === "keep") diagnostic(`view_layout close: the stored draft of ${tab.path} is kept as a recovery item`);
      });
      return;
    }
    // The draft goes when the close lands, not when it is asked for: a
    // close the core refuses, one that turns out not to be the last view, or
    // a tab that leaves for another reason keeps the recovery copy.
    let watch: CloseWatch = {
      tabId: tab.id,
      workspace: workspaceKey(target.workspace),
      displayId: target.displayId,
      hostId: state.daemon?.host_id,
      device: deviceOfCheckout(state.rest, tab.checkout_id),
      errorAt: state.rest?.status?.last_error?.occurred_at ?? null,
      contents: pending.contents_utf8,
      sawSave: false,
    };
    noteClosing(tab.id, true);
    const unsubscribe = useShellStore.subscribe((next, previous) => {
      // Only a frame that can change the answer is read; terminal output is not one.
      if (
        next.editor === previous.editor &&
        next.documents === previous.documents &&
        next.rest === previous.rest &&
        next.connection === previous.connection &&
        next.daemon === previous.daemon
      ) {
        return;
      }
      const { outcome, sawSave } = closeWithSaveOutcome(watch, closeWatchFrame(next, tab.id));
      watch = { ...watch, sawSave };
      if (outcome === "wait") return;
      unsubscribe();
      noteClosing(tab.id, false);
      if (outcome === "landed" && draftKey) void deleteBuffer(draftKey);
      else if (outcome === "keep") diagnostic(`view_layout close: ${tab.path} did not close; its draft is kept`);
    });
  };

  /**
   * Closes one display (S7 B5, contract 4.1). The document's unsaved text
   * rides every close as `pending_save`, since the core and not this frame
   * knows whether the display is the document's last; on any other display
   * the core drops it and the document keeps its draft and dirty state. When
   * this frame shows the document's last display, the close is watched, and
   * unsaved work this page cannot reproduce is not sent at all: a notice
   * offers Don't save, the only close that drops unsaved text.
   */
  let stopCloseFocus: (() => void) | null = null;
  const followViewClose = (frame: ViewFrame, displayId: string) => {
    stopCloseFocus?.();
    stopCloseFocus = null;
    const located = locateDisplay(frame.layout.root, displayId);
    const owner = keyboardCommandOwner();
    const checkout = frontCheckout(rest());
    if (!located || owner.kind !== "view" || owner.workspace !== checkout?.id) return;
    if (located.area.active !== displayId || owner.areaId !== located.area.id) {
      // Clicking a background X borrows native keyboard response even when
      // preventDefault keeps the shell's DOM focus. Give the visible page back.
      const inputArea = findArea(frame.layout.root, owner.areaId);
      const page = inputArea?.displays.find((display) => display.id === inputArea.active && display.kind === "browser");
      if (page) focusBrowserDisplay(workspaceKey(frame.workspace), page.id);
      return;
    }
    const revision = keyboardInputRevision();
    const workspace = workspaceKey(frame.workspace);
    const errorAt = rest()?.status?.last_error?.occurred_at;
    const finish = () => { stop(); if (stopCloseFocus === finish) stopCloseFocus = null; };
    // One pending close follow, ended on removal, newer input, leaving the
    // Workspace or disconnect. The core alone selects the MRU replacement.
    const stop = useShellStore.subscribe((next) => {
      const view = workspaceViewOf(next.rest);
      if (keyboardInputRevision() !== revision || !view || workspaceKey(view) !== workspace || next.connection !== "live" || next.rest?.status?.last_error?.occurred_at !== errorAt) {
        finish();
        return;
      }
      if (!view.layout || locateDisplay(view.layout.root, displayId)) return;
      finish();
      requestAnimationFrame(() => {
        if (keyboardInputRevision() !== revision) return;
        const current = workspaceViewOf(rest());
        if (!current?.layout || workspaceKey(current) !== workspace) return;
        const area = findArea(current.layout.root, located.area.id) ?? findArea(current.layout.root, current.layout.active_area);
        const screen = document.querySelector<HTMLElement>(`[data-workspace-screen="${CSS.escape(checkout.id)}"]`);
        if (current.layout.display_count > 0 && area) {
          const element = screen?.querySelector<HTMLElement>(`[data-view-area-id="${CSS.escape(area.id)}"]`);
          const page = element?.querySelector<HTMLElement>("[data-browser-slot]")?.dataset.browserSlot;
          if (page) focusBrowserDisplay(workspace, page);
          else {
            const content = element?.querySelector<HTMLElement>('.cm-content');
            if (content) content.focus({ preventScroll: true });
            else ui().setViewFocusRequest({ workspace, areaId: area.id, revision });
          }
        } else if (current.open && current.explorer) {
          screen?.querySelector<HTMLElement>("[data-explorer-tree]")?.focus({ preventScroll: true });
        } else {
          const pane = useShellStore.getState().focusedPaneId;
          if (pane && screen?.querySelector(`[data-pane-view="${CSS.escape(pane)}"]`)) focusTerminal(pane);
        }
      });
    });
    stopCloseFocus = finish;
  };

  const closeView = (displayId: string) => {
    const frame = frameFor("close");
    if (!frame) return;
    const located = locateDisplay(frame.layout.root, displayId);
    if (!located) return diagnostic(`view_layout close: ${displayId} is not open`);
    const state = useShellStore.getState();
    const tab = editorTabFor(state.editor, located.display.tab_id);
    if (!tab || tab.kind !== "file") {
      followViewClose(frame, displayId);
      if (viewLayout(frame, { action: "close", display_id: displayId }) === false) stopCloseFocus?.();
      return;
    }
    const last = displaysOfDocument(frame.layout.root, tab.id).length === 1;
    const document = state.documents[tab.id] ?? null;
    const carries = documentCloseCarries({ draft: latestDraft(tab.id), document, dirty: tab.dirty });
    if (carries.kind === "unloaded" && last) {
      ui().showNotice({
        level: "important",
        text: translate("shell.unloadedChanges", { name: tab.label }),
        refreshable: false,
        dontSave: { workspace: frame.workspace, displayId },
      });
      return;
    }
    const pending = carries.kind === "save" ? { tab_id: tab.id, path: tab.path, contents_utf8: carries.contents } : null;
    followViewClose(frame, displayId);
    if (last) watchDocumentClose(tab, { workspace: frame.workspace, displayId }, pending, document);
    if (viewLayout(frame, { action: "close", display_id: displayId, ...(pending ? { pending_save: pending } : {}) }) === false) stopCloseFocus?.();
  };

  /**
   * Close all views (with-hide/hide issue 3988): the strip's tabs close in one
   * event. Documents with unsaved work are not named, and the core keeps any
   * it knows of, so nothing here is saved, dropped or asked about.
   */
  const closeAllViews = (displayId: string) => {
    const frame = frameFor("close_many");
    if (!frame) return;
    const { ids, unavailable } = stripToClose(frame, displayId);
    if (unavailable !== null) return diagnostic(`view_layout close_many: ${unavailable}`);
    const front = locateDisplay(frame.layout.root, displayId)?.area.active;
    followViewClose(frame, ids.find((id) => id === front) ?? ids[0]!);
    if (viewLayout(frame, { action: "close_many", display_ids: ids }) === false) stopCloseFocus?.();
  };

  /**
   * The operator's explicit Don't save (contract 4.1): the view closes, and
   * with it its document without the unsaved text, on the Workspace the
   * close was asked on. A copy stored in this browser stays a recovery item.
   */
  const closeViewWithoutSaving = (target: { workspace: ViewWorkspace; displayId: string }) => {
    ui().dismissNotices((notice) => notice.dontSave?.displayId === target.displayId);
    const frame = frameNow();
    if (frame && workspaceKey(frame.workspace) === workspaceKey(target.workspace)) followViewClose(frame, target.displayId);
    if (dispatch({ schema_version: 2, kind: "view_layout", payload: viewLayoutPayload(target.workspace, { action: "close", display_id: target.displayId, discard: true }) }) === false) stopCloseFocus?.();
  };

  /** A preview display becomes an ordinary one (B2): the named one, or the active one. */
  const keepViewOpen = (displayId?: string) => {
    const frame = frameNow();
    if (!frame) return;
    const located = displayId ? locateDisplay(frame.layout.root, displayId) : activeDisplay(frame.layout);
    if (!located?.display.preview) return;
    viewLayout(frame, { action: "keep_open", display_id: located.display.id });
  };

  /** Selects a file in the OS file manager through the desktop host; refusals are the host's to log. */
  const revealExternal = (path: string) => {
    const bridge = hostBridge();
    if (!bridge) return diagnostic("reveal externally: this host has no file manager");
    bridge.revealPath(path);
  };

  /** Hands a file of this computer to its default application through the desktop host (a bot room's file head, frame 3). */
  const openInApp = (path: string) => {
    const bridge = hostBridge();
    if (!bridge) return diagnostic("open in another app: this host cannot open a path");
    bridge.openPath(path);
  };

  /** Opens a folder of this computer as a VS Code window through the desktop host; its outcome is the host's to log (B16). */
  const openInEditor = (path: string) => {
    const bridge = hostBridge();
    if (!bridge) return diagnostic("open in VS Code: this host has no desktop app");
    bridge.openInEditor(path);
  };

  /** Shows the Explorer with a file's row unfolded and selected; nothing is opened and the viewing column stays (lane-two-columns B8). */
  const revealInExplorer = (path: string) => {
    setWorkspaceView({ reveal: path });
    ui().setExplorerSelection(path);
  };

  /** One command of a display's tab menu, its area's overflow menu or the palette (B11, B20). */
  const runViewMenu = (id: ViewMenuId, displayId: string) => {
    const frame = frameFor(id);
    const located = frame ? locateDisplay(frame.layout.root, displayId) : null;
    if (!frame || !located) return diagnostic(`view menu ${id}: ${displayId} is not open`);
    const edge = menuEdge(id);
    if (id === "keep_open") return keepViewOpen(displayId);
    if (id === "copy_path") {
      const outside = located.display.external ? useExternalStore.getState().described[located.display.external.grant]?.path : undefined;
      const text = located.display.kind === "browser" ? (located.display.url ?? "") : located.display.kind === "external" ? (outside ?? "") : located.display.path;
      return void board.write(text, "view path");
    }
    if (id === "select_in_tree") return revealInExplorer(located.display.path);
    if (id === "reveal_external") return revealExternal(located.display.path);
    if (id === "close_view") return closeView(displayId);
    if (id === "close_all_views") return closeAllViews(displayId);
    if (!edge) return;
    if (id.startsWith("split_")) return splitView(displayId, located.area.id, edge);
    const target = findArea(frame.layout.root, neighbourArea(frame.layout.root, located.area.id, edge) ?? "");
    if (!target) return diagnostic(`view menu ${id}: no view area lies ${edge} of ${located.area.id}`);
    moveView(displayId, target.id, target.displays.length);
  };

  /**
   * The View area commands (PRD cmdk-navigation D-05): focus to the next or
   * previous area, or grow or shrink the one in use. One that cannot run now
   * is not sent and says why in the diagnostic log.
   */
  const runViewArea = (step: ViewAreaStep) => {
    const frame = frameFor(step);
    if (!frame) return;
    const drawn = drawnViews();
    const reason = viewAreaStepUnavailable(frame.layout, drawn, step);
    if (reason) return diagnostic(`view area ${step}: ${reason}`);
    if (step === "focus_next" || step === "focus_previous") {
      const next = adjacentInOrder(frame.layout.root, frame.layout.active_area, step === "focus_next" ? 1 : -1);
      if (next) focusViewArea(next.id);
      return;
    }
    const target = resizeTarget(frame.layout, drawn?.geometry ?? null, step === "grow");
    if ("ratio" in target) resizeViewSplit(target.splitId, target.ratio);
  };

  const createTab = (areaId?: string) => {
      const view = workspaceViewOf(rest());
      if (view?.agent_layout?.groups) {
        agentGroup({ device_id: view.device_id, path: view.path }, view.agent_layout.group_id ?? null, { action: "new_tab", terminal: true, ...(areaId ? { area_id: areaId } : {}) });
        return;
      }
      if (remoteContext(rest())) {
        const host = remoteHost("shell.command.newTab");
        if (!host) return;
        const checkout = host.view?.checkout;
        if (!checkout) return diagnostic("create_tab: the remote device has no workspace open");
        sendRemote(host.targetId, { action: "create_tab", workspace_id: checkout.workspace_id, checkout_id: checkout.id, cwd: checkout.path, label: checkout.next_tab_label });
        return;
      }
      const here = current();
      if (!here) return diagnostic("create_tab: no focused checkout");
      const requestId = remoteRequestId();
      dispatch({
        schema_version: 2,
        kind: "create_tab",
        payload: { workspace_id: here.checkout.workspace_id, checkout_id: here.checkout.id, label: here.checkout.next_tab_label, request_id: requestId, ...(areaId ? { area_id: areaId } : {}) },
      });
      armKeyTarget(requestId);
    };

  const closeTab = (tabId: string) => {
      const frame = areaFrame("agent");
      if (frame?.layout.drafts?.includes(tabId)) {
        const request = agentGroup(frame.workspace, frame.layout.group_id ?? null, { action: "close_draft", tab_id: tabId });
        useInlineStarts.getState().noteClose(request, frame.workspace.device_id, frame.workspace.path, tabId);
        return;
      }
      if (remoteContext(rest())) {
        const host = remoteHost("shell.command.closeTab");
        if (!host) return;
        const tab = host.view?.checkout.tabs.find((row) => row.id === (tabId ?? host.view?.tab?.id));
        if (!tab?.id) return diagnostic("close_tab: no visible remote tab");
        requestClose("tab", tab.id, tab.panes, host.targetId);
        return;
      }
      const here = current();
      const id = tabId ?? here?.tab?.id;
      if (!here || !id) return diagnostic("close_tab: no visible tab");
      const tab = here.checkout.tabs.find((row) => row.id === id);
      requestClose("tab", id, tab?.panes ?? [], null);
    };

  const agentGroup = (workspace: ViewWorkspace, groupId: string | null, action: { action: string } & Record<string, unknown>, requestId = remoteRequestId()) => {
    if (["select", "create", "new_tab", "move", "dissolve", "undo"].includes(action.action)) {
      const checkout = catalogWorkspaces(rest()).filter((project) => project.device_id === workspace.device_id).flatMap((project) => project.checkouts).find((checkout) => checkout.path === workspace.path);
      if (checkout) beginOpening({ checkoutId: checkout.id, deviceId: workspace.device_id, path: checkout.path, workspaceId: checkout.workspace_id });
    }
    useGroupFeedback.setState({ request: { workspace, id: requestId } });
    dispatch({ schema_version: 2, kind: "agent_group", payload: { workspace, group_id: groupId, request_id: requestId, ...action } });
    if (action.action === "new_tab" && action.terminal === true && workspace.device_id === localDeviceId(rest())) armKeyTarget(requestId);
    return requestId;
  };
  const agentLayout = (action: { action: string } & Record<string, unknown>) => {
    const frame = areaFrame("agent");
    if (!frame) return diagnostic("agent_layout: no Agent areas are drawn");
    dispatch({ schema_version: 2, kind: "agent_layout", payload: { workspace: frame.workspace, group_id: frame.layout.group_id ?? null, ...action } });
  };
  const runAgentCommand = (command: AgentCommand, tabId?: string) => {
    const frame = areaFrame("agent");
    if (!frame) return;
    const id = tabId ?? activeAgentDisplay(frame.layout)?.display.id;
    // The area steps are the keyboard's and name no tab; every other command is a tab menu's.
    const step = command === "focus_next" || command === "focus_previous" || command === "grow" || command === "shrink" ? (command as AgentAreaStep) : null;
    if (step) {
      if (agentAreaStepUnavailable(frame, step)) return;
    } else {
      const entry = tabId ? agentMenu(frame, tabId).find((row) => row.id === command) : undefined;
      if (!entry || entry.unavailable) return;
    }
    if (command === "new_tab") return createTab(id ? locateAgentTab(frame.layout.root, id)?.area.id : undefined);
    if (command === "focus_next" || command === "focus_previous") {
      const area = adjacentAgentArea(frame.layout.root, frame.layout.active_area, command === "focus_next" ? 1 : -1);
      if (area) agentLayout({ action: "focus_area", area_id: area.id });
      return;
    }
    if (command === "grow" || command === "shrink") {
      const target = resizeAgentTarget(frame.layout, frame.geometry, command === "grow", AGENT_WORDS);
      if (!("reason" in target)) agentLayout({ action: "resize", split_id: target.splitId, ratio: target.ratio });
      return;
    }
    if (!id) return;
    const located = locateAgentTab(frame.layout.root, id);
    if (!located) return;
    if (command.startsWith("split_")) agentLayout({ action: "split", tab_id: id, area_id: located.area.id, edge: command.slice(6), request_id: remoteRequestId() });
    if (command.startsWith("move_")) {
      const area = neighbourAgentArea(frame.layout.root, located.area.id, command.slice(5) as AgentEdge);
      if (area) agentLayout({ action: "move", tab_id: id, area_id: area, index: findAgentArea(frame.layout.root, area)?.displays.length ?? 0 });
    }
    if (command === "copy_name") {
      const checkout = remoteContext(rest()) ? remoteView(remoteContext(rest())!.session, rest()?.workspace_view)?.checkout : current()?.checkout;
      const label = checkout?.strip.find((row) => row.source_id === id)?.label;
      if (label) void board.write(label, "tab name");
    }
    if (command === "close_tab") closeTab(id);
  };

  return {
    dispatch,
    revealAncestors,
    taskIdNow,

    openSettings(tab: SettingsTab = "general") {
      ui().openSettings(tab);
    },

    /**
     * The gear beside the rail, which is this window's: while a paired
     * machine's screen stands in front it opens that screen's Settings, as ⌘,
     * does (PRD device-connect-iroh B20), else this window's own.
     */
    openSettingsInFront() {
      const settings = hostBridge()?.remoteScreens?.settings;
      if (ui().remoteScreen !== null && settings) return settings();
      this.openSettings();
    },

    /** 확인하기 on an install an agent asked for: its confirm in Settings › 스킬·MCP. */
    openStoreAsk(id: string) {
      ui().openStoreAsk(id);
    },

    setAccent(hex: string) {
      updateUiState({ accent_hex: hex });
    },

    /** One typed event; the core owns the shared interface choice. */
    setInterfaceLanguage(language: InterfaceLanguage | null) {
      const payload = { language } satisfies InterfaceLanguageSetPayload;
      dispatch({ schema_version: 2, kind: "interface_language_set", payload });
    },
    /** One typed event; the core owns the choice and stores it (D-15). */
    setTheme(theme: ThemeChoice) {
      dispatch({ schema_version: 2, kind: "theme_set", payload: { theme } });
    },
    /** One typed event; the core owns where a plain click on a web link opens and stores it (Settings > General > Opening). */
    setLinkOpen(link_open: LinkOpenSetPayload["link_open"]) {
      const payload = { link_open } satisfies LinkOpenSetPayload;
      dispatch({ schema_version: 2, kind: "link_open_set", payload });
    },
    /** One typed event; the core owns the color theme and stores it (hide-color-theme D-08). */
    setColorTheme(color_theme: ColorThemeSetPayload["color_theme"]) {
      const payload = { color_theme } satisfies ColorThemeSetPayload;
      dispatch({ schema_version: 2, kind: "color_theme_set", payload });
    },

    /** One typed event; the core owns whether list rows and tabs draw the agent's logo (PRD agent-logo-view-mode D-07). */
    setAgentLogoMode(mode: AgentLogoMode) {
      const payload = { mode } satisfies AgentLogoModeSetPayload;
      dispatch({ schema_version: 2, kind: "agent_logo_mode_set", payload });
    },
    setPaneTurnRowMode(mode: PaneTurnRowMode) {
      const payload = { mode } satisfies PaneTurnRowModeSetPayload;
      dispatch({ schema_version: 2, kind: "pane_turn_row_mode_set", payload });
    },

    /** Sleep idle agents after `hours`; null is Never (PRD agent-sleep B2). */
    setAgentSleepAfter(hours: number | null) {
      dispatch({ schema_version: 2, kind: "agent_sleep_set", payload: { after_hours: hours } });
    },

    /** Sleep agent from the pane menu (B15). */
    sleepAgent(paneId: string) {
      dispatch({ schema_version: 2, kind: "agent_sleep", payload: { pane_id: paneId } });
    },

    /** `이어하기` on an agent its usage limit stopped: its conversation goes on in the account `profile` of its agent, `default` being the agent's own, or its work in that profile of the agent `agent`. */
    continueAgent(paneId: string, profile: string, agent?: string) {
      dispatch({ schema_version: 2, kind: "agent_continue", payload: { pane_id: paneId, profile, ...(agent ? { agent } : {}) } });
    },

    /** `자동 계정 전환` of `agent`, by its adapter's id: at its usage limit it goes on in the next account by itself, on every machine. */
    setAutoSwitch(agent: string, enabled: boolean) {
      dispatch({ schema_version: 2, kind: "auto_switch_set", payload: { op: "enable", agent, enabled } });
    },

    /** Keeps one profile of `agent` out of `자동 계정 전환`, or lets it in again. */
    skipAutoSwitch(agent: string, profile: string, skipped: boolean) {
      dispatch({ schema_version: 2, kind: "auto_switch_set", payload: { op: "skip", agent, profile, skipped } });
    },

    /**
     * Done on a person's turn (PRD ask-human B18): the core sends the agent
     * that declared `declaration` one letter and takes the declaration down;
     * a repeat from any surface finds nothing standing and sends nothing.
     */
    finishHumanTurn(declaration: string) {
      dispatch({ schema_version: 2, kind: "human_turn_done", payload: { declaration } satisfies HumanTurnDonePayload });
    },

    /**
     * `세션 보관` (PRD session-archive B5-B7): a session that is not working,
     * or waits on the operator, goes at once; one with work running asks
     * first with what is working.
     */
    archiveSession(paneId: string) {
      const byPane = agentsByPane(allPaneAgents(useShellStore.getState().agents, rest()?.status?.remote));
      const root = byPane.get(paneId);
      if (root && archiveWorking(root, byPane).length > 0) return ui().setPendingArchive({ paneId });
      closeAfterDrafts([paneId], { kind: "archive", paneId, confirmed: false });
    },
    /** 작업 멈추고 보관: the confirmation the working session asked for (B6). */
    confirmArchive() {
      const pending = ui().pendingArchive;
      if (!pending) return;
      ui().setPendingArchive(null);
      closeAfterDrafts([pending.paneId], { kind: "archive", paneId: pending.paneId, confirmed: true });
    },
    cancelArchive() {
      ui().setPendingArchive(null);
    },
    /** 이어가기: the archived root and its descendants, or the one member named (B21, B24). */
    resumeArchived(archiveId: string, sessionId?: string) {
      dispatch({ schema_version: 2, kind: "archive_resume", payload: { archive_id: archiveId, ...(sessionId ? { session_id: sessionId } : {}) } });
    },
    /** 상태 확인 after a restart left an archive or a resume unknown (B34). */
    checkArchived(archiveId: string) {
      dispatch({ schema_version: 2, kind: "archive_check", payload: { archive_id: archiveId } });
    },
    /** 보관함에서 지우기…: asks first (B28). */
    deleteArchived(archiveId: string) {
      ui().setPendingArchiveDelete({ id: archiveId });
    },
    confirmArchiveDelete() {
      const pending = ui().pendingArchiveDelete;
      if (!pending) return;
      ui().setPendingArchiveDelete(null);
      dispatch({ schema_version: 2, kind: "archive_delete", payload: { archive_id: pending.id } });
    },
    keepArchived() {
      ui().setPendingArchiveDelete(null);
    },

    /**
     * Fork agent (`tab`) and Fork agent to the side (`side`) from the pane menu: a
     * new execution of this agent's conversation, the operator's own root, which
     * takes the keyboard. Keys typed before its agent starts wait for it.
     */
    forkPane(paneId: string, placement: ForkPlacement) {
      const requestId = remoteRequestId();
      dispatch({ schema_version: 2, kind: "fork_pane", payload: { pane_id: paneId, placement, origin: "operator", request_id: requestId } });
      armKeyTarget(requestId);
    },

    /** Wake agent and Retry resume the conversation; Start new session is `fresh` (B12, B14). */
    wakeAgent(paneId: string, fresh = false) {
      dispatch({ schema_version: 2, kind: "agent_wake", payload: { pane_id: paneId, fresh } });
    },

    /** A closed pane has no input/focus address. Wake the saved conversation explicitly. */
    wakeSleepingSession(sleepId: string) {
      dispatch({ schema_version: 2, kind: "wake_sleeping_session", payload: { sleep_id: sleepId } });
    },

    checkSleepingSession(sleepId: string) {
      dispatch({ schema_version: 2, kind: "check_sleeping_session", payload: { sleep_id: sleepId } });
    },

    /** Reopen a pane Hide cannot hear, in place and on the same conversation (the Not connected popover, B29). */
    reopenPane(paneId: string) {
      dispatch({ schema_version: 2, kind: "pane_reopen", payload: { pane_id: paneId } });
    },

    /** Turn off Codex's shared server on one machine (the core's own node id for this Mac), the popover's secondary link (B30). */
    turnOffCodexSharedServer(deviceId: string) {
      dispatch({ schema_version: 2, kind: "codex_daemon_disable", payload: { device_id: deviceId } });
    },

    setFontSize(size: number) {
      updateUiState({ font_size: size });
    },

    setTerminalFontSize(size: number) {
      updateUiState({ terminal_font_size: size });
    },

    /** General's Terminal font, trimmed; empty returns every terminal to the `--font-mono` token. */
    setTerminalFontFamily(family: string) {
      updateUiState({ terminal_font_family: family.trim() });
    },

    /** The width a sidebar drag or its reset lands on, sent once per gesture (PRD sidebar-typography D-09). */
    setSidebarWidth(width: number) {
      updateUiState({ sidebar_width: width });
    },

    /** `host`'s pane chords, replaced as a whole; the other host's set is untouched. */
    setPaneShortcuts(host: HostKind, bindings: Record<string, string>) {
      updateUiState(host === "electron" ? { shortcut_bindings: bindings } : { browser_shortcut_bindings: bindings });
    },

    /** The relay is down or refused: try it again now rather than at the next backoff. */
    retryMobile() {
      dispatch({ schema_version: 2, kind: "mobile_retry", payload: {} });
    },
    /** Settings › Devices open or closed on this machine's own window: hided sends the `mobile` frame while it is open; a code is made only by the QR window. */
    observeMobile(observing: boolean) {
      dispatch({ schema_version: 2, kind: "mobile_observe", payload: { observing } });
    },
    /** The QR window: hided makes one pairing code and shows it in the `mobile` frame (PRD settings-cleanup B58). */
    showMobileCode() {
      dispatch({ schema_version: 2, kind: "mobile_show_code", payload: {} });
    },
    /** The QR window closed: the code leaves the frame. */
    hideMobileCode() {
      dispatch({ schema_version: 2, kind: "mobile_hide_code", payload: {} });
    },
    revokePhone(phoneId: string) {
      dispatch({ schema_version: 2, kind: "mobile_revoke", payload: { phone_id: phoneId } });
    },
    /** The name this computer shows a phone under; an empty name takes it back to the one it paired with. */
    renamePhone(phoneId: string, name: string) {
      dispatch({ schema_version: 2, kind: "mobile_rename", payload: { phone_id: phoneId, name } });
    },
    /**
     * One thing the operator does about pairing this machine with another
     * Hide (PRD device-connect-iroh B1-B3, B24-B26, B50): hided's pairing
     * answers it for this window alone, and what changed comes back in the
     * `pairing` frame and the snapshot's paired machines.
     */
    pairing(verb: PairingVerb, payload: Record<string, unknown> = {}) {
      dispatch({ schema_version: 2, kind: `pairing_${verb}`, payload });
    },
    revokeAccess(id: string) {
      dispatch({ schema_version: 2, kind: "access_revoke", payload: { id } });
    },
    /** Takes back a bot the operator made that no program joined yet; its code joins nothing more. */
    cancelAccessInvite(id: string) {
      dispatch({ schema_version: 2, kind: "access_invite_cancel", payload: { id } });
    },
    setPushMode(mode: "app_closed" | "always") {
      dispatch({ schema_version: 2, kind: "mobile_push_mode", payload: { mode } });
    },
    observeAgents(observing: boolean) {
      dispatch({ schema_version: 2, kind: "ai_settings", payload: { observing } });
    },
    /**
     * Whether this window holds the keyboard, on the Workspace screen or with Desk's desk drawn, so the View in front of
     * it is seen (PRD unseen-agent-views D-07; 한눈에). Another machine's page of this one says it as any window does:
     * hided holds it on that view's seat, as the view's keyboard and never this machine's windows' (ADR 0063).
     */
    noteWindowFocus(screen: "workspace" | "desk" | null) {
      dispatch({ schema_version: 2, kind: "window_focus", payload: screen ? { focused: true, screen } : { focused: false } });
    },
    /**
     * The room this window shows (`deskSides.ts`): the core keeps its right side for its bot, the panel's tab with it,
     * and brings the desk of its thread in front (`desk_front`).
     */
    noteDeskFront({ bot, thread, desk, tab }: DeskRoomSide) {
      // A session no longer stands at the right (operator decision 2026-12-09, thread #66), so the side names none.
      dispatch({ schema_version: 2, kind: "desk_front", payload: { bot, thread, session: null, from: null, ...(desk === undefined ? {} : { desk }), ...(tab === undefined ? {} : { tab }) } });
    },
    /** The bot's conversation and the thread this window draws (`windowThread.ts`): the core reads both while they show. */
    noteShownTalk({ thread, conversation }: ShownTalk) {
      dispatch({ schema_version: 2, kind: "window_thread", payload: { thread, conversation } });
    },
    /** Which machine's screen this window shows, told to a new connection, which has heard nothing yet (`windowScreen.ts`). */
    noteWindowScreen() {
      tellWindowScreen(true);
    },
    /** What this window shows may have changed outside an action (a snapshot, a screen's page): told when it did. */
    followWindowScreen() {
      tellWindowScreen();
    },
    /** A paired machine's screen says which pane of another machine's work its page shows now (D-55). */
    noteRemoteShowing(device: string, shown: ShownGuestPane | null) {
      ui().setRemoteShowing(device, shown);
      tellWindowScreen();
    },
    /**
     * Shows `device`'s screen in this window, or this machine's own with
     * null, and runs `then`, the action's own events, before the daemon is
     * told which screen shows; the one way to enter or leave another
     * computer's screen.
     */
    showScreen(device: string | null, then?: () => void) {
      showScreen(device, then);
    },
    /** Whether this page shows the request view; while one does, the core re-reads running checks (PRD overview-request-view D-32). */
    observeRequestView(observing: boolean) {
      dispatch({ schema_version: 2, kind: "request_view", payload: { observing } });
    },
    /** A finished row opened in the request view: the pane is read, the focus stays (D-29). */
    openResult(paneId: string) {
      dispatch({ schema_version: 2, kind: "overview_open_result", payload: { pane_id: paneId } });
    },

    /**
     * Whether the window is on screen and whether the Weekly Usage popover is
     * open, the two hints the core's usage timer reads. They ride the UI-state
     * event, which replaces the whole state, so they go with its echo.
     */
    setUsagePin(payload: UsagePinSetPayload) {
      dispatch({ schema_version: 2, kind: "usage_pin_set", payload: { ...payload } });
    },
    setUsageHidden(payload: UsageHiddenSetPayload) {
      dispatch({ schema_version: 2, kind: "usage_hidden_set", payload: { ...payload } });
    },
    observeUsage(hints: UiStateUsageHints) {
      updateUiState(hints);
    },

    /** Runs on is `item` on its device (null: the core's own machine); with `model`, that item's model, wherever it runs (PRD agent-profiles-phase2 D-07). */
    chooseAi(item: AiItemRef, model?: string) {
      const named = { provider: item.provider, ...(item.profile ? { profile: item.profile } : {}) };
      dispatch({ schema_version: 2, kind: "ai_settings", payload: model === undefined ? { ...named, device: item.device } : { ...named, model } });
    },
    /** Gives an item's model back to Hide (`알아서`): each piece of work is asked of the model that fits it. */
    chooseAiModelAuto(item: AiItemRef) {
      dispatch({ schema_version: 2, kind: "ai_settings", payload: { provider: item.provider, ...(item.profile ? { profile: item.profile } : {}), model_auto: true } });
    },
    /** Memory for every project, from its one-time notice or Settings › Hide AI; either answer also settles the notice. */
    setMemoryForAll(on: boolean) {
      dispatch({ schema_version: 2, kind: "ai_settings", payload: { memory: on } });
    },
    /** The `에이전트 요약` switch (PRD overview-request-view D-11): off, agent labels are neither asked for nor shown. */
    setAgentSummary(on: boolean) {
      dispatch({ schema_version: 2, kind: "ai_settings", payload: { agent_summary: on } });
    },
    /** The usage limit (PRD hide-ai-usage-limit D-01): a percent, or `"none"`; the core refuses a number outside 1 to 100. */
    setAiUsageLimit(limit: number | "none") {
      dispatch({ schema_version: 2, kind: "ai_settings", payload: { usage_limit: limit } });
    },
    /** Use Hide AI (PRD settings-cleanup D-14): off, no model is asked anything and the other Hide AI values stay stored. */
    setHideAiEnabled(on: boolean) {
      dispatch({ schema_version: 2, kind: "ai_settings", payload: { enabled: on } });
    },
    /** Adds an item at the end of "If <Runs on> can't answer" (D-16); another item of the Runs on agent may be one (PRD agent-profiles-phase2 B16). */
    addAiFallback(item: AiItemRef) {
      dispatch({ schema_version: 2, kind: "ai_settings", payload: { fallback_add: item.provider, ...(item.profile ? { profile: item.profile } : {}), device: item.device } });
    },
    removeAiFallback(item: AiItemRef) {
      dispatch({ schema_version: 2, kind: "ai_settings", payload: { fallback_remove: item.provider, ...(item.profile ? { profile: item.profile } : {}) } });
    },

    /** Reinstall on a machine's row repairs every part that needs it; a hook row names its one part. */
    reinstallKit(deviceId: string, components?: KitComponentId[], agents?: string[]) {
      dispatch({
        schema_version: 2,
        kind: "kit_reinstall",
        payload: { device_id: deviceId, ...(components ? { components } : {}), ...(agents ? { agents } : {}) },
      });
    },

    /**
     * The wizard's first step, Continue: the agents left on are switched on
     * here and on every device that waits for the choice; once the choice is
     * answered, only the agents whose switch changed move (B45). The core
     * moves the wizard on when this Mac's kit pass lands, and `finish` ends
     * it there, a browser tab's whole wizard (B26).
     */
    applyAgentOnboarding(agents: string[], finish = false) {
      dispatch({ schema_version: 2, kind: "agent_onboarding_apply", payload: { agents, finish } });
    },

    /**
     * The operator left the wizard's step `from` (Continue, Not now, Skip for now, a project added); the core moves only the step on screen.
     * `notifications` is the desktop switch the notification step leaves with: on for Continue on a Mac that already allows Hide (B16),
     * off for Not now (B21), absent to leave it as it is. The agent step leaves this way only while this Mac's pass is refused: the
     * wizard closes with the question unanswered.
     */
    advanceFirstRun(from: "agents" | "devices" | "notifications" | "project", notifications?: boolean) {
      dispatch({ schema_version: 2, kind: "first_run_advance", payload: notifications === undefined ? { from } : { from, notifications } });
    },
    backFirstRun(from: "devices" | "notifications" | "project") {
      dispatch({ schema_version: 2, kind: "first_run_back", payload: { from } });
    },
    /**
     * The operator's answer to moving this machine's Herdr save into Hide's own engine (PRD engine-bundle-4-herdr-removal): `move`
     * stops Hide's Herdr and moves its session, `import` imports a save read only, `look` reads it again, `continue` closes the
     * last move's result. One press is one event; a second press while a move runs is the same move. `device` names a
     * device's save (B18); absent, it is this machine's.
     */
    herdrImport(action: "import" | "look" | "continue", device?: string) {
      dispatch({ schema_version: 2, kind: "herdr_import", payload: device === undefined ? { action } : { action, device } });
    },
    saveFirstRunDraft(draft: { agents?: string[]; devices?: string[]; project_device?: string; project_form?: Partial<import("./snapshot").FirstRunProjectForm>; way?: import("./snapshot").FirstRunWay | null }) {
      dispatch({ schema_version: 2, kind: "first_run_draft", payload: draft });
    },
    listMachineProfiles() {
      dispatch({ schema_version: 2, kind: "machine_profiles_list", payload: {} });
    },
    connectMachineProfile(profileId: string) {
      dispatch({ schema_version: 2, kind: "machine_profile_connect", payload: { profile_id: profileId, host_consent: true } });
    },
    /** The Devices step went away: the sign-ins its own Connect started end, as a closed screen's do (B8). */
    withdrawFirstRunSignIns() {
      dispatch({ schema_version: 2, kind: "first_run_sign_in_withdraw", payload: {} });
    },

    /** Needs You, with an optional Done choice for the reopened wizard's Not now. */
    setProductAnalytics(enabled: boolean) {
      dispatch({ schema_version: 2, kind: "product_analytics_set", payload: { enabled } });
    },
    setRailCounts(shown: boolean) {
      dispatch({ schema_version: 2, kind: "rail_counts_set", payload: { shown } });
    },
    setDesktopNotifications(enabled: boolean) {
      dispatch({ schema_version: 2, kind: "desktop_notifications_set", payload: { enabled } });
    },

    /** A screen's one-line introduction was shown, so it is not shown again (B43). */
    markScreenIntroSeen(screen: ScreenIntro) {
      dispatch({ schema_version: 2, kind: "screen_intro_seen", payload: { screen } });
    },

    /** This desktop window shows the notices of 내 차례, or stops; hided rings this computer only while one does. */
    wantAgentNotices(wanted: boolean) {
      dispatch({ schema_version: 2, kind: "desktop_notices", payload: { wanted } });
    },

    reportComputerUse(inUse: boolean, idleSeconds?: number) {
      const idle = idleSeconds === undefined ? {} : { idle_seconds: Math.max(0, Math.floor(idleSeconds)) };
      dispatch({ schema_version: 2, kind: "desktop_activity", payload: { in_use: inUse, ...idle } satisfies DesktopActivityPayload });
    },

    /** An agent's switch on its machine's row (agent adapters): its skill and hook go in or come out. */
    setKitAgent(deviceId: string, agent: string, enabled: boolean) {
      dispatch({ schema_version: 2, kind: "kit_agent_set", payload: { device_id: deviceId, agent, enabled } });
    },

    /** An agent's 권한 on its machine's row: full access, the CLI's own questions, or options the operator typed. */
    setAgentPermission(deviceId: string, agent: string, permission: { mode: "full" | "ask" } | { mode: "custom"; text: string }) {
      dispatch({ schema_version: 2, kind: "agent_permission_set", payload: { device_id: deviceId, agent, ...permission } });
    },

    /**
     * One change to a machine's agent profiles (PRD agent-profiles B1-B13,
     * B26-B28). The core checks it as `hide agent profile` is checked and
     * answers in `status.agent_profile_answer` under `requestId`.
     */
    changeAgentProfile(deviceId: string, requestId: string, change: import("./agentProfiles").ProfileChange) {
      dispatch({ schema_version: 2, kind: "agent_profile_change", payload: { device_id: deviceId, request_id: requestId, change } });
    },

    /** Signs a new account of `agent` in by the agent's own sign-in in the browser; `account_sign_in` with this request id says how it goes. */
    startAccountSignIn(deviceId: string, requestId: string, agent: string, away: boolean) {
      dispatch({ schema_version: 2, kind: "agent_account_sign_in", payload: { op: "start", request_id: requestId, device_id: deviceId, agent, away } });
    },

    /** The code the sign-in's page gave, for an account made on another machine than this window's. */
    pasteAccountSignInCode(requestId: string, code: string) {
      dispatch({ schema_version: 2, kind: "agent_account_sign_in", payload: { op: "code", request_id: requestId, code } });
    },

    /** Lets go of that sign-in: one that waits ends, and an account with no name yet is removed. */
    endAccountSignIn(requestId: string) {
      dispatch({ schema_version: 2, kind: "agent_account_sign_in", payload: { op: "end", request_id: requestId } });
    },

    /**
     * Changes to one machine's store of skills and MCP items, in order (PRD
     * skill-mcp-manager): a switch, an install, a delete, an undo, a take-over,
     * an update. The core answers in `status.store_answers` under `requestId`.
     */
    changeStore(deviceId: string, requestId: string, changes: import("./snapshot").StoreChange[]) {
      dispatch({ schema_version: 2, kind: "kit_store", payload: { device_id: deviceId, request_id: requestId, changes } });
    },

    /**
     * The operator's answer to an install or update an agent asked for (B32):
     * `confirm` false declines it; an MCP's key values typed on the confirm
     * travel only in this event, to the machine's store.
     */
    answerStoreAsk(id: string, confirm: boolean, detail: { names?: string[]; keys?: Record<string, string> } = {}) {
      dispatch({ schema_version: 2, kind: "store_ask_answer", payload: { id, confirm, ...detail } });
    },

    /** A tab showing the kit opened: this Mac's parts are read once. */
    checkKit() {
      dispatch({ schema_version: 2, kind: "kit_check", payload: {} });
    },

    /** Add device opened: hided reads the account's ssh config Hosts once and publishes `status.ssh_hosts`. */
    listSshHosts() {
      dispatch({ schema_version: 2, kind: "ssh_hosts_list", payload: {} });
    },
    /** Settings › Agents opened: hided reads `~/.hide/agents` again and publishes `status.agent_definitions`. */
    readAgentDefinitions() {
      dispatch({ schema_version: 2, kind: "agent_definitions_read", payload: {} });
    },
    /** 빼기 on a definition file in Settings › Agents: the core moves it aside into `~/.hide/agents/removed/` and reads the folder again (mission-164). */
    removeAgentDefinition(file: string) {
      dispatch({ schema_version: 2, kind: "agent_definition_remove", payload: { file } });
    },
    /** 되돌리기 on the file 빼기 kept aside under the name `file`: it goes back into `~/.hide/agents`. */
    restoreAgentDefinition(file: string) {
      dispatch({ schema_version: 2, kind: "agent_definition_restore", payload: { file } });
    },
    /** 다시 시험 on an agent a definition file adds: its last failure is forgotten and it is read once more. */
    testAddedAgent(agent: string) {
      dispatch({ schema_version: 2, kind: "agent_added_test", payload: { agent } });
    },
    /**
     * 파일 열기 on a definition file: Settings closes and the file opens read-only where a file outside every project
     * does (`openOutsideFile`), in the Workspace or bot room in front, else in the system's own app.
     */
    openAgentFile(path: string) {
      ui().closeOverlay("settings");
      this.openOutsideFile({ real: path, kind: "file" }, null, null, "auto", linkHere("outside", false));
    },

    /** Adds an SSH device; the core gives it its id, its machine's own once it first connects. */
    registerDevice(label: string, alias: string, options: { hostConsent: boolean }) {
      dispatch({
        schema_version: 2,
        kind: "register_device",
        payload: { label, ssh_alias: alias, host_consent: options.hostConsent },
      });
    },

    /** Adds this PC's WSL distribution as a device with the same install consent (PRD wsl-device B4); the core names it `WSL <distro>`. */
    registerWslDevice(distro: string) {
      dispatch({ schema_version: 2, kind: "register_device", payload: { wsl_distro: distro, host_consent: true } });
    },

    /** Gives or withdraws the one consent for Hide's helper on a device (PRD S5.5 B50-B52). */
    setDeviceHostConsent(deviceId: string, allow: boolean) {
      dispatch({ schema_version: 2, kind: "device_host_consent", payload: { device_id: deviceId, allow } });
    },

    retryDeviceHost(deviceId: string) {
      dispatch({ schema_version: 2, kind: "device_host_retry", payload: { device_id: deviceId } });
    },

    /** The name this computer shows an SSH or WSL device under; a paired machine is renamed through `pairing("rename")`. */
    renameDevice(deviceId: string, name: string) {
      dispatch({ schema_version: 2, kind: "rename_device", payload: { device_id: deviceId, name } });
    },

    testDevice(deviceId: string) {
      dispatch({ schema_version: 2, kind: "test_device", payload: { device_id: deviceId } });
    },

    retryDevice(deviceId: string) {
      dispatch({ schema_version: 2, kind: "retry_connect", payload: { target_id: deviceId } });
    },

    /**
     * The operator's answer to what a device's ssh asks on its row (PRD
     * system-ssh-device-link B6-B8, B12): text for a masked question, accept
     * to trust a server or say yes, cancel to end the attempt. It names the
     * question it answers, so an answer to one ssh no longer asks reaches nothing.
     */
    answerDeviceSignIn(deviceId: string, question: number, reply: SignInReply) {
      dispatch({ schema_version: 2, kind: "device_sign_in", payload: { device_id: deviceId, question, ...reply } });
    },

    /**
     * A node's window ends or restores its link to the core on another machine (B16), or retries a link that stopped
     * on what only the operator can fix; the node's own daemon answers.
     */
    coreLink(action: "disconnect" | "reconnect" | "retry") {
      dispatch({ schema_version: 2, kind: "core_link", payload: { action } });
    },

    /** Answers what ssh asks the core link's dial on this window's connection notice (PRD system-ssh-device-link B33). */
    answerCoreLinkSignIn(question: number, reply: SignInReply) {
      dispatch({ schema_version: 2, kind: "core_link", payload: { action: "sign_in", question, ...reply } });
    },

    /**
     * The core closes the device's file tabs without saving, so every draft of
     * them this browser is still writing lands first and stays as a recovery
     * item (B26). A draft that could not be stored then (B44) would be lost
     * with its tab, so nothing is sent and its path is returned instead.
     */
    async removeDevice(deviceId: string): Promise<string[]> {
      const state = useShellStore.getState();
      const keys = (state.editor?.tabs ?? [])
        .filter((tab) => tab.device_id === deviceId)
        .map((tab) => tabBufferKey(state.daemon?.host_id, state.rest, tab))
        .filter((key): key is BufferKey => key !== null);
      await Promise.all(keys.map((key) => flushBuffer(key)));
      const flushed = useShellStore.getState();
      const unstored = unstoredDeviceDrafts(deviceId, flushed.editor?.tabs ?? [], flushed.bufferWarnings, draftExported(flushed.exportedDrafts, latestDraft));
      if (unstored.length > 0) {
        diagnostic(`remove_device: ${deviceId} kept because ${unstored.length} draft(s) could not be stored`);
        return unstored;
      }
      dispatch({ schema_version: 2, kind: "remove_device", payload: { device_id: deviceId } });
      return [];
    },

    /**
     * A rail tile (PRD home-device-rail D-09): that device in front. A device
     * Overview on screen follows the device, so the sidebar and the center
     * keep naming the same one.
     */
    focusDevice(deviceId: string) {
      // The window shows its own screen again, told once the device it chose is sent.
      showScreen(null, () => {
        const screen = ui().screen;
        // A device reached over SSH or WSL alone has none of these screens, which are the core's machine's (`directDevice.ts`).
        if ((screen?.kind === "desk" || screen?.kind === "missions" || screen?.kind === "automations") && directDevice(rest()?.navigator?.devices, deviceId)) {
          ui().setMissions({ deviceId: null });
          if (showDeviceWork(deviceId)) return;
        // The mission screen follows the rail to the device chosen (PRD mission-screen D-06).
        } else if (screen?.kind === "missions") {
          ui().setMissions({ deviceId: null });
        } else if (screen?.kind === "main" && screen.deviceId !== deviceId) {
          // The rail's choice replaces a device the Overview's own switch picked earlier (D-02, D-17).
          ui().setOverview({ deviceId: null, projectId: null, panel: null });
          ui().setScreen({ kind: "main", deviceId });
        }
        if (frontDeviceId(rest()) === deviceId) return;
        dispatch({ schema_version: 2, kind: "focus_device", payload: { device_id: deviceId } });
      });
    },

    /**
     * A computer tile or ⌥⌘n (PRD device-connect-iroh D-37, B17, B47): a
     * paired machine's own Hide screen where the desktop app can draw it,
     * else that device's part of this one. A paired machine with no device
     * here and no desktop to draw it is reached through Settings › Devices,
     * where its row is.
     */
    selectComputer(id: string) {
      const tile = computerTiles(rest()).find((row) => row.id === id);
      if (tile?.screen && hostBridge()?.remoteScreens) {
        showScreen(tile.screen.device_id);
        return;
      }
      if (tile?.screen && tile.screen.device_id === id && !rest()?.navigator?.devices?.some((device) => device.id === id)) {
        this.openSettings("devices");
        return;
      }
      this.focusDevice(id);
    },

    /** A paired computer's work on that computer's own screen (`handComputerWork`). */
    openComputerWork: handComputerWork,

    /**
     * Another computer's agent chosen here, by a row of that computer's own
     * work or the notice it handed over: that computer's screen comes
     * forward on the agent's pane, as an SSH device's agent opens on its
     * pane; `pane` is the pane that computer's core knows it by. Where no
     * screen of it can be drawn here (a browser tab, an older desktop app),
     * its tile comes forward as before.
     */
    openComputerAgent(deviceId: string, pane: string) {
      if (this.openComputerWork(deviceId, { op: "show", pane }) !== "handed") this.focusDevice(deviceId);
    },

    /** A line of a paired computer's 내 차례 no agent row carries, opened on that computer's screen as its notice opens there; its tile where none can be drawn. */
    openComputerLine(deviceId: string, line: OwnLine) {
      if (this.openComputerWork(deviceId, { op: "open", line }) !== "handed") this.focusDevice(deviceId);
    },

    /** Every entry point of Add device (the rail's `+`, the hidden rail's menu, Add project's Host list) opens the one dialog on its three choices (D-11; mission-127). */
    openAddDevice() {
      ui().openAddDevice();
    },

    /**
     * A Workspace chosen on All projects or an Overview, on any device (S6 B2, B21).
     * A Workspace on another device than the one in front is one event that
     * also brings its device forward, so a refusal moves neither. The screen
     * follows once the core has moved there (`opening`).
     */
    openWorkspace(deviceId: string, workspaceId: string, checkoutId: string, expanded?: FocusCheckoutPayload["expanded"], projectExpanded?: boolean) {
      const path =
        (deviceId === localDeviceId(rest()) ? rest()?.navigator?.workspaces : rest()?.status?.remote?.find((row) => row.target_id === deviceId)?.session?.workspaces)
          ?.flatMap((row) => row.checkouts)
          .find((row) => row.id === checkoutId)?.path ?? null;
      beginOpening({ checkoutId, deviceId, path, workspaceId, expanded });
      const front = frontDeviceId(rest());
      if (front === deviceId) return focusCheckout(workspaceId, checkoutId, expanded, projectExpanded);
      if (deviceId === localDeviceId(rest())) {
        dispatch({ schema_version: 2, kind: "focus_checkout", payload: { workspace_id: workspaceId, checkout_id: checkoutId, focus_device: true, ...(expanded === undefined ? {} : { expanded }), ...(projectExpanded === undefined ? {} : { project_expanded: projectExpanded }) } });
        return;
      }
      dispatch(withDeviceForward(remoteControl(deviceId, { action: "focus_workspace", workspace_id: workspaceId, checkout_id: checkoutId })));
    },

    followRelation,

    /**
     * A session pressed inside another session or a mission on a desk (the
     * list beside the desk, a pane head's children and plan chips, a name in
     * its conversation, a map's `터미널`; operator decision 2026-12-15): it
     * opens as a tab of the desk `at` names, by default `source`'s, whose
     * session stays where it is and which the tab belongs to. One already in
     * a tab on screen is gone to instead, since a pane shows in one place,
     * and so is one with no desk in front to open on, one no catalog lists,
     * and one with a screen of its own (an automation's run, Hide AI's).
     */
    openSessionBeside(source: string | null, target: string, at: import("./snapshot").DetailPlace = source ? { pane: source } : "here") {
      const state = useShellStore.getState();
      const agent = agentsByPane(allPaneAgents(state.agents, state.rest?.status?.remote)).get(target);
      if (homeOpening(state.rest, agent) || automationOpening(state.automations, agent)) return this.openListedAgent(target);
      const item = sessionItemOf(state.rest, state.agents, target);
      if (item && workspaceInFront() && !ui().overviewOpen && !paneInShownTab(state.rest, target)) return openDetail(item, at);
      if (source) followRelation(source, target, agent?.identity_label ?? target);
      else openAgent(target);
    },

    dismissOpening() {
      ui().setOpening(null);
    },

    /**
     * Asks the core to read a local Git project's pull requests and issues,
     * the tasks the sidebar's 태스크 list and the Overview's backlog draw; the core reads a project
     * once and keeps the answer, so asking again costs nothing (D-14).
     */
    readProjectTasks(workspaceId: string) {
      dispatch({ schema_version: 2, kind: "github_request", payload: { workspace_id: workspaceId, refresh: false } });
    },

    /**
     * Says the operator is looking at this local Git project; the core reads it
     * again when its last good answer is old, and shows no spinner for it.
     */
    lookAtProject(workspaceId: string) {
      dispatch({ schema_version: 2, kind: "github_request", payload: { workspace_id: workspaceId, refresh: false, look: true } });
    },

    /**
     * Says the operator's window came forward; the core fetches the repository
     * in front when its last fetch is older than a minute and lets a fetch
     * that stopped on a credential or the network try again (PRD git-freshness D-02).
     */
    lookForFetch() {
      dispatch({ schema_version: 2, kind: "fetch_look", payload: {} });
    },

    /**
     * `받기`: moves the checkout's branch to its upstream as Hide last fetched
     * it, fast-forward only, from the commit the header showed.
     */
    catchUpCheckout(deviceId: string, path: string, headSha: string) {
      dispatch({ schema_version: 2, kind: "checkout_catch_up", payload: { device_id: deviceId, path, head_sha: headSha } });
    },

    /** Reads each of these local Git projects' GitHub answer again (General's GitHub row, Check again). */
    refreshGithub(workspaceIds: readonly string[]) {
      for (const workspaceId of workspaceIds) dispatch({ schema_version: 2, kind: "github_request", payload: { workspace_id: workspaceId, refresh: true } });
    },

    /** Re-read a local Git project's checkout facts and pull requests when its Overview opens. */
    refreshProjectOverview(workspaceId: string) {
      dispatch({ schema_version: 2, kind: "overview_refresh", payload: { workspace_id: workspaceId } });
    },

    /**
     * A new tab in a checkout with the provider started in it (D-05); `terminal` is the tab alone. `prompt` is
     * the agent's first prompt, sent once it is ready, `model` a catalog id
     * (absent is the CLI's default), and `requestId` how the surface finds its
     * own answer among the core's receipts. A device's start names `deviceId`;
     * this machine's leaves it out.
     */
    startAgent(request: {
      target: { checkoutPath: string };
      deviceId?: string;
      provider: AgentKind;
      /** The model and effort chosen (`launchToSend`); null where the surface offers no choice of them. */
      launch: Launch | null;
      prompt?: string | null;
      requestId?: string;
      /** The profile the operator picked in the start panel; absent lets the core pick (PRD agent-profiles D-32). */
      profile?: string | null;
      tabTarget?: import("./agentLayout").AgentStartTarget;
      confirmOnly?: boolean;
      /** The operator's own to-do the agent is started on. */
      taskKey?: string;
      /** The session to resume instead of a new conversation (PRD link-graph B12); never with a prompt. */
      resumeSessionId?: string;
      resumeSessionPath?: string;
      /** False keeps the screen in front instead of bringing the started pane's Workspace forward (the start panel's `stay`). */
      present?: boolean;
    }) {
      if (request.present !== false && !request.tabTarget && request.requestId && !request.resumeSessionId) beginOpening({ startRequestId: request.requestId });
      dispatch({
        schema_version: 2,
        kind: "agent_start_in_checkout",
        payload: {
          checkout_path: request.target.checkoutPath,
          ...(request.deviceId ? deviceField(request.deviceId, localDeviceId(rest())) : {}),
          provider: request.provider,
          ...launchFields(request.launch),
          ...(request.prompt ? { prompt: request.prompt } : {}),
          ...(request.requestId ? { request_id: request.requestId } : {}),
          ...(request.profile ? { profile: request.profile } : {}),
          ...(request.tabTarget ? { target: request.tabTarget } : {}),
          ...(request.confirmOnly ? { confirm_only: true } : {}),
          ...(request.taskKey ? { task_key: request.taskKey } : {}),
          ...(request.resumeSessionId ? { resume_session_id: request.resumeSessionId } : {}),
          ...(request.resumeSessionPath ? { resume_session_path: request.resumeSessionPath } : {}),
        },
      });
      // Keys typed before the new tab holds the keyboard reach its agent once
      // it has started, never the pane that had the keyboard.
      if (!request.confirmOnly && request.requestId && (!request.deviceId || request.deviceId === localDeviceId(rest()))) armKeyTarget(request.requestId);
    },

    /**
     * Opens the start panel (⌘N, or ⌘K's `에이전트 시작…`); the keyboard goes
     * to its text box. The draft it kept comes back.
     */
    /**
     * Opens the start panel. Over Settings the panel takes Settings' place,
     * because Settings holds the keyboard, and Settings is what was in front (B25).
     */
    openStartPanel(projectId?: string, options?: { stay?: boolean; agent?: StartPreset["agent"] }) {
      const overSettings = ui().overlay === "settings";
      if (overSettings) ui().closeOverlay("settings");
      useStartPanel.getState().open(overSettings, projectId || options?.agent ? { projectId, agent: options?.agent } : null, options?.stay === true);
    },

    /**
     * Watches the model catalog for a picker on screen; the returned release
     * is called when it goes away. The first watcher asks hided to read the
     * catalog and the last one stops it, so two pickers never switch each other off.
     */
    observeCatalog(): () => void {
      return catalogObserver.acquire();
    },

    /** An issue's body, labels, author, assignees and comments for its panel and the Start dialog, answered in `issue_work.detail`. */
    requestIssueDetail(workspaceId: string, taskKey: string, commentsAfter?: string) {
      dispatch({ schema_version: 2, kind: "issue_detail_request", payload: { workspace_id: workspaceId, task_key: taskKey, ...(commentsAfter ? { comments_after: commentsAfter } : {}) } });
    },

    /** Asks the background AI to name a worktree; `prefix` stays at the front. Answered in `issue_work.name`. */
    suggestWorktreeName(requestId: string, prefix: string, title: string, body: string) {
      dispatch({ schema_version: 2, kind: "worktree_name_suggest", payload: { request_id: requestId, prefix, title, body } });
    },

    /** A project's issue source; `auto` returns it to the default. */
    setIssueSource(projectPath: string, source: "auto" | "github" | "local") {
      dispatch({ schema_version: 2, kind: "issue_source_set", payload: { project_path: projectPath, source } });
    },

    setIssueSettings(patch: Partial<IssueSettings>) {
      dispatch({ schema_version: 2, kind: "issue_settings_set", payload: patch });
    },

    /** The parts of a Local issue edited in their place (`todoEdits.ts`), a part left out staying as it is; answered in `issue_work.update` by `requestId`. The project is named since a key names only a path, and `""` names no project. False when nothing could be sent. */
    updateLocalIssue(requestId: string, workspaceId: string, taskKey: string, parts: import("./todoEdits").TodoParts, /** The project it goes to, `""` for none; its answer names its new key. */ moveTo?: string): boolean {
      return dispatch({ schema_version: 2, kind: "local_issue_update", payload: { request_id: requestId, workspace_id: workspaceId, task_key: taskKey, ...parts, ...(moveTo === undefined ? {} : { move_to: moveTo }) } }) !== false;
    },

    /**
     * Links a pull request to an issue of its project, one the source has or
     * a new one (PRD overview-lenses-prs D-13, D-31, D-34); a retry sends the
     * same issue again. Answered in `pr_work.link` by `requestId`.
     */
    linkPullRequestIssue(requestId: string, workspaceId: string, prNumber: number, issue: { key: string } | { title: string; body: string }) {
      const target = "key" in issue ? { issue_key: issue.key } : { new_issue: { title: issue.title, body: issue.body } };
      dispatch({ schema_version: 2, kind: "pr_link_issue", payload: { request_id: requestId, workspace_id: workspaceId, pr_number: prNumber, ...target } });
    },

    /** A pull request's failed checks and change requests, for an agent's first prompt (D-46); answered in `pr_work.feedback`. */
    readPullRequestFeedback(requestId: string, workspaceId: string, prNumber: number) {
      dispatch({ schema_version: 2, kind: "pr_feedback_read", payload: { request_id: requestId, workspace_id: workspaceId, pr_number: prNumber } });
    },

    /** An agent started on a pull request's branch with `prompt` (D-12); it reports through `task_operation`. */
    delegatePullRequest(workspace: { id: string; device_id: string }, prNumber: number, provider: ProviderKind, launch: Launch, prompt: string, startKind: "agent_start" | "worktree_create", intent?: "review") {
      // A start on this machine comes forward through the core's follow, as
      // `createWorktree`'s does; a device's is opened once listed (`followStartedPane`).
      // A pre-check carries its request on a device too: the core follows
      // it to the session it records as the pull request's agent review.
      const local = workspace.device_id === localDeviceId(rest());
      const requestId = local || intent === "review" ? startRequestId() : null;
      if (requestId && local) beginOpening({ startRequestId: requestId, startKind });
      dispatch({ schema_version: 2, kind: "pr_delegate", payload: { workspace_id: workspace.id, pr_number: prNumber, provider, ...launchFields(launch), prompt, ...(requestId ? { request_id: requestId } : {}), ...(intent ? { intent } : {}) } });
    },

    /**
     * The link record of one pull request or issue for the panel showing it
     * (PRD link-graph B24, B25): read off the core's lock and answered in
     * `link_panel`; Retry sends the same event.
     */
    openLinks(workspaceId: string, target: LinkTarget) {
      dispatch({ schema_version: 2, kind: "links_open", payload: { workspace_id: workspaceId, target } });
    },

    /** The panel went away; an answer still on its way is dropped. */
    closeLinks() {
      dispatch({ schema_version: 2, kind: "links_close", payload: {} });
    },

    /**
     * A Hide AI branch as a card tab on a desk (PRD hide-ai-branch-first-apply
     * B4): its card of files, or with `path` that file's diff against the
     * branch's base. One event; the checkout in front, its Agent tab and the
     * keyboard stay where they are.
     */
    openBranchCard(workspaceId: string, row: string, path?: string | null) {
      const state = ui();
      if (state.overviewOpen) state.setOverviewOpen(false);
      const item = { kind: "branch", workspace_id: workspaceId, row } as const;
      sendCardOpen({ ...item, path: path || null }, { schema_version: 2, kind: "detail_open", payload: { item: path ? { ...item, path } : item } }, false);
    },

    /**
     * A session link retains repository identity even when its maker moved
     * projects. `at` says where it was pressed: an agent's row passes its
     * pane, a card tab on the desk in front `here`, and a place with no agent leaves
     * it to the agent that made the pull request.
     */
    openSessionPullRequest(pull: {workspace_id: string | null; url: string; number: number; reference?: ChangeRequestRef | null}, at: import("./snapshot").DetailPlace = "owner") {
      const projects = catalogWorkspaces(rest());
      const holds = (row: Workspace) => row.pull_requests?.some((pr) => samePull(pr.reference, pull.reference));
      const project = projects.find((row) => row.id === pull.workspace_id && holds(row)) ?? projects.find(holds);
      if (project) this.openPrCard(project.id, pull.number, undefined, at);
      else this.openLink(pull.url, false);
    },

    /**
     * A pull request's decision card (PRD sidebar-task-lens D-50, B14,
     * B17): one event, and the core puts the card on the desk of the
     * agent `at` names (operator decision 2026-11-09): by default the one
     * that made it, which comes forward with its pane. At Home the PR's
     * Workspace opens too, with the card in its lane. A project this core
     * does not read opens the page on GitHub instead. A modal Overview
     * closes first so the card shows.
     */
    openPrCard(projectId: string, number: number, checkoutId?: string, at: import("./snapshot").DetailPlace = "owner") {
      const project = catalogWorkspaces(rest()).find((row) => row.id === projectId);
      if (!project) return diagnostic(`pr_open: no project ${projectId}`);
      const pull = project.pull_requests?.find((row) => row.number === number);
      if (!readsHere(project, rest()?.navigator?.devices)) {
        if (pull) this.openPullRequest(pull.url, project.device_id, true);
        return;
      }
      const state = ui();
      const openWorkspace = !workspaceInFront();
      if (state.overviewOpen || state.screen?.kind !== "workspace") state.setScreen({ kind: "workspace" });
      sendCardOpen({ kind: "pull_request", workspace_id: projectId, number }, { schema_version: 2, kind: "pr_open", payload: { workspace_id: projectId, pr_number: number, ...(checkoutId ? { checkout_id: checkoutId } : {}), ...(openWorkspace ? { open_workspace: true } : {}), ...placeOf(at) } });
    },

    /**
     * The sidebar's `미션` row, `Open missions` and a chord bound to the
     * retired `Toggle Mission tool` (PRD mission-screen B2, B21): the mission
     * screen on its table, whatever the center showed (D-04), the device the
     * rail has in front, every project and 끝남 folded (B3, B4).
     */
    openMissions() {
      leaveDirectDevice();
      ui().setMissions(MISSION_ENTRY);
      ui().setScreen({ kind: "missions" });
    },

    /** Settings › Labs' switch for the task board; off, nothing of it shows and no to-do is lost. */
    setTaskBoard(on: boolean) {
      dispatch({ schema_version: 2, kind: "task_board_set", payload: { on } });
    },

    /**
     * The button beside `프로젝트 | 태스크` and ⌘K's entry: the 태스크 list widens into the board over the center, or
     * narrows back to the screen it was widened over (docs/ui-behavior/task-board.md). It opens on the project the
     * list is narrowed to, so what was in sight stays in sight.
     */
    toggleTaskBoard() {
      const { screen, overviewOpen } = ui();
      if (screen?.kind === "board" && !overviewOpen) return ui().restoreScreen(screen.back ?? { kind: "main" });
      this.openTaskBoard();
    },

    /** The board in front, with `open` in the place at its right. */
    openTaskBoard(open: import("./ui").BoardOpen | null = null) {
      const { screen } = ui();
      if (sidebarLensOf(rest()?.ui_state?.sidebar_lens) !== "tasks") this.setSidebarLens("tasks");
      if (screen?.kind === "board") ui().setBoard({ open });
      else {
        const narrowed = sidebarProjectOf(rest(), frontDeviceId(rest()));
        ui().setBoard({ ...BOARD_ENTRY, chip: narrowed ? { kind: "project", id: narrowed.workspace_id } : ALL_CARDS, open });
      }
      ui().setScreen({ kind: "board", back: screen?.kind === "board" ? screen.back : screen });
    },

    /** A finished turn whose conversation the board shows is read, as its pane's focus would read it; the core leaves an ask as it is. */
    readSession(paneId: string) {
      dispatch({ schema_version: 2, kind: "session_read", payload: { pane_id: paneId } });
    },

    /**
     * The sidebar's `자동화` row (PRD automations B1, D-01): the automation
     * screen on its table, whatever the center showed, as the `미션` row opens
     * the mission screen.
     */
    openAutomations() {
      leaveDirectDevice();
      ui().setAutomations(AUTOMATION_ENTRY);
      ui().setScreen({ kind: "automations" });
    },

    /**
     * One automation on the automation screen, with the run whose terminal
     * the detail shows, if any (B11, B15-B17): the sidebar's row, a Needs You
     * line or a run agent's row brings it, whatever the center showed.
     * Pressed inside a bot's room (`from` `bot`: a 개요 row, a reply's
     * automation chip) on an automation that writes to that room's bot, its
     * detail stands at the room's right instead and the operator stays in
     * the bot (mission-135 bot-side-automation, operator 2026-12-07); this is
     * the one place that decides it.
     */
    openAutomation(id: string, run: number | null = null, from: AutomationPress = "app") {
      if (from === "bot" && run === null && inRoomOf(id)) {
        ui().setDeskRoom((room) => openAutomationSide(room, id));
        return;
      }
      const state = ui();
      if (state.overviewOpen) state.setOverviewOpen(false);
      leaveDirectDevice();
      state.setAutomations({ selected: id, run, form: null });
      if (state.screen?.kind !== "automations") state.setScreen({ kind: "automations" });
    },

    /**
     * An automation's edit form, as its detail's `편집` opens it: on the automation screen, or, pressed inside the room of
     * the bot it writes to (its detail at the room's right, a 개요 row's `⋯`), in a dialog over the bot's screen, the
     * form `＋ 새 자동화` opens there (mission-135 bot-side-automation), decided as `openAutomation` decides; a card's `고치기`
     * opens it with 지침 focused (`task`, round-3 decision 26).
     */
    editAutomation(id: string, from: AutomationPress = "app", task = false) {
      if (from === "bot" && inRoomOf(id)) {
        ui().setDeskRoom((room) => editAutomationOver(room, id, task));
        return;
      }
      this.openAutomation(id);
      ui().setAutomations({ form: "edit" });
    },

    /** The dialog `editAutomation` stood over the bot's screen is put away: cancelled, saved or its automation gone. */
    closeAutomationEdit() {
      ui().setDeskRoom((room) => editAutomationOver(room, null));
    },

    /**
     * A press on an automation whose result the snapshot shows (PRD
     * automations B11, B16, B19, B23, B25, B27): `automation_run`,
     * `automation_pause`, `automation_resume`, `automation_remove`,
     * `automation_seen`, `automation_run_stop` and `automation_run_viewing`,
     * each the core's `Call` of that name. A refusal is the core's to log;
     * the screen draws what the section then says. Opening a finished run's
     * conversation is a call the run view waits on (`callAutomations`), since
     * its refusal is the operator's to read.
     */
    automation(kind: "run" | "pause" | "resume" | "remove" | "seen", id: string) {
      dispatch({ schema_version: 2, kind: `automation_${kind}`, payload: { id } });
    },
    automationRunStop(id: string, run: number) {
      dispatch({ schema_version: 2, kind: "automation_run_stop", payload: { id, run } });
    },
    /** A press on a result row of the run's summary: the core brings that View in front on the run's desk, opening it again from what it kept when its tab was closed (operator choice 2026-11-24). */
    automationRunResultOpen(id: string, run: number, key: string) {
      dispatch({ schema_version: 2, kind: "automation_run_result_open", payload: { id, run, key } });
    },
    /** The detail shows the run's terminal (`on`), or no longer does: while it does, the core keeps that terminal open (B15). */
    /** A pane's terminal this window shows outside its tab, the session's beside Desk, or no longer (`terminalViewing.ts`). */
    paneViewing(paneId: string, on: boolean) {
      dispatch({ schema_version: 2, kind: "pane_viewing", payload: { pane_id: paneId, on } });
    },

    automationRunViewing(id: string, run: number, on: boolean, restore: string | null = null) {
      dispatch({ schema_version: 2, kind: "automation_run_viewing", payload: { id, run, on, ...(restore ? { restore } : {}) } });
    },

    /**
     * A run's terminal shown in the automation screen (operator decision
     * 2026-11-21): the core's focus moves to the run's tab, so the desk in
     * front is the run's, with what its agent opened and the operator has
     * not seen brought forward, and the screen draws it beside the
     * terminal. No opening begins, so the screen stays where it is.
     */
    showAutomationRunPane(paneId: string) {
      dispatch(openPaneEvent(paneId, { revealUnseen: true }).event);
    },

    /**
     * A mission's map as a card tab on a desk, under the same rules
     * as a pull request's card (operator decision 2026-11-09, replacing PRD
     * mission-screen D-09, B12): a pane's mission chip, a 내 차례 or Needs
     * You row and the Overview open it in the Conductor's slot, which the
     * core brings forward with its pane, or in the slot in front while no
     * Conductor of this machine holds the mission; an agent row's mark
     * passes its pane, the row pressed (operator decision 2026-11-09). Away
     * from a
     * Workspace (Home, the Overview, the mission screen with no checkout in
     * front) the mission's checkout comes to the front first, as a card's
     * project does; a mission whose checkout no list holds opens on the
     * mission screen instead, the one other place a map draws.
     */
    openMission(missionId: string, at: import("./snapshot").DetailPlace = "owner") {
      const mission = rest()?.missions?.items.find((row) => row.id === missionId);
      if (!mission) return diagnostic(`mission_open: no mission ${missionId}`);
      const state = ui();
      if (state.overviewOpen) state.setOverviewOpen(false);
      leaveMissionsForSlot();
      if (!workspaceInFront()) {
        const checkout = (mission.device_id === localDeviceId(rest()) ? rest()?.navigator?.workspaces : rest()?.status?.remote?.find((row) => row.target_id === mission.device_id)?.session?.workspaces)
          ?.flatMap((row) => row.checkouts)
          .find((row) => row.path === mission.checkout_path);
        if (!checkout) {
          diagnostic(`mission_open: checkout ${mission.checkout_path} is not listed; showing the mission screen`);
          return this.showMissionOnScreen(missionId);
        }
        this.openWorkspace(mission.device_id, checkout.workspace_id, checkout.id);
        state.setScreen({ kind: "workspace" });
      }
      ui().setStackFront("view");
      const item = { kind: "mission", mission: missionId } as const;
      sendCardOpen(item, { schema_version: 2, kind: "detail_open", payload: { item, ...placeOf(at) } });
    },

    /**
     * A mission's detail on the mission screen (PRD mission-screen B10, B11,
     * B13): a row of the screen's table or list, ↑ and ↓ in the list. A
     * mission of another device brings that device's rail tile forward first.
     */
    showMissionOnScreen(missionId: string) {
      const mission = rest()?.missions?.items.find((row) => row.id === missionId);
      if (!mission) return diagnostic(`mission_open: no mission ${missionId}`);
      const state = ui();
      if (state.overviewOpen) state.setOverviewOpen(false);
      const projectId = state.missions.projectId === mission.workspace_id ? state.missions.projectId : null;
      const home = missionHome(rest()?.navigator?.devices, mission.device_id);
      if (home !== frontDeviceId(rest())) this.focusDevice(home);
      // A chip that leaves this mission out lets go, so the list beside it holds the mission (B10).
      state.setMissions({ deviceId: home, selected: missionId, projectId });
      if (state.screen?.kind !== "missions") state.setScreen({ kind: "missions" });
    },

    /** The mission the mission screen's detail shows, or none, so the core sends that mission's events alone (PRD mission-screen D-16); a card as a card tab on a desk the core reads itself. */
    missionShown(missionId: string | null) {
      dispatch({ schema_version: 2, kind: "mission_shown", payload: { mission: missionId } });
    },

    /**
     * 이어받기's new agent (D-40, B44; PRD mission-tool D-11, B15): a tab in
     * the mission's checkout told to take the mission, for a Conductor whose
     * own conversation cannot be resumed; the core refuses it while a
     * Conductor is still there. `request` lets the caller follow its answer.
     */
    /** 미션 종료 (UI_BEHAVIOR, A mission's map): the core asks the Conductor to end it, or cancels a mission no Conductor holds. */
    endMission(missionId: string) {
      dispatch({ schema_version: 2, kind: "mission_end", payload: { mission: missionId } });
    },
    /** 모두 멈추기 (missions.md, Stopping a whole mission): everyone of the mission rests until the operator goes on; pressed on a stopped one, the agents that did not stop are tried again. */
    haltMission(missionId: string) {
      dispatch({ schema_version: 2, kind: "mission_halt", payload: { mission: missionId } });
    },
    /** 다시 시작 on the stop `key`: `text` goes to the Conductor, who changes the plan first; empty, everyone goes on where they were. */
    goOnMission(missionId: string, key: number, text: string) {
      dispatch({ schema_version: 2, kind: "mission_go_on", payload: { mission: missionId, key, text } });
    },
    /** A person's title for a mission, or with `node` one of its nodes; `null` goes back to the plan's (issue 3465), answered on `status.mission_rename`. */
    renameMission(missionId: string, node: string | null, title: string | null, requestId: string) {
      dispatch({ schema_version: 2, kind: "mission_rename", payload: { request_id: requestId, mission: missionId, node, title } });
    },
    /** 치우기 on a mission's 내 차례 row (operator decision 2026-11-20): the core keeps the row out until something newer asks the operator. */
    putAwayMission(missionId: string) {
      dispatch({ schema_version: 2, kind: "mission_put_away", payload: { mission: missionId } });
    },
    /** 다시 열기 on a closed mission's map (PRD mission-node-simple B18): the operator's reopen, as the Conductor's `hide mission reopen`. */
    reopenMission(missionId: string) {
      dispatch({ schema_version: 2, kind: "mission_reopen", payload: { mission: missionId } });
    },

    /**
     * The operator's choice for a mission node that waits on someone to look,
     * or 다시 진행 on a done or dropped one (PRD mission-node-simple B15, B16,
     * B20): the core settles the node, tells the Conductor what changed, and
     * reopens a closed mission a resumed node belongs to. `since` names the
     * raise the choice was made on, so a choice that arrives after the raise
     * went is refused rather than applied to a node that no longer waits.
     */
    settleMissionNode(missionId: string, node: string, action: import("./snapshot").MissionOperatorAction, since?: number) {
      dispatch({ schema_version: 2, kind: "mission_attention", payload: { mission: missionId, node, action, ...(since === undefined ? {} : { since_unix_ms: since }) } });
    },
    /** The panel's folded 지시 원문 was opened: the core puts that node's brief in the `mission_brief` section. */
    readMissionBrief(missionId: string, node: string) {
      dispatch({ schema_version: 2, kind: "mission_brief_read", payload: { mission: missionId, node } });
    },
    /** A turn card's `전체 보기` was pressed: the core reads that turn's last message and puts it in the `turn_answer` section. */
    readTurnAnswer(paneId: string, offset: number) {
      dispatch({ schema_version: 2, kind: "turn_answer_read", payload: { pane_id: paneId, offset } });
    },
    /** A question opened on a pane's sheet: the core reads the message that asked it into the same `turn_answer` section, named by the question. */
    readAskContext(paneId: string, id: string) {
      dispatch({ schema_version: 2, kind: "ask_context_read", payload: { pane_id: paneId, id } });
    },
    /** `보내기` on a pane's sheet: `text` answers the questions `ids`, which stay on the sheet until the pane took it (`sessionDraftSends.ts`). */
    sendPaneAnswers(owner: AnswersOwner, ids: readonly string[], text: string) {
      const request = useShellStore.getState().connection === "live" ? submitPaneAnswers(owner.pane, owner.session, text) : null;
      useUiStore.setState((s) => ({ paneAnswers: request === null ? refuseAnswers(s.paneAnswers, owner, "unavailable") : sendAnswers(s.paneAnswers, owner, request, ids) }));
    },
    /** `취소` on answers that wait for the agent's rest: they are the sheet's again once the core says they left the pane's line (`sessionDraftSends.ts`). Gives the request to wait for, none when it could not be asked. */
    takeBackPaneAnswers(paneId: string, waiting: readonly WaitingAnswers[]): string | null {
      const request = useShellStore.getState().connection === "live" ? submitTakeBack(paneId, waiting.map(({ line }) => line)) : null;
      if (request !== null) useUiStore.setState((s) => ({ answersTakenBack: { ...s.answersTakenBack, pending: [...s.answersTakenBack.pending, { request, pane: paneId, waiting }] } }));
      return request;
    },
    /** `×` on an answer taken back whose question waits no more. */
    dropReturnedAnswer(session: string, at: number) {
      useUiStore.setState((s) => ({ paneAnswers: dropReturned(s.paneAnswers, session, at) }));
    },
    /** Shows a pane's terminal with the keyboard in it, over its conversation too. */
    goToPaneTerminal(paneId: string) {
      useUiStore.setState((s) => ({ paneAnswers: visitAnswersTerminal(s.paneAnswers, paneId) }));
      if (ui().paneConversation?.paneId === paneId) {
        this.togglePaneConversation(paneId);
        return;
      }
      this.focusPane(paneId);
      focusTerminal(paneId);
    },
    /** The pane turns to its conversation, when it is not there already. */
    showPaneConversation(paneId: string) {
      if (ui().paneConversation?.paneId !== paneId) this.togglePaneConversation(paneId);
    },
    /** `대화에서 보기`: the pane turns to its conversation, at the place question `id` was asked. */
    showAskInConversation(paneId: string, id: string) {
      this.showPaneConversation(paneId);
      if (ui().paneConversation?.paneId === paneId) useUiStore.setState({ askSought: { paneId, id } });
    },
    takeOverMission(missionId: string, request?: { requestId: string; confirmOnly: boolean }) {
      const mission = rest()?.missions?.items.find((row) => row.id === missionId);
      if (!mission) return diagnostic(`mission_take: no mission ${missionId}`);
      const start = rest()?.ui_state?.agent_start;
      const provider = takeOverProvider(mission, start);
      const remembered = selectKind(provider, start);
      this.startAgent({
        target: { checkoutPath: mission.checkout_path },
        ...(mission.device_id !== localDeviceId(rest()) ? { deviceId: mission.device_id } : {}),
        provider,
        launch: launchToSend(remembered, startCatalog(rest(), provider, { deviceId: mission.device_id, workspaceId: projectAt(rest(), mission.device_id, mission.checkout_path) })),
        prompt: takeOverPrompt(mission),
        ...request,
      });
    },

    /**
     * The operator's answer to a mission's decision from its banner (PRD
     * mission-plan-visibility B26): the option pressed, counted from 1, or
     * what was written. The core types it into the Conductor's conversation
     * as the operator's own input, refuses it once the question with `key`
     * changed, and keeps the first answer to the same question.
     */
    answerMission(missionId: string, key: number, answer: { option: number } | { text: string } | { resend: true } | { now: true }) {
      return dispatch({ schema_version: 2, kind: "mission_answer", payload: { mission: missionId, key, ...answer } }) !== false;
    },

    /** `자료 요청` on the question with `key`: its Conductor is asked once for one page to look at. */
    askMissionMaterial(missionId: string, key: number) {
      dispatch({ schema_version: 2, kind: "mission_material", payload: { mission: missionId, key } });
    },

    /**
     * A View linked to the question with `key` (PRD mission-human-gate D-20)
     * or in the `결과` of done node `node` (issue 2637): an open one
     * comes forward as any View does; a closed one is opened again by the
     * core from what its link kept, its checkout brought forward, in one
     * event. Pressed in Hide Bot thread `thread`, open or closed, it opens on
     * that thread's desk beside it and the screen stays on the thread
     * (operator decision 2026-12-09): the same event names the thread.
     */
    openLinkedView(missionId: string, owner: { key: number } | { node: string }, view: import("./snapshot").LinkedView, thread?: number) {
      if (thread !== undefined) {
        ui().setDeskRoom(showDesk);
        return dispatch({ schema_version: 2, kind: "mission_view_reopen", payload: { mission: missionId, ...owner, view: view.view, thread } });
      }
      if (!view.closed) return this.openViewAt(view.device_id, view.checkout_path, view.display_id);
      const project = catalogWorkspaces(rest()).find((row) => row.device_id === view.device_id && row.checkouts.some((checkout) => checkout.path === view.checkout_path));
      const checkout = project?.checkouts.find((row) => row.path === view.checkout_path);
      if (!project || !checkout) return diagnostic(`linked view: ${view.checkout_path} is no longer open on ${view.device_id}`);
      beginOpening({ checkoutId: checkout.id, deviceId: view.device_id, path: checkout.path, workspaceId: project.id });
      dispatch({ schema_version: 2, kind: "mission_view_reopen", payload: { mission: missionId, ...owner, view: view.view } });
    },

    /** The fields of Settings › Mission one edit changes (D-31, B48); the core keeps the rest and checks the result before it is kept. */
    setConductorSettings(patch: Partial<import("./snapshot").ConductorSettings>) {
      dispatch({ schema_version: 2, kind: "conductor_settings_set", payload: patch });
    },

    /** Settings of the computer this window shows: ask this window's computer for its settings to copy there (mission-121). The core knows whose view sent it. */
    askSettingsCopy() {
      dispatch({ schema_version: 2, kind: "settings_copy_ask", payload: {} });
    },

    /** Copy the chosen items of that offer onto the computer shown; a failed item's Retry sends it alone. */
    applySettingsCopy(items: readonly import("./settingsCopy").SettingsCopyItem[]) {
      dispatch({ schema_version: 2, kind: "settings_copy_apply", payload: { items: [...items] } });
    },

    /**
     * The PR list in Overview: ⇧⌘R, a bound chord of the PRs tool before it,
     * or a list not tied to one pull request. Opens Overview on the PR tab
     * for the front device.
     */
    openOverviewPrs() {
      this.openOverview(frontDeviceId(rest()), { view: "prs" });
    },

    /**
     * A 현황 tile's sessions: the sidebar's 태스크 list, narrowed to the
     * project until the chip's ✕.
     */
    showProjectInSidebar(lens: "tasks", deviceId: string, projectId: string) {
      this.setSidebarProject({ device_id: deviceId, workspace_id: projectId }, lens);
    },

    /**
     * The project the sidebar's 태스크 list shows, or every project; with
     * `lens`, the sidebar turns to that list and shows itself in the same event.
     */
    setSidebarProject(project: import("./snapshot").SidebarProject | null, lens?: import("./snapshot").SidebarLens) {
      const show = lens !== undefined && !rest()?.ui_state?.left_sidebar_visible;
      dispatch({ schema_version: 2, kind: "sidebar_project_set", payload: { project, ...(lens ? { lens } : {}), ...(show ? { show } : {}) } });
    },

    /** The 태스크 list's `PR 있는 것` filter chip: keeps only rows carrying a pull request. */
    setTaskPrOnly(onlyPrs: boolean) {
      dispatch({ schema_version: 2, kind: "task_pr_only_set", payload: { only_prs: onlyPrs } });
    },

    /** Reorders the sidebar's top-level sections (`바로가기`, `봇`, `목록`) for this device. */
    setSidebarSectionOrder(order: readonly import("./snapshot").SidebarSection[]) {
      dispatch({ schema_version: 2, kind: "sidebar_sections_set", payload: { change: "order", order: [...order] } });
    },

    /** Folds or unfolds one sidebar section to its head row. */
    setSidebarSectionFolded(section: import("./snapshot").SidebarSection, folded: boolean) {
      dispatch({ schema_version: 2, kind: "sidebar_sections_set", payload: { change: "fold", section, folded } });
    },

    /** Hides or restores one hideable sidebar section (`바로가기` or `봇`). */
    setSidebarSectionHidden(section: import("./snapshot").SidebarSection, hidden: boolean) {
      dispatch({ schema_version: 2, kind: "sidebar_sections_set", payload: { change: "hide", section, hidden } });
    },

    /**
     * The 세션 tile's 놓친 일 N (B28): the Overview's backlog for the project,
     * its 놓친 일 group unfolded.
     */
    openProjectMissed(deviceId: string, projectId: string) {
      this.openOverview(deviceId, { view: "backlog", projectId, open: [MISSED_FOLD] });
    },

    /**
     * A 현황 tile or 할 일 row whose list is not in the sidebar (B30-B32, B35):
     * its item opens in the viewing column, and pressed again while the
     * column shows it, the column folds.
     */
    /** An item in the viewing column, whatever it showed (PRD project-panel-results B9, B22, B25). */
    openDetail(item: import("./snapshot").DetailItem) {
      openDetail(item);
    },

    /** A card's control pressed while its card is in front of the drawn desk folds the desk; otherwise it opens the card (PRD lane-desk-pair-view B6). */
    toggleDetailItem(item: import("./snapshot").DetailItem) {
      if (viewUp("documents") && sameDetailItem(frontCard(workspaceViewOf(rest())), item)) {
        return setWorkspaceView({ documents: false });
      }
      openDetail(item);
    },

    /** ⇧⌘L (B25): the Hide AI tool's Memory tab for the Project in front. */
    openFrontProjectMemory() {
      if (!workspaceInFront()) return diagnostic("project_memory: no Workspace in front");
      useUiStore.getState().showHideAiTab("memory");
      showTool("memory");
    },

    /** The mission detail's ⚙ (PRD mission-screen B10): Settings › Mission, the one place a new mission's defaults are edited. */
    openMissionSettings() {
      ui().openSettings("conductor");
    },


    /** The 프로젝트 | 태스크 switch (B1), or ⇧⌘B with `show` set while the sidebar is hidden (B2). */
    setSidebarLens(lens: import("./snapshot").SidebarLens, show = false) {
      dispatch({ schema_version: 2, kind: "sidebar_lens_set", payload: { lens, ...(show ? { show } : {}) } });
    },

    /** ⇧⌘B (B2): the next list, and the sidebar shown when it was hidden. */
    toggleSidebarLens() {
      const state = rest()?.ui_state;
      if (!state) return;
      this.setSidebarLens(nextSidebarLens(state.sidebar_lens), !state.left_sidebar_visible);
    },

    /** 상태별 | 프로젝트별 (B4, B6). */
    setTaskView(view: import("./snapshot").TaskView) {
      dispatch({ schema_version: 2, kind: "task_view_set", payload: { view } });
    },

    /** A chapter of the practice window reached `progress` (`practice/channel.ts`). */
    setPracticeProgress(chapter: string, progress: import("./practice/channel").ChapterProgress) {
      dispatch({ schema_version: 2, kind: "practice_progress_set", payload: { chapter, ...progress } });
    },

    /** The sidebar's invitation to practice was closed; it never shows again. */
    closePracticeInvite() {
      dispatch({ schema_version: 2, kind: "practice_invite_close", payload: {} });
    },

    /** One action on the Overview map: a filter, a hide, a fold, a drop or Reset layout (PRD overview-graph-remembered D-10). */
    changeOverviewGraph(change: OverviewGraphChange) {
      dispatch({ schema_version: 2, kind: "overview_graph_change", payload: { change } });
    },

    /**
     * A task's row asked for from outside the list (B40): a pane head's agent
     * tree button or a started backlog item. The sidebar shows the 태스크 list
     * with the row unfolded and selected, and the agent's record opens in the
     * desk, or in the Overview's panel at Home.
     */
    revealTask(paneId: string) {
      const agent = allPaneAgents(useShellStore.getState().agents, rest()?.status?.remote).find((row) => row.pane_id === paneId);
      const session = agent ? sessionOfAgent(agent) : null;
      const inFront = workspaceInFront() && !ui().overviewOpen;
      dispatch({ schema_version: 2, kind: "task_reveal", payload: { pane_id: paneId, ...(inFront && session ? { session } : {}) } });
      if (!inFront && session) this.openOverview(session.device_id, { panel: { kind: "record", session } });
    },

    /** Reads a card's body, files and review threads again, or the part that failed. */
    readPrCard(workspaceId: string, number: number) {
      dispatch({ schema_version: 2, kind: "pr_card_read", payload: { workspace_id: workspaceId, pr_number: number } });
    },

    /** The operator's Look again after a refused write: dismisses its notice and reads the list and the card. */
    lookAgainPrCard(workspaceId: string, number: number) {
      dispatch({ schema_version: 2, kind: "pr_card_read", payload: { workspace_id: workspaceId, pr_number: number, look_again: true } });
    },

    /** Merge (or add to the merge queue) from a card, conditioned on the head commit the card showed (D-21, D-22). */
    mergePullRequest(workspaceId: string, number: number, head: string, method: PrMergeMethod | null) {
      dispatch({ schema_version: 2, kind: "pr_merge", payload: { workspace_id: workspaceId, pr_number: number, head, ...(method ? { method } : {}) } });
    },

    /** Brings a behind pull request's branch up to its base, conditioned on the head commit the card showed. */
    updatePullRequestBranch(workspaceId: string, number: number, head: string) {
      dispatch({ schema_version: 2, kind: "pr_update_branch", payload: { workspace_id: workspaceId, pr_number: number, head } });
    },

    /**
     * The Overview of one device at a place (PRD overview-device-tasks D-02,
     * D-30, D-31): as a layer over work, or as the page when no Workspace is
     * in front. Only the Overview moves to the device; the rail, the sidebar
     * and the Workspace in front stay (B2).
     */
    openOverview(deviceId: string, place: Partial<OverviewPlace> & { view?: MainView } = {}) {
      const state = ui();
      const { view, ...patch } = place;
      const modal = state.screen?.kind === "workspace" && Boolean(frontCheckout(rest()) && rest()?.workspace_view);
      const target = state.overlay === "search" ? state.searchReturnFocus : document.activeElement instanceof HTMLElement ? document.activeElement : null;
      if (view) state.setMainView(view);
      state.setOverview({ deviceId, projectId: null, panel: null, ...patch });
      useUiStore.setState({ opening: null, overviewOpen: modal || state.overviewOpen, overviewReturnFocus: state.overviewOpen ? state.overviewReturnFocus : target, overviewReveal: null, overlay: "none", ...(!modal && !state.overviewOpen ? { screen: { kind: "main" as const, deviceId } } : {}) });
    },

    /**
     * A pane's `개요에서 보기` (PRD pane-open-in-overview D-02, B4): the Overview's
     * Work tab on the device the pane runs on, with its session chosen on the map,
     * and Escape at the end hands the keyboard back to that pane's terminal.
     */
    openPaneInOverview(paneId: string) {
      const agent = allPaneAgents(useShellStore.getState().agents, rest()?.status?.remote).find((row) => row.pane_id === paneId);
      const deviceId = agent?.device_id ?? localDeviceId(rest());
      const session = agent ? sessionOfAgent(agent) : null;
      this.openOverview(deviceId, { view: "work" });
      // A pane whose session is not reported yet opens Work with nothing chosen (B10).
      if (!session) useShellStore.getState().noteDiagnostic(`overview: pane ${paneId} has no session to choose on the map`);
      useUiStore.setState({
        overviewReveal: session ? { deviceId, paneId, sessionId: session.session_id } : null,
        overviewReturnFocus: document.querySelector<HTMLElement>(`[data-pane-view="${CSS.escape(paneId)}"] .xterm-helper-textarea`) ?? ui().overviewReturnFocus,
      });
    },

    /** A project's panel on the Overview's Projects (PRD sidebar-task-lens B41): a breadcrumb's project, a cross-project chip, a Recent Panels project. */
    openProjectPanel(deviceId: string, projectId: string) {
      this.openOverview(deviceId, { view: "projects", projectId });
    },

    /**
     * An issue or memo from ⌘K, a Factory card, a recorded issue or a missed
     * line's `· 백로그 #N` (B44, B60): the task card it is on when it was
     * started, else the item in the backlog.
     */
    openBacklogItem(deviceId: string, projectId: string, taskKey: string) {
      const found = cardOfItem(boardProjects(rest(), useShellStore.getState().agents, deviceId), taskKey);
      if (found) return this.revealTask(found.card.root);
      this.openOverview(deviceId, { view: "backlog", projectId, panel: { kind: "item", workspaceId: projectId, taskKey } });
    },

    /**
     * `View conversation` on a linked session (B58): its record in the 보기
     * slot, or in the Overview's panel when no Workspace is in front.
     */
    openSessionConversation(session: import("./snapshot").WorkSession) {
      if (frontCheckout(rest()) && rest()?.workspace_view) this.closeOverview();
      this.openSessionRecord(session);
    },

    /** ⌘K's `GitHub에서 "…" 검색` row: one search of this Mac's GitHub projects, answered in `issue_work.search` by `requestId`. */
    searchGithub(requestId: string, query: string) {
      dispatch({ schema_version: 2, kind: "github_search", payload: { request_id: requestId, query } });
    },

    /** Closes or reopens a Local issue of a project; a GitHub one closes on GitHub. */
    setIssueOpen(workspaceId: string, taskKey: string, open: boolean) {
      dispatch({ schema_version: 2, kind: "issue_set_open", payload: { workspace_id: workspaceId, task_key: taskKey, open } });
    },

    /**
     * A to-do handed to an agent (`시작`), one event the core carries through: the folder, the agent with the spec as its
     * first words, and the run it keeps. Answered in `issue_work.start` by `requestId`; the board stays in front. False
     * when nothing could be sent.
     */
    startTodo(request: { requestId: string; workspaceId: string; taskKey: string; agentKind: string; launch: Launch; words: string; /** A new working folder, else the project's own. */ worktree: boolean }): boolean {
      return dispatch({ schema_version: 2, kind: "todo_start", payload: { request_id: request.requestId, workspace_id: request.workspaceId, task_key: request.taskKey, agent_kind: request.agentKind, ...launchFields(request.launch), words: request.words, worktree: request.worktree } }) !== false;
    },

    /** `할 일로`: an open to-do is taken back from its agent, which goes on as an agent of its own. */
    takeTodoBack(workspaceId: string, taskKey: string) {
      dispatch({ schema_version: 2, kind: "todo_take_back", payload: { workspace_id: workspaceId, task_key: taskKey } });
    },

    /** `지금 알리기`: the to-do's agent is told at once that its spec changed. */
    tellTodo(workspaceId: string, taskKey: string) {
      dispatch({ schema_version: 2, kind: "todo_tell", payload: { workspace_id: workspaceId, task_key: taskKey } });
    },

    /** Opening the disk cleanup sheet, or its `다시 검토`: the core reviews the project and measures it again. */
    reviewDiskCleanup(workspaceId: string) {
      dispatch({ schema_version: 2, kind: "cleanup_review", payload: { workspace_id: workspaceId } });
    },

    /** The one event a `정리` press is: the worktrees to remove and the cache cells to empty (D-15, B27). */
    confirmDiskCleanup(id: number, paths: string[], cells: { path: string; layer: string }[]) {
      dispatch({ schema_version: 2, kind: "cleanup_confirm", payload: { id, paths, cells } });
    },

    /** Closing the sheet; the core keeps a cleanup that is still removing. */
    dismissDiskCleanup() {
      dispatch({ schema_version: 2, kind: "cleanup_dismiss", payload: {} });
    },

    /**
     * Opens a catalog Project's Memory for the Memory tool (PRD
     * project-memory-v2 D-17); the core keeps one opened Project per daemon
     * and reads it again when asked for the same one.
     */
    memoryOpen(workspaceId: string) {
      dispatch({ schema_version: 2, kind: "memory_open", payload: { workspace_id: workspaceId } });
    },

    setProjectSettings(target: import("./projectSettings").ProjectSettingsTarget, patch: import("./projectSettings").ProjectSettingsPatch, requestId: string) {
      return dispatch({ schema_version: 2, kind: "project_settings_set", payload: { device_id: target.deviceId, root: target.root, request_id: requestId, patch } });
    },

    openProjectMemory(deviceId: string, workspaceId: string) {
      const workspace = catalogWorkspaces(rest()).find((row) => row.id === workspaceId && row.device_id === deviceId);
      const checkout = workspace && deviceConnected(rest(), deviceId) ? projectCheckout(workspace, rest()?.ui_state?.recent_checkouts) : null;
      if (!checkout) return false;
      useUiStore.getState().showHideAiTab("memory");
      beginOpening({ checkoutId: checkout.id, deviceId, path: checkout.path, workspaceId, tool: "memory" });
      return dispatch({ schema_version: 2, kind: "project_memory_navigate", payload: { device_id: deviceId, workspace_id: workspaceId, checkout_id: checkout.id, request_id: crypto.randomUUID() } });
    },

    /** Shows one card of the opened Project in full; null folds it. */
    memoryExpand(workspaceId: string, number: number | null) {
      dispatch({ schema_version: 2, kind: "memory_expand", payload: { workspace_id: workspaceId, number } });
    },

    /** The Memory tool showed how many older cards were cleared, the newest at `throughUnixMs`; false when it was not sent. */
    memoryEvictionsSeen(workspaceId: string, throughUnixMs: number): boolean {
      return dispatch({ schema_version: 2, kind: "memory_evictions_seen", payload: { workspace_id: workspaceId, through_unix_ms: throughUnixMs } }) !== false;
    },

    /** Searches the opened Project's cards; empty words clear the search. */
    memorySearch(workspaceId: string, query: string) {
      dispatch({ schema_version: 2, kind: "memory_search", payload: { workspace_id: workspaceId, query } });
    },

    /** One operator action on the opened Project's Memory or one of its cards. */
    memoryAction(workspaceId: string, action: MemoryAction, number: number | null = null, numbers: readonly number[] = []) {
      dispatch({ schema_version: 2, kind: "memory_action", payload: { workspace_id: workspaceId, action, number, ...(numbers.length ? { numbers } : {}) } });
    },

    /** Takes back one row of a card's change history (PRD memory-self-improve B34). */
    memoryUndoChange(workspaceId: string, number: number, change: number) {
      dispatch({ schema_version: 2, kind: "memory_action", payload: { workspace_id: workspaceId, action: "undo_change", number, change } });
    },

    /** One operator action on a row of the opened Project's 제안 tab (PRD hide-ai-suggestions B10-B16). */
    suggestionAction(workspaceId: string, id: string, action: SuggestionAction, preview?: string) {
      dispatch({ schema_version: 2, kind: "suggestion_action", payload: { workspace_id: workspaceId, id, action, ...(preview === undefined ? {} : { preview }) } });
    },

    /** Opens Desk's room (PRD Desk 1차 B1); switched off in Settings › 봇, there is no room to open (D-76). */
    openDesk() {
      if (!deskOn(useShellStore.getState().desk)) return diagnostic("desk: switched off");
      const state = ui();
      // The Overview closes over it, as it does over a pane `openAgent` brings forward.
      if (state.overviewOpen) state.setOverviewOpen(false);
      leaveDirectDevice();
      state.setScreen({ kind: "desk" });
    },

    /** One window's pane conversation; the terminal remains mounted under it. */
    togglePaneConversation(paneId: string) {
      const row = allPaneAgents(useShellStore.getState().agents, rest()?.status?.remote).find((row) => row.pane_id === paneId);
      if (row?.thread_capability !== "ready" || !row.thread_identity) return;
      const selected = ui().paneConversation;
      useUiStore.setState({ paneConversation: selected?.paneId === paneId ? null : { paneId, session: row.thread_identity }, ...(selected?.paneId === paneId ? { sessionDrafts: visitSessionTerminal(ui().sessionDrafts, paneId) } : {}) });
      if (selected?.paneId === paneId) focusTerminal(paneId);
      // In a session's tab on a desk the conversation's box takes the keys once it stands, and no pane is chosen for it.
      else if (!terminalShownBeside(paneId)) this.focusPane(paneId);
    },

    /**
     * The shared chord toggles a session's conversation and its terminal in place: the session at the left of Hide
     * Bot's room (its terminal drawn there, `DeskLeftSession.terminal`), or the focused pane.
     */
    deskTerminal() {
      const state = ui();
      if (state.screen?.kind === "desk") {
        const pane = leftSession(state.deskRoom);
        if (!pane) return;
        if (!state.deskRoom.left?.session?.terminal) useUiStore.setState({ sessionDrafts: visitSessionTerminal(state.sessionDrafts, pane) });
        state.setDeskRoom(toggleDeskTerminal);
        return;
      }
      const owner = keyboardOwner();
      const pane = owner.kind === "pane" ? owner.paneId : keyboardSession(rest(), keyboardCommandOwner()) ?? useShellStore.getState().focusedPaneId;
      if (pane) this.togglePaneConversation(pane);
    },

    /**
     * A session opened in Hide Bot's room (PRD desk-2-ui B2, B3, B7, B13, B47; operator decision 2026-12-09, thread
     * #66): Desk comes to the front with that session's conversation at the left, the thread or 개요 at the right
     * staying; `answer` gives the keyboard to its input box, and `terminal` shows its terminal in place of its conversation.
     */
    openDeskSession(paneId: string, options: { answer?: boolean; terminal?: boolean } = {}) {
      if (!deskOn(useShellStore.getState().desk)) return diagnostic("desk: switched off");
      // The room first, then the screen: the room left behind is no visit of the recent order.
      ui().setDeskRoom((room) => openDeskSession(room, paneId, options));
      if (ui().screen?.kind !== "desk") this.openDesk();
    },

    /**
     * A Hide Bot thread opened at the right on its replies (PRD hide-bot-threads B9, B12, B19, B54), from any
     * screen: its line in the conversation, a head count, a chip, a Needs You row or its notice; in its bot's room
     * (PRD Hide Bot 2 B7, B18), the cursor in its box (contract B21) unless `reply` is false, where something else the
     * press opens takes it. `item` goes to that item of the thread, the reply that follows it in view and lit once: a record
     * line's source chip (PRD bot-thread-analysis B10, B15). A bot's lasting conversation named by its number is its room's
     * centre, never the right side.
     */
    openDeskThread(thread: number, bot?: string, options: { reply?: boolean; item?: number; exact?: true } = {}) {
      if (!deskOn(useShellStore.getState().desk)) return diagnostic("desk: switched off");
      const own = conversationBot(useShellStore.getState().deskThreads, thread);
      const owner = bot ?? knownThreadBot(thread) ?? undefined;
      if (own !== null) {
        const side = useShellStore.getState().desk?.lane.bot_sides?.[own];
        ui().setDeskRoom((room) => openConversation(room, own, side, ui().deskNarrow, options.item === undefined ? null : { thread, item: options.item, ...(options.exact ? { exact: true as const } : {}) }));
      } else {
        ui().setDeskRoom((room) => openDeskThread(room, thread, owner, options));
        // The thread rings once, so it is not taken for the bot's conversation; not under something else the press opens.
        if (options.reply !== false) ui().setArrival(threadBox(thread));
      }
      // The Overview may stand over the room itself (a press inside it): it closes, as it does over another screen.
      if (ui().screen?.kind !== "desk" || ui().overviewOpen) this.openDesk();
    },

    /**
     * A bot's room on its conversation, from any screen (the recent place cycle's row of the room, operator 2026-12-18):
     * as its tile opens it, but a thread it was left with at its right closes, the cursor going to the conversation's box.
     */
    openDeskConversation(bot: string) {
      if (!deskOn(useShellStore.getState().desk)) return diagnostic("desk: switched off");
      ui().setDeskRoom((room) => {
        const there = comeToBot(room, bot);
        return there.thread === null ? there : closeThread(there, true);
      });
      if (ui().screen?.kind !== "desk" || ui().overviewOpen) this.openDesk();
    },

    /**
     * Settings › Agents' 에이전트 추가 › Hide 봇에게 맡기기 (mission-164): `text` goes to the operator's Hide bot as a new
     * thread's first message, the path ⌘↵ in its box takes (`start: "new"`), and once the core took it Settings closes and
     * that thread opens. `intent` is the press's retry key. The refusal's code, or null once taken.
     */
    async askHideBotInThread(text: string, intent: string): Promise<string | null> {
      const answer = await callDeskThreads({ send: { bot: DEFAULT_BOT, start: "new", intent, text, mentions: [] } });
      if (!answer.ok) return answer.code;
      ui().closeOverlay("settings");
      this.openDeskThread(answer.value.thread, DEFAULT_BOT);
      return null;
    },

    /** `스레드 열기` on a message of a bot's conversation, or its dashed line (contract B6): the new thread's empty side, the cursor in its box. */
    openDeskStart(start: ThreadStart) {
      ui().setDeskRoom((room) => openStart(room, start));
    },

    /** `대화에서 보기`, or a thread's title (contract B23): the conversation goes to the message the thread started from and lights it once. */
    showDeskStart(start: ThreadStart) {
      ui().setDeskRoom((room) => showStart(room, start, ui().deskNarrow));
    },

    /** A dimmed box pressed, or words put in one from elsewhere (contract B21): it takes the cursor. */
    deskEnterBox(side: TalkSide) {
      ui().setDeskRoom((room) => enterBox(room, side));
    },

    /**
     * Words put into bot `bot`'s conversation box from elsewhere in its room, not sent (round-3: an automation card's
     * `직접`, the phone card's `고치기`, an empty 자동화 tab's example): after what the box held, on a line of their own, and the box
     * takes the cursor at their end.
     */
    deskCompose(bot: string, text: string) {
      const now = ui().deskBoxes[botBox(bot)] ?? EMPTY_BOX;
      ui().setDeskBox(botBox(bot), { draft: givenBack(now.draft, { text, mentions: [] }, "after"), caret: null });
      this.openDeskBot(bot);
      this.deskEnterBox("centre");
    },

    /**
     * A View a thread opened, pressed on its line outside its room (mission-132 bot-reads): the thread comes forward in
     * its room and the View opens on its desk, as its chip there opens it, by its id as the thread's made lists it.
     */
    openThreadOutput(thread: number, output: import("./snapshot").DeskOutput, project: string | null) {
      this.openDeskThread(thread);
      this.deskOpen({ kind: "output", output, project, listed: true });
    },

    /** A bot's room (PRD Hide Bot 2 B7), from any screen; the sidebar's tile leaves it when pressed again (`pressBotTile`). */
    openDeskBot(bot: string) {
      if (!deskOn(useShellStore.getState().desk)) return diagnostic("desk: switched off");
      ui().setDeskRoom((room) => comeToBot(room, bot));
      if (ui().overviewOpen || ui().screen?.kind !== "desk") this.openDesk();
    },

    /** A room's project filter (B11), or none; kept per bot by the core. */
    deskBotFilter(bot: string, filter: DeskBotFilter | null) {
      dispatch({ schema_version: 2, kind: "desk_lane", payload: { bot_filter: { bot, filter } } });
    },

    /** Where a room's 스레드 tab takes its threads from (`거르기 › 어디서 연 스레드`, mission-168 T1), or every place; kept per bot by the core. */
    deskBotOpened(bot: string, opened: DeskThreadsOpened | null) {
      dispatch({ schema_version: 2, kind: "desk_lane", payload: { bot_opened: { bot, opened } } });
    },

    /** Both of a room's picks at once (개요's source row, `모든 스레드 보기`): one event, so no frame lists by one and not the other. */
    deskBotPicks(bot: string, picks: { filter: DeskBotFilter | null; opened: DeskThreadsOpened | null }) {
      dispatch({ schema_version: 2, kind: "desk_lane", payload: { bot_filter: { bot, filter: picks.filter }, bot_opened: { bot, opened: picks.opened } } });
    },

    /** `모두 읽음으로 표시` on a bot's tile (B12): every thread of that bot read, in one event. */
    deskBotSeen(bot: string) {
      dispatch({ schema_version: 2, kind: "desk_thread_seen", payload: { bot } });
    },

    /**
     * `안 읽음으로 표시` on a thread's row (B12): its last reply unread again. Open at the right, the thread would be
     * read again at once, so it closes there first.
     */
    deskThreadUnread(thread: number) {
      if (ui().deskRoom.thread === thread) ui().setDeskRoom((room) => closeThread(room, false, thread));
      dispatch({ schema_version: 2, kind: "desk_thread_seen", payload: { thread, unread: true } });
    },

    /**
     * Every open in Desk's room (PRD desk-own-desk D-12, D-15, B10, B11, B14,
     * B37-B39): one `desk_view_open`, which puts the file, the output or the
     * card in front of Desk's own desk, and the desk shows; the keyboard
     * follows a file or a card there once the core shows it (`ViewAreas.tsx`).
     * A pull request no project lists opens its page as a link pressed here
     * opens (`openLink`). Answers the open's request id when the keyboard
     * follows its receipt.
     */
    deskOpen(open: DeskOpen, options: DeskOpenOptions = {}): string | undefined {
      if (!deskOn(useShellStore.getState().desk)) {
        diagnostic("desk: switched off");
        return undefined;
      }
      const jobs = useShellStore.getState().deskJobs;
      const same = (output: import("./snapshot").DeskOutput) => (one: import("./snapshot").DeskOutput) => one.id === output.id && one.device_id === output.device_id && one.checkout === output.checkout;
      // A View a session's card lists, or one 한눈에 lists (a file Desk's own agent opened is on Desk's desk already).
      const listed = (output: import("./snapshot").DeskOutput) => laneCards(jobs).some((job) => job.outputs.some(same(output))) || (jobs?.glance.files.some(same(output)) ?? false);
      const from = options.from ?? pressPlace(ui().deskRoom);
      const sent = deskOpenSend(rest(), open, listed, options);
      if ("refused" in sent) {
        diagnostic(sent.refused);
        return undefined;
      }
      if ("link" in sent) {
        this.openLink(sent.link, false);
        return undefined;
      }
      if (ui().screen?.kind !== "desk") this.openDesk();
      ui().setDeskRoom((room) => showDesk(room, from));
      // It opens on the desk of the thread the room shows, which the core brings in front with it (operator decision
      // 2026-12-04).
      const thread = deskThreadNow();
      const desk = deskWorkspaceOf(rest(), thread);
      let payload: Record<string, unknown> = { ...sent.send, thread };
      let request_id: string | undefined;
      if ("card" in sent.focus) ui().setViewFocusRequest(sent.focus);
      else if (desk && "receipt" in sent.focus) {
        request_id = followBrowserOpen(desk);
        payload = { ...payload, request_id };
      } else if (desk && "opened" in sent.focus) ui().setViewFocusRequest({ workspace: workspaceKey(desk), opened: sent.focus.opened });
      dispatch({ schema_version: 2, kind: "desk_view_open", payload });
      return request_id;
    },

    /**
     * A ⌘P pick on Desk (PRD desk-own-desk D-15, B38, B39): the file opens on
     * Desk's desk, as the area's preview tab as the app's ⌘P opens it, or in
     * the area to the right (`beside`, ⌘↵), an HTML file as its source as
     * there. The Explorer column stays as it was.
     */
    openDeskIndexEntry(hit: { device_id: string; root_path: string; path: string }, beside = false) {
      ui().closeOverlay();
      ui().setExplorerSelection(hit.path);
      this.deskOpen({ kind: "file", device_id: hit.device_id, root: hit.root_path, path: hit.path }, beside ? { beside: true, source: true } : { preview: true, source: true });
    },

    /**
     * `파일 ⇧⌘E` in Hide Bot's room (PRD desk-own-desk B37): with a session at the left, the tree of its checkout in
     * the left's column, or that column closed; with none and a thread at the right, the thread's `파일`.
     */
    deskToggleExplorer() {
      const room = ui().deskRoom;
      const session = leftSession(room);
      // With no session at the left it is the thread's `파일`, which knows the thread's projects (Doop 12-04 ⑨, 3).
      if (ui().screen?.kind === "desk" && session === null && room.thread !== null) return ui().requestDeskFiles();
      if (ui().screen?.kind !== "desk" || session === null) return diagnostic("desk explorer: no session at the left");
      const open = room.left?.tree && "pane" in room.left.tree && room.left.tree.pane === session;
      if (!open && !checkoutOfPane(rest(), session)) return diagnostic("desk explorer: the session's checkout is not listed");
      ui().setDeskRoom(toggleDeskExplorer);
    },

    /**
     * The tree's head's fold in Hide Bot's room (operator, 2026-12-19): the tree at the left's column closes as its list
     * icon closes it, and the list column folds to its rail, the one event this sends.
     */
    deskFoldTree() {
      const tabs = deskTabCount(deskViewOf(rest(), deskThreadNow()));
      ui().setDeskRoom((now) => closeDeskTree(now, tabs));
      dispatch({ schema_version: 2, kind: "desk_lane", payload: { list_folded: true } });
    },

    /**
     * A project's `파일`, on a thread's head (Doop 12-04 ⑨, 3) or its row of 개요's `프로젝트` (drawing ⑪ ②): the tree of
     * `project`'s own folder in the left's column, the thread's or the room's own, or that column closed. A project
     * the catalog no longer lists opens nothing.
     */
    deskToggleProjectFiles(project: string) {
      const room = ui().deskRoom;
      if (ui().screen?.kind !== "desk" || room.settings) return diagnostic("desk files: the bot settings stand at the right");
      const listed = room.left?.tree && "project" in room.left.tree && room.left.tree.project === project;
      if (!listed && !projectPlace(rest(), project)) return diagnostic("desk files: the project is not listed");
      const tabs = deskTabCount(deskViewOf(rest(), deskThreadNow()));
      ui().setDeskRoom((now) => toggleProjectFiles(now, project, tabs));
    },

    /**
     * A project's row in 파일's explorer (frame 22, P1): its tree unfolds there, the one unfolded before folding, or it
     * folds; `start` is the bot's start folder, unfolded until the operator picks. A project the catalog no longer lists
     * unfolds nothing.
     */
    deskFilesProject(project: string, start: string | null) {
      const room = ui().deskRoom;
      if (ui().screen?.kind !== "desk" || !filesShown(room)) return diagnostic("desk files: the files tab is not in front");
      if (filesProject(room, start) !== project && !projectPlace(rest(), project)) return diagnostic("desk files: the project is not listed");
      ui().setDeskRoom((now) => toggleFilesProject(now, project, start));
    },

    /**
     * The bot settings at the room's right (drawing ⑪): `⚙` in the room's head, a tile's `봇 설정` or `이름 바꾸기`, from
     * any screen; the room of the bot they edit comes forward.
     */
    openBotSettings(open: BotSettingsOpen) {
      if (!deskOn(useShellStore.getState().desk)) return diagnostic("desk: switched off");
      ui().setDeskRoom((room) => openDeskSettings(room, open, useShellStore.getState().desk?.lane.bot_sides?.[open.id]));
      if (ui().overviewOpen || ui().screen?.kind !== "desk") this.openDesk();
    },

    /**
     * The sidebar's `+` (mission-132): a new bot's settings in a window over the screen in front, which Escape and a
     * press outside close; the bot it makes has its room come forward (`BotSettingsPanel`).
     */
    openBotCreate() {
      if (!deskOn(useShellStore.getState().desk)) return diagnostic("desk: switched off");
      ui().setBotCreate(true);
    },

    /**
     * The bot settings' `‹`, Escape in them, or a save the core took (drawing ⑪; review round 1, S2): only while `open`
     * still stands over the room's panel, they go and the tab under them stands again; settings the operator already left
     * move nothing.
     */
    closeBotSettings(open: BotSettingsOpen) {
      if (ui().deskRoom.settings !== open) return;
      ui().setDeskRoom(closeSettings);
    },

    /** `최근 7일` at 개요's foot pressed: its page stands in the 개요 tab until its `‹`. */
    deskOpenPage(page: GlancePage) {
      ui().setDeskRoom((room) => openPage(room, page));
    },

    /** The `‹` of 개요's page: 개요 itself stands in its tab again. */
    deskPageBack() {
      ui().setDeskRoom(closePage);
    },

    /** The room head's counts (contract B19, B23): the 개요 tab in front, at its top, the panel showing. */
    deskGlanceTop() {
      ui().setDeskRoom(toTop);
    },

    /** A tab pressed in the panel's head (mission-168): it comes in front, the 스레드 tab's thread kept while another is; the one in front goes back to its first view (`pressTab`). */
    deskSelectTab(tab: PanelTab) {
      ui().setDeskRoom((room) => pressTab(room, tab));
    },

    /**
     * 개요's `바깥에서 온 대화` (design.md settled 4): a place's row or `모두 n` lists that talk in the 스레드 tab, the tab's
     * `거르기` kept on it by the core (`deskBotOpened`) and its project filter let go, so every thread from there stands.
     */
    deskOpenOutside(bot: string, opened: DeskThreadsOpened) {
      this.deskBotPicks(bot, { filter: null, opened });
      ui().setDeskRoom(openOutside);
    },

    /** Where bot `bot`'s 스레드 tab list was left as a thread opens over it or another tab comes in front (frame 20). */
    deskThreadsListLeave(bot: string, place: ThreadsListPlace) {
      ui().setDeskRoom((room) => leaveThreadsList(room, bot, place));
    },

    /** The automation's detail `‹` in the 자동화 tab, or its automation gone: its cards stand again. */
    deskAutomationBack() {
      ui().setDeskRoom(closeAutomation);
    },

    /** A thread's `✕` (B44): the 스레드 tab's list stands again, its desk's left kept, and the cursor goes to the conversation's box (contract B21). */
    deskCloseSession() {
      ui().setDeskRoom((room) => closeThread(room, true));
    },

    /** Thread `thread` is no longer kept, or was set aside: it goes from the 스레드 tab, or its shelf, and the cursor goes nowhere. */
    deskDropSide(thread: number | null = null) {
      ui().setDeskRoom((room) => closeThread(room, false, thread));
    },

    /**
     * A press in the bot's conversation that opens a file, page, session, mission map or pull request (design.md, Where
     * a press opens, rule 2): it lands where `tabFor` puts it from the room, 파일 coming in front to take it with the tab
     * it came over kept for its ✕, the 스레드 tab keeping its thread.
     */
    deskConversationPress() {
      ui().setDeskRoom((room) => takeRight(room, "room"));
    },

    /** A message's pictures pressed in the room's conversation (`room`) or a thread (`thread`) open beside it, at `at`. */
    deskShowPictures(images: readonly import("./components/conversation/image-preview").PreviewImage[], at: number, from: import("./deskRoom").PressPlace) {
      ui().setDeskRoom((room) => showPicture(room, { from, images, at }));
    },

    /** The picture open in the room closes (its ✕, Escape). */
    deskClosePicture() {
      ui().setDeskRoom((room) => showPicture(room, null));
    },

    /**
     * The panel's `▯`, or the same icon in the room's head (mission-168, frames 1, 20): this bot room's panel folds or
     * unfolds, which the core keeps (`glance_fold`), on the tab and thread it was left on; in a narrow room it stands over
     * the conversation and its `✕` puts it away, this window's own (drawing 13).
     */
    deskPanelFold(folded: boolean) {
      ui().setDeskRoom((room) => showPanel(room, !folded));
      if (!ui().deskNarrow) dispatch({ schema_version: 2, kind: "desk_lane", payload: { glance_fold: { bot: ui().deskRoom.bot, folded } } });
    },

    /** The panel's `⤢` (frame 1; B11): it widens over the conversation, or goes back to its width. */
    deskToggleWide() {
      ui().setDeskRoom(toggleWide);
    },

    /**
     * A file chip in the bot's conversation pressed (operator decision 2026-12-17; design.md rule 2): it opens on the
     * conversation's desk in 파일, the 스레드 tab keeping its thread; a press on the modifier goes where `openFileLink`
     * sends it, moving nothing in the room.
     */
    deskConversationFile(file: import("./answerPaths").FoundAnswerPath, external: boolean) {
      this.openFileLink(file, external, undefined, "room");
    },

    /** The desk's `✕`, Escape or a press on the dimmed outside (B18): the desk hides and its tabs stay. */
    deskHideDesk() {
      ui().setDeskRoom(hideDesk);
    },

    /** The desk's `⤢` (B40). */
    deskToggleExpanded() {
      ui().setDeskRoom(toggleDeskExpanded);
    },

    /**
     * The thread head's panel toggle (operator decision 2026-12-09, thread #66): the left opens on the thread's list,
     * standing with no tab too, or folds, as ⌘E does there (`toggleLeft`).
     */
    deskToggleList() {
      const room = ui().deskRoom;
      if (room.thread === null) return diagnostic("desk list: no thread at the right");
      const tabs = deskTabCount(deskViewOf(rest(), deskThreadNow()));
      ui().setDeskRoom((now) => toggleLeft(now, tabs));
    },

    /** `×` on a line of the thread's list (decision D-C): the line leaves the list, kept with the thread's left (`listKey`). */
    deskListClear(key: string) {
      ui().setDeskRoom((room) => clearFromList(room, key));
    },

    /** Cleared lines of Views that changed since (decision D-E): let go, so those Views stay on the thread's list. */
    deskListForget(keys: readonly string[]) {
      ui().setDeskRoom((room) => forgetFromList(room, keys));
    },

    /** `볼 것 N` or `이전 N개 ›` on the thread's list: 볼 것 all, as picture cards, in the left's content. */
    deskShowViews() {
      ui().setDeskRoom(showViews);
    },

    /**
     * A browser tab pressed on the thread's list: that tab in front on the thread's desk, which the left's content shows;
     * the desk is the front Workspace on Hide Bot's screen, so the core takes the focus there.
     */
    deskFocusTab(displayId: string) {
      const desk = deskWorkspaceOf(rest(), deskThreadNow());
      if (!desk) return diagnostic("desk list: no desk to focus a tab on");
      ui().setDeskRoom(showDesk);
      ui().setViewFocusRequest({ workspace: workspaceKey(desk), displayId, from: null });
      dispatch({ schema_version: 2, kind: "view_layout", payload: viewLayoutPayload(desk, { action: "focus", display_id: displayId }) });
    },

    /**
     * A press on a sidebar row of an agent, in a project's tree or in the 태스크 tab: its own tab and panel, Hide
     * Bot's room left if it was in front (PRD Hide Bot 2 B22, D-27, which ends desk-2-ui D-03's session beside Desk
     * from the sidebar); a thread's session tab, 개요 and ⌘K still open a session beside Hide Bot.
     */
    openSidebarRow(paneId: string) {
      this.openListedAgent(paneId);
    },

    /**
     * One move on Desk's waiting messages (PRD desk-queue B14-B17, B30, B31): ✕ (`remove`) or `보내기` (`send`) on
     * message `id`, `▶ 이어 보내기` (`resume`), `모두 지우기` (`clear`) and `되돌리기` (`restore`).
     */
    deskQueue(thread: number, action: QueueAction, id?: number) {
      dispatch({ schema_version: 2, kind: `desk_queued_${action}`, payload: id === undefined ? { thread } : { thread, id } });
    },

    /**
     * `지금 전달` on waiting message `id`, or ↵ in the empty box for the first one (with-hide/hide issue 4185): the running turn
     * reads it without ending. Refused (the turn ended meanwhile), it waits as it did and goes in its turn.
     */
    deskDeliver(thread: number, id: number) {
      void callDeskThreads({ deliver: { thread, id } }).then((answer) => {
        if (!answer.ok) useShellStore.getState().noteDiagnostic(`desk deliver: ${answer.code}`);
      });
    },

    /** `새 주제로 시작` in bot `bot`'s room (mission-163): the core places the divider now, or once the turn under way ends. */
    deskNewTopic(bot: string) {
      void callDeskThreads({ topic: { bot } }).then((answer) => {
        if (!answer.ok) useShellStore.getState().noteDiagnostic(`desk new topic: ${answer.code}`);
      });
    },

    /**
     * ■ in a conversation's or a thread's box, or on its line: ends that answer and nothing it started (B7, PRD hide-bot-threads
     * B33). When the core gives the message back, the bot having done nothing but think, its words stand in its box
     * before any typed since, its files held there as a taken-back post's are, and only then is the core told the box
     * holds them (`stop_taken`): until it hears so, an answer lost on the way included, the message stays in the thread.
     * A thread that leaves with that message gives its words, and what its own box held after them, to the box it was
     * written in: `written` for a window with a box of its own, else `stoppedBox`'s. Resolves to whether the thread leaves.
     */
    async deskStop(thread: number, written?: string): Promise<boolean> {
      // Read before the press goes: a thread that leaves takes its row with it.
      const row = threadRow(thread, useShellStore.getState().deskThreads);
      const answer = await callDeskThreads({ stop: { thread } });
      if (!answer.ok) {
        useShellStore.getState().noteDiagnostic(`desk thread stop: ${answer.code}`);
        return false;
      }
      const { back, item, thread_leaves: leaves = false } = answer.value;
      if (!back) return false;
      const own = boxOf(useShellStore.getState().deskThreads, thread);
      const place = stoppedBox(own, leaves, row?.origin, row?.bot ?? DEFAULT_BOT);
      const key = leaves && written !== undefined ? written : place.key;
      const there = ui().deskBoxes[key] ?? EMPTY_BOX;
      const typed = key === own ? EMPTY_BOX : (ui().deskBoxes[own] ?? EMPTY_BOX);
      if (key !== own) {
        ui().setDeskBox(own, { draft: EMPTY_BOX.draft, kept: [] });
        moveTray(own, key);
      }
      ui().setDeskBox(key, { draft: withStopped(there.draft, typed.draft, back), kept: [...back.kept, ...typed.kept, ...there.kept] });
      if (item !== undefined) {
        void callDeskThreads({ stop_taken: { thread, item } }).then((taken) => {
          if (!taken.ok) useShellStore.getState().noteDiagnostic(`desk thread stop taken: ${taken.code}`);
        });
      }
      if (leaves && ui().deskRoom.thread === thread) {
        if (place.start) this.openDeskStart(place.start);
        else this.deskCloseSession();
      }
      return leaves;
    },

    /**
     * `읽음으로 표시` on a thread's menu, a 내 차례 line's 무시하기: read through its last reply or its bot's question,
     * so the thread's question leaves 내 차례 for 쉬는 중 and stays over its input box; `안 읽음으로 표시` brings it back.
     */
    deskThreadRead(thread: number) {
      dispatch({ schema_version: 2, kind: "desk_thread_seen", payload: { thread } });
    },

    /**
     * A Hide Bot box started or stopped being written in (mission-132): a thread's reply box by its number, a bot's
     * post box by the bot (none for a core before many bots). While written in, the core opens the seat its next message
     * goes to, and closes it when the box is cleared or left.
     */
    deskTyping(box: { thread: number } | { bot: string | null }, typing: boolean) {
      const named = "bot" in box && box.bot !== null && useShellStore.getState().desk?.bots !== undefined;
      const payload = "thread" in box ? { thread: box.thread, typing } : named ? { bot: box.bot, typing } : { typing };
      dispatch({ schema_version: 2, kind: "desk_typing", payload });
    },

    /**
     * Dictation (`voice/dictation.ts`, contract `voice`), each to this window's own daemon, which transcribes on this
     * machine: where the speech model stands (answered once and then on every change), fetching it, and a session's
     * start, its stop (the last phrase is transcribed and `voice_final` ends it) and its cancel (nothing more comes).
     * The audio itself rides the socket as binary frames, never as an event.
     */
    voiceModelRead() {
      return dispatch({ schema_version: 2, kind: "voice_model_read", payload: {} }) !== false;
    },
    voiceModelWarm() {
      return dispatch({ schema_version: 2, kind: "voice_model_warm", payload: {} }) !== false;
    },
    voiceModelDownload() {
      return dispatch({ schema_version: 2, kind: "voice_model_download", payload: {} }) !== false;
    },
    voiceModelDownloadCancel() {
      dispatch({ schema_version: 2, kind: "voice_model_download_cancel", payload: {} });
    },
    voiceStart(session: string) {
      return dispatch({ schema_version: 2, kind: "voice_start", payload: { session } }) !== false;
    },
    voiceStop(session: string) {
      dispatch({ schema_version: 2, kind: "voice_stop", payload: { session } });
    },
    voiceCancel(session: string) {
      dispatch({ schema_version: 2, kind: "voice_cancel", payload: { session } });
    },

    /**
     * `×` on a thread's question in its `확인할 것` or `모두 치우기` on several (`dismissed`), or `되돌리기` (`open`), by
     * the questions' ids (`desk:<thread>:<item>`): each leaves 내 차례, 쉬는 중, the tray and its bot's list, or comes back,
     * as a session's does. One press is one event, however many it names.
     */
    deskAskFold(ids: readonly string[], status: "open" | "dismissed") {
      dispatch({ schema_version: 2, kind: "desk_ask_fold", payload: { ids, status } });
    },

    /** `확인할 것` over bot `bot`'s main box folded to its head line or unfolded, kept per bot by the core. */
    deskChecksFold(bot: string, folded: boolean) {
      dispatch({ schema_version: 2, kind: "desk_lane", payload: { checks_fold: { bot, folded } } });
    },

    /** One of the agent's own options on an approval card (D-92), by its id, or null for `거절…` on a card that offers no rejecting option; a refusal's line goes to Desk with it, a blank one is a plain refusal. */
    deskApproval(thread: number, id: number, option: string | null, text?: string) {
      dispatch({ schema_version: 2, kind: "desk_approval", payload: text ? { thread, id, option, text } : { thread, id, option } });
    },

    /** `다시 시작` after Desk's agent stopped (B13). */
    deskRestart(thread: number) {
      dispatch({ schema_version: 2, kind: "desk_restart", payload: { thread } });
    },

    /** The `/` menu opened on `agent`, in Desk's box or a session's: Hide reads its list again in the background only when its program, skills or sign-in moved (`desk_commands_check`). */
    deskCommandsCheck(agent: DeskAgentId) {
      dispatch({ schema_version: 2, kind: "desk_commands_check", payload: { agent } });
    },

    /** The agent, its profile (`default` for its built-in one, mission-132), model or effort under the composer (B4, B8, B9); a model, effort or profile left null keeps the current one. */
    deskSelect(agent: DeskAgentId | null, model: string | null, effort: string | null, bot?: string, profile?: string) {
      // An older core refuses a field it does not know, so `bot` goes only to one that lists bots (PRD Hide Bot 2 B8).
      const named = bot !== undefined && useShellStore.getState().desk?.bots !== undefined;
      dispatch({ schema_version: 2, kind: "desk_select", payload: { ...(named ? { bot } : {}), agent, model, effort, ...(profile !== undefined ? { profile } : {}) } });
    },

    /** A thread's model, effort or profile, in its own box (PRD hide-bot-threads D-10, B30; mission-132): its agent never changes, and a new profile opens its next turn in that profile's account, carrying the conversation. */
    deskThreadSelect(thread: number, model: string | null, effort: string | null, profile?: string) {
      dispatch({ schema_version: 2, kind: "desk_select", payload: { thread, model, effort, ...(profile !== undefined ? { profile } : {}) } });
    },

    /**
     * Thread `thread`'s agent bar picked an agent (mission-163): another one than the thread's waits for its next turn,
     * with the profile, model and effort picked beside it; the thread's own drops that wait and takes the profile.
     */
    deskThreadSwitch(thread: number, pick: { agent: DeskAgentId; model?: string | null; effort?: string | null; profile?: string }) {
      dispatch({ schema_version: 2, kind: "desk_select", payload: { thread, agent: pick.agent, model: pick.model ?? null, effort: pick.effort ?? null, ...(pick.profile !== undefined ? { profile: pick.profile } : {}) } });
    },

    deskModels(agent: DeskAgentId, profile: string | null, bot?: string) {
      dispatch({ schema_version: 2, kind: "desk_models", payload: { agent, profile, bot } });
    },

    /** `다시 받기` after an agent's adapter failed to install (B5). */
    deskInstall(agent: DeskAgentId) {
      dispatch({ schema_version: 2, kind: "desk_install", payload: { agent } });
    },

    /** Settings › 봇 (B4, B19, B21): its own fields, never the permission under Desk's box. */
    deskSettings({ enabled, location, threads_cap }: { enabled: boolean; location: DeskLocation; threads_cap: number | null }) {
      dispatch({ schema_version: 2, kind: "desk_settings_set", payload: { enabled, location, threads_cap } });
    },

    /** `취소` on a waiting card (B21). */
    deskJobCancel(id: string) {
      dispatch({ schema_version: 2, kind: "desk_job_cancel", payload: { id } });
    },

    /** `다시 맡기기` on a cancelled card, `다시 시도` on a failed one (B21, B22). */
    deskJobRequeue(id: string) {
      dispatch({ schema_version: 2, kind: "desk_job_requeue", payload: { id } });
    },

    /** The operator saw a job's card, which reads its row as the sidebar does. */
    deskJobRead(id: string) {
      dispatch({ schema_version: 2, kind: "desk_job_read", payload: { id } });
    },

    /**
     * A Desk panel's width let go after a drag (PRD desk-2-ui B22, B23), in whole CSS pixels from 1 to
     * 8192, which this rounds and clamps to: the core refuses any other. One event per drag, and a
     * keyboard handle's ←→ commits once, on key up, never per key repeat: each event resends the `desk`
     * section, conversation included. The core keeps it across a restart.
     */
    deskLaneWidth(panel: "view_width" | "session_width", width: number) {
      const whole = Math.min(8192, Math.max(1, Math.round(width)));
      dispatch({ schema_version: 2, kind: "desk_lane", payload: { [panel]: whole } });
    },

    /**
     * A thread's list column let go after a drag or a double-click on its edge (`listColumn.ts`): its width, whether it
     * is folded to its rail, or both, as one event, a width in whole CSS pixels from 1 to 8192, which the core keeps
     * across a restart.
     */
    deskListColumn(change: ListColumnChange) {
      const payload = change.list_width === undefined ? change : { ...change, list_width: Math.min(8192, Math.max(1, Math.round(change.list_width))) };
      dispatch({ schema_version: 2, kind: "desk_lane", payload });
    },

    /** The row whose evidence is open, read again masked (PRD memory-self-improve B7); null when none is. */
    suggestionEvidence(workspaceId: string, id: string | null) {
      dispatch({ schema_version: 2, kind: "suggestion_evidence", payload: { workspace_id: workspaceId, id } });
    },

    /** The file of its ready branch the open 제안 row unfolds, whose diff the core reads; null when it unfolds none. */
    suggestionBranchFile(workspaceId: string, row: string, path: string | null) {
      dispatch({ schema_version: 2, kind: "suggestion_branch_file", payload: { workspace_id: workspaceId, row, path } });
    },

    /** Hands a file Hide owns, such as the Hide global instruction, to the system's editor; refusals are the host's to log. */
    openOwnedFile(path: string) {
      const bridge = hostBridge();
      if (!bridge) return diagnostic("open file: this host cannot open a path");
      bridge.openPath(path);
    },

    /** Whether this window runs on the core's machine, where a path the core names is a file it can open. */
    onCoreMachine(): boolean {
      const now = rest();
      return now !== null && windowDeviceId(now.navigator?.devices) === localDeviceId(now);
    },

    /** One change in the ⚙ sheet's 제안 group (D-26); the fields left out stay as they are. */
    suggestionSettings(workspaceId: string, patch: SuggestionSettingsPatch) {
      dispatch({ schema_version: 2, kind: "suggestion_settings", payload: { workspace_id: workspaceId, ...patch } });
    },

    /** The Hide AI tool head's switch: all of Hide AI in this Project, 제안 and Memory (B3). */
    hideAiSwitch(workspaceId: string, on: boolean) {
      dispatch({ schema_version: 2, kind: "hide_ai_switch", payload: { workspace_id: workspaceId, on } });
    },

    /** The one-time line about the subscription and what is sent was shown (B3). */
    suggestionsIntroSeen() {
      dispatch({ schema_version: 2, kind: "suggestions_intro_seen", payload: {} });
    },

    /**
     * A card number under a past conversation (B33): that Project's Memory
     * opens with the card in full, in the Memory tool of one of its checkouts.
     */
    openMemoryCard(deviceId: string, workspaceId: string, number: number) {
      this.memoryOpen(workspaceId);
      this.memoryExpand(workspaceId, number);
      this.openProjectById(deviceId, workspaceId);
      useUiStore.getState().showHideAiTab("memory");
      showTool("memory");
    },

    /** A Project's Hide AI tool on 제안 with one row open (PRD hide-ai-suggestions B11). */
    openSuggestion(deviceId: string, workspaceId: string, row: string) {
      this.memoryOpen(workspaceId);
      this.openProjectById(deviceId, workspaceId);
      useUiStore.getState().showHideAiTab("suggestions", row);
      showTool("memory");
    },

    /**
     * Deliver now on a pane whose letters wait on a possible draft: one event,
     * and the core rings them as its doorbell would (docs/delivery.md). A press
     * the core no longer stands behind is logged there, never shown.
     */
    deliverLettersNow(paneId: string) {
      dispatch({ schema_version: 2, kind: "deliver_letters_now", payload: { pane_id: paneId } });
    },

    /** An agent chosen on an Overview or in the Agents list: its Workspace and pane (B12). */
    resolveSession(paneId: string) {
      dispatch({ schema_version: 2, kind: "resolve_session", payload: { pane_id: paneId } });
    },

    /**
     * 마무리 맡기기 on a 흘린 것 row (PRD project-panel-results B11, B12): one
     * request, which the core sends once however often it arrives.
     */
    handOffStray(workspaceId: string, checkoutId: string, requestId: string) {
      dispatch({ schema_version: 2, kind: "stray_hand_off", payload: { workspace_id: workspaceId, checkout_id: checkoutId, request_id: requestId } });
    },

    /** 놔두기 on a 흘린 것 row, until a new commit or CI failure (B15). */
    dismissStray(workspaceId: string, checkoutId: string) {
      dispatch({ schema_version: 2, kind: "stray_dismiss", payload: { workspace_id: workspaceId, checkout_id: checkoutId } });
    },

    /** 되돌리기 after 놔두기 (B15). */
    restoreStray(workspaceId: string, checkoutId: string) {
      dispatch({ schema_version: 2, kind: "stray_restore", payload: { workspace_id: workspaceId, checkout_id: checkoutId } });
    },

    /** The Hide AI tool's 제안 tab for a Project, no row open (PRD project-panel-results B26). */
    openSuggestions(deviceId: string, workspaceId: string) {
      this.memoryOpen(workspaceId);
      this.openProjectById(deviceId, workspaceId);
      useUiStore.getState().showHideAiTab("suggestions");
      showTool("memory");
    },

    /** ★ a task so it waits in 다시 볼 것 while quiet (PRD revisit-group D-03). */
    starSession(paneId: string) {
      dispatch({ schema_version: 2, kind: "revisit_star", payload: { pane_id: paneId } });
    },

    /** Pin or Unpin a root session: pinned sessions stand first in their project, in pin order (issue 3587). */
    setSessionPinned(paneId: string, pinned: boolean) {
      dispatch({ schema_version: 2, kind: "session_pin_set", payload: { pane_id: paneId, pinned } });
    },

    /** 다시 볼 것에서 빼기: the ★ goes and the read ask standing now is put away (D-05). */
    finishRevisit(paneId: string) {
      dispatch({ schema_version: 2, kind: "revisit_done", payload: { pane_id: paneId } });
    },

    /**
     * An agent chosen in a list that shows only what the operator has to do
     * (the sidebar, Sessions, a digit): a row its home owns opens the home,
     * the Hide AI tool's 제안 tab with that attempt's row open, while the
     * home waits on the operator's decision; a Hide AI agent that asks
     * something opens its pane, where the question is answered, as any
     * other row does (PRD hide-ai-work-home B11, PRD hide-ai-suggestions
     * B11).
     */
    openListedAgent(paneId: string) {
      const state = useShellStore.getState();
      const agent = agentsByPane(allPaneAgents(state.agents, state.rest?.status?.remote)).get(paneId);
      const home = agent?.state.asking ? null : homeOpening(state.rest, agent);
      if (home) return this.openSuggestion(home.deviceId, home.workspaceId, home.row);
      // An automation run's row opens the run in the automation screen, where opening it puts the row away; a View it opened has its own chip (operator decision 2026-11-21).
      const run = automationOpening(state.automations, agent);
      if (run) return this.openAutomation(run.id, run.run);
      // The agent only: a View it opened stays to look at, behind its chip (operator decision 2026-11-23).
      this.openAgent(paneId);
    },

    /**
     * A View's chip under a row, or a 볼 것 notice (operator decision
     * 2026-11-23): that View in focus mode, the pane of the agent that
     * opened it on the left and the View in front of its desk on the right,
     * with the keyboard. One `pair_view` that brings the pane's Workspace and
     * device forward too, so it works from anywhere; looking at the View sees
     * it as any look does. An automation run's View opens in the run's
     * screen, laid out as focus mode already, which brings what the run
     * opened forward (operator decision 2026-11-21).
     */
    openLook(paneId: string, look: Pick<LookAt, "view_id" | "workspace_id" | "checkout_id">) {
      const state = useShellStore.getState();
      const agent = agentsByPane(allPaneAgents(state.agents, state.rest?.status?.remote)).get(paneId);
      const run = automationOpening(state.automations, agent);
      if (run) return this.openAutomation(run.id, run.run);
      beginOpening({ paneId });
      if (look.workspace_id && look.checkout_id) {
        const view = state.rest?.navigator?.workspaces?.find((workspace) => workspace.id === look.workspace_id);
        const checkout = view?.checkouts.find((one) => one.id === look.checkout_id);
        if (view && checkout) ui().setViewFocusRequest({ workspace: workspaceKey({ device_id: view.device_id, path: checkout.path }), displayId: look.view_id, from: null });
      }
      askPairView({ pane_id: paneId, display_id: look.view_id, bring_forward: true }, "desk");
    },

    /**
     * A page View still open in `workspace`, the checkout a session's
     * conversation names it in, opened as its chip opens it (`openLook`):
     * that conversation's page tile, pressed. A display id is minted per
     * desk, so the page is looked for by its id in that checkout alone.
     * False when it holds no such page, for the caller to open what the page
     * showed.
     */
    openPageView(paneId: string, viewId: string, workspace: ViewWorkspace): boolean {
      const open = rest()?.browser_views?.some((one) => one.view_id === viewId && one.device_id === workspace.device_id && one.path === workspace.path);
      const place = open ? checkoutAtRoot(rest(), workspace.device_id, workspace.path) : null;
      if (!place) return false;
      this.openLook(paneId, { view_id: viewId, workspace_id: place.workspace, checkout_id: place.checkout.id });
      return true;
    },

    openAgent,

    /**
     * Pins or unpins a project. A row the engine shows without a registration is
     * registered with its device and root by the same event (PRD
     * sidebar-context-menus D-14), so pinning it is one action.
     */
    setPinned(workspaceId: string, pinned: boolean) {
      dispatch({ schema_version: 2, kind: "workspace_pin_set", payload: { workspace_id: workspaceId, pinned } });
    },

    /**
     * A new tab in one checkout, brought to the front (PRD sidebar-context-menus
     * D-08): the core focuses the checkout and asks the engine for the tab in the
     * same event. A device's checkout gets its tab on that device's engine.
     */
    newTabIn(deviceId: string, checkout: Checkout) {
      beginOpening({ checkoutId: checkout.id, deviceId, path: checkout.path, workspaceId: checkout.workspace_id });
      if (checkout.agent_groups) {
        agentGroup({ device_id: deviceId, path: checkout.path }, checkout.agent_groups.selected, { action: "new_tab", terminal: true });
        return;
      }
      if (deviceId !== localDeviceId(rest())) {
        const host = remoteHost("shell.command.newTab");
        if (!host) return ui().setOpening(null);
        if (host.targetId !== deviceId) return diagnostic(`create_tab: ${checkout.id} is not on the device in front`);
        sendRemote(deviceId, { action: "create_tab", workspace_id: checkout.workspace_id, checkout_id: checkout.id, cwd: checkout.path, label: checkout.next_tab_label });
        return;
      }
      const requestId = remoteRequestId();
      dispatch({ schema_version: 2, kind: "create_tab", payload: { workspace_id: checkout.workspace_id, checkout_id: checkout.id, label: checkout.next_tab_label, request_id: requestId } });
      armKeyTarget(requestId);
    },

    /** Makes a checkout its project's default: the home glyph and the first place move to it (D-03). */
    setPrimaryCheckout(workspaceId: string, checkoutId: string) {
      dispatch({ schema_version: 2, kind: "set_primary_checkout", payload: { workspace_id: workspaceId, checkout_id: checkoutId } });
    },

    /** Puts text on the clipboard, answering whether it took it; a refused write is the log's, not a notice (design principle 13). */
    copyText(text: string, what: string): Promise<boolean> {
      return board.write(text, what);
    },

    /**
     * Copy diagnostics asked of this page by the window that shows it as
     * another machine's screen (`COPY_DIAGNOSTICS_COMMAND`): About's text of
     * this machine on the clipboard, and a notice that says whether it went.
     */
    async copyDiagnostics(): Promise<void> {
      const copied = await board.write(diagnosticsText(diagnosticsInputOf(useShellStore.getState(), navigator.userAgent)), "diagnostics");
      ui().showNotice({ level: "info", text: translate(copied ? "sidebar.help.diagnosticsCopied" : "sessions.copyFailed"), refreshable: false });
    },

    readsClipboard: board.reads,

    /** What the clipboard holds for a paste, or null when it cannot be read, which is the log's. */
    readClipboard(what: string): Promise<ClipboardContent | null> {
      return board.read(what);
    },

    /**
     * The native folder picker of the desktop app, for Add a project. A cancel
     * answers null; so does a picker that failed, which goes to the log.
     */
    async pickFolder(): Promise<string | null> {
      const bridge = hostBridge();
      if (!bridge) {
        diagnostic("add project: this host has no folder picker");
        return null;
      }
      try {
        return await bridge.pickFolder();
      } catch (error) {
        diagnostic(`add project: the folder picker failed: ${String(error)}`);
        return null;
      }
    },

    /**
     * `reveal_external` (issue 324): the desktop app selects a file or folder
     * of this computer in its parent folder in the OS file manager; a browser
     * tab has no such item.
     */
    revealExternal,
    openInApp,
    openInEditor,

    /** A new worktree; `taskKey` links it to that issue, and `prompt` is its agent's first prompt. */
    createWorktree(request: {
      requestId?: string;
      deviceId: string;
      repositoryRoot: string;
      branch: string;
      baseBranch: string | null;
      agentKind: string | null;
      /** The model and effort chosen (`launchToSend`); null where the surface offers no choice of them. */
      launch: Launch | null;
      purpose: string | null;
      taskKey?: string | null;
      prompt?: string | null;
      /** As `startAgent`'s. */
      profile?: string | null;
      /** As `startAgent`'s. */
      present?: boolean;
    }) {
      // A worktree on this machine comes forward through its start's follow
      // in the core; the page only presents what the core selected, as for an
      // agent start, and a device's worktree is opened once listed instead
      // (`followStartedPane`).
      const local = request.deviceId === localDeviceId(rest());
      const requestId = request.requestId ?? (local ? startRequestId() : undefined);
      if (local && requestId && request.present !== false) beginOpening({ startRequestId: requestId, startKind: "worktree_create" });
      dispatch({
        schema_version: 2,
        kind: "create_worktree",
        payload: {
          ...(requestId ? { request_id: requestId } : {}),
          device_id: request.deviceId,
          repository_root: request.repositoryRoot,
          branch: request.branch,
          base_branch: request.baseBranch,
          agent_kind: request.agentKind,
          ...launchFields(request.launch),
          purpose: request.purpose,
          ...(request.taskKey ? { task_key: request.taskKey } : {}),
          ...(request.prompt ? { prompt: request.prompt } : {}),
          ...(request.profile ? { profile: request.profile } : {}),
        },
      });
    },

    setPurpose(checkoutId: string, text: string) {
      dispatch({ schema_version: 2, kind: "set_checkout_purpose", payload: { checkout_id: checkoutId, text } });
    },

    /** `discardChanges`: the operator ticked the discard the core's gate offered, accepting the folder's uncommitted work is lost. */
    /** `closeDescendants`: the agents outside the worktree the operator chose to close first (PRD close-agent-subtree D-36). */
    removeWorktree(deviceId: string, checkoutPath: string, deleteBranch: boolean, discardChanges: boolean, closeDescendants: string[] = [], ignoredRepositories: string[] = []) {
      dispatch({
        schema_version: 2,
        kind: "remove_worktree",
        payload: { device_id: deviceId, checkout_path: checkoutPath, delete_branch: deleteBranch, discard_changes: discardChanges, expected_ignored_repositories: ignoredRepositories, ...(closeDescendants.length > 0 ? { close_descendant_pane_ids: closeDescendants } : {}) },
      });
    },

    retryTaskAgent(id: number) {
      dispatch({ schema_version: 2, kind: "task_agent_retry", payload: { id } });
    },

    focusPane,

    createTab,
    agentGroup,
    agentLayout,
    movePane(intent: import("./paneMove").PaneMoveIntent) {
      dispatch({ schema_version: 2, kind: "pane_move", payload: intent });
    },
    previewPaneMove(payload: { request_id: string; workspace: { device_id: string; checkout_path: string }; group_id: string | null; tab_id: string }) {
      dispatch({ schema_version: 2, kind: "pane_move_preview", payload });
    },
    cancelPaneMovePreview(requestId: string) {
      dispatch({ schema_version: 2, kind: "pane_move_preview_cancel", payload: { request_id: requestId } });
    },
    /** Asks the core to settle a move whose answer this page did not get; `request` is the move this page sent, so a move the core never received is settled too. */
    checkPaneMove(requestId: string, request?: import("./paneMove").PaneMoveIntent) {
      dispatch({ schema_version: 2, kind: "pane_move_check", payload: request ? { request_id: requestId, request } : { request_id: requestId } });
    },
    runAgentCommand,

    /** A tab of the drawn Agent areas, chosen as a click on it chooses it (⌘n). */
    selectAgentTab(tabId: string) {
      const frame = areaFrame("agent");
      if (!frame) return diagnostic("select_tab: no Agent areas are drawn");
      if (frame.remote) return this.focusTab(tabId);
      agentLayout({ action: "focus", tab_id: tabId });
    },

    focusTab(tabId: string) {
      const frame = areaFrame("agent");
      if (frame?.layout.drafts?.includes(tabId)) return agentLayout({ action: "focus", tab_id: tabId });
      if (remoteContext(rest())) {
        const host = remoteHost("shell.command.switchTab");
        if (!host) return;
        const event = remoteControl(host.targetId, { action: "focus_tab", tab_id: tabId });
        dispatch(event);
        return;
      }
      const here = current();
      if (!here) return;
      dispatch({
        schema_version: 2,
        kind: "focus_tab",
        payload: { workspace_id: here.checkout.workspace_id, checkout_id: here.checkout.id, tab_id: tabId },
      });
    },

    /**
     * A Recent Panels or Recent Projects commit: the surface comes forward in
     * its own checkout, bringing this machine and that Workspace to the front
     * when they are not, as one event. An engine tab is a `focus_tab`; a display
     * is the checkout's `focus_checkout` naming it, and the keyboard follows
     * into the display once the core shows it.
     */
    openSurface(surface: Surface) {
      if (surface.deviceId !== localDeviceId(rest())) {
        // A device's tab comes forward on that device's engine, bringing the device with it: one event for rail, sidebar and center (D-16).
        const status = rest()?.status?.remote?.find((row) => row.target_id === surface.deviceId);
        const checkout = status?.session?.workspaces.flatMap((row) => row.checkouts).find((row) => row.id === surface.checkoutId);
        if (!checkout) return diagnostic(`recent: ${surface.checkoutId} is no longer open on ${surface.deviceId}`);
        expectSurface(surface.key);
        beginOpening({ checkoutId: checkout.id, deviceId: surface.deviceId, path: checkout.path, workspaceId: surface.workspaceId });
        dispatch(withDeviceForward(remoteControl(surface.deviceId, { action: "focus_tab", tab_id: surface.id })));
        return;
      }
      const checkout = rest()?.navigator?.workspaces?.flatMap((row) => row.checkouts).find((row) => row.id === surface.checkoutId);
      if (!checkout) return diagnostic(`recent: ${surface.checkoutId} is no longer open`);
      const node = localDeviceId(rest());
      const focusDevice = frontDeviceId(rest()) !== node ? { focus_device: true } : {};
      const ids = { workspace_id: surface.workspaceId, checkout_id: surface.checkoutId };
      expectSurface(surface.key);
      beginOpening({ checkoutId: checkout.id, deviceId: node, path: checkout.path, workspaceId: surface.workspaceId });
      if (surface.kind === "engine") {
        dispatch({ schema_version: 2, kind: "focus_tab", payload: { ...ids, tab_id: surface.id, ...focusDevice } });
        return;
      }
      ui().setViewFocusRequest({ workspace: workspaceKey({ device_id: node, path: checkout.path }), displayId: surface.id, from: null });
      dispatch({ schema_version: 2, kind: "focus_checkout", payload: { ...ids, display_id: surface.id, ...focusDevice } });
    },

    renameTab(tabId: string, label: string, requestId: string) {
      dispatch({ schema_version: 2, kind: "rename_tab", payload: { tab_id: tabId, label, request_id: requestId } });
    },

    /** Gives a session the one name every screen calls it by; an empty name takes it back to its automatic one (docs/adr/0021-agent-labels.md). */
    renameSession(session: import("./snapshot").WorkSession, name: string, requestId: string) {
      dispatch({ schema_version: 2, kind: "session_rename", payload: { request_id: requestId, session, name } });
    },

    reorderTab(stripId: string, toIndex: number) {
      // A device's strip is arranged by the core as this machine's is; a
      // engine tab moves on the device's own engine (`reorder_tab`).
      // A file slot moves with the device offline too; the core refuses a
      // engine move while the device is not connected.
      const context = remoteContext(rest());
      if (context) {
        const checkout = remoteView(context.session, rest()?.workspace_view)?.checkout;
        if (!checkout) return diagnostic("reorder_tab: no device checkout in front");
        dispatch({
          schema_version: 2,
          kind: "reorder_tab",
          payload: { workspace_id: checkout.workspace_id, checkout_id: checkout.id, tab_id: stripId, to_index: toIndex },
        });
        return;
      }
      diagnostic("reorder_tab: local tabs are ordered by their Agent area");
    },

    closeFocused() {
      const owner = keyboardCommandOwner();
      const agents = areaFrame("agent");
      const active = agents ? activeAgentDisplay(agents.layout)?.display.id : null;
      if (owner.kind !== "view" && active && agents?.layout.drafts?.includes(active)) return closeTab(active);
      const frame = frameNow();
      const area = owner.kind === "view" && frame ? findArea(frame.layout.root, owner.areaId) : null;
      const checkout = frontCheckout(rest());
      const tab = remoteContext(rest()) ? remoteView(remoteContext(rest())?.session ?? null, rest()?.workspace_view)?.tab : current()?.tab;
      // In Desk's room the View areas are Desk's own desk, drawn only while it shows (PRD desk-own-desk B6).
      const onDesk = ui().screen?.kind === "desk";
      const target = closeShortcutPolicy({
        owner,
        workspace: onDesk ? DESK_SCREEN : ui().screen?.kind === "workspace" ? checkout?.id ?? null : null,
        displayId: (onDesk ? drawnViews() !== null : viewUp("documents")) ? area?.active ?? null : null,
        fixed: area?.displays.some((display) => display.id === area.active && isFixedDisplay(display)) ?? false,
        paneIds: tab?.panes.map((pane) => pane.id) ?? [],
      });
      if (target.kind === "view") return closeView(target.id);
      if (target.kind === "pane") return this.closePane(target.id);
      diagnostic(`close_shortcut: ${target.reason}`);
    },

    /**
     * The new tab chord (issue 239): the View strip's New tab in the View
     * area that holds the keyboard, an agent tab at the end of the Agent area
     * showing the keyboard's pane, else one in the Agent active area.
     */
    newTabFocused() {
      const drawn = drawnViews();
      const agents = areaFrame("agent");
      const tabs = current()?.checkout.tabs ?? [];
      const paneAreas: Record<string, string> = {};
      for (const area of agents ? areasOf(agents.layout.root) : []) {
        const shown = agents?.layout.canvases[area.id] ?? area.active;
        for (const pane of tabs.find((tab) => tab.id === shown)?.panes ?? []) paneAreas[pane.id] = area.id;
      }
      const target = newTabPolicy({
        owner: keyboardCommandOwner(),
        workspace: ui().screen?.kind === "desk" ? DESK_SCREEN : ui().screen?.kind === "workspace" ? frontCheckout(rest())?.id ?? null : null,
        viewAreaIds: drawn ? areasOf(drawn.layout.root).map((area) => area.id) : [],
        paneAreas,
      });
      if (target.kind === "view" && drawn) return this.openBrowser("", drawn.workspace, target.areaId);
      createTab(target.areaId ?? undefined);
    },

    closeTab,

    /**
     * Reconnects a terminal transport or retries a pane whose restore or
     * initial holder start failed, on this machine or a connected device.
     */
    reconnectPane(paneId: string) {
      dispatch({ schema_version: 2, kind: "reconnect_pane", payload: { pane_id: paneId } });
    },

    closePane(paneId?: string) {
      const id = paneId ?? keyboardPane();
      if (remoteContext(rest())) {
        const host = remoteHost("shell.command.closePane");
        if (!host) return;
        const pane = host.view?.tab?.panes.find((row) => row.id === id);
        if (!id || !pane) return diagnostic("close_pane: no focused remote pane");
        requestClose("pane", id, [pane], host.targetId);
        return;
      }
      const here = current();
      if (!here || !id) return diagnostic("close_pane: no focused pane");
      const pane = here.checkout.tabs.flatMap((tab) => tab.panes).find((row) => row.id === id);
      if (!pane) return diagnostic("close_pane: the pane is no longer visible");
      requestClose("pane", id, [pane], null);
    },

    /**
     * 세션 닫기 on a session's row in any list (`sessionRowMenu.ts`): the
     * row's pane on whichever host holds it, through the same consequence flow
     * as the pane menu's close.
     */
    closeSession(paneId: string) {
      const targetId = remoteTargetOfPane(rest(), paneId);
      const target = closeTarget({ kind: "pane", id: paneId, targetId });
      if (!target) return diagnostic(`close_session: ${paneId} is not open on a connected host`);
      requestClose("pane", paneId, target.panes, targetId);
    },

    /**
     * The operator chose "Stop work and close" on the confirmation, or
     * 이것만 닫기 on the subtree sheet: the target alone, as an ordinary
     * close, with no second question (B12).
     */
    confirmClose() {
      const pending = ui().pendingClose;
      if (!pending) return;
      ui().setPendingClose(null);
      // The confirmation names the host it was asked about; switching devices
      // while it was open does not move the close to another one.
      sendClose(pending.kind, pending.id, pending.targetId, true);
    },

    /** 모두 닫기: the target and exactly the descendants the sheet shows at the press, in one event (D-20, D-21). */
    closeSubtree(ids: string[]) {
      const pending = ui().pendingClose;
      if (!pending) return;
      ui().setPendingClose(null);
      const target = closeTarget(pending)?.panes.map((pane) => pane.id) ?? [];
      closeAfterDrafts([...target, ...ids], { kind: "tree", close: pending, ids });
    },

    /**
     * Save and close (PRD session-files D-14): each unsaved document the
     * closing session's Views alone show is saved and its View closed, then
     * the close goes. One this page holds no text for stays open, as the
     * operator's View, for the operator to settle.
     */
    saveViewsAndClose() {
      const pending = ui().pendingViewsClose;
      if (!pending) return;
      ui().setPendingViewsClose(null);
      const state = useShellStore.getState();
      for (const view of pending.views) {
        const tab = editorTabFor(state.editor, view.tab_id);
        if (!tab) continue;
        const document = state.documents[tab.id] ?? null;
        const carries = documentCloseCarries({ draft: latestDraft(tab.id), document, dirty: tab.dirty });
        if (carries.kind !== "save") {
          diagnostic(`session close: ${tab.path} has unsaved work this page does not hold; its view stays open`);
          continue;
        }
        const save = { tab_id: tab.id, path: tab.path, contents_utf8: carries.contents };
        watchDocumentClose(tab, { workspace: pending.workspace, displayId: view.display_id }, save, document);
        dispatch({ schema_version: 2, kind: "view_layout", payload: viewLayoutPayload(pending.workspace, { action: "close", display_id: view.display_id, pending_save: save }) });
      }
      runClose(pending.then);
    },

    /** Close without saving: the session's Views of unsaved documents close with their text dropped, then the close goes. */
    closeViewsWithoutSaving() {
      const pending = ui().pendingViewsClose;
      if (!pending) return;
      ui().setPendingViewsClose(null);
      for (const view of pending.views) {
        dispatch({ schema_version: 2, kind: "view_layout", payload: viewLayoutPayload(pending.workspace, { action: "close", display_id: view.display_id, discard: true }) });
      }
      runClose(pending.then);
    },

    cancelViewsClose() {
      ui().setPendingViewsClose(null);
    },

    /**
     * Another machine's pane on this computer in the center (PRD
     * device-connect-iroh B10): the window's own page, since that pane is
     * no tab of this core's and the core hears nothing of it.
     */
    openGuestPane(paneId: string) {
      ui().setScreen({ kind: "guest", paneId });
    },

    /** Asks before this window ends another machine's pane: the work in it stops. */
    askCloseGuestPane(paneId: string) {
      ui().setGuestClose(paneId);
    },

    /**
     * The operator confirmed: a page that showed the pane shows what stands
     * in its place at once (`afterGuestClose`), while the pane's node ends it
     * and tells the machine that asked for the work, which can take seconds.
     * A close that did not go says why in one line and moves nothing: the
     * pane is still in its list, and the operator may be typing by then.
     */
    async closeGuestPane() {
      const paneId = ui().guestClose;
      if (paneId === null) return;
      ui().setGuestClose(null);
      const panes = guestPanes(rest(), catalogWorkspaces(rest()).filter((project) => !project.remote_target_id), (branch) => branch);
      const pane = panes.find((row) => row.id === paneId);
      const after = pane ? afterGuestClose(panes, pane) : ({ kind: "workspace" } as const);
      const closing = callGuestClose(paneId);
      const screen = ui().screen;
      if (screen?.kind === "guest" && screen.paneId === paneId) {
        // Its project's row, or this computer's Workspace as it stands: the page leaves at once, so the open never waits on a core that need not move.
        if (after.kind === "checkout") this.openWorkspace(localDeviceId(rest()), after.projectId, after.checkoutId);
        ui().setScreen(after.kind === "pane" ? { kind: "guest", paneId: after.paneId } : { kind: "workspace" });
      }
      const answer = await closing;
      if (!answer.ok) ui().showNotice({ level: "important", text: translate(guestCloseFailure(answer.code)), refreshable: false, key: "guest_pane_close" });
    },

    cancelGuestPaneClose() {
      ui().setGuestClose(null);
    },

    /** A Workspace command pressed over another machine's pane: said, not done (D-74). */
    refuseOnGuestPane(paneId: string) {
      const state = rest();
      const pane = guestPanes(state, [], (branch) => branch).find((row) => row.id === paneId);
      if (!pane) return;
      ui().showNotice({ level: "info", text: translate("pairing.work.onThatMachine", { name: pane.machine }), refreshable: false, key: "guest_pane_refused" });
    },

    /** Every current agent row the close lists read, this machine's and each connected device's. */
    everyAgent,

    closeTarget,

    keepOpen() {
      ui().setPendingClose(null);
    },

    refreshStatus() {
      ui().dismissNotices((notice) => notice.refreshable);
      dispatch({ schema_version: 2, kind: "refresh_status", payload: {} });
    },

    /** A close whose outcome the core could not read; asks it to check (`check_close_status`). */
    retryAgentClose(key: string) {
      dispatch({ schema_version: 2, kind: "retry_agent_close", payload: { key } });
    },
    dismissAgentClose(key: string) {
      dispatch({ schema_version: 2, kind: "dismiss_agent_close", payload: { key } });
    },
    checkCloseStatus(key: string) {
      dispatch({ schema_version: 2, kind: "check_close_status", payload: { key } });
    },

    reopenClosed() {
      // The core reopens the newest close of the device in front, and
      // `recent_closed` already speaks for that device.
      const recent = rest()?.recent_closed;
      if (!recent?.can_reopen) {
        diagnostic(`reopen_closed: nothing to reopen${recent?.reopen_blocked_reason ? ` (${recent.reopen_blocked_reason})` : ""}`);
        return;
      }
      dispatch({ schema_version: 2, kind: "reopen_closed", payload: {} });
    },

    /**
     * Splits `target`, a pane the operator pointed at, else the pane the
     * keyboard is on (`keyboardPane`). The core splits its current pane,
     * which the pointing or the click already focused.
     */
    split(direction: "right" | "down", target?: string) {
      if (remoteContext(rest())) {
        const host = remoteHost("shell.command.split");
        if (!host) return;
        const pane = host.view?.tab?.panes.find((row) => row.id === (target ?? keyboardPane()));
        if (!pane) return diagnostic("split_pane: no focused remote pane");
        sendRemote(host.targetId, { action: "split_pane", pane_id: pane.id, direction, cwd: pane.cwd || null });
        return;
      }
      const here = current();
      const paneId = target ?? keyboardPane();
      const pane = here?.tab?.panes.find((row) => row.id === paneId);
      // Named, because a split that sends nothing is otherwise invisible:
      // the core's keyboard pane outside the tab it shows was the whole
      // trace of a flaky split (with-hide/hide-private issue 476).
      if (!here?.tab?.id || !pane) return diagnostic(`create_pane: no focused pane in the visible tab (pane ${paneId ?? "none"}, tab ${here?.tab?.id ?? "none"})`);
      const requestId = remoteRequestId();
      dispatch({
        schema_version: 2,
        kind: "create_pane",
        payload: { tab_id: here.tab.id, cwd: pane.cwd, command: null, direction, request_id: requestId },
      });
      armKeyTarget(requestId);
    },

    /** Zooms or unzooms `target`, a pane the operator pointed at, else the pane the keyboard is on (`keyboardPane`). */
    toggleZoom(target?: string) {
      // Focus mode leaves the tab's layout and zoom as they are, a device pane's too; the pane is alone already (D-16, D-65).
      if (drawnPair(workspaceViewOf(rest()))) return diagnostic("toggle_zoom: pair view leaves the tab's zoom as it is");
      if (remoteContext(rest())) {
        const host = remoteHost("shell.command.zoomPane");
        if (!host) return;
        const paneId = target ?? keyboardPane();
        if (!paneId) return diagnostic("toggle_pane_zoom: no focused remote pane");
        sendRemote(host.targetId, { action: "toggle_pane_zoom", pane_id: paneId });
        return;
      }
      const paneId = target ?? keyboardPane();
      if (!paneId) return diagnostic("toggle_zoom: no focused pane");
      dispatch({ schema_version: 2, kind: "toggle_zoom", payload: { pane_id: paneId } });
    },

    /**
     * ◧ on a pane's head or in its menus, and the band's way back (PRD
     * lane-desk-pair-view B18, B20, B26, D-46, D-53): the pane beside its
     * tab's desk, or alone while it has no View to show, or, pressed on the
     * pane already there, pair view off everywhere (D-45). The core decides
     * what the desk puts in front.
     */
    togglePairView(paneId: string) {
      const pair = drawnPair(workspaceViewOf(rest()));
      askPairView(pair?.pane_id === paneId ? {} : { pane_id: paneId });
    },

    /**
     * ⌘. (B18, B26, D-45, D-53): the mode turns off wherever the keyboard
     * is; otherwise, with the keyboard on a desk tab, that tab enters it in
     * front beside the pane it belongs to, as its pin does; elsewhere the
     * focused pane enters it, beside its desk or alone. One key, one event.
     */
    pairViewKey() {
      const view = workspaceViewOf(rest());
      if (pairModeOn(view)) return askPairView({});
      const owner = keyboardCommandOwner();
      const onDesk = owner.kind === "view" && view?.layout ? findArea(view.layout.root, owner.areaId)?.active ?? null : null;
      if (onDesk) return this.pinPairView(onDesk);
      const paneId = keyboardPane();
      if (!paneId) return diagnostic("pair_view: no focused pane");
      askPairView({ pane_id: paneId });
    },

    /**
     * A desk tab's pin (B17, D-21, D-42): that tab beside the pane of the
     * agent it belongs to, or the focused pane for a tab nobody's agent
     * opened. The desk draws no pin in pair view.
     */
    pinPairView(displayId: string) {
      const view = workspaceViewOf(rest());
      const owner = view?.layout ? locateDisplay(view.layout.root, displayId)?.display.owner_pane : null;
      const paneId = owner ?? useShellStore.getState().focusedPaneId;
      if (!paneId) return diagnostic("pair_view: the pin has no pane to show beside the desk");
      askPairView({ pane_id: paneId, display_id: displayId });
    },

    /** ⌘= / ⌘- / ⌘0 scale whichever surface is showing: an image or PDF
     * zooms when its display holds the keyboard, the document's text when an
     * editor tab owns the canvas, else the focused terminal pane's. */
    textScale(direction: "in" | "out" | "reset") {
      // A viewer's zoom is its display's own, page-local and never sent.
      const owner = keyboardCommandOwner();
      const frame = frameNow();
      const area = owner.kind === "view" && frame ? findArea(frame.layout.root, owner.areaId) : null;
      if (area?.active && zoomViewer(area.active, direction)) return;
      // A pane's text size is this page's drawing, stored in the core's ui
      // state by pane id; a remote pane is sized the same way and nothing is
      // sent to its host.
      if (editorFor(useShellStore.getState().editor) && owner.kind === "view") {
        dispatch({ schema_version: 2, kind: "editor_text_scale", payload: { direction } });
        return;
      }
      const paneId = keyboardSession(rest(), owner) ?? keyboardPane();
      if (!paneId) return diagnostic("pane_text_scale: no focused pane");
      dispatch({ schema_version: 2, kind: "pane_text_scale", payload: { pane_id: paneId, direction } });
    },

    focusCheckout,

    toggleSessionFold(key: string) {
      dispatch({ schema_version: 2, kind: "session_fold_toggle", payload: { key } });
    },

    /** Folds or opens the head of `deviceId`'s work in the place whose folder is `folder` (`""` outside every project); the core keeps it. */
    toggleGuestWorkFold(deviceId: string, folder: string) {
      dispatch({ schema_version: 2, kind: "guest_work_fold_toggle", payload: { device_id: deviceId, folder } });
    },

    toggleInactiveCheckouts(projectPath: string) {
      dispatch({ schema_version: 2, kind: "inactive_checkouts_toggle", payload: { project_path: projectPath } });
    },

    /** Reports the operator's visit to a place; the core keeps the recent place cycle's order (`ui_state.recent_places`). */
    placeVisit(place: RecentPlace) {
      dispatch({ schema_version: 2, kind: "place_visit", payload: { place } });
    },

    /** Folds or unfolds an agent's children in the sidebar tree; the core keeps the choice. */
    toggleAgentTree(paneId: string) {
      dispatch({ schema_version: 2, kind: "agent_tree_toggle", payload: { pane_id: paneId } });
    },

    /** Folds or unfolds an agent's children in the 태스크 list, kept apart from the 프로젝트 tree's (PRD sidebar-task-lens D-48). */
    toggleSessionTree(paneId: string) {
      dispatch({ schema_version: 2, kind: "session_tree_toggle", payload: { pane_id: paneId } });
    },

    toggleInactiveProjects(deviceId: string) {
      dispatch({ schema_version: 2, kind: "inactive_projects_toggle", payload: { device_id: deviceId } });
    },

    /** Folds or unfolds a project's checkouts in the Projects list; the core keeps the choice and says it back as `expanded`. */
    toggleProjectCheckouts(workspace: Workspace) {
      foldProject(workspace);
    },

    /** Open the project's usable checkout and admit its disclosure in the same event. */
    openProject(workspace: Workspace, expanded: boolean | undefined) {
      const checkout = deviceConnected(rest(), workspace.device_id) ? projectCheckout(workspace, rest()?.ui_state?.recent_checkouts) : null;
      if (!checkout) return this.openProjectPanel(workspace.device_id, workspace.id);
      this.openWorkspace(workspace.device_id, workspace.id, checkout.id, undefined, expanded);
    },

    openProjectById(deviceId: string, projectId: string) {
      const workspace = catalogWorkspaces(rest()).find((row) => row.id === projectId && row.device_id === deviceId);
      if (workspace) return this.openProject(workspace, undefined);
      this.openProjectPanel(deviceId, projectId);
    },

    /** Opens or closes the agent rows under a checkout in the Projects list; they start closed and the core keeps the choice. */
    toggleCheckoutAgents(checkoutId: string) {
      dispatch({ schema_version: 2, kind: "checkout_agents_toggle", payload: { checkout_id: checkoutId } });
    },

    toggleLeftSidebar() {
      const state = rest()?.ui_state;
      if (state) setLeftSidebarVisible(!state.left_sidebar_visible);
    },

    /** Shows or hides the device rail; the core keeps the choice across a restart. */
    toggleDeviceRail() {
      setDeviceRailVisible(!railShown(rest()));
    },

    hideDeviceRail() {
      setDeviceRailVisible(false);
    },

    showDeviceRail() {
      setDeviceRailVisible(true);
    },

    focusSidebar() {
      useUiStore.setState({ overviewOpen: false, overviewReturnFocus: null, sidebarFocus: ui().sidebarFocus + 1 });
      if (!rest()?.ui_state?.left_sidebar_visible) setLeftSidebarVisible(true);
    },

    toggleOverview() {
      const state = ui();
      if (state.overviewOpen) return state.setOverviewOpen(false);
      if (state.overlay !== "none" && (state.overlay !== "search" || state.searchOver !== "none")) return;
      // What covers the screen keeps it; a place, a filter or a box inside it does not.
      if (state.workspaceDialog || state.pendingClose || (state.overlay !== "search" && coveringLayer(state.escapeLayers) !== null)) return;
      if (state.overlay === "search") state.closeOverlay();
      if (state.screen?.kind === "main") {
        if (frontCheckout(rest()) && rest()?.workspace_view) state.setScreen({ kind: "workspace" });
        return;
      }
      // Every open starts on the scope in front, the rail's device, with no project chosen (B1), as a page or as a layer.
      state.setOverview({ deviceId: null, projectId: null, panel: null });
      useUiStore.setState({ overviewReveal: null });
      if (state.screen?.kind !== "workspace" || !frontCheckout(rest()) || !rest()?.workspace_view) {
        state.setScreen({ kind: "main" });
        return;
      }
      const target = state.overlay === "search" ? state.searchReturnFocus : document.activeElement instanceof HTMLElement ? document.activeElement : null;
      useUiStore.setState({ overviewOpen: true, overviewReturnFocus: target, overlay: "none" });
    },

    /**
     * ⌘⇧M (PRD overview-device-tasks B37): the quick add over any screen, a
     * terminal holding the keyboard included; ⌘K and the find bar close
     * first, and the keyboard goes back to where it was before them. A second
     * press closes it.
     */
    openQuickAdd() {
      const state = ui();
      if (state.quickAdd) return useUiStore.setState({ quickAdd: null });
      const returnFocus = state.overlay === "search" ? state.searchReturnFocus : document.activeElement instanceof HTMLElement ? document.activeElement : null;
      if (state.overlay === "search" || state.overlay === "find") state.closeOverlay();
      useUiStore.setState({ quickAdd: { returnFocus } });
    },

    closeQuickAdd() {
      useUiStore.setState({ quickAdd: null });
    },

    openOverviewEntry() {
      if (ui().screen?.kind === "main") return;
      this.toggleOverview();
    },

    openUsageHistory() {
      // The Usage tab is the device Overview's; from a Workspace the Overview opens over it first.
      if (ui().screen?.kind !== "main" && !ui().overviewOpen) this.toggleOverview();
      // Account usage is the core's machine's, so an Overview on a device reached over a login alone moves to it.
      const screen = ui().screen;
      const shown = overviewDeviceOf(rest(), ui().overview.deviceId, screen?.kind === "main" ? screen.deviceId : null);
      if (directDevice(rest()?.navigator?.devices, shown)) ui().setOverview({ deviceId: localDeviceId(rest()), projectId: null, panel: null });
      ui().setMainView("usage");
    },

    closeOverview() {
      if (ui().overviewOpen) return ui().setOverviewOpen(false);
      if (frontCheckout(rest()) && rest()?.workspace_view) ui().setScreen({ kind: "workspace" });
    },

    /**
     * A session's record (PRD sidebar-task-lens D-44, B15, B17): in the
     * desk of the agent `at` names (operator decision 2026-11-09), by
     * default the session's own, which the core brings forward with its
     * pane, where it starts its read, or in the Overview's panel when no
     * Workspace is in front. A session with no pane on this machine opens in
     * the slot in front.
     */
    openSessionRecord(session: import("./snapshot").WorkSession, at: import("./snapshot").DetailPlace = "owner", keyboard = true) {
      if (workspaceInFront() && !ui().overviewOpen) return openDetail({ kind: "record", session }, at, keyboard);
      this.openOverview(session.device_id, { panel: { kind: "record", session } });
    },
    /**
     * A session's plan, large as a card tab on a desk (PRD hide-plan B11), in
     * the session's own slot as its record opens (operator decision
     * 2026-11-09); a mission node's `크게 ›` passes `here`, so the plan stays
     * in the slot the map was pressed in, as a worker's record does.
     */
    openPlan(session: import("./snapshot").WorkSession, at: import("./snapshot").DetailPlace = "owner") {
      leaveMissionsForSlot();
      if (ui().screen?.kind === "missions") return diagnostic("plan_open: no Workspace in front to draw the slot");
      const item = { kind: "plan", session } as const;
      sendCardOpen(item, { schema_version: 2, kind: "detail_open", payload: { item, ...placeOf(at) } });
    },
    /**
     * ⇧⌘U: pins the focused pane's plan chip open, or a Conductor pane's
     * mission chip (PRD hide-plan B7, mission-pane-chip D-07), or closes it
     * when it is pinned there. A pane with neither draws no chip and pins
     * nothing, so the popover never opens by itself later.
     */
    togglePlanChip(target?: string) {
      const state = useShellStore.getState();
      const paneId = target ?? keyboardPane();
      if (!paneId) return;
      if (ui().planPane === paneId) return ui().setPlanPane(null);
      if (planOfPane(state.rest, paneId) || missionOfPane(state.rest, allPaneAgents(state.agents, state.rest?.status?.remote), paneId)) ui().setPlanPane(paneId);
    },
    /**
     * A child's record from the one shown (B16): it takes the slot, and ←
     * comes back to the parent. From a mission's detail it opens as any record
     * does, in the Workspace in front or at Home in the Overview's panel.
     */
    openChildRecord(session: import("./snapshot").WorkSession) {
      if (ui().screen?.kind === "missions") {
        leaveMissionsForSlot();
        return this.openSessionRecord(session);
      }
      const item = { kind: "record", session } as const;
      sendCardOpen(item, { schema_version: 2, kind: "detail_open", payload: { item } });
    },
    /**
     * A pane head's title (B15): its session's record opens on the pane's
     * tab desk, or, while the drawn desk shows it in front, the desk folds.
     * The keyboard goes to the pane pressed.
     */
    togglePaneRecord(session: import("./snapshot").WorkSession, paneId: string) {
      const top = frontCard(workspaceViewOf(rest()));
      if (top?.kind === "record" && workKey(top.session) === workKey(session) && viewUp("documents")) return setWorkspaceView({ documents: false });
      this.openSessionRecord(session, { pane: paneId }, false);
    },
    searchSessionWork(query: string, options?: Partial<import("./snapshot").SessionSearchOptions>) {
      dispatch({ schema_version: 2, kind: "session_work_search", payload: { query, ...(options ? { options } : {}) } });
    },
    setMissedStatus(session: import("./snapshot").WorkSession, id: string, status: "open" | "dismissed") {
      dispatch({ schema_version: 2, kind: "session_missed_status", payload: { session, id, status } });
    },
    /**
     * A title for a project's backlog (PRD overview-device-tasks D-10, D-13,
     * D-34): a memo at once, or one title-only GitHub issue; a missed line's
     * `백로그로` names the line. The returned intent names the item in
     * `issue_work.backlog` and is what a retry sends again.
     */
    addBacklog(workspaceId: string, title: string, missed?: { session: import("./snapshot").WorkSession; id: string }, destination?: { kind: "local" } | { kind: "github"; repository: string }): string {
      const intent = backlogIntent();
      dispatch({ schema_version: 2, kind: "backlog_add", payload: { intent, workspace_id: workspaceId, title, destination: destination?.kind ?? "local", ...(destination?.kind === "github" ? { repository: destination.repository } : {}), ...(missed ? { missed } : {}) } });
      return intent;
    },
    /** `다시 시도` on a failed item: the same intent, so a create GitHub already made is joined, not repeated (B30, B45). */
    retryBacklog(intent: string) {
      dispatch({ schema_version: 2, kind: "backlog_retry", payload: { intent } });
    },
    /** `지우기` on a failed item; for a missed line's item the core also puts the line away (one event). */
    dismissBacklog(intent: string) {
      dispatch({ schema_version: 2, kind: "backlog_dismiss", payload: { intent } });
    },
    /** `되돌리기` (B32): a memo is deleted, an issue closed, and a missed line it came from opens again. */
    undoBacklog(workspaceId: string, taskKey: string) {
      dispatch({ schema_version: 2, kind: "backlog_undo", payload: { workspace_id: workspaceId, task_key: taskKey } });
    },
    /** Where an item came from, for its panel (B31). */
    readBacklogOrigin(workspaceId: string, deviceId: string, taskKey: string) {
      dispatch({ schema_version: 2, kind: "backlog_origin", payload: { workspace_id: workspaceId, device_id: deviceId, task_key: taskKey } });
    },
    /** No screen shows that item's origin any more: the core drops the session text it held for it. */
    closeBacklogOrigin(workspaceId: string, deviceId: string, taskKey: string) {
      dispatch({ schema_version: 2, kind: "backlog_origin_close", payload: { workspace_id: workspaceId, device_id: deviceId, task_key: taskKey } });
    },
    /** The projects the Projects tab shows, in its order, for the disk sweep; none when it is hidden (D-15, B53). */
    watchDisk(workspaceIds: readonly string[]) {
      dispatch({ schema_version: 2, kind: "disk_watch", payload: { workspace_ids: [...workspaceIds] } });
    },
    /** A session thread of `paneId` (B25): its record is read, and read on as the session writes, until it closes. */
    openThread(paneId: string, paneConversation = false) {
      dispatch({ schema_version: 2, kind: "session_thread_open", payload: { pane_id: paneId, ...(paneConversation ? { pane_conversation: true } : {}) } });
    },
    /** The page before the oldest one the thread holds. */
    readOlderThread(generation: number) {
      dispatch({ schema_version: 2, kind: "session_thread_older", payload: { generation } });
    },
    /** The page after the newest one a detached thread holds (a find moved it to an older hit); the one that reaches the record's end makes it live again. */
    readNewerThread(generation: number) {
      dispatch({ schema_version: 2, kind: "session_thread_newer", payload: { generation } });
    },
    /** A detached thread read again from its newest page, as an open reads it. */
    readLatestThread(generation: number) {
      dispatch({ schema_version: 2, kind: "session_thread_latest", payload: { generation } });
    },
    /**
     * A find over the open thread's whole record, or over the Hide Bot conversation `bot` names in its place: a term
     * other than the find's searches it (sent on Enter, not on each key), the same term steps (`1` older, `-1` newer),
     * and an empty term ends it.
     */
    findInThread(generation: number, term: string, step: -1 | 0 | 1, bot?: BotConversation) {
      dispatch({ schema_version: 2, kind: "session_thread_find", payload: bot ? { generation, term, step, bot } : { generation, term, step } });
    },
    closeThread() {
      dispatch({ schema_version: 2, kind: "session_thread_close", payload: {} });
    },
    /**
     * Changes the model or the effort of the session thread `generation` shows, the way its agent does in its
     * terminal (`[switch]` of its definition); answered on the thread's input state by the request id returned,
     * or null when nothing could be sent.
     */
    switchThread(generation: number, paneId: string, change: { model: string } | { effort: string }): string | null {
      const requestId = crypto.randomUUID();
      const sent = dispatch({ schema_version: 2, kind: "session_thread_switch", payload: { generation, pane_id: paneId, request_id: requestId, ...change } });
      return sent === false ? null : requestId;
    },
    /** The same moves on a pane's waiting line (PRD desk-queue B7, B14-B17), which every window and the phone share. */
    inputQueue(paneId: string, action: QueueAction, id?: number) {
      dispatch({ schema_version: 2, kind: `input_queue_${action}`, payload: id === undefined ? { pane_id: paneId } : { pane_id: paneId, id } });
    },
    /**
     * ■ on the session input (B10-B12): the keys the agent's `[interrupt]` names, typed while it works, and its
     * waiting line paused; answered on the thread's input state by the request id returned, or null when nothing
     * could be sent.
     */
    interruptThread(generation: number, paneId: string): string | null {
      const requestId = crypto.randomUUID();
      const sent = dispatch({ schema_version: 2, kind: "session_thread_interrupt", payload: { generation, pane_id: paneId, request_id: requestId } });
      return sent === false ? null : requestId;
    },
    /** The Overview panel's record: read, without the lane moving. */
    readSessionRecord(session: import("./snapshot").WorkSession) {
      dispatch({ schema_version: 2, kind: "session_record_open", payload: { session } });
    },
    /** The Overview panel's record closed: the record in front of the desk, when there is one, is read again. */
    leaveOverviewRecord() {
      // Another record taking the panel reads its own session; only a record that left the screen hands the read back.
      const state = ui();
      const shown = state.overviewOpen || state.screen?.kind === "main";
      if (shown && state.overview.panel?.kind === "record") return;
      const top = frontCard(workspaceViewOf(rest()));
      const lane = top?.kind === "record" ? top.session : null;
      if (lane) dispatch({ schema_version: 2, kind: "session_record_open", payload: { session: lane } });
      else dispatch({ schema_version: 2, kind: "session_record_close", payload: {} });
    },
    /** `레인에서 보기` (B18): the Overview closes, the checkout opens and a desk shows the same record. */
    viewRecordInLane(deviceId: string, workspaceId: string, checkoutId: string, session: import("./snapshot").WorkSession) {
      this.closeOverview();
      this.openWorkspace(deviceId, workspaceId, checkoutId);
      const item = { kind: "record", session } as const;
      sendCardOpen(item, { schema_version: 2, kind: "detail_open", payload: { item } });
    },
    /**
     * A tile of the record's 결과물 gallery (PRD session-docs-and-assistant
     * D-40): its View in front of its checkout's documents. In the
     * Workspace on screen it is a pane's `N views` row; anywhere else the
     * checkout comes forward naming the View, which brings the session that
     * opened it to the keyboard when its strip does not show it. A device's
     * View needs its device's Workspace in front first, so there only the
     * Workspace comes forward.
     */
    openRecordView(view: import("./snapshot").RecordView) {
      this.openViewAt(view.device_id, view.checkout_path, view.display_id);
    },

    /**
     * A View of a checkout, wherever the screen is: in the Workspace on
     * screen it comes to the front of the documents; anywhere else the
     * checkout comes forward naming it. A device's View needs its device's
     * Workspace in front first, so there only the Workspace comes forward.
     */
    openViewAt(deviceId: string, checkoutPath: string, displayId: string) {
      const front = frontViewWorkspace();
      const state = ui();
      if (!state.overviewOpen && state.screen?.kind !== "main" && state.screen?.kind !== "desk" && state.screen?.kind !== "missions" && state.screen?.kind !== "automations" && front?.device_id === deviceId && front.path === checkoutPath) {
        showDocuments();
        focusView(displayId, true);
        return;
      }
      const project = catalogWorkspaces(rest()).find((row) => row.device_id === deviceId && row.checkouts.some((checkout) => checkout.path === checkoutPath));
      const checkout = project?.checkouts.find((row) => row.path === checkoutPath);
      if (!project || !checkout) return diagnostic(`record view: ${checkoutPath} is no longer open on ${deviceId}`);
      const node = localDeviceId(rest());
      if (deviceId !== node) return this.openWorkspace(deviceId, project.id, checkout.id);
      beginOpening({ checkoutId: checkout.id, deviceId: node, path: checkout.path, workspaceId: project.id });
      ui().setViewFocusRequest({ workspace: workspaceKey({ device_id: node, path: checkout.path }), displayId, from: null });
      dispatch({ schema_version: 2, kind: "focus_checkout", payload: { workspace_id: project.id, checkout_id: checkout.id, display_id: displayId, ...(frontDeviceId(rest()) !== node ? { focus_device: true } : {}) } });
    },

    toggleTool,
    toggleExplorer,
    foldTree,
    closeTool,
    closeDocuments,
    toggleDocuments,
    showDocuments,
    closeLane,

    toggleLane() {
      // In Desk's room the right side is Desk's desk, which `deskToggleDesk` opens and folds.
      if (ui().screen?.kind === "desk") return this.deskToggleDesk();
      return toggleLane();
    },

    /**
     * ⌘E in Desk's room (operator decision 2026-11-27, replacing 2026-11-25's close and reopen of the session): the left
     * opens as a thread's panel toggle opens it, with the keyboard in the desk's area in front, as a work tab's ⌘E opens
     * its right lane, and pressed again folds the left, a session there with it, its tabs kept, the keyboard going back
     * to where it was (`toggleLeft`). The room's own desk with no tab has nothing to show, which only the log says.
     */
    deskToggleDesk() {
      const room = ui().deskRoom;
      const view = deskViewOf(rest(), deskThreadNow());
      const tabs = deskTabCount(view);
      const next = toggleLeft(room, tabs);
      if (next === room) return diagnostic("toggle_lane: Desk's desk holds no tab to show");
      ui().setDeskRoom(() => next);
      if (view && tabs > 0 && next.left !== null) ui().setViewFocusRequest({ workspace: workspaceKey(view), areaId: view.layout.active_area });
    },

    setWorkspaceView,

    revealInExplorer,

    showTool,

    /** A History row's diff in the active View area's preview (a single click) or pinned (a double click). */
    selectChange(path: string, committed: boolean, preview: boolean) {
      selectChangeIn(path, committed, preview, false);
    },

    /** "Open to the side" on a History row (S7 B4): its diff pinned beside the active View area. */
    openChangeBeside(path: string, committed: boolean) {
      selectChangeIn(path, committed, false, true);
    },

    openShortcuts() {
      ui().openOverlay(ui().overlay === "shortcuts" ? "none" : "shortcuts");
    },

    /**
     * ⌘F on the focused pane. An agent that searches its own conversation
     * hands the question to the core, which opens the agent's search or
     * answers that this pane's find bar should open (`FindBar` acts on the
     * answer); any other pane's find bar opens now. The core searches a
     * device pane through that device's engine. A pane that shows its
     * conversation opens the bar on the conversation's whole record.
     */
    openFind(target?: string) {
      // On Hide Bot's screen the find is over the conversation where the keyboard is (`deskFindPlace`): another place
      // ends the find standing and opens the bar there.
      if (ui().screen?.kind === "desk" && target === undefined) {
        const at = focusedPlace(document.activeElement);
        const conversation = conversationRow(useShellStore.getState().deskThreads, ui().deskRoom.bot)?.number ?? null;
        const place = deskFindPlace(ui().deskRoom, at === null ? null : at.closest("[data-desk-tab-panel]") ? "left" : "side", conversation);
        const was = ui().overlay === "find" ? ui().deskFind : null;
        if (was && sameDeskFind(was, place)) {
          document.querySelector<HTMLInputElement>("[data-find-bar] input")?.focus();
          return;
        }
        if (was) this.endDeskFind(was);
        useUiStore.setState({ deskFind: place });
        ui().openOverlay("find");
        return;
      }
      if (ui().overlay === "find") {
        document.querySelector<HTMLInputElement>("[data-find-bar] input")?.focus();
        return;
      }
      // A pointed-at pane is focused by the pointing; the find bar follows the
      // focused pane, so only the agent's own search needs the target named.
      // ⌘F in a session's tab on a desk finds in that session, and its bar stands there.
      const beside = target === undefined || target === keyboardSession(rest(), keyboardCommandOwner()) ? keyboardSession(rest(), keyboardCommandOwner()) : null;
      useUiStore.setState({ findBeside: beside });
      const paneId = target ?? beside ?? keyboardPane();
      // A pane that shows its conversation finds in the conversation's record, not in its terminal or the agent's own find.
      if (paneId && ui().paneConversation?.paneId === paneId) {
        ui().openOverlay("find");
        return;
      }
      const agent = paneId ? contextAgents(rest(), rest()?.navigator?.agents ?? []).find((row) => row.pane_id === paneId) : undefined;
      if (paneId && agent?.own_find) {
        const requestId = remoteRequestId();
        ui().setAgentFindRequest({ id: requestId, owner: keyboardOwner() });
        dispatch({ schema_version: 2, kind: "pane_find_open", payload: { pane_id: paneId, request_id: requestId } });
        return;
      }
      ui().openOverlay("find");
    },

    /** Ends the find on Hide Bot's screen over `place`: its search in the core stops, and nothing stands lit. */
    endDeskFind(place: DeskFind) {
      if ("bot" in place) return this.findInThread(0, "", 0, place.bot);
      const thread = useShellStore.getState().sessionThread;
      if (thread?.pane_id === place.session) this.findInThread(thread.generation, "", 0);
    },

    /**
     * Add a project: the dialog, whose ways depend on the host chosen and on whether this window has a folder picker (`hostWays`).
     * `device` is the host it opens on, the focused device without one. `opener` is a surface that wants the project for itself,
     * such as a bot overview's start folder: the dialog says why under its title and hands it the first project it adds.
     */
    openAddProject(device: string | null = null, opener: AddProjectOpener | null = null) {
      ui().setAddProjectDevice(device);
      ui().setAddProjectOpener(opener);
      ui().openOverlay("add_project");
    },

    /** ⌘P: the file palette over hided's index of the focused checkout. */
    openFilePalette() {
      ui().openOverlay(ui().overlay === "file_palette" ? "none" : "file_palette");
    },

    /** ⌘K: the palette that searches the snapshot's agents, projects and checkouts. */
    openSearch() {
      ui().openOverlay(ui().overlay === "search" ? "none" : "search");
    },

    /** Asks for the index of `root` on `device`; a device's is walked by its helper. */
    requestFileIndex(root: string, query: string, device: string, browse = false) {
      dispatch({ schema_version: 2, kind: "file_index", payload: { root, query, ...(browse ? { browse } : {}), ...deviceField(device, localDeviceId(rest())) } });
    },

    /** Reads what the agent in `paneId` asks on its own screen now; a `pane_ask` frame answers (PRD desk-2-ui B14). */
    askPane(deviceId: string, paneId: string) {
      dispatch({ schema_version: 2, kind: "pane_ask", payload: { device_id: deviceId, pane_id: paneId } });
    },

    /**
     * Answers the ask a `pane_ask` frame showed with one of its choice ids, as the phone does: `ask` goes back as
     * the frame gave it, untouched, and the daemon types the keys the agent's screen takes for the choice only
     * while the agent asks exactly that. Returns the request id the `pane_choice_result` frame names, or null when
     * nothing could be sent.
     */
    answerPane(deviceId: string, paneId: string, ask: PhoneAsk, choice: string): string | null {
      const requestId = crypto.randomUUID();
      const sent = dispatch({ schema_version: 2, kind: "pane_choice", payload: { request_id: requestId, device_id: deviceId, pane_id: paneId, choice, ask } });
      return sent === false ? null : requestId;
    },

    /**
     * Asks every project's index at once (Desk's ⌘P with no session open, PRD desk-2-ui B38); `prefer`, the
     * project Desk named last, comes first in the answer.
     */
    requestFileIndexAll(query: string, prefer?: { device_id: string; root_path: string }) {
      dispatch({ schema_version: 2, kind: "file_index_all", payload: prefer ? { query, prefer } : { query } });
    },

    /**
     * A palette pick opens in the checkout's preview tab (B12) and closes the palette; finding a file to
     * edit, it opens an HTML file's source, as Desk's palette does (docs/ui-behavior/files.md, An HTML file's one tab).
     */
    openIndexEntry(path: string) {
      ui().closeOverlay();
      // The core's selected_path may already be this file from an earlier
      // open, so the row is highlighted from the pick itself (B3).
      ui().setExplorerSelection(path);
      openInFront(path, true, "file_open", false, true);
    },

    /** A pick from "Open file to the side": a pinned display beside the active area (S7 B4), an HTML file's source. */
    openIndexEntryBeside(path: string) {
      ui().closeOverlay();
      ui().setExplorerSelection(path);
      openInFront(path, false, "file_open", true, true);
    },

    /**
     * Registers a folder on `deviceId`; a device's own helper judges it against that device's home.
     * `confirmed` carries the operator's answer to the question a folder outside home asks: it names
     * that same path, and the boundary takes it for no other (PRD wsl-device B15). `requestId` names
     * the add so its refusal is read as its own (`last_error.request_id`, `path_refused.request_id`).
     */
    createWorkspace(path: string, label: string, deviceId = localDeviceId(rest()), confirmed = false, requestId?: string) {
      const confirmation = confirmed ? { confirmed_outside_home: path } : {};
      const request = requestId ? { request_id: requestId } : {};
      dispatch({ schema_version: 2, kind: "create_workspace", payload: { ...deviceField(deviceId, localDeviceId(rest())), path, label, initialize_git: false, ...confirmation, ...request } });
    },

    /**
     * Asks whether a clone could land at `parent/name` on `deviceId`: hided's `$HOME` line answers for
     * the core's machine, the device's node for a device; answered as a `clone_target` frame.
     */
    checkCloneTarget(parent: string, name: string, deviceId = localDeviceId(rest())) {
      dispatch({ schema_version: 2, kind: "clone_target", payload: { ...deviceField(deviceId, localDeviceId(rest())), parent, name } });
    },

    /** Clones `url` into `parent/name` on `deviceId`; the core reports it as `repository_clone`. */
    cloneRepository(url: string, parent: string, name: string, deviceId = localDeviceId(rest())) {
      dispatch({ schema_version: 2, kind: "clone_repository", payload: { ...deviceField(deviceId, localDeviceId(rest())), url, parent, name } });
    },

    /** One folder under `deviceId`'s home for Add a project's folder list, answered as a `home_folder_list` frame. */
    listHomeFolder(deviceId: string, path: string) {
      dispatch({ schema_version: 2, kind: "home_folder_list", payload: { device_id: deviceId, path } });
    },

    /** The projects worth adding on `deviceId`, answered as an `importable_projects` frame (PRD device-add-project D-09). */
    listImportableProjects(deviceId: string) {
      dispatch({ schema_version: 2, kind: "importable_projects", payload: { device_id: deviceId } });
    },

    /** The core remembers the folder the list last showed on each machine (PRD device-add-project D-04). */
    setAddProjectFolder(deviceId: string, path: string) {
      dispatch({ schema_version: 2, kind: "add_project_folder_set", payload: { device_id: deviceId, path } });
    },

    cancelRepositoryClone(id: number) {
      dispatch({ schema_version: 2, kind: "cancel_repository_clone", payload: { id } });
    },

    /** Asks where Create new project would make `name` in `parent` on `deviceId`; answered as a `project_target` frame. */
    probeProjectTarget(parent: string, name: string, deviceId = localDeviceId(rest())) {
      dispatch({ schema_version: 2, kind: "project_target", payload: { ...deviceField(deviceId, localDeviceId(rest())), parent, name } });
    },

    /** Makes `path` as a new folder with its own Git repository on `deviceId`, then registers it there. */
    createProject(path: string, label: string, deviceId = localDeviceId(rest())) {
      dispatch({ schema_version: 2, kind: "create_workspace", payload: { ...deviceField(deviceId, localDeviceId(rest())), path, label, initialize_git: true, new_folder: true } });
    },

    /** Removes a registration after its panes close (D-10); the folder is never touched. */
    removeWorkspace(workspaceId: string, closeDescendants: string[] = []) {
      dispatch({ schema_version: 2, kind: "remove_workspace", payload: { workspace_id: workspaceId, ...(closeDescendants.length > 0 ? { close_descendant_pane_ids: closeDescendants } : {}) } });
    },

    ...explorerOps(explorerTarget, () => explorerContext(rest()).device),

    /**
     * The Explorer's listing, expansion and changes for the checkout at
     * `root` on `device` whatever is in front: Desk's Explorer of its
     * session's checkout (PRD desk-2-ui B35). Its changes carry `desk: true`,
     * so the core plans them against that checkout.
     */
    explorerIn(device: string, root: string) {
      return explorerOps(() => ({ root, ...deviceField(device, localDeviceId(rest())), desk: true }), () => device);
    },

    /**
     * A file chip a session's or Hide Bot's words drew, pressed: it opens as
     * a terminal's link to that file does (`openTerminalPath`), where
     * `linkWhere` says. On the modifier this computer's file goes to its
     * default application; a device's file has no form here, so it opens as
     * a plain press does. `paneId` is the pane whose conversation drew it.
     */
    openFileLink(file: import("./answerPaths").FoundAnswerPath, external: boolean, paneId?: string, from?: PressPlace) {
      const bridge = hostBridge();
      if (file.kind === "outside") {
        if (!bridge) return diagnostic("file link: this host cannot open a path");
        const where = linkHere("outside", external, from);
        if (where.to === "system") return bridge.openPath(file.path);
        // A path outside every project is a terminal's outside link, as this computer's host found it.
        return this.openOutsideFile({ real: file.path, kind: file.folder ? "directory" : "file" }, null, null, "auto", where, paneId, from);
      }
      const ownsIt = bridge !== null && file.device === windowDeviceId(rest()?.navigator?.devices);
      const where = linkHere("file", external && ownsIt, from);
      if (where.to === "system") return bridge!.openPath(file.path);
      const place = checkoutAtRoot(rest(), file.device, file.root);
      if (!place) return diagnostic("file link: checkout unavailable");
      this.openCheckoutPath({ checkout: place.checkout, path: file.path, deviceId: file.device }, "file", null, null, "auto", where, paneId, [file.path], from);
    },

    /**
     * A path of a registered checkout a link names, opened where `where`
     * says (docs/ARCHITECTURE.md, A clicked path is one event): on Hide Bot's
     * desk a file opens there, an HTML file as its page unless `source`; in
     * a Workspace, or with no Views in front, one event naming the checkout:
     * `browser_open` for HTML, `file_open` or `reveal_path` for another file
     * or Open source, `reveal_path` for a folder. A file of another checkout
     * opens in the Workspace in front and moves no checkout; a file of the
     * checkout in front, or a folder, is revealed with its checkout forward.
     * `lineKeys` are the spellings the file view looks its line up by.
     */
    openCheckoutPath(owner: { checkout: Checkout; path: string; deviceId: string }, kind: "file" | "directory", line: number | null, column: number | null, mode: "auto" | "source", where: LinkWhere, openerPane: string | undefined, lineKeys: string[], from?: PressPlace) {
      const { path, deviceId } = owner;
      // An HTML file opens as its page unless its source was asked for; the core decides, and its source opens at this line.
      if (kind === "file" && line !== null) requestLine(lineKeys, line, column);
      if (where.to === "desk" && kind === "file") return this.deskOpen({ kind: "file", device_id: deviceId, root: owner.checkout.path, path }, { ...(mode === "source" ? { source: true } : {}), from });
      // The pane's agent opens what lands in View (PRD view-opener-feedback D-02).
      const opener = { ...(openerPane ? { opener_pane: openerPane } : {}), ...(mode === "source" ? { source: true } : {}) };
      const front = where.to === "workspace" ? where.workspace : null;
      const here = kind === "file" && front?.device_id === deviceId && front.path !== owner.checkout.path ? front : null;
      if (kind === "file") followOpen(path, "file", null, here ?? { device_id: deviceId, path: owner.checkout.path });
      // A node's own checkout is its machine's path: hided leaves it to that node's helper, not the core's roots.
      const device = deviceField(deviceId, localDeviceId(rest()));
      if (here) {
        dispatch({
          schema_version: 2,
          kind: "file_open",
          payload: { path, workspace_id: owner.checkout.workspace_id, checkout_id: owner.checkout.id, preview: false, view: here, ...device, ...opener },
        });
        return;
      }
      dispatch({
        schema_version: 2,
        kind: "reveal_path",
        payload: { path, workspace_id: owner.checkout.workspace_id, checkout_id: owner.checkout.id, is_directory: kind === "directory", ...device, ...opener },
      });
    },

    /**
     * A single click opens the active area's preview slot; a double click
     * pins it. An HTML file opens as its page unless `source` asks for its text.
     */
    openFile(path: string, preview: boolean, source = false) {
      openInFront(path, preview, "file_open", false, source);
    },

    /** "Open to the side" (S7 B4): a second, pinned display in the next area, an HTML file as its source. */
    openFileBeside(path: string) {
      openInFront(path, false, "file_open", true, true);
    },

    /** The View `displayId` of an HTML file turns into its page or its source in place (`view_show_as`). */
    showViewAs(workspace: ViewWorkspace, displayId: string, form: HtmlForm) {
      dispatch({ schema_version: 2, kind: "view_show_as", payload: { workspace: { device_id: workspace.device_id, path: workspace.path }, display_id: displayId, form } satisfies ViewShowAsPayload });
    },

    /**
     * A browser display of `url` in a Workspace (issue 155): the front one,
     * or the one a page that opened a tab belongs to, beside that page
     * (`besideDisplay`) so it stays in view. An address the Workspace
     * already shows is focused and loaded again.
     */
    openBrowser(url: string, workspace?: ViewWorkspace, areaId?: string, besideDisplay?: string, openerPane?: string) {
      const target = workspace ?? frontViewWorkspace();
      if (!target) return diagnostic("browser_open: no Workspace in front");
      if (isDeskWorkspace(target)) ui().setDeskRoom(showDesk);
      // The keyboard goes with a page the operator opened, as with a file;
      // a page's own new tab leaves it with the page that asked, and a New
      // tab's address field takes it as it mounts.
      const follows = url !== "" && !besideDisplay;
      dispatch({
        schema_version: 2,
        kind: "browser_open",
        payload: {
          url,
          workspace: { device_id: target.device_id, path: target.path },
          ...(areaId ? { area_id: areaId } : {}),
          ...(besideDisplay ? { beside_display: besideDisplay } : {}),
          ...(openerPane ? { opener_pane: openerPane } : {}),
          ...(follows ? { request_id: followBrowserOpen(target) } : {}),
        },
      });
    },

    /**
     * A file page's link to a file of its checkout at `root` that is not a
     * page (docs/browser-displays/ownership-and-opening.md, Opening a page):
     * the file view of `path` opens beside the page `pageId`, which stays.
     * A page of Desk's desk names its checkout's machine by its origin.
     */
    openPageFile(workspace: ViewWorkspace, pageId: string, root: string, path: string) {
      if (isDeskWorkspace(workspace)) {
        const layout = deskViewAt(rest(), workspace)?.layout;
        const origin = layout ? locateDisplay(layout.root, pageId)?.display.origin : undefined;
        if (!origin) return diagnostic("page file link: the Desk page has no checkout");
        return this.deskOpen({ kind: "file", device_id: origin.device_id, root, path }, { beside: true });
      }
      const place = checkoutAtRoot(rest(), workspace.device_id, root);
      if (!place) return diagnostic("page file link: its checkout is not registered");
      // The page's Workspace is in front, where its link was clicked; the
      // file may be another checkout's, as a page of it can be shown here.
      dispatch({
        schema_version: 2,
        kind: "file_open",
        payload: {
          path,
          workspace_id: place.workspace,
          checkout_id: place.checkout.id,
          preview: false,
          beside: true,
          view: { device_id: workspace.device_id, path: workspace.path },
          ...deviceField(workspace.device_id, localDeviceId(rest())),
        },
      });
    },

    /**
     * A web address a pane, a text or a card links to, opened where
     * `linkWhere` says: a browser display in the Workspace in front or on
     * Hide Bot's desk in a bot's room, and the default browser on ⌘ (Ctrl off
     * macOS) or where no Views are in front (All projects, an Overview, a
     * mission). The default browser is reached the way a page's own link is:
     * the desktop host routes `window.open` to the system, and a browser tab
     * opens a tab. `openerPane` is the pane whose terminal or conversation
     * holds the link; beside the task board that pane comes forward first, as
     * a page opens in its Workspace (`linkPlace`).
     */
    openLink(url: string, external: boolean, openerPane?: string, from?: PressPlace) {
      const page = (workspace: ViewWorkspace) => {
        if (openerPane !== undefined && ui().screen?.kind === "board") openAgent(openerPane);
        this.openBrowser(url, workspace, undefined, undefined, openerPane);
      };
      // A device's local-network link opens beside its pane, through the
      // device, just as a host's local link opens inside its paired screen.
      // A public modified click keeps the showing computer's browser.
      // Only a Workspace in front opens such a page as that machine's: a
      // page of Hide Bot's desk opened from here would be this machine's (its
      // machine comes from a session's own View alone), so in a bot's room and
      // with no Workspace in front the link goes nowhere rather than to this
      // machine's browser or loopback.
      const onDevice = openerPane !== undefined && remoteTargetOfPane(rest(), openerPane) !== null;
      if ((isRemoteView() || onDevice) && localNetworkLink(url)) {
        const there = linkHere("page", false, undefined, openerPane);
        if (there.to !== "workspace") return diagnostic("open link: another machine's local address with no Workspace in front");
        return page(there.workspace);
      }
      const where = linkHere(isMailAddress(url) ? "mail" : "page", external, from, openerPane);
      if (where.to === "workspace") return page(where.workspace);
      if (where.to === "desk") {
        // Pressed in the room, the page lands in 파일 (`tabFor`), a thread in 스레드 set aside.
        if (from !== undefined) ui().setDeskRoom((room) => showDesk(room, from));
        return this.openBrowser(url, where.workspace);
      }
      window.open(url, "_blank", "noopener,noreferrer");
    },

    /**
     * A web address clicked in a terminal or a text, with or without the
     * modifier: it opens as `openLink` opens it, the operator's choice of
     * the default browser swapping the two (`clickAsksSystem`).
     */
    openClickedLink(url: string, modifier: boolean, openerPane?: string, from?: PressPlace) {
      this.openLink(url, clickAsksSystem("page", modifier, rest()?.ui_state?.link_open ?? "hide"), openerPane, from);
    },

    /** A checkout's pull request (PRD checkout-pr-glyph-card D-02, D-11): a link, and the default browser's for an SSH device's checkout. */
    openPullRequest(url: string, deviceId: string, external: boolean) {
      this.openLink(url, external || deviceId !== localDeviceId(rest()));
    },

    /** A project's repository page, as its host's unit made it: the default browser's for an SSH device's project, as for its pull request. */
    openRepository(url: string, deviceId: string, external: boolean) {
      this.openLink(url, external || deviceId !== localDeviceId(rest()));
    },

    /**
     * A path a terminal link names on this window's machine: on ⌘ (Ctrl off
     * macOS) the desktop host hands it to the operating system; a path inside
     * a registered checkout opens where `linkWhere` says, under the checkout
     * whose physical root holds it longest (`openCheckoutPath`); a file
     * outside every checkout opens read-only in the Workspace in front
     * (`openOutsideFile`). A project's path another machine answered for
     * (`found.device`) opens as a plain click opens it on the modifier too,
     * since this computer's system has no such file.
     */
    openTerminalPath(found: FoundPath, line: number | null, column: number | null, external: boolean, mode: "auto" | "source" = "auto", openerPane?: string) {
      const away = found.device !== undefined;
      const bridge = away ? null : hostBridge();
      if (!away && !bridge) return diagnostic("terminal link: this host cannot open a path");
      // Where it goes is read at the press; the modifier, or a folder in a bot's room, needs no owner.
      const where = linkHere(found.kind === "directory" ? "folder" : "file", external && !away);
      if (where.to === "system") return bridge ? bridge.openPath(found.real) : diagnostic("terminal link: a bot's room holds no folder of another machine");
      void terminalPathOwner(found).then((owner) => {
        if (owner === undefined) return;
        if (owner) return this.openCheckoutPath(owner, found.kind, line, column, mode, where, openerPane, [owner.path, found.real]);
        if (!bridge) return;
        const outside = linkHere("outside", external);
        if (outside.to === "system") return bridge.openPath(found.real);
        this.openOutsideFile(found, line, column, mode, outside, openerPane);
      });
    },

    /** A program's link to a file outside every project of `device`, which only that machine's own window opens: says so, and what opens it here. */
    outsideDeviceProjects(device: string) {
      ui().showNotice({ level: "info", text: translate("panes.link.outsideDeviceProjects", { device: machineName(rest()?.navigator?.devices, device, translate) }), refreshable: false, key: "terminal_link_outside" });
    },

    /**
     * A file outside every checkout (PRD outside-path-in-hide B1-B3, B13): the
     * desktop host grants it to this window and the core shows a read-only
     * tab of it, by its grant alone, in the Workspace in front, or with none
     * in front in the Workspace of the pane that printed it, brought forward;
     * in a bot's room (`where` names Hide Bot's desk) on that thread's desk.
     * The host hands to the system what no viewer shows (a folder, audio, a
     * program, past the size, the grants full), and so does a window that is
     * not on the core's machine, which may not open one (D-09).
     */
    openOutsideFile(found: FoundPath, line: number | null, column: number | null, mode: "auto" | "source", where: LinkWhere, openerPane?: string, from?: PressPlace) {
      const bridge = hostBridge();
      if (!bridge) return diagnostic("terminal link: this host cannot open a path");
      const external = externalBridge();
      const now = rest();
      const onCore = now !== null && windowDeviceId(now.navigator?.devices) === localDeviceId(now);
      const onDesk = where.to === "desk";
      // The core keeps a Workspace in front while the page shows All
      // projects or an Overview; a tab opened there would land out of sight.
      const front = ui().screen?.kind === "workspace" ? frontViewWorkspace() : null;
      const own = windowDeviceId(now?.navigator?.devices);
      const pane = !front && !onDesk && openerPane ? paneContext(now, openerPane) : null;
      const target = front ?? (pane?.root && pane.device === own ? { device_id: own, path: pane.root } : null);
      if (!external || !onCore || found.kind !== "file" || !(target || onDesk)) {
        bridge.openPath(found.real);
        return;
      }
      void external.open(found.real, mode).then((granted) => {
        if (!granted) return;
        if (line !== null && granted.kind === "text") requestLine([externalLineKey(granted.id)], line, column);
        if (onDesk) {
          const request_id = this.deskOpen({ kind: "outside", grant: granted.id, name: granted.name, file_kind: granted.kind }, { from });
          if (request_id) notePendingGrant(granted.id, request_id);
          return;
        }
        if (!target) return;
        const request_id = followBrowserOpen(target);
        notePendingGrant(granted.id, request_id);
        dispatch({
          schema_version: 2,
          kind: "external_open",
          payload: {
            grant: granted.id,
            name: granted.name,
            kind: granted.kind,
            request_id,
            // The pane whose link was pressed owns the View, a shell's too (D-54).
            ...(openerPane ? { opener_pane: openerPane } : {}),
            ...(front ? { workspace: front } : { pane_id: openerPane, reveal: true }),
          },
        });
      }, () => diagnostic("terminal link: the desktop host did not answer for an outside file"));
    },

    /**
     * The desktop host's grants when this window attaches (PRD
     * outside-path-in-hide D-07): an outside file's tab whose grant the host
     * no longer holds, since the app quit, goes.
     */
    keepExternalGrants(live: string[]) {
      dispatch({ schema_version: 2, kind: "external_grants", payload: { live } });
    },

    /** The files the desktop host forgot past the ones it remembers: their tabs close, and no other. */
    forgetExternalGrants(grants: string[]) {
      dispatch({ schema_version: 2, kind: "external_forgotten", payload: { grants } });
    },

    /** Explorer "Open in Browser" on an HTML file of this machine's checkout. */
    /**
     * One change to the operator's comments on a View (PRD
     * view-opener-feedback): add, edit, delete, undo or relocate. An image
     * or PDF comment's crop rides as `shot_png`, which hided stages before
     * the core sees the event (D-23).
     */
    commentView(workspace: ViewWorkspace, action: { action: "add" | "edit" | "delete" | "undo" | "relocate" } & Record<string, unknown>) {
      dispatch({ schema_version: 2, kind: "view_comment", payload: { workspace: { device_id: workspace.device_id, path: workspace.path }, ...action } });
    },

    /**
     * Sends a recipient group's comments as one letter from the operator
     * (B16-B20). A Retry sends the same `requestId` with `to` `retry`: the
     * core sends again what that Send asked, and a letter the first try
     * stored is not stored twice (B27, engineering principle 11).
     */
    sendViewFeedback(workspace: ViewWorkspace, requestId: string, group: string, to: { kind: "default" } | { kind: "pane"; pane_id: string } | { kind: "reopen" } | { kind: "retry" }, displayId: string | null) {
      dispatch({
        schema_version: 2,
        kind: "view_feedback_send",
        payload: { workspace: { device_id: workspace.device_id, path: workspace.path }, request_id: requestId, group, to, ...(displayId ? { display_id: displayId } : {}) },
      });
    },

    /**
     * Comment mode on a browser View, on or off, and the pins it draws
     * (B9-B11): hided holds the page while it is on (`browser_comment`).
     */
    browserComment(payload: Record<string, unknown>) {
      dispatch({ schema_version: 2, kind: "browser_comment", payload });
    },

    /** The address field: the display loads what was typed. */
    navigateBrowser(displayId: string, url: string) {
      const frame = frameFor("navigate");
      if (frame) viewLayout(frame, { action: "navigate", display_id: displayId, url });
    },


    /** What a page says (its address and title), recorded so the tab and a relaunch show it, and whether a slot on screen shows it (`shown`) and how many loads it started (`loads`), which a mission node's picture waits for. */
    reportBrowserState(workspace: ViewWorkspace, displayId: string, url: string, title: string, load: number, loading: boolean, failure: string | null, present: boolean, shown: boolean, loads: number | null) {
      dispatch({
        schema_version: 2,
        kind: "browser_state",
        payload: { workspace: { device_id: workspace.device_id, path: workspace.path }, display_id: displayId, url, title, load, loading, failure, present, shown, ...(loads === null ? {} : { loads }) },
      });
    },

    /** ⌘⇧K, a double click or Keep open: a preview display becomes an ordinary one. */
    keepViewOpen,

    focusView,
    /** A View an agent opened, chosen from its pane's `N views` (B8): the documents come in front and the View forward; in focus mode the one focus event also stands a folded desk (D-63). */
    revealView(displayId: string) {
      if (!drawnPair(workspaceViewOf(rest()))) {
        showDocuments();
        return focusView(displayId, true);
      }
      // A folded desk draws no View areas, so the focus names the Workspace in front.
      const workspace = frontViewWorkspace();
      if (!workspace) return diagnostic("view_layout focus: no Workspace in front");
      ui().setViewFocusRequest({ workspace: workspaceKey(workspace), displayId, from: null });
      dispatch({ schema_version: 2, kind: "view_layout", payload: viewLayoutPayload(workspace, { action: "focus", display_id: displayId }) });
    },
    focusViewArea,
    moveView,
    splitView,
    resizeViewSplit,
    closeView,
    closeViewWithoutSaving,
    runViewMenu,
    runViewArea,

    /** Re-reads an unavailable display's file (S7 B16). */
    retryView(displayId: string) {
      const frame = frameFor("retry");
      if (frame) viewLayout(frame, { action: "retry", display_id: displayId });
    },

    confirmTrash() {
      const pending = ui().pendingTrash;
      ui().setPendingTrash(null);
      if (!pending) return;
      dispatch({
        schema_version: 2,
        kind: "path_trash",
        payload: {
          ...pending.target,
          path: pending.path,
          select_after: pending.selectAfter,
          inode: pending.inode,
        },
      });
    },

    cancelTrash() {
      ui().setPendingTrash(null);
    },

    /** One keystroke's contents for one document; the core keeps the draft and the dirty flag. */
    updateDraft(tabId: string, contents: string) {
      dispatch({ schema_version: 2, kind: "file_draft", payload: { tab_id: tabId, contents_utf8: contents } });
    },

    /**
     * A save of the showing document, or of the named tab: the expected
     * modification time is the one the core read when it opened the file, so a
     * disk change since then makes the save a conflict rather than a silent
     * overwrite (B5).
     */
    saveFile,

    /** A document's Markdown mode and wrap choice; the core persists both. */
    setFileView(tabId: string, live: boolean, wrap: boolean) {
      dispatch({ schema_version: 2, kind: "file_view", payload: { tab_id: tabId, markdown_live: live, wrap } });
    },

    /** "reload" reads the disk contents; "keep_editing" accepts the disk
     * timestamp so the next save overwrites; "follow" reads the disk contents
     * after the file changed there, only while the tab holds no edit, save or
     * conflict of its own, which the core decides. */
    resolveConflict(tabId: string, action: "reload" | "keep_editing" | "follow") {
      dispatch({ schema_version: 2, kind: "file_conflict", payload: { tab_id: tabId, action } });
    },

    /** ⌘F for one display, by default the active one: only its editor opens its find panel. */
    requestEditorFind(displayId?: string) {
      ui().requestEditorFind(displayId ?? activeDisplayNow()?.display.id ?? null);
    },

    /** `step` 0 searches and keeps the current match; +1 and -1 move (core `PaneFindPayload`). */
    find(paneId: string, term: string, step: -1 | 0 | 1) {
      dispatch({
        schema_version: 2,
        kind: "pane_find",
        payload: { pane_id: paneId, term, case_sensitive: false, whole_word: false, regex: false, step },
      });
    },
  };
}

/** Whether `url` is a web address on its machine's loopback, its LAN or a local name. */
export function localNetworkLink(url: string): boolean {
  try {
    const address = new URL(url);
    return (address.protocol === "http:" || address.protocol === "https:") && isLocalNetworkHost(address.hostname);
  } catch {
    return false;
  }
}

/** The operator's reply to what ssh asks, on whichever screen shows it: the device row, a node window's strip, the move dialog. */
export type SignInReply = { reply: "text"; text: string } | { reply: "accept" } | { reply: "cancel" };

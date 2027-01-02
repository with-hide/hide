// Shell-local UI state the core does not own: which overlay is open, the
// pending close confirmation, and the notices in the window's corner. Everything the core
// owns (focus, tabs, layout, sidebar visibility) stays in `store.ts`.

import { type AnsweredHere, keepAnswered } from "./answeredHere";
import { changeBox, type DeskBox } from "./deskBoxes";
import type { ShownGuestPane } from "./remoteView";
import type { RemoteScreensBridge, RemoteScreenState } from "./host";
import { create } from "zustand";
import type { ToastLevel } from "./components/ui/toast";
import type { ProjectSettingsTarget } from "./projectSettings";
import type { Filter as DiskFilter } from "./diskCleanup";
import type { Relation } from "./lineage";
import type { Opening } from "./navigation";
import type { SettingsTab } from "./settings";
import type { CycleItem } from "./recent";
import type { NumberedFamily } from "./shortcuts";
import type { ViewFocusRequest, ViewWorkspace } from "./viewLayout";
import type { KeyboardOwner } from "./viewFocus";
import { DESK_ROOM_CLOSED, leaveRoom, type DeskFind, type DeskRoomWindow } from "./deskRoom";
import { NO_PANE_ANSWERS, type PaneAnswerBook, type TakeBack } from "./paneAnswers";
import { keepSessionDraft, NO_SESSION_DRAFTS, sendSessionDraft, sessionDraftsLeft, sessionDraftTakes, settleSessionSend, type SessionDrafts } from "./sessionDrafts";
import type { RemoteStatus } from "./snapshot";
import type { BrowserDevice } from "./browserDevice";
import type { AddProjectOpener } from "./addProject";
import type { EscapeStop } from "./escapeStops";
import { NO_CALLS_SEEN, NO_DRAWN_PAGES, type CallsSeen, type DrawnPages, type LaneMode, type LaneSide, type LaneView } from "./workspace";
import type { Tool } from "./laneTools";
import type { AutomationExample } from "./automationDraft";
import { ALL_CARDS, type BoardChip } from "./boardModel";
import type { TodoEdits } from "./todoEdits";

import type { SessionThreadSection, SessionThreadHistorySection } from "./snapshot";

/** What a settings copy's follow-up opens on the server: a profile by its agent and name, or an MCP server by its name. */
export type FollowUpTarget = { kind: "profile"; agent: string; name: string } | { kind: "mcp"; server: string };

export type ThreadLease = { paneId: string; taken: boolean; acquired: boolean; thread: SessionThreadSection | null; history: SessionThreadHistorySection | null };

export type { ViewFocusRequest } from "./viewLayout";

/**
 * What the Workspace screen draws of the lane now, which the rail, the
 * chords and the close shortcut read: what the viewing column shows and the
 * tool column's tool, each `none`/null while that column is not drawn, a
 * stacked lane's back column included (PRD lane-two-columns B19).
 */
/** `explorer`: the viewing column is drawn with the file tree in its list column (mission-152). */
export type DrawnLane = { mode: LaneMode; view: LaneView; tool: Tool | null; explorer: boolean; stacked: boolean };

/**
 * A close the operator is being asked about. The sheet holds only what is
 * being closed: every snapshot re-derives whether it is the Stop-work sheet
 * or the subtree sheet, who is listed and in what state, and the sheet
 * closes by itself only when the target is gone (PRD close-agent-subtree
 * B13, B28, D-20, D-39, D-40).
 */
export type PendingClose = {
  kind: "pane" | "tab";
  id: string;
  /** The SSH device the pane or tab is on, or null for this machine. */
  targetId: string | null;
};

/**
 * A close that would close a session's Views of unsaved documents, asked
 * before it is sent (PRD session-files D-14): Save and close, Close without
 * saving or Cancel. `then` is the close itself, sent once the documents are.
 */
export type PendingViewsClose = {
  workspace: import("./viewLayout").ViewWorkspace;
  views: { display_id: string; tab_id: string }[];
  then:
    | { kind: "close"; close: PendingClose; confirmed: boolean }
    | { kind: "tree"; close: PendingClose; ids: string[] }
    | { kind: "archive"; paneId: string; confirmed: boolean };
};

/**
 * The scope the center shows, picked in the sidebar (PRD S6 D-02): All
 * projects (`main`) lists every Project, `overview` is one Project, and
 * Workspace is the front checkout. It is this page's own navigation, like
 * the sidebar's mode: every value it shows is the core's, and the Workspace
 * it shows is the core's front checkout.
 * `null` until the first snapshot decides where the page starts (D-11).
 * `main` is one device's all-projects Overview, the screen its Home row opens
 * (PRD home-device-rail D-13): `deviceId` names the device, and without one it
 * is the device in front. `desk` is Hide Bot's room, the code's Desk (PRD
 * hide-bot-threads), which the sidebar's Hide Bot row opens. `missions` is one device's mission
 * screen (PRD mission-screen D-01), which the sidebar's `미션` row and every
 * mission entry open; where it stands is `MissionPlace`.
 */
/**
 * The center's page. The Overview (`main`) and the mission screen show one
 * device, the one they name or else the core's front device.
 */
/**
 * `board` is the sidebar's 태스크 list widened (docs/ui-behavior/task-board.md),
 * which `back` narrows again to the screen it was widened over.
 * `guest` is a pane of another machine's work on this computer (PRD
 * device-connect-iroh B10): the window's own page, since that pane is no
 * tab of this core's. It is read, typed into, sized and closed here.
 */
export type Screen = { kind: "main"; deviceId?: string } | { kind: "workspace" } | { kind: "desk" } | { kind: "missions" } | { kind: "automations" } | { kind: "board"; back: Exclude<Screen, { kind: "board" }> | null } | { kind: "guest"; paneId: string };

/**
 * The task board's page state (docs/ui-behavior/task-board.md): what its
 * chips narrow it to, what the place at its right shows, and whether 지난 일
 * is unfolded. Page navigation, never saved.
 */
export type BoardPlace = { chip: BoardChip; open: BoardOpen | null; past: boolean };

/**
 * What the place at the right shows: a to-do, or the conversation of an agent that works on none. `hand` is the hand
 * over of that to-do, opened by its `place` or by a drop on 작업 중, which decides where 취소 goes back to; `moving` is
 * the edit that gives it another project, whose answer names the key it is opened by next.
 */
export type BoardOpen = { kind: "todo"; workspaceId: string; key: string; hand?: "place" | "drop"; moving?: { request: string; to: string }; /** The key it was opened by, which names the place while a move gives its to-do another. */ place?: string } | { kind: "agent"; paneId: string };

export const BOARD_ENTRY: BoardPlace = { chip: ALL_CARDS, open: null, past: false };

/**
 * The mission screen's page state (PRD mission-screen D-10): the device it
 * shows, the mission its detail shows, the project chip, the pane it was
 * opened from and the table's scroll. Page navigation, never saved; the core
 * hears only which mission the detail shows (`mission_shown`, D-16).
 */
export type MissionPlace = {
  /** The device whose missions it lists; null follows the rail's front device. A mission of another device names its own (B13). */
  deviceId: string | null;
  /** The mission the detail shows beside the list (B10); null shows the table (B2). */
  selected: string | null;
  /** The project chip (B3): a catalog project id, or null for every project. */
  projectId: string | null;
  /** 끝남 opened whole by `모두 ›` (B4). */
  closedAll: boolean;
  /** The table's scroll, so ✕ comes back to where it was (B11). */
  scroll: number;
};

export const MISSION_ENTRY: MissionPlace = { deviceId: null, selected: null, projectId: null, closedAll: false, scroll: 0 };

/**
 * Where the automation screen stands (PRD automations D-02): the table, an
 * automation's detail with the run its terminal shows, or the form. Page
 * navigation, never saved; the core hears only the run whose terminal shows
 * (`automation_run_viewing`, B15) and that a detail was opened (`automation_seen`, B11).
 */
export type AutomationPlace = {
  /** The automation the detail shows; null shows the table. */
  selected: string | null;
  /** The run whose terminal the detail shows (B16, B17); null shows the run list alone. */
  run: number | null;
  /** The form, new or editing the selected automation (B4, B26); null shows the table or the detail. */
  form: "new" | "edit" | null;
  /**
   * The selected automation and run are what the core just answered a make
   * with (B8): they wait for the section that holds them instead of reading
   * as removed, since the answer and the snapshot reach the window in no fixed order.
   */
  arriving: boolean;
  /** The starting point a new automation's form opens on, picked on the empty screen (B2, B4); null opens it blank. */
  example: AutomationExample | null;
  /** The done once automations are unfolded under the table (mission-104 S-1); folded each time the screen is entered. */
  doneOpen: boolean;
};

export const AUTOMATION_ENTRY: AutomationPlace = { selected: null, run: null, form: null, arriving: false, example: null, doneOpen: false };

/**
 * The Overview's six tabs share the selected device and project, except
 * account usage. Work is the first visit; reopening remembers the last tab.
 */
export type MainView = "work" | "prs" | "projects" | "backlog" | "history" | "usage";

export const MAIN_VIEWS: readonly MainView[] = ["work", "prs", "projects", "backlog", "history", "usage"];

/** The panel open beside an Overview tab: a session's record at Home (B16; PRD sidebar-task-lens B17), a backlog item (B31) or a project (B57). */
export type OverviewPanel =
  | { kind: "record"; session: import("./snapshot").WorkSession; locator?: { request_offset: number; query?: string }; returnTo?: MainView }
  | { kind: "item"; workspaceId: string; taskKey: string }
  | { kind: "project"; workspaceId: string };

/**
 * The Overview's page state (PRD overview-device-tasks): the device shown, the
 * project the Tasks and backlog tabs are filtered to, the open panel, and each
 * tab's own filters. Every value it draws is the core's; nothing here is stored.
 */
export type OverviewPlace = {
  /** The device the Overview shows; null follows the rail's front device (D-02, D-17). */
  deviceId: string | null;
  /** The backlog shows this project alone (B5); cleared when the device changes. */
  projectId: string | null;
  panel: OverviewPanel | null;
  backlogQuery: string;
  backlogLabels: readonly string[];
  /** The Projects rows stand by disk size (B52). */
  bySize: boolean;
  /** The Overview PR tab's active chip filter. */
  prFilter: import("./prWork").OverviewPrFilter;
  /** Folds the operator opened, by key (`more:<project>`, `quiet`). */
  open: readonly string[];
};

/**
 * A pane's `개요에서 보기` (PRD pane-open-in-overview D-02): the session the
 * Overview's Work map opens chosen, named by the device, the pane and the native
 * session the pane showed when it was pressed. The map takes it once; any other
 * opening clears it, so ⌘⇧O only highlights (D-03).
 */
export type OverviewReveal = { deviceId: string; paneId: string; sessionId: string };

export const OVERVIEW_ENTRY: OverviewPlace = { deviceId: null, projectId: null, panel: null, backlogQuery: "", backlogLabels: [], bySize: false, prFilter: "all", open: [] };

/** `folds` with `fold` opened, or closed again when it was open. */
export function toggledFold(folds: readonly string[], fold: string): string[] {
  return folds.includes(fold) ? folds.filter((open) => open !== fold) : [...folds, fold];
}

/** The Hide AI tool's two tabs (PRD hide-ai-suggestions D-01). */
export type HideAiTab = "suggestions" | "memory";

/** What Settings › Devices was opened for (`devicesRequest`). */
export type DevicesRequest = "add" | "phones";

export type Overlay = "none" | "shortcuts" | "find" | "add_project" | "file_palette" | "diff_palette" | "search" | "settings" | "project_settings";

/**
 * A notice the operator can act on, shown in the window's corner: an `info`
 * one leaves on its own, an `important` one stays until it is dismissed or
 * its cause clears. `refreshable` offers `refresh_status` (activity unknown),
 * and `dontSave` offers closing a view whose document holds unsaved work this
 * page cannot save, without saving it (S7 B5). A notice with the same `key`,
 * or with no key and the same text, replaces the one shown.
 */
export type Notice = {
  level: ToastLevel;
  text: string;
  refreshable: boolean;
  dontSave?: { workspace: ViewWorkspace; displayId: string };
  /** The id of a skill or MCP ask this notice stands for; its press opens that ask's confirm (`openStoreAsk`). */
  storeAsk?: string;
  /** Memory is on for every project and the operator has yet to say so stands: it offers keeping it and turning it off (`memoryNotice.ts`). */
  memory?: true;
  /**
   * A relationship focus that failed (`requestId`) and can be asked again; its
   * Retry asks it as a new request, and the core landing that failed one after
   * all takes the notice away (`relationAnswer.ts`).
   */
  retryFocus?: { requestId: string; sourcePaneId: string; targetPaneId: string; label: string };
  key?: string;
};

export type ShownNotice = Notice & { id: number };

/** The most notices the corner holds; past it the oldest info notice leaves first, then the oldest of any. */
export const NOTICE_LIMIT = 3;

let noticeSeq = 0;

function sameNotice(a: Notice, b: Notice) {
  return a.key !== undefined || b.key !== undefined ? a.key === b.key : a.text === b.text;
}

/** `notices` with `notice` shown newest, within `NOTICE_LIMIT`. */
export function withNotice(notices: readonly ShownNotice[], notice: Notice): ShownNotice[] {
  const next = [...notices.filter((shown) => !sameNotice(shown, notice)), { ...notice, id: ++noticeSeq }];
  while (next.length > NOTICE_LIMIT) {
    const info = next.findIndex((shown) => shown.level === "info");
    next.splice(info >= 0 && info < next.length - 1 ? info : 0, 1);
  }
  return next;
}

/** A project or checkout management dialog, named by the row that opened it. */
export type WorkspaceDialog =
  | { kind: "new_worktree"; workspaceId: string }
  /** Work started from an issue: a worktree named for it, its agent and first prompt. */
  | { kind: "start_issue"; workspaceId: string; taskKey: string }
  /** A pull request linked to an issue of its project's source (PRD overview-lenses-prs B10, B11). */
  | { kind: "pr_link"; workspaceId: string; prNumber: number; issueKey: string }
  /** A new issue made from a pull request's title and body, then linked (B12, B13). */
  | { kind: "pr_new_issue"; workspaceId: string; prNumber: number }
  /** A pull request handed to an agent on its branch (B15, B16, B18). */
  | { kind: "pr_delegate"; workspaceId: string; prNumber: number; /** `review`: the agent reads the pull request and reports to the operator (PRD work-tab-pr-lens B35). */ intent?: "review" }
  | { kind: "purpose"; workspaceId: string; checkoutId: string }
  | { kind: "delete_worktree"; workspaceId: string; checkoutId: string }
  /** The disk cleanup sheet of a local Git project, opened on a filter (PRD disk-layers B1-B3). */
  | { kind: "disk_cleanup"; workspaceId: string; filter: DiskFilter }
  | { kind: "remove_project"; workspaceId: string };

/**
 * A held switcher. `area` is a View area's tabs and `places` the places the
 * operator has been (agent panes, missions, automations, Desk); both compare
 * the highlight with `originKey`, while Recent Panels and Recent Projects
 * start on the row in use. A `places` cycle with no place in use starts at
 * -1, before its first row. `thread` is the items of the Hide Bot thread the
 * keyboard is in, which takes the `area` family's chord there, as a View area
 * does; it too starts at -1 when no item of it is in use.
 */
export type Cycle = {
  kind: "panels" | "projects" | "area" | "places" | "thread";
  scope?: import("./areaCycle").CycleScope;
  /** The thread a `thread` cycle walks. */
  thread?: import("./areaCycle").ThreadScope;
  originKey?: string;
  items: CycleItem[];
  index: number;
};

/** The Explorer's inline name field: a new entry in `parent`, or a rename of
 * `path`. `parent` is where a create lands; a rename ignores it. */
export type ExplorerDraft = {
  kind: "file" | "folder" | "rename";
  parent: string;
  path: string;
  initial: string;
};

/** What ⌘X or ⌘C took in the Explorer, until a paste (a cut) or the next cut or copy replaces it. It names the checkout it came from, because a paste works inside one checkout only. */
export type ExplorerClipboard = {
  mode: "copy" | "cut";
  path: string;
  isDirectory: boolean;
  root: string;
  device: string;
  /** Copy also wrote the absolute path to the system clipboard for a terminal. */
  terminalCopy?: boolean;
};

/** A failure the page itself found - a paste across checkouts, a drop past a cap or one hided refused - drawn in the Explorer's failure line under `path`, a folder. The core's own failures arrive in `explorer_operation`. */
export type ExplorerNotice = { path: string; message: string };

/** The trash confirmation: what is about to move, and the row the tree selects
 * once it is gone. */
export type PendingTrash = {
  path: string;
  name: string;
  isDirectory: boolean;
  selectAfter: string;
  /** The row's inode when the prompt opened: the host refuses an item that replaced it. */
  inode: string | null;
  /**
   * The checkout and device the prompt was opened for. A device's front
   * checkout follows its own engine focus and can move while the prompt is
   * open, so the confirmation goes to this target, not the one in front then (B34).
   */
  target: ExplorerTarget;
};

/** The checkout an Explorer change names: its root and its device, and `desk` for Desk's Explorer, which changes its session's checkout rather than the one in front (PRD desk-2-ui B35). */
export type ExplorerTarget = { root: string; device_id?: string; desk?: true };

type UiStore = {
  screen: Screen | null;
  /**
   * The paired machine whose own Hide screen this window shows in place of
   * its sidebar and center (PRD device-connect-iroh B17), by its id; null
   * while this window shows its own. The window's choice, kept by no core;
   * it is changed through `actions.showScreen`, which tells the daemon
   * which screen this window shows (`windowScreen.ts`), never by its setter
   * alone.
   */
  remoteScreen: string | null;
  setRemoteScreen: (device: string | null) => void;
  /** The stage's one native-screen load report, kept while covered and cleared when the chosen computer or stage leaves. */
  remoteScreenState: RemoteScreenState | null;
  setRemoteScreenState: (state: RemoteScreenState | null) => void;
  /** The stage's last native-view placement; null while it stands aside. */
  remoteScreenView: Parameters<RemoteScreensBridge["show"]>[0];
  setRemoteScreenView: (view: Parameters<RemoteScreensBridge["show"]>[0]) => void;
  /**
   * Per paired machine's screen, by the device it is shown under, the pane
   * of another machine's work its page shows now, as that page last told
   * (`RemoteBridge.showing`, D-55): the guest machine's device id and its
   * node's id for the pane; null while it shows none.
   */
  remoteShowing: Record<string, ShownGuestPane | null>;
  setRemoteShowing: (device: string, shown: ShownGuestPane | null) => void;
  /** What each Hide Bot box holds, by its key (`deskBoxes.ts`): a bot's conversation's, a thread's, a new thread's not sent yet. */
  deskBoxes: Readonly<Record<string, DeskBox>>;
  setDeskBox: (key: string, change: Partial<DeskBox>) => void;
  /** The answers sent from a bot's conversation to another thread's question, each shown there until the conversation goes on (`answeredHere`). */
  answeredHere: readonly AnsweredHere[];
  noteAnswered: (answer: AnsweredHere) => void;
  /** The bot whose delete asks once (B28), by id; null while no delete asks. */
  botDelete: string | null;
  setBotDelete: (bot: string | null) => void;
  /** The new bot's window over the screen in front (the sidebar's `+`, mission-132). */
  botCreate: boolean;
  setBotCreate: (open: boolean) => void;
  /** What each session's input beside Desk holds, kept across opening another session and leaving Desk (`sessionDrafts.ts`). */
  sessionDrafts: SessionDrafts;
  /** What each pane's sheet holds answered and not sent (`paneAnswers.ts`). */
  paneAnswers: PaneAnswerBook;
  /** `취소` presses on waiting answers the core has not answered yet, and the requests it granted last (`takeBackAnswers`). */
  answersTakenBack: { pending: readonly TakeBack[]; granted: readonly string[] };
  /** Keeps `pane`'s words unless the edit makes them longer past one send (`sessionDraftTakes`); false when it did not take them. */
  setSessionDraft: (pane: string, device: string | null, text: string) => boolean;
  /** `pane`'s box sent its words, and the tray files `files`, as `request`; they wait beside the draft for the pane's answer (`sessionDraftSends.ts`). */
  sendSessionDraft: (pane: string, device: string | null, request: string, words: string, preserveDraft?: boolean, files?: readonly string[]) => void;
  /** The pane answered `request`: taken, its words go; refused, they come back to its box. */
  settleSessionSend: (request: string, taken: boolean) => void;
  /** Lets go of the drafts whose pane its machine says is gone (`sessionDraftsLeft`). */
  keepSessionDraftsOf: (local: readonly { pane_id: string }[], remote: readonly RemoteStatus[] | undefined) => void;
  /** Desk's room in this window: the session open beside Desk and Desk's desk (`deskRoom.ts`); its desk folds each time the room is left (PRD desk-2-ui B26), the session staying (`leaveRoom`). */
  deskRoom: DeskRoomWindow;
  setDeskRoom: (change: (room: DeskRoomWindow) => DeskRoomWindow) => void;
  /** Hide Bot's room is too narrow for its right side beside the conversation, so a right side stands over it (`roomWidths`). */
  deskNarrow: boolean;
  setDeskNarrow: (narrow: boolean) => void;
  /** The conversation the find bar searches on Hide Bot's screen while `overlay` is `find` (`deskFindPlace`). */
  deskFind: DeskFind | null;
  /** One pane's conversation choice and bounded thread cache, kept only in this window. */
  paneConversation: { paneId: string; session: string } | null;
  /** The question whose place a pane's conversation goes to once it is read (`대화에서 보기`); none once it took it. */
  askSought: { paneId: string; id: string } | null;
  /** The session's tab on a desk ⌘F opened its bar in (`keyboardSession`); null while the bar is the focused pane's. */
  findBeside: string | null;
  threadLease: ThreadLease | null;
  /** How far above the window's foot the corner's notices stand: the top of the input boxes drawn there (`noticeFloor.ts`). */
  noticeFloor: number;
  setNoticeFloor: (floor: number) => void;
  /** How far left of the corner the notices stand, clear of the browser pages drawn over the shell (`noticeShift` in `browserViews.ts`). */
  noticeShift: number;
  setNoticeShift: (shift: number) => void;
  /** Overview is a shell layer; opening it leaves the Workspace mounted. */
  overviewOpen: boolean;
  overview: OverviewPlace;
  overviewReturnFocus: HTMLElement | null;
  overviewReveal: OverviewReveal | null;
  /** ⌘⇧M's input (PRD overview-device-tasks B37-B42), and where the keyboard goes back to when it closes. */
  quickAdd: { returnFocus: HTMLElement | null } | null;
  searchReturnFocus: HTMLElement | null;
  setOverviewOpen: (open: boolean) => void;
  /** Changes the Overview's page state; a new device clears the project filter and the panel (B5). */
  setOverview: (patch: Partial<OverviewPlace>) => void;
  /** The Overview's tab; the page keeps it between openings. */
  mainView: MainView;
  /** The focus asked for by a chip, a Return or a relationship Open, until another replaces it (S6 B15, B16). */
  relation: Relation | null;
  sidebarFocus: number;
  /**
   * The sidebar's content width while its edge drags it, and after the release until the core carries the width it
   * landed; null at rest. The shell, the top row and the sidebar read it before the stored width (`useSidebarColumns`).
   */
  sidebarDragWidth: number | null;
  /** The raised Projects sections the operator unfolded past their cap; this page's alone, so a fresh list starts short. */
  raisedOpen: readonly string[];
  /** The raised Projects sections the operator folded to their head; page-local, so a fresh list starts open. */
  raisedFolded: readonly string[];
  /** The 태스크 list's open folds (`rest:<group>`, `cleanup:<group>`, `archived:<group>`); page-local, opened by the operator or by entering a resting task (sidebar-task-lens B5). */
  taskFoldsOpen: readonly string[];
  /** The Explorer row the operator last touched; the core owns the opened
   * document's `selected_path`, and a reveal syncs that into here. */
  explorerSelection: string | null;
  /** Bumped by ⌘F while a document shows; the editor of `editorFindDisplay` opens its find panel. */
  editorFindRequest: number;
  /** ⇧⌘E on a Hide Bot thread's replies tab: its `파일` takes it, toggling its one project's folder or opening the menu of several (Doop 12-04 ⑨, 3). */
  deskFilesRequest: number;
  /** The display the latest ⌘F is for; one display answers it, whichever else shows the document. */
  editorFindDisplay: string | null;
  /** The `pane_find_open` whose answer ⌘F waits for, until the find bar or the agent's own search takes it, with where the keyboard was when ⌘F was pressed. */
  agentFindRequest: { id: string; owner: KeyboardOwner } | null;
  viewFocusRequest: ViewFocusRequest | null;
  /** Whether the lane takes the whole body (D-04); never sent. */
  laneExpanded: boolean;
  /**
   * The operator's last ask for focus mode on a pane: the keyboard's input count then (`keyboardInputRevision`), and
   * where the keys go on arriving. `pane`: the pane it draws takes them only while the operator has not moved them
   * since, such as onto a desk tab pressed before the core answered (D-26, B26). `desk`: a View's chip asked for that
   * View, which takes them (`viewFocusRequest`), so the pane leaves them (operator decision 2026-11-23).
   */
  pairEntry: { input: number; keys: "pane" | "desk" } | null;
  /** Whether the Workspace screen has drawn the focus mode that is on, so the lane is unexpanded once as the mode comes on and once as it ends (D-59). Kept here, not on the Workspace screen, so leaving that screen in focus mode forgets nothing. */
  pairDrawn: boolean;
  /**
   * The Hide AI tool's tab and the 제안 row shown in full, by its id (`s12`,
   * `m72`); a Needs You row opens the tool on its row (PRD hide-ai-suggestions
   * B11). Page-local and never sent: the core keeps no reading position here.
   */
  hideAiTab: HideAiTab;
  openSuggestion: string | null;
  /** Shows the Hide AI tool's tab, with `row` open in 제안 or none. */
  showHideAiTab: (tab: HideAiTab, row?: string | null) => void;
  /**
   * The 작업 비용 table's filter and the task it shows unfolded (PRD
   * project-panel-results D-14, B22, B25): the panel opens the table on one,
   * and the table's own filter and folds move it. Page-local and never sent.
   */
  taskTable: { filter: import("./projectStatus").TaskFilter; task: string | null };
  showTaskTable: (filter: import("./projectStatus").TaskFilter, task: string | null) => void;
  /** Where the mission screen stands (PRD mission-screen D-10). */
  missions: MissionPlace;
  setMissions: (patch: Partial<MissionPlace>) => void;
  /** The mission's, or with `node` the node's, title that is a field now (issue 3465, `MissionTitleField`): one at a time, never sent. */
  missionRenaming: { mission: string; node: string | null } | null;
  setMissionRenaming: (renaming: { mission: string; node: string | null } | null) => void;
  /** Where the task board stands. */
  board: BoardPlace;
  setBoard: (patch: Partial<BoardPlace>) => void;
  /** What was typed into a to-do and the core has not kept yet (`todoEdits.ts`), by its key. */
  todoEdits: TodoEdits;
  /** Where the automation screen stands (PRD automations D-02). */
  automations: AutomationPlace;
  setAutomations: (patch: Partial<AutomationPlace>) => void;
  /** The column in front while a narrow lane stacks its two (PRD lane-two-columns B19): a call or the rail's top buttons bring the viewing column, a tool its own. Never sent. */
  stackFront: LaneSide;
  /** What the page has read of the core's lane calls (`laneCalls.ts`). */
  laneCallsSeen: CallsSeen;
  /** The page each Workspace drew last in front of its desk (`laneCalls.ts`). Never sent. */
  drawnPages: DrawnPages;
  /**
   * The Workspace (`workspaceKey`) whose lane call put a page in front, until
   * the Workspace screen, which measures the body, widens its lane for it
   * (PRD browser-width-zoom D-04, D-06). Never sent.
   */
  pageWiden: string | null;
  /**
   * The device size each browser display shows its page at, by host key
   * (`hostKey`); a display missing here fits its area (PRD browser-width-zoom
   * D-11). Page-local: never sent, and gone with a reload of the shell.
   */
  browserDevices: Record<string, BrowserDevice>;
  /** What the Workspace screen draws of the lane now. */
  drawnLane: DrawnLane;
  /** The Explorer's inline name field, or null. */
  explorerDraft: ExplorerDraft | null;
  /** The trash confirmation the Explorer is showing, or null. */
  pendingTrash: PendingTrash | null;
  /** The item the Explorer cut or copied, or null. */
  explorerClipboard: ExplorerClipboard | null;
  /** The failure line the page itself drew for the Explorer, or null. */
  explorerNotice: ExplorerNotice | null;
  overlay: Overlay;
  projectSettingsTarget: ProjectSettingsTarget | null;
  projectSettingsReturnFocus: HTMLElement | null;
  /** The field the Project settings dialog focuses when it opens: its name, for Rename project…. */
  projectSettingsFocus: "name" | null;
  /** The tab the Settings sheet opens on. */
  settingsTab: SettingsTab;
  /** What Settings › Devices was opened for, which the tab does once and clears: the Add dialog asking computer or phone, the Add dialog on a computer, or the phone group in view. */
  devicesRequest: DevicesRequest | null;
  /** The `hide skill` / `hide mcp` confirm 확인하기 opened, which Settings › 스킬·MCP shows until it is answered or gone. */
  storeAskRequested: string | null;
  /** What a settings copy's follow-up asked to open for its empty keys (mission-121), which its page opens once it lists it: a profile in Settings › Agents, an MCP server in Settings › Skills & MCP. */
  followUpRequested: FollowUpTarget | null;
  pendingClose: PendingClose | null;
  /** The working session whose Archive session waits for Stop work and archive (PRD session-archive B6). */
  pendingArchive: { paneId: string } | null;
  pendingViewsClose: PendingViewsClose | null;
  /** The pane of another machine's work this window is asked to close, until the operator confirms or cancels (PRD device-connect-iroh B10). */
  guestClose: string | null;
  setGuestClose: (paneId: string | null) => void;
  /** The archived session whose delete waits for its confirmation (B28). */
  pendingArchiveDelete: { id: string } | null;
  cycle: Cycle | null;
  /** The notices in the window's corner, oldest first. */
  notices: ShownNotice[];
  /** The management dialog a sidebar menu opened, or null. */
  workspaceDialog: WorkspaceDialog | null;
  /** The device Add a project opens on, set by the surface that opened it (the start panel's empty device); null follows the focused device. */
  addProjectDevice: string | null;
  /** The surface that opened Add a project for a project of its own (a bot's start folder), handed the project the dialog adds; null for every other opening. */
  addProjectOpener: AddProjectOpener | null;
  /** The pane whose plan chip is pinned open by its press or ⇧⌘U (PRD hide-plan B7). */
  planPane: string | null;
  /**
   * The node a mission's map picks once it shows that mission (mission-149): a thread's answer line pressed opens the
   * map at its question's node, whose panel holds what it asked and what the operator answered. Spent by the map.
   */
  missionPick: { mission: string; node: string } | null;
  /**
   * The task and removal this page started, so their later answers (an agent
   * start after the creation dialog closed, a removal that finished after its
   * dialog was hidden) are reported here and another page's are not.
   */
  watchedTask: number | null;
  /** The pane a creation made, to be focused once the snapshot lists it (B13). */
  focusWhenListed: string | null;
  /** A Workspace or agent asked for from All projects, an Overview or the Agents list, until it is in front or refused (S6 B2, B21). */
  opening: Opening | null;
  /**
   * The pane an open from the sidebar, Ctrl+Tab, a list or a link landed on, until that pane, once it holds the keyboard
   * among other panes, draws its arrival ring, or the operator presses a key or the pointer first (`PaneArriveRing`);
   * or the Hide Bot thread a press opened (`threadBox`), which draws it as it stands. `useArrivalRing` takes it.
   */
  arrival: { at: string; revision: number } | null;
  watchedRemoval: { deviceId: string; path: string; afterId: number } | null;
  /** True while a Shortcuts row is recording: the window listener then runs no command. */
  recordingShortcut: boolean;
  /**
   * The numbered family a modifier hold has revealed (`hints.ts`): the tabs
   * of the strip in front or the Agents list's rows carry their number
   * while it is set. Published by the window listener only on a change, so
   * an unrevealed hold renders nothing.
   */
  hint: NumberedFamily | null;
  /**
   * Escape handlers of the layers open inside an overlay, innermost last. The
   * window listener answers Escape with the innermost one first, so a nested
   * confirmation closes before the sheet behind it.
   */
  escapeLayers: (() => void)[];
  /** Each ■ standing on Hide Bot's screen and the place whose keyboard it answers (`useEscapeStop`, `escapeStopFor`). */
  escapeStops: EscapeStop[];
  /**
   * The closers of the tooltips open on hover or focus (`Hint` and the
   * checkout card). Not Escape layers: a tooltip must not take the Escape a
   * focused terminal is about to receive, so its own dismiss closes it. An
   * Escape the shell consumes never reaches that dismiss, so the shell
   * closes these itself as it consumes.
   */
  tooltips: (() => void)[];
  /** A way into a screen. */
  setScreen: (screen: Screen) => void;
  /** A screen brought back as it was left (Recent Panels): Home keeps the view it had. */
  restoreScreen: (screen: Screen) => void;
  setMainView: (view: MainView) => void;
  setRelation: (relation: Relation | null) => void;
  toggleRaised: (group: string) => void;
  toggleRaisedFolded: (group: string) => void;
  toggleTaskFold: (key: string) => void;
  setExplorerSelection: (path: string | null) => void;
  requestEditorFind: (displayId: string | null) => void;
  requestDeskFiles: () => void;
  setAgentFindRequest: (request: { id: string; owner: KeyboardOwner } | null) => void;
  setViewFocusRequest: (request: ViewFocusRequest | null) => void;
  setPageWiden: (workspace: string | null) => void;
  setBrowserDevice: (key: string, device: BrowserDevice) => void;
  /** Drops the device sizes of displays the core no longer keeps (`keep` holds their host keys). */
  keepBrowserDevices: (keep: ReadonlySet<string>) => void;
  setLaneExpanded: (expanded: boolean) => void;
  setStackFront: (side: LaneSide) => void;
  setDrawnLane: (drawn: DrawnLane) => void;
  setExplorerDraft: (draft: ExplorerDraft | null) => void;
  setPendingTrash: (trash: PendingTrash | null) => void;
  setExplorerClipboard: (clipboard: ExplorerClipboard | null) => void;
  setExplorerNotice: (notice: ExplorerNotice | null) => void;
  openOverlay: (overlay: Overlay) => void;
  /** The overlay ⌘K replaced when it opened, so Settings in front reads as a screen with nothing to relate to (PRD cmdk-navigation B7). */
  searchOver: Overlay;
  closeOverlay: (overlay?: Overlay) => void;
  openStoreAsk: (id: string) => void;
  clearStoreAsk: () => void;
  requestFollowUp: (target: FollowUpTarget | null) => void;
  openSettings: (tab: SettingsTab) => void;
  openProjectSettings: (target: ProjectSettingsTarget, returnFocus?: HTMLElement | null, focus?: "name") => void;
  /** Opens Settings on Devices with the Add device dialog in front, asking computer or phone unless `kind` names a computer. */
  openAddDevice: () => void;
  /** Opens Settings on Devices with its phone group in view, where every way to a phone's settings leads. */
  openPhones: () => void;
  clearDevicesRequest: () => void;
  /** The devices whose switch to their machine's own Hide landed while this window watched, until the notice on their row is confirmed (PRD device-connect-iroh D-48). */
  switchedDevices: string[];
  markSwitched: (deviceId: string) => void;
  clearSwitched: (deviceId: string) => void;
  /** The rows of Settings › Devices that are opened on how their device is connected; emptied when the tab closes. */
  devicesOpen: string[];
  toggleDeviceOpen: (deviceId: string) => void;
  /** Opens a device's row and leaves an opened one as it is: Add device's way to that device's 서버로 연결. */
  openDevice: (deviceId: string) => void;
  closeDevices: () => void;
  /** How this window's last press of 서버로 연결 ended for a device that was not switched, until it is pressed again or its row reads the machine again (folded or opened again). */
  switchOutcomes: Record<string, import("./settings/switchWays").SwitchOutcome>;
  setSwitchOutcome: (deviceId: string, outcome: import("./settings/switchWays").SwitchOutcome | null) => void;
  setPendingClose: (pending: PendingClose | null) => void;
  setPendingArchive: (pending: { paneId: string } | null) => void;
  setPendingViewsClose: (pending: PendingViewsClose | null) => void;
  setPendingArchiveDelete: (pending: { id: string } | null) => void;
  setCycle: (cycle: Cycle | null) => void;
  showNotice: (notice: Notice) => void;
  dismissNotice: (id: number) => void;
  /** Dismisses every notice `match` accepts, or every notice. */
  dismissNotices: (match?: (notice: ShownNotice) => boolean) => void;
  setWorkspaceDialog: (dialog: WorkspaceDialog | null) => void;
  setAddProjectDevice: (device: string | null) => void;
  setAddProjectOpener: (opener: AddProjectOpener | null) => void;
  setPlanPane: (paneId: string | null) => void;
  setMissionPick: (pick: { mission: string; node: string } | null) => void;
  setWatchedTask: (id: number | null) => void;
  setFocusWhenListed: (paneId: string | null) => void;
  setOpening: (opening: Opening | null) => void;
  /** Marks the pane an open landed on, or the bot thread it opened, as arrived at (`arrival`), or clears it with null. */
  setArrival: (at: string | null) => void;
  setWatchedRemoval: (removal: { deviceId: string; path: string; afterId: number } | null) => void;
  setRecordingShortcut: (recording: boolean) => void;
  setHint: (hint: NumberedFamily | null) => void;
  /**
   * Registers an Escape layer and returns its removal. An `inline` layer (a
   * filter, a field being added, a drag, a pane's find bar) covers nothing,
   * so the close chords pass it (`coveringLayer`).
   */
  pushEscape: (handler: () => void, base?: boolean, inline?: boolean) => () => void;
  /** Registers a ■ in `escapeStops` and returns its removal. */
  holdEscapeStop: (stop: EscapeStop) => () => void;
  /** Registers an open tooltip's close and returns its removal. */
  pushTooltip: (close: () => void) => () => void;
};

/** The Escape layers registered `inline`: they answer Escape but cover nothing. */
const inlineLayers = new WeakSet<() => void>();

/** The innermost open layer that covers the screen (a menu, popover, dialog or sheet), or null. */
export function coveringLayer(layers: readonly (() => void)[]): (() => void) | null {
  return [...layers].reverse().find((layer) => !inlineLayers.has(layer)) ?? null;
}


export const useUiStore = create<UiStore>((set, get) => ({
  screen: null,
  remoteScreen: null,
  setRemoteScreen: (remoteScreen) => set({ remoteScreen }),
  remoteScreenState: null,
  setRemoteScreenState: (remoteScreenState) => set({ remoteScreenState }),
  remoteScreenView: null,
  setRemoteScreenView: (remoteScreenView) => set({ remoteScreenView }),
  remoteShowing: {},
  setRemoteShowing: (device, shown) => set((state) => ({ remoteShowing: { ...state.remoteShowing, [device]: shown } })),
  deskBoxes: {},
  setDeskBox: (key, change) => set((state) => ({ deskBoxes: changeBox(state.deskBoxes, key, change) })),
  answeredHere: [],
  noteAnswered: (answer) => set((state) => ({ answeredHere: keepAnswered(state.answeredHere, answer) })),
  botDelete: null,
  setBotDelete: (botDelete) => set({ botDelete }),
  botCreate: false,
  setBotCreate: (botCreate) => set({ botCreate }),
  sessionDrafts: NO_SESSION_DRAFTS,
  paneAnswers: NO_PANE_ANSWERS,
  answersTakenBack: { pending: [], granted: [] },
  setSessionDraft: (pane, device, text) => {
    if (!sessionDraftTakes(get().sessionDrafts, pane, text)) return false;
    set((state) => ({ sessionDrafts: keepSessionDraft(state.sessionDrafts, pane, device, text) }));
    return true;
  },
  sendSessionDraft: (pane, device, request, words, preserveDraft, files) => set((state) => ({ sessionDrafts: sendSessionDraft(state.sessionDrafts, pane, device, request, words, preserveDraft, files) })),
  settleSessionSend: (request, taken) => {
    const drafts = get().sessionDrafts;
    const next = settleSessionSend(drafts, request, taken);
    if (next !== drafts) set({ sessionDrafts: next });
  },
  keepSessionDraftsOf: (local, remote) => {
    const drafts = get().sessionDrafts;
    const left = sessionDraftsLeft(drafts, local, remote);
    if (left !== drafts) set({ sessionDrafts: left });
  },
  deskRoom: DESK_ROOM_CLOSED,
  deskNarrow: false,
  setDeskNarrow: (deskNarrow) => set((state) => (state.deskNarrow === deskNarrow ? state : { deskNarrow })),
  setDeskRoom: (change) => set((state) => ({ deskRoom: change(state.deskRoom) })),
  deskFind: null,
  paneConversation: null,
  askSought: null,
  findBeside: null,
  threadLease: null,
  noticeFloor: 0,
  setNoticeFloor: (noticeFloor) => set({ noticeFloor }),
  noticeShift: 0,
  setNoticeShift: (noticeShift) => set({ noticeShift }),
  overviewOpen: false,
  overview: OVERVIEW_ENTRY,
  overviewReturnFocus: null,
  overviewReveal: null,
  quickAdd: null,
  searchReturnFocus: null,
  // A pane's 개요에서 보기 belongs to the opening it was pressed for: closing the Overview or moving it to another device drops one the map never took.
  setOverviewOpen: (overviewOpen) => set({ overviewOpen, ...(overviewOpen ? {} : { overviewReveal: null }) }),
  setOverview: (patch) => {
    const current = get().overview;
    const moved = patch.deviceId !== undefined && patch.deviceId !== current.deviceId;
    set({ overview: { ...current, ...(moved ? { projectId: null, panel: null, open: [] } : {}), ...patch }, ...(moved ? { overviewReveal: null } : {}) });
  },
  mainView: "work",
  relation: null,
  sidebarFocus: 0,
  sidebarDragWidth: null,
  raisedOpen: [],
  raisedFolded: [],
  taskFoldsOpen: [],
  explorerSelection: null,
  editorFindRequest: 0,
  deskFilesRequest: 0,
  editorFindDisplay: null,
  agentFindRequest: null,
  viewFocusRequest: null,
  laneExpanded: false,
  pairDrawn: false,
  pairEntry: null,
  hideAiTab: "memory",
  openSuggestion: null,
  missions: MISSION_ENTRY,
  board: BOARD_ENTRY,
  setBoard: (patch) => set({ board: { ...get().board, ...patch } }),
  todoEdits: {},
  automations: AUTOMATION_ENTRY,
  stackFront: "view",
  laneCallsSeen: NO_CALLS_SEEN,
  drawnPages: NO_DRAWN_PAGES,
  pageWiden: null,
  browserDevices: {},
  drawnLane: { mode: "closed", view: "none", tool: null, explorer: false, stacked: false },
  explorerDraft: null,
  pendingTrash: null,
  explorerClipboard: null,
  explorerNotice: null,
  overlay: "none",
  projectSettingsTarget: null,
  projectSettingsReturnFocus: null,
  projectSettingsFocus: null,
  settingsTab: "general",
  devicesRequest: null,
  storeAskRequested: null,
  followUpRequested: null,
  switchedDevices: [],
  devicesOpen: [],
  switchOutcomes: {},
  pendingClose: null,
  pendingArchive: null,
  pendingViewsClose: null,
  guestClose: null,
  pendingArchiveDelete: null,
  cycle: null,
  notices: [],
  workspaceDialog: null,
  addProjectDevice: null,
  addProjectOpener: null,
  planPane: null,
  missionPick: null,
  watchedTask: null,
  focusWhenListed: null,
  opening: null,
  arrival: null,
  watchedRemoval: null,
  recordingShortcut: false,
  hint: null,
  escapeLayers: [],
  escapeStops: [],
  tooltips: [],
  // Moving by hand drops an open still waiting for its Workspace, so a late
  // answer does not pull the screen away from where the operator went.
  // Leaving Desk closes its right side, so the room starts closed the next time it is entered (PRD desk-2-ui B26).
  setScreen: (screen) => set({ screen, opening: null, overviewOpen: false, overviewReveal: null }),
  restoreScreen: (screen) => set({ screen, opening: null, overviewOpen: false, overviewReveal: null }),
  setMainView: (mainView) => set({ mainView }),
  setRelation: (relation) => set({ relation }),
  toggleRaised: (group) => {
    const open = get().raisedOpen;
    set({ raisedOpen: open.includes(group) ? open.filter((row) => row !== group) : [...open, group] });
  },
  toggleRaisedFolded: (group) => {
    const folded = get().raisedFolded;
    set({ raisedFolded: folded.includes(group) ? folded.filter((row) => row !== group) : [...folded, group] });
  },
  toggleTaskFold: (key) => {
    const open = get().taskFoldsOpen;
    set({ taskFoldsOpen: open.includes(key) ? open.filter((row) => row !== key) : [...open, key] });
  },
  setExplorerSelection: (explorerSelection) => set({ explorerSelection }),
  requestEditorFind: (displayId) => set({ editorFindRequest: get().editorFindRequest + 1, editorFindDisplay: displayId }),
  requestDeskFiles: () => set({ deskFilesRequest: get().deskFilesRequest + 1 }),
  setAgentFindRequest: (agentFindRequest) => set({ agentFindRequest }),
  setViewFocusRequest: (viewFocusRequest) => set({ viewFocusRequest }),
  setPageWiden: (pageWiden) => {
    if (get().pageWiden !== pageWiden) set({ pageWiden });
  },
  setBrowserDevice: (key, device) => {
    const devices = get().browserDevices;
    if ((devices[key] ?? "fit") === device) return;
    const next = { ...devices };
    if (device === "fit") delete next[key];
    else next[key] = device;
    set({ browserDevices: next });
  },
  keepBrowserDevices: (keep) => {
    const devices = get().browserDevices;
    const gone = Object.keys(devices).filter((key) => !keep.has(key));
    if (gone.length === 0) return;
    const next = { ...devices };
    for (const key of gone) delete next[key];
    set({ browserDevices: next });
  },
  setMissions: (patch) => set({ missions: { ...get().missions, ...patch } }),
  missionRenaming: null,
  setMissionRenaming: (missionRenaming) => set({ missionRenaming }),
  // Any move but the one that names an answered automation ends its wait, and any but the one that picks an example drops it.
  setAutomations: (patch) => set({ automations: { ...get().automations, arriving: false, example: null, ...patch } }),
  showHideAiTab: (hideAiTab, row) => set(row === undefined ? { hideAiTab } : { hideAiTab, openSuggestion: row }),
  taskTable: { filter: "all", task: null },
  showTaskTable: (filter, task) => set({ taskTable: { filter, task } }),
  setLaneExpanded: (laneExpanded) => {
    if (get().laneExpanded !== laneExpanded) set({ laneExpanded });
  },
  setStackFront: (stackFront) => {
    if (get().stackFront !== stackFront) set({ stackFront });
  },
  setDrawnLane: (drawn) => {
    const current = get().drawnLane;
    if (current.mode !== drawn.mode || current.view !== drawn.view || current.tool !== drawn.tool || current.explorer !== drawn.explorer || current.stacked !== drawn.stacked) set({ drawnLane: drawn });
  },
  setExplorerDraft: (explorerDraft) => set({ explorerDraft }),
  setPendingTrash: (pendingTrash) => set({ pendingTrash }),
  setExplorerClipboard: (explorerClipboard) => set({ explorerClipboard }),
  setExplorerNotice: (explorerNotice) => set({ explorerNotice }),
  searchOver: "none",
  openOverlay: (overlay) => set((state) => (overlay === "search" ? { overlay, searchOver: state.overlay, searchReturnFocus: document.activeElement instanceof HTMLElement ? document.activeElement : null } : { overlay })),
  closeOverlay: (overlay) => {
    if (!overlay || get().overlay === overlay) set({ overlay: "none" });
  },
  openSettings: (settingsTab) => set({ overlay: "settings", settingsTab }),
  openProjectSettings: (projectSettingsTarget, returnFocus, focus) => set({ overlay: "project_settings", projectSettingsTarget, projectSettingsFocus: focus ?? null, projectSettingsReturnFocus: returnFocus ?? (document.activeElement instanceof HTMLElement ? document.activeElement : null) }),
  openAddDevice: () => set({ overlay: "settings", settingsTab: "devices", devicesRequest: "add" }),
  openPhones: () => set({ overlay: "settings", settingsTab: "devices", devicesRequest: "phones" }),
  clearDevicesRequest: () => set({ devicesRequest: null }),
  openStoreAsk: (id) => set({ overlay: "settings", settingsTab: "skills", storeAskRequested: id }),
  clearStoreAsk: () => set({ storeAskRequested: null }),
  requestFollowUp: (followUpRequested) => set({ followUpRequested }),
  markSwitched: (deviceId) => set((state) => (state.switchedDevices.includes(deviceId) ? state : { switchedDevices: [...state.switchedDevices, deviceId] })),
  clearSwitched: (deviceId) => set((state) => (state.switchedDevices.includes(deviceId) ? { switchedDevices: state.switchedDevices.filter((id) => id !== deviceId) } : state)),
  toggleDeviceOpen: (deviceId) => set((state) => ({ devicesOpen: state.devicesOpen.includes(deviceId) ? state.devicesOpen.filter((id) => id !== deviceId) : [...state.devicesOpen, deviceId] })),
  openDevice: (deviceId) => set((state) => (state.devicesOpen.includes(deviceId) ? state : { devicesOpen: [...state.devicesOpen, deviceId] })),
  closeDevices: () => set((state) => (state.devicesOpen.length === 0 ? state : { devicesOpen: [] })),
  setSwitchOutcome: (deviceId, outcome) =>
    set((state) => {
      const rest = Object.fromEntries(Object.entries(state.switchOutcomes).filter(([id]) => id !== deviceId));
      return { switchOutcomes: outcome ? { ...rest, [deviceId]: outcome } : rest };
    }),
  setPendingClose: (pendingClose) => set({ pendingClose }),
  setPendingArchive: (pendingArchive) => set({ pendingArchive }),
  setPendingViewsClose: (pendingViewsClose) => set({ pendingViewsClose }),
  setGuestClose: (guestClose) => set({ guestClose }),
  setPendingArchiveDelete: (pendingArchiveDelete) => set({ pendingArchiveDelete }),
  setCycle: (cycle) => set({ cycle }),
  showNotice: (notice) => set((state) => ({ notices: withNotice(state.notices, notice) })),
  dismissNotice: (id) => set((state) => ({ notices: state.notices.filter((notice) => notice.id !== id) })),
  dismissNotices: (match) => set((state) => ({ notices: match ? state.notices.filter((notice) => !match(notice)) : [] })),
  setWorkspaceDialog: (workspaceDialog) => set({ workspaceDialog }),
  setAddProjectDevice: (addProjectDevice) => set({ addProjectDevice }),
  setAddProjectOpener: (addProjectOpener) => set({ addProjectOpener }),
  setPlanPane: (planPane) => set({ planPane }),
  setMissionPick: (missionPick) => set({ missionPick }),
  setWatchedTask: (watchedTask) => set({ watchedTask }),
  setFocusWhenListed: (focusWhenListed) => set({ focusWhenListed }),
  setOpening: (opening) => set({ opening }),
  setArrival: (at) => set({ arrival: at === null ? null : { at, revision: (get().arrival?.revision ?? 0) + 1 } }),
  setWatchedRemoval: (watchedRemoval) => set({ watchedRemoval }),
  setRecordingShortcut: (recordingShortcut) => set({ recordingShortcut }),
  setHint: (hint) => {
    if (get().hint !== hint) set({ hint });
  },
  pushEscape: (handler, base = false, inline = false) => {
    if (inline) inlineLayers.add(handler);
    set({ escapeLayers: base ? [handler, ...get().escapeLayers] : [...get().escapeLayers, handler] });
    return () => set({ escapeLayers: get().escapeLayers.filter((layer) => layer !== handler) });
  },
  holdEscapeStop: (stop) => {
    set({ escapeStops: [...get().escapeStops, stop] });
    return () => set({ escapeStops: get().escapeStops.filter((held) => held !== stop) });
  },
  pushTooltip: (close) => {
    set({ tooltips: [...get().tooltips, close] });
    return () => set({ tooltips: get().tooltips.filter((tooltip) => tooltip !== close) });
  },
}));

// Desk's room is this window's and folds its desk whenever the screen leaves
// Desk (PRD desk-2-ui B26), whichever way the screen moved: a setter, a
// restore or a direct `setState`; the session beside Desk stays for the
// return (`leaveRoom`).
useUiStore.subscribe((state, previous) => {
  if (previous.screen?.kind === "desk" && state.screen?.kind !== "desk") {
    const left = leaveRoom(state.deskRoom);
    if (left !== state.deskRoom) useUiStore.setState({ deskRoom: left });
  }
});

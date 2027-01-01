import type { StoredBuffer } from "./buffers";
import { setAgentCopies } from "./agentAdapters";
import { setAddedLogos } from "./agentLogos";
import type { PhoneAsk } from "./mobile/protocol";
import type { TerminalFrame, UsageSnapshot } from "./generated/hided-ws";
import { create } from "zustand";
import type { ConnectionState } from "./connection";
import type { Away } from "./mobile/link";
import type { CoreLink, CoreLinkLive, SplitFailure } from "./coreLink";
import { frontDeviceId, localDeviceId } from "./devices";
import { appliedAfter } from "./operatorFocus";
import { remoteContext, remoteView } from "./remote";
import { patchedRest } from "./restPatch";
import { share } from "./share";
import {
  type AgentRow,
  type ChangesSnapshot,
  type DocumentsSection,
  type EditorDocumentSnapshot,
  type EditorSnapshot,
  type PaneFind,
  type RowMark,
  type SnapshotRest,
} from "./snapshot";

export type { AgentRow, SnapshotRest } from "./snapshot";
import type { MobileState } from "./mobileSettings";
import type { PairingResult, PairingView } from "./pairing";

/** The pane holding the keyboard on the device in front, as the core reports it. */
export function focusedPaneOf(rest: SnapshotRest): string | null {
  const remote = remoteContext(rest);
  if (remote) return remoteView(remote.session, rest.workspace_view)?.focusedPaneId ?? null;
  return rest.terminal?.pane_id ?? rest.focused?.pane_id ?? null;
}

/** One pane's output in a `terminal` frame, from the screen-side hub. */
export type TerminalChunk = TerminalFrame["chunks"][number];

/** `inode` is the entry's own identity in a checkout listing, which a trash of the row confirms: decimal text, because a number would round a 64-bit id. */
export type DirectoryEntry = { name: string; path: string; is_directory: boolean; inode?: string };
export type DirectoryList = {
  /** The event that asked: `file_list`, the Explorer's. */
  kind: string;
  root_path: string;
  entries: DirectoryEntry[];
  truncated: boolean;
  /** The folder changed and is being read again; its rows stay drawn until the new listing lands. */
  stale?: boolean;
};
/** A device folder its helper could not list now (`directory_unavailable`); the reason is the helper's. */
/** `reason` is the helper's refusal code on `code: "refused"`, worded by `fileFailure.ts`; its sentence stays in hided's log. */
export type DirectoryUnavailable = { device_id: string; root_path: string; code: string; reason: string | null };
/** `confirm` is the project root a `needs_confirmation` asks about instead of the folder sent. */
/** A path hided refused; `request_id` is the add's own when it sent one (Add a project's importable list). */
export type PathRefusal = { kind: string; path: string; reason: string; confirm?: string; home?: true; request_id?: string };
/** The answer to where a clone would land on `device_id`: `path` when it may, `reason` when it may not. */
export type CloneTarget = { device_id: string; parent: string; name: string; path: string | null; reason: string | null };
/** One child of a folder in Add a project's folder list (`hide_node_link::browse::HomeEntry`). */
export type HomeEntry = { name: string; is_directory: boolean; repository?: boolean; branch?: string; repositories?: number };
/** One folder under a machine's home (`hide_node_link::browse::HomeListing`). */
export type HomeListing = { path: string; label: string; home: string; entries: HomeEntry[]; truncated: boolean };
/** Where a machine's node found a project worth adding: an agent's session format (`claude`, `codex`, ...), `paseo` or `herdr`. */
export type ImportSource = string;
/** One project worth adding on a machine (`hide_node_link::importable::ImportableProject`). */
export type ImportableProject = { path: string; label: string; name: string; sources: ImportSource[]; active_at_unix_ms: number };
/** A machine's answer to `importable_projects`: at most twenty projects, or why the machine could not be asked. */
export type ImportableAnswer = { device_id: string; projects: ImportableProject[] | null; reason: string | null; seq: number };
/** A machine's answer to `home_folder_list`: the listing, or the reason it could not list `request`. */
export type HomeFolderAnswer = { device_id: string; request: string; listing: HomeListing | null; reason: string | null; seq: number };
/**
 * hided's answer to a `project_target` probe: where Create new project would
 * make `name` in `parent`, as sent, and what the create would be refused for.
 */
export type ProjectTarget = {
  device_id: string;
  parent: string;
  name: string;
  parent_path: string | null;
  /** The parent as `~` spells it. */
  parent_label: string | null;
  /** The folder the project takes; null until a name is checked. */
  path: string | null;
  /** An empty folder is already there and is used. */
  leftover: boolean;
  reason: string | null;
};
export type DirectoryChanged = { path: string };
export type FileIndexEntry = { path: string; relative_path: string };
export type FileIndexResult = {
  /** The device the root is on; the core's own node id for this Hide host. */
  device_id: string;
  root_path: string;
  query: string;
  /** Named `files`, not `entries`: the directory_list frame owns `entries`. */
  files: FileIndexEntry[];
  truncated: boolean;
  indexing: boolean;
  /** Why a device's helper could not walk the root; the next query walks again. */
  unavailable: string | null;
};
/**
 * What an agent asks on its own screen, as a window's `pane_ask` read it (PRD desk-2-ui B14): the phone's ask
 * (`PhoneAsk`), or null with why (`not_asking`, `gone`, `invalid_request`, `unavailable`).
 */
export type PaneAskAnswer = { device_id: string; pane_id: string; ask: PhoneAsk | null; reason: string | null };

/** Where a `pane_choice` stands: the phone's reasons on a refusal (`stale`, `unknown_choice`, `uncertain`, ...). */
export type PaneChoiceResult = { request_id: string; ok: boolean; reason: string | null };

/** The answer to a `file_index_all` query: every project's matches, each naming its project root (PRD desk-2-ui B38). */
export type FileIndexAllResult = {
  query: string;
  /** The `prefer` project's first (up to 40 while others match), then the others' by score; at most 80. */
  files: (FileIndexEntry & { device_id: string; root_path: string })[];
  /** Some project matched more than are listed. */
  more: boolean;
  /** Some project's index stopped at its 50,000-file cap. */
  index_truncated: boolean;
  /** A project's walk has not landed or is refreshing: ask again. */
  indexing: boolean;
  /** The projects whose walk failed, with the code a `file_index_result` would carry. */
  unavailable: { device_id: string; root_path: string; code: string }[];
};

export type Frame = {
  type: string;
  message?: string;
  payload?: {
    revision?: number;
    terminal_sequence?: number;
    terminal_epoch?: string;
    rest?: SnapshotRest;
    rest_format?: "semantic-rest-v1";
    rest_patch?: import("./generated/hided-ws").RestPatch;
    usage?: UsageSnapshot;
    editor?: EditorSnapshot | null;
    changes?: ChangesSnapshot | null;
    documents?: DocumentsSection | null;
    memory?: import("./snapshot").MemorySection;
    suggestions?: import("./snapshot").SuggestionsSection;
    desk?: import("./snapshot").DeskSection;
    desk_live?: import("./snapshot").DeskLive;
    desk_threads?: import("./snapshot").DeskThreadsSection;
    desk_jobs?: import("./snapshot").DeskJobsSection;
    session_cards?: import("./snapshot").SessionCardsSection;
    desk_mentions?: import("./snapshot").DeskMentions;
    desk_commands?: import("./snapshot").DeskCommands;
    access?: import("./snapshot").AccessSection;
    automations?: import("./snapshot").AutomationsSection;
    link_panel?: import("./snapshot").LinkPanel;
    link_summaries?: import("./snapshot").LinkSummaries;
    session_record?: import("./snapshot").SessionRecordSection | null;
    session_work_search?: import("./snapshot").SessionWorkSearch | null;
    session_thread?: import("./snapshot").SessionThreadSection;
    session_thread_history?: import("./snapshot").SessionThreadHistorySection;
    session_thread_find?: import("./snapshot").SessionThreadFindSection;
    find?: PaneFind;
    browse?: boolean;
    chunks?: TerminalChunk[];
  } & Partial<DirectoryList> &
    Partial<DirectoryUnavailable> &
    Partial<PathRefusal> &
    Partial<DirectoryChanged> &
    Partial<FileIndexResult>;
};

/** What the daemon says about itself after a handshake (hided `daemon` frame). */
export type DaemonInfo = {
  version: string;
  /** This daemon host's lasting identity; a draft is filed under it (S5.5 B9). */
  host_id: string;
  /** The machine the daemon runs on, which owns every value it stores (S5.5 B35); null when the system gives none. */
  host_name: string | null;
  schema_version: number;
  /** The run of the core behind it, which numbers its own revisions; absent from an older one. */
  core_instance?: string;
  pid: number;
  started_at_unix: string;
  state_dir: string;
  core_state_path: string;
  keep_alive: boolean;
  idle_secs: number;
};

type Store = {
  connection: ConnectionState;
  /** The daemon this page is connected to; null until the first handshake. */
  daemon: DaemonInfo | null;
  /** Settings › Devices' phones as the daemon reports them (`mobile` frame); null until the first one. */
  mobile: MobileState | null;
  /** The pairings under way as the daemon reports them (`pairing` frame), sent to this machine's own windows only; null until the first one. */
  pairing: PairingView | null;
  /** The daemon's answer to the last `pairing_*` event this window sent. */
  pairingResult: PairingResult | null;
  /** Where this node's link to its core stands while its screen waits (`core_link` frame); null once the core draws it. */
  coreLink: CoreLink | null;
  /** Why this node was not split from its core on this connection (`core_link` frame, phase `live`); null when it was not tried, did not fail, or the window is no node's. */
  coreSplit: SplitFailure | null;
  /**
   * The key of the computer whose window shows this screen (`viewer` frame), by which Settings find
   * that computer's copy of its settings; null on a computer's own window.
   */
  viewerKey: string | null;
  revision: number;
  /** The hub's cursor after the last `terminal` frame; null after a whole snapshot until the hub names the new one. */
  terminalSequence: number | null;
  /** The epoch of the hub that gave `terminalSequence`: a cursor resumes only on that hub. */
  terminalEpoch: string | null;
  /** The core's rest section, structurally shared across frames (`share.ts`). */
  rest: SnapshotRest | null;
  /** Independently revisioned usage; history changes leave navigation untouched. */
  usage: UsageSnapshot | null;
  /**
   * The core's editor section, one of the three sections the core revisions on
   * its own. A delta carries it only when it changed, so a null in a delta
   * keeps what the store holds; a snapshot always carries every section.
   */
  editor: EditorSnapshot | null;
  /** The core's changes section, read the same way and for the same reason. */
  changes: ChangesSnapshot | null;
  /**
   * The documents the front Workspace's visible displays show, by editor tab
   * id (S7 contract 3.1). A snapshot replaces the map; a delta that carries
   * the section keeps the documents still visible, overwrites the ones that
   * changed and drops the rest; a delta without it keeps the map as it is.
   */
  documents: Documents;
  /**
   * The opened Project's Memory (`memory`), its own section: absent until a
   * shell opens one; a delta without it keeps what the store holds.
   */
  memory: import("./snapshot").MemorySection | null;
  /**
   * The Hide AI tool's 제안 tab (`suggestions`), its own section with its own
   * revision: absent until the tool opens a Project; a delta without it keeps
   * what the store holds.
   */
  suggestions: import("./snapshot").SuggestionsSection | null;
  /**
   * The Desk room (`desk`, PRD Desk 1차), its own section with its own
   * revision: absent until hided starts Desk; a delta without it keeps what
   * the store holds.
   */
  desk: import("./snapshot").DeskSection | null;
  /** The Desk reply being written (`desk_live`), apart so a chunk never resends the conversation. */
  deskLive: import("./snapshot").DeskLive | null;
  /** Hide Bot's thread rows, counts and Needs You rows (`desk_threads`), apart so a row's change never resends a conversation. */
  deskThreads: import("./snapshot").DeskThreadsSection | null;
  /** Desk's cards (`desk_jobs`), `@` menu (`desk_mentions`) and `/` menu (`desk_commands`), each its own section. */
  deskJobs: import("./snapshot").DeskJobsSection | null;
  /** The cards of the sessions the open session conversation names (`session_cards`), Desk on or off. */
  sessionCards: import("./snapshot").SessionCardsSection | null;
  deskMentions: import("./snapshot").DeskMentions | null;
  deskCommands: import("./snapshot").DeskCommands | null;
  /** Settings › External tools (`access`): its own section, absent until the core sends it. */
  access: import("./snapshot").AccessSection | null;
  /** The automations of this window's core (`automations`, PRD automations D-02): its own section, absent until the core restored its book. */
  automations: import("./snapshot").AutomationsSection | null;
  /** The link record of the open PR or issue panel (`link_panel`); null until one opens. */
  linkPanel: import("./snapshot").LinkPanel | null;
  /** Each Project's link counts and chips (`link_summaries`). */
  linkSummaries: import("./snapshot").LinkSummaries | null;
  sessionRecord: import("./snapshot").SessionRecordSection | null;
  sessionWorkSearch: import("./snapshot").SessionWorkSearch | null;
  /** The session thread a screen has open (`session_thread`); null until one opens. */
  sessionThread: import("./snapshot").SessionThreadSection | null;
  /** Its kept pages (`session_thread_history`). */
  sessionThreadHistory: import("./snapshot").SessionThreadHistorySection | null;
  /** A find over the open thread's record (`session_thread_find`). */
  sessionThreadFind: import("./snapshot").SessionThreadFindSection | null;
  /** Request-specific completion; unlike a snapshot, every frame is observed. */
  threadInputResult: import("./snapshot").SessionThreadSection["input"];
  /** hided refused a composer's send (a thread's input, a Desk message) before the core saw it: its request and why. */
  composerRefusal: { request_id: string; reason: string } | null;
  agents: AgentRow[];
  /**
   * The keyboard-focus pane of the context on screen: the core's
   * `terminal.pane_id` for this machine, the host's own focus for a selected
   * SSH device (`remote.ts`).
   */
  focusedPaneId: string | null;
  /**
   * The newest operator `focus_pane` number this page sent on the open
   * connection, and the newest the snapshot says the core applied. While the
   * second is behind the first, the snapshot's focused pane predates the
   * operator's last click and does not move DOM focus (`operatorFocus.ts`).
   */
  operatorFocusSent: number;
  operatorFocusApplied: number;
  engineState: string | null;
  find: PaneFind | null;
  /** The Explorer's listings, one per expanded folder, oldest evicted past `LISTING_CAP`. */
  listings: Record<string, DirectoryList>;
  /** The last path hided refused; Add a project clears it before it sends a folder. */
  pathRefusal: PathRefusal | null;
  /** The last `clone_target` answer; Clone from URL reads the one for its own parent and name. */
  cloneTarget: CloneTarget | null;
  /** Add a project's folder list answers, by `homeFolderKey`, oldest evicted past `HOME_FOLDER_CAP`. */
  homeFolders: Record<string, HomeFolderAnswer>;
  /** How many folder list answers arrived; an asker keeps only answers newer than its ask. */
  homeFolderSeq: number;
  /** Add a project's importable projects, the newest answer per machine; `seq` counts every answer, as `homeFolderSeq` does. */
  importable: Record<string, ImportableAnswer>;
  /** hided's last answer about where Create new project would make its folder. */
  projectTarget: ProjectTarget | null;
  /** The last device folder that could not be listed, until a listing for it arrives. */
  directoryUnavailable: DirectoryUnavailable | null;
  /** The ⌘P palette's last answer, keyed by the query it answered. */
  fileIndex: FileIndexResult | null;
  browseIndex: FileIndexResult | null;
  fileIndexAll: FileIndexAllResult | null;
  /** The last ask a `pane_ask` read, for the session open beside Desk (B14). */
  paneAsk: PaneAskAnswer | null;
  /** The last `pane_choice` answered, by its request id. */
  paneChoice: PaneChoiceResult | null;
  /** The last attachment the daemon refused, drawn as one line over its pane (B15). */
  attachmentRefusal: { pane_id: string; reason: string } | null;
  /** Tabs whose save is in flight; the strip shows only these (D-10). */
  savingTabs: Set<string>;
  /** Tabs whose buffer could not be stored; they say "kept in this tab only" (D-14). */
  bufferWarnings: Set<string>;
  /** The draft text last exported per tab, which no longer needs its tab to survive (B26, B44). */
  exportedDrafts: Map<string, string>;
  /** Stored drafts no open tab stands for, to open, export or discard (S5.5 B10-B12). */
  recoveryDrafts: StoredBuffer[];
  setRecoveryDrafts: (drafts: StoredBuffer[]) => void;
  /** Watch frames per folder, counted so the Explorer re-reads even a folder
   * whose listing was in flight when the change landed. */
  folderChanges: Record<string, number>;
  /** Watch frames per shown file (`file_changed`), counted so each View
   * showing the file reads it again once per change. */
  fileChanges: Record<string, number>;
  /** The newest `DIAGNOSTIC_CAP` entries; older ones are counted in `diagnosticsDropped`. */
  diagnostics: string[];
  diagnosticsDropped: number;
  /** Counts self-contained snapshots; every terminal re-requests its view on each. */
  viewGeneration: number;
  refused: boolean;
  setConnection: (connection: ConnectionState, refused?: boolean) => void;
  /** How long the connection has been away, read only while it is not live; the clock is the socket's (`ws.ts`). */
  away: Away;
  /** A wait that starts anew has lost no keys yet. */
  setAway: (away: Away) => void;
  /** Whether keys typed while the socket was down went nowhere, until the operator was told. */
  keysUnsent: boolean;
  setKeysUnsent: (keysUnsent: boolean) => void;
  /** An operator focus left on the socket with this number. */
  noteOperatorFocusSent: (sequence: number) => void;
  /** A new connection starts with nothing in flight: what the old socket lost is not awaited. */
  releaseOperatorFocus: () => void;
  noteDiagnostic: (message: string) => void;
  /** Forgets the pairings an earlier connection showed; the next connection says again whether this screen may see them. */
  clearPairing: () => void;
  clearPathRefusal: () => void;
  setAttachmentRefusal: (refusal: { pane_id: string; reason: string } | null) => void;
  setComposerRefusal: (refusal: { request_id: string; reason: string } | null) => void;
  noteSaving: (tabId: string, saving: boolean) => void;
  noteBufferWarning: (tabId: string, warned: boolean) => void;
  noteDraftExported: (tabId: string, contents: string) => void;
  /** Drops cached listings outright, for expanded folders past the watch cap; nothing is re-read for them. */
  invalidateListings: (paths: string[]) => void;
  /** Marks cached listings stale: the Explorer re-reads those folders and keeps drawing them meanwhile. */
  refreshListings: (paths: string[]) => void;
  applyFrame: (frame: Frame) => TerminalChunk[];
};

export type Documents = Readonly<Record<string, EditorDocumentSnapshot>>;

const NO_DOCUMENTS: Documents = {};

/**
 * One `documents` section applied to the map the store holds. An unchanged
 * document keeps its object, and a section that changes nothing returns the
 * same map, so a view of another document does not redraw for this one.
 */
function mergeDocuments(previous: Documents, section: DocumentsSection): Documents {
  const next: Record<string, EditorDocumentSnapshot> = {};
  for (const id of section.visible) {
    const kept = previous[id];
    if (kept) next[id] = kept;
  }
  for (const change of section.changed) next[change.tab_id] = change.document;
  const ids = Object.keys(next);
  const same = ids.length === Object.keys(previous).length && ids.every((id) => previous[id] === next[id]);
  return same ? previous : next;
}

const KNOWN_GROUPS = new Set(["needs_you", "done", "working", "seen"]);
// Every mark the type names, so a mark the core adds cannot be read as unknown here.
const KNOWN_MARKS = new Set(Object.keys({ turn: true, look: true, going: true, waiting: true, done: true, unread: true, quiet: true, unknown: true, asleep: true } satisfies Record<RowMark, true>));
export const DIAGNOSTIC_CAP = 200;

/** Expanded folders the store keeps a listing for; the PRD's watch cap is the same number. */
export const LISTING_CAP = 64;

/** Folder list answers the store keeps; a list reads a handful of folders while it is open. */
export const HOME_FOLDER_CAP = 32;

/** Where a folder list answer for `request` on `device` is kept. */
export function homeFolderKey(device: string, request: string): string {
  return `${device}\n${request}`;
}

function withHomeFolder(answers: Record<string, HomeFolderAnswer>, answer: HomeFolderAnswer): Record<string, HomeFolderAnswer> {
  const key = homeFolderKey(answer.device_id, answer.request);
  const next: Record<string, HomeFolderAnswer> = { ...answers };
  // A newer answer for the same folder moves to the end, so eviction takes the oldest.
  delete next[key];
  next[key] = answer;
  const keys = Object.keys(next);
  for (const old of keys.slice(0, Math.max(0, keys.length - HOME_FOLDER_CAP))) delete next[old];
  return next;
}

/** Watch-frame counts the store keeps; far above the 64-folder watch set. */
export const FOLDER_CHANGE_CAP = 512;

/** One more watch frame for `path`, in a map bounded to `FOLDER_CHANGE_CAP`
 * and ordered by recency, so a path that keeps changing is evicted last. */
function countChange(changes: Record<string, number>, path: string): Record<string, number> {
  const next = { ...changes };
  delete next[path];
  next[path] = (changes[path] ?? 0) + 1;
  const paths = Object.keys(next);
  const overflow = paths.length - FOLDER_CHANGE_CAP;
  for (const stale of overflow > 0 ? paths.slice(0, overflow) : []) delete next[stale];
  return next;
}

function withListing(
  listings: Record<string, DirectoryList>,
  listing: DirectoryList,
): Record<string, DirectoryList> {
  const next: Record<string, DirectoryList> = { ...listings, [listing.root_path]: listing };
  const paths = Object.keys(next);
  const overflow = Math.max(0, paths.length - LISTING_CAP);
  for (const path of paths.slice(0, overflow)) delete next[path];
  return next;
}

function withDiagnostics(
  diagnostics: string[],
  dropped: number,
  added: string[],
): { diagnostics: string[]; diagnosticsDropped: number } {
  if (added.length === 0) return { diagnostics, diagnosticsDropped: dropped };
  const all = [...diagnostics, ...added];
  const overflow = Math.max(0, all.length - DIAGNOSTIC_CAP);
  return { diagnostics: all.slice(overflow), diagnosticsDropped: dropped + overflow };
}

export const useShellStore = create<Store>((set, get) => ({
  connection: "connecting",
  daemon: null,
  mobile: null,
  pairing: null,
  pairingResult: null,
  coreLink: null,
  coreSplit: null,
  viewerKey: null,
  revision: 0,
  terminalSequence: null,
  terminalEpoch: null,
  rest: null,
  usage: null,
  editor: null,
  changes: null,
  documents: NO_DOCUMENTS,
  memory: null,
  suggestions: null,
  desk: null,
  deskLive: null,
  deskThreads: null,
  deskJobs: null,
  sessionCards: null,
  deskMentions: null,
  deskCommands: null,
  access: null,
  automations: null,
  linkPanel: null,
  linkSummaries: null,
  sessionRecord: null,
  sessionWorkSearch: null,
  sessionThread: null,
  sessionThreadHistory: null,
  sessionThreadFind: null,
  threadInputResult: null,
  composerRefusal: null,
  agents: [],
  focusedPaneId: null,
  operatorFocusSent: 0,
  operatorFocusApplied: 0,
  engineState: null,
  find: null,
  listings: {},
  pathRefusal: null,
  cloneTarget: null,
  homeFolders: {},
  homeFolderSeq: 0,
  importable: {},
  projectTarget: null,
  directoryUnavailable: null,
  fileIndex: null,
  browseIndex: null,
  fileIndexAll: null,
  paneAsk: null,
  paneChoice: null,
  attachmentRefusal: null,
  savingTabs: new Set<string>(),
  bufferWarnings: new Set<string>(),
  exportedDrafts: new Map<string, string>(),
  recoveryDrafts: [],
  setRecoveryDrafts: (recoveryDrafts) => set({ recoveryDrafts }),
  folderChanges: {},
  fileChanges: {},
  diagnostics: [],
  diagnosticsDropped: 0,
  viewGeneration: 0,
  refused: false,
  setConnection: (connection, refused = false) => set({ connection, refused }),
  away: "retrying",
  setAway: (away) => set(away === "retrying" ? { away, keysUnsent: false } : { away }),
  keysUnsent: false,
  setKeysUnsent: (keysUnsent) => set({ keysUnsent }),
  noteOperatorFocusSent: (sequence) => set({ operatorFocusSent: sequence }),
  releaseOperatorFocus: () => set({ operatorFocusSent: get().operatorFocusApplied }),
  noteDiagnostic: (message) =>
    set(withDiagnostics(get().diagnostics, get().diagnosticsDropped, [message])),
  clearPairing: () => {
    if (get().pairing !== null || get().pairingResult !== null) set({ pairing: null, pairingResult: null });
  },
  clearPathRefusal: () => {
    if (get().pathRefusal) set({ pathRefusal: null });
  },
  setAttachmentRefusal: (attachmentRefusal) => set({ attachmentRefusal }),
  setComposerRefusal: (composerRefusal) => set({ composerRefusal }),
  noteDraftExported: (tabId, contents) => {
    const next = new Map(get().exportedDrafts);
    next.set(tabId, contents);
    set({ exportedDrafts: next });
  },
  noteBufferWarning: (tabId, warned) => {
    const current = get().bufferWarnings;
    if (warned === current.has(tabId)) return;
    const next = new Set(current);
    if (warned) next.add(tabId);
    else next.delete(tabId);
    // A draft stored here again no longer needs the text it was exported as.
    if (!warned && get().exportedDrafts.has(tabId)) {
      const exportedDrafts = new Map(get().exportedDrafts);
      exportedDrafts.delete(tabId);
      set({ bufferWarnings: next, exportedDrafts });
      return;
    }
    set({ bufferWarnings: next });
  },
  noteSaving: (tabId, saving) => {
    const current = get().savingTabs;
    if (saving === current.has(tabId)) return;
    const next = new Set(current);
    if (saving) next.add(tabId);
    else next.delete(tabId);
    set({ savingTabs: next });
  },
  invalidateListings: (paths) => {
    const listings = get().listings;
    if (!paths.some((path) => path in listings)) return;
    const next = { ...listings };
    for (const path of paths) delete next[path];
    set({ listings: next });
  },
  refreshListings: (paths) => {
    const listings = get().listings;
    const changed = paths.filter((path) => listings[path] && !listings[path].stale);
    if (changed.length === 0) return;
    const next = { ...listings };
    for (const path of changed) next[path] = { ...listings[path]!, stale: true };
    set({ listings: next });
  },
  applyFrame: (frame) => {
    const payload = frame.payload ?? {};
    // The core revisions `editor`, `changes`, `documents` and the named
    // the link and record sections on their own, beside `rest`: a snapshot
    // carries every section it has, a delta only the ones that changed since
    // the client's revision. They land before the routing below, which
    // answers a listing or a refusal with an early return.
    if (frame.type === "snapshot") {
      set({
        // The core draws this screen again: the node's wait is over.
        coreLink: null,
        editor: payload.editor ?? null,
        changes: payload.changes ?? null,
        documents: payload.documents ? mergeDocuments(NO_DOCUMENTS, payload.documents) : NO_DOCUMENTS,
        memory: payload.memory ?? null,
        suggestions: payload.suggestions ?? null,
        desk: payload.desk ?? null,
        deskLive: payload.desk_live ?? null,
        deskThreads: payload.desk_threads ?? null,
        deskJobs: payload.desk_jobs ?? null,
        sessionCards: payload.session_cards ?? null,
        deskMentions: payload.desk_mentions ?? null,
        deskCommands: payload.desk_commands ?? null,
        access: payload.access ?? null,
        automations: payload.automations ?? null,
        linkPanel: payload.link_panel ?? null,
        linkSummaries: payload.link_summaries ?? null,
        sessionRecord: payload.session_record ?? null,
        sessionWorkSearch: payload.session_work_search ?? null,
        sessionThread: payload.session_thread ?? null,
        sessionThreadHistory: payload.session_thread_history ?? null,
        sessionThreadFind: payload.session_thread_find ?? null,
      });
    } else if (
      payload.editor !== undefined ||
      payload.changes !== undefined ||
      payload.documents !== undefined ||
      payload.memory !== undefined ||
      payload.suggestions !== undefined ||
      payload.desk !== undefined || payload.desk_live !== undefined || payload.desk_threads !== undefined ||
      payload.desk_jobs !== undefined || payload.session_cards !== undefined || payload.desk_mentions !== undefined || payload.desk_commands !== undefined || payload.access !== undefined || payload.automations !== undefined ||
      payload.link_panel !== undefined || payload.link_summaries !== undefined ||
      payload.session_record !== undefined || payload.session_work_search !== undefined ||
      payload.session_thread !== undefined || payload.session_thread_history !== undefined || payload.session_thread_find !== undefined
    ) {
      set({
        editor: payload.editor ?? get().editor,
        changes: payload.changes ?? get().changes,
        documents: payload.documents ? mergeDocuments(get().documents, payload.documents) : get().documents,
        memory: payload.memory ? share(get().memory, payload.memory) : get().memory,
        suggestions: payload.suggestions ? share(get().suggestions, payload.suggestions) : get().suggestions,
        desk: payload.desk ? share(get().desk, payload.desk) : get().desk,
        deskLive: payload.desk_live ?? get().deskLive,
        deskThreads: payload.desk_threads ? share(get().deskThreads, payload.desk_threads) : get().deskThreads,
        deskJobs: payload.desk_jobs ? share(get().deskJobs, payload.desk_jobs) : get().deskJobs,
        sessionCards: payload.session_cards ? share(get().sessionCards, payload.session_cards) : get().sessionCards,
        deskMentions: payload.desk_mentions ? share(get().deskMentions, payload.desk_mentions) : get().deskMentions,
        deskCommands: payload.desk_commands ? share(get().deskCommands, payload.desk_commands) : get().deskCommands,
        access: payload.access ? share(get().access, payload.access) : get().access,
        automations: payload.automations ? share(get().automations, payload.automations) : get().automations,
        linkPanel: payload.link_panel ? share(get().linkPanel, payload.link_panel) : get().linkPanel,
        linkSummaries: payload.link_summaries ? share(get().linkSummaries, payload.link_summaries) : get().linkSummaries,
        sessionRecord: payload.session_record !== undefined ? payload.session_record && share(get().sessionRecord, payload.session_record) : get().sessionRecord,
        sessionWorkSearch: payload.session_work_search !== undefined ? payload.session_work_search && share(get().sessionWorkSearch, payload.session_work_search) : get().sessionWorkSearch,
        sessionThread: payload.session_thread ? share(get().sessionThread, payload.session_thread) : get().sessionThread,
        sessionThreadHistory: payload.session_thread_history ? share(get().sessionThreadHistory, payload.session_thread_history) : get().sessionThreadHistory,
        sessionThreadFind: payload.session_thread_find ? share(get().sessionThreadFind, payload.session_thread_find) : get().sessionThreadFind,
      });
    }
    if (frame.type === "directory_list") {
      const listing: DirectoryList = {
        kind: payload.kind ?? "",
        root_path: payload.root_path ?? "",
        entries: payload.entries ?? [],
        truncated: payload.truncated ?? false,
      };
      if (listing.kind === "file_list") {
        // A listing belongs to the device that answered it; one for a device
        // no longer selected would show its rows under this device's paths.
        if ((payload.device_id || localDeviceId(get().rest)) !== frontDeviceId(get().rest)) return [];
        const unavailable = get().directoryUnavailable;
        set({
          listings: withListing(get().listings, listing),
          directoryUnavailable: unavailable?.root_path === listing.root_path ? null : unavailable,
        });
      } else {
        get().noteDiagnostic(`directory_list without a known kind=${listing.kind || "none"}`);
      }
      return [];
    }
    if (frame.type === "directory_unavailable") {
      set({
        directoryUnavailable: {
          device_id: payload.device_id ?? "",
          root_path: payload.root_path ?? "",
          code: payload.code ?? "",
          reason: payload.reason ?? null,
        },
      });
      return [];
    }
    if (frame.type === "path_refused") {
      set({
        pathRefusal: {
          kind: payload.kind ?? "",
          path: payload.path ?? "",
          reason: payload.reason ?? "",
          ...(payload.confirm ? { confirm: payload.confirm } : {}),
          ...(payload.home === true ? { home: true as const } : {}),
          ...(payload.request_id ? { request_id: payload.request_id } : {}),
        },
      });
      return [];
    }
    if (frame.type === "clone_target") {
      const answer = payload as Partial<CloneTarget>;
      set({
        cloneTarget: { device_id: answer.device_id ?? "", parent: answer.parent ?? "", name: answer.name ?? "", path: answer.path ?? null, reason: answer.reason ?? null },
      });
      return [];
    }
    if (frame.type === "home_folder_list") {
      const answer = payload as Partial<HomeFolderAnswer>;
      set((state) => ({
        homeFolderSeq: state.homeFolderSeq + 1,
        homeFolders: withHomeFolder(state.homeFolders, {
          device_id: answer.device_id ?? "",
          request: answer.request ?? "",
          listing: answer.listing ?? null,
          reason: answer.reason ?? (answer.listing ? null : "unreadable"),
          seq: state.homeFolderSeq + 1,
        }),
      }));
      return [];
    }
    if (frame.type === "importable_projects") {
      const answer = payload as Partial<ImportableAnswer>;
      const device = answer.device_id ?? "";
      set((state) => ({
        homeFolderSeq: state.homeFolderSeq + 1,
        importable: {
          ...state.importable,
          [device]: {
            device_id: device,
            projects: answer.projects ?? null,
            reason: answer.reason ?? (answer.projects ? null : "unreadable"),
            seq: state.homeFolderSeq + 1,
          },
        },
      }));
      return [];
    }
    if (frame.type === "project_target") {
      const answer = payload as Partial<ProjectTarget>;
      set({
        projectTarget: {
          device_id: answer.device_id ?? "",
          parent: answer.parent ?? "",
          name: answer.name ?? "",
          parent_path: answer.parent_path ?? null,
          parent_label: answer.parent_label ?? null,
          path: answer.path ?? null,
          leftover: answer.leftover ?? false,
          reason: answer.reason ?? null,
        },
      });
      return [];
    }
    if (frame.type === "file_changed") {
      // A file a View shows changed on disk; every View showing it reads it
      // again (`useFileBytes`, `DocumentKeeper`). The watch stamps the files
      // of the Workspace in front on its own device, so a frame for another
      // device is not for them.
      const path = payload.path;
      const shownDevice = get().rest?.workspace_view?.device_id ?? frontDeviceId(get().rest);
      if (path && (payload.device_id || localDeviceId(get().rest)) === shownDevice) {
        set({ fileChanges: countChange(get().fileChanges, path) });
      }
      return [];
    }
    if (frame.type === "directory_changed") {
      // A watched folder moved; its cached listing turns stale, so its rows
      // stay drawn until the re-read lands instead of vanishing for the round
      // trip, and the count lets the Explorer re-read even a listing that was
      // still in flight.
      // Listings are the shown device's, so another device's frame names a
      // path that is not the one listed here (S5.5 B2).
      const path = payload.path;
      const shownDevice = frontDeviceId(get().rest);
      if (path && (payload.device_id || localDeviceId(get().rest)) === shownDevice) {
        get().refreshListings([path]);
        set({ folderChanges: countChange(get().folderChanges, path) });
      }
      return [];
    }
    if (frame.type === "open_external_result") return [];
    if (frame.type === "daemon") {
      set({ daemon: frame.payload as unknown as DaemonInfo });
      return [];
    }
    if (frame.type === "mobile") {
      set({ mobile: frame.payload as unknown as MobileState });
      return [];
    }
    if (frame.type === "pairing") {
      set({ pairing: frame.payload as unknown as PairingView });
      return [];
    }
    if (frame.type === "viewer") {
      set({ viewerKey: (payload as { key?: string }).key ?? null });
      return [];
    }
    if (frame.type === "pairing_result") {
      set({ pairingResult: frame.payload as unknown as PairingResult });
      return [];
    }
    if (frame.type === "core_link") {
      const link = frame.payload as unknown as CoreLink | CoreLinkLive;
      // Once the core draws the screen the node's daemon says only what the core cannot know of this machine's
      // link; a link that waits again starts a new connection, whose split is tried again.
      if (link.phase === "live") set({ coreSplit: link.split_failed ?? null });
      else set({ coreLink: link, coreSplit: null });
      return [];
    }
    if (frame.type === "pane_ask") {
      set({ paneAsk: frame.payload as unknown as PaneAskAnswer });
      return [];
    }
    if (frame.type === "pane_choice_result") {
      set({ paneChoice: frame.payload as unknown as PaneChoiceResult });
      return [];
    }
    if (frame.type === "file_index_all_result") {
      set({ fileIndexAll: frame.payload as unknown as FileIndexAllResult });
      return [];
    }
    if (frame.type === "file_index_result") {
      const result = {
        device_id: payload.device_id || localDeviceId(get().rest),
        unavailable: payload.unavailable ?? null,
        root_path: payload.root_path ?? "",
        query: payload.query ?? "",
        files: payload.files ?? [],
        truncated: payload.truncated ?? false,
        indexing: payload.indexing ?? false,
      };
      set(payload.browse ? { browseIndex: result } : { fileIndex: result });
      return [];
    }
    // The daemon refused an event this connection may not send (D-67): the
    // refusal is the daemon's log; the page keeps only its own note of it.
    if (frame.type === "refused") {
      const refused = frame.payload as { kind?: string; reason?: string } | undefined;
      get().noteDiagnostic(`hided refused: ${refused?.kind ?? "unknown"} ${refused?.reason ?? ""}`.trimEnd());
      return [];
    }
    if (frame.type === "error") {
      get().noteDiagnostic(`hided error: ${frame.message ?? "unknown"}`);
      return [];
    }
    // Pane output comes from the hub beside the core's frames, never inside them.
    if (frame.type === "terminal") {
      set({
        terminalSequence: payload.terminal_sequence ?? get().terminalSequence,
        terminalEpoch: payload.terminal_epoch ?? get().terminalEpoch,
      });
      return payload.chunks ?? [];
    }
    const cursors = {
      usage: frame.type === "snapshot"
        ? payload.usage ?? null
        : payload.usage && (payload.revision ?? get().revision) >= get().revision ? share(get().usage, payload.usage) : get().usage,
      revision: frame.type === "snapshot" ? (payload.revision ?? get().revision) : Math.max(payload.revision ?? 0, get().revision),
      // A whole snapshot resets every terminal, so the old cursor names
      // output those terminals no longer hold.
      terminalSequence: frame.type === "snapshot" ? null : get().terminalSequence,
      terminalEpoch: frame.type === "snapshot" ? null : get().terminalEpoch,
      find: payload.find ? share(get().find, payload.find) : get().find,
    };
    if (frame.type === "snapshot" || payload.rest || payload.rest_patch) {
      const previous = get().rest;
      // Negotiated semantic frames retain omitted nested fields. Legacy
      // schema-2 frames carry complete nested sections and omitted Workspace
      // still clears it, including when connecting to an older daemon.
      const incoming =
        frame.type === "snapshot"
          ? payload.rest ?? {}
          : payload.rest_format === "semantic-rest-v1"
            ? {
                ...previous,
                ...payload.rest,
                ...(payload.rest?.navigator ? { navigator: { ...previous?.navigator, ...payload.rest.navigator } } : {}),
                ...(payload.rest?.terminal ? { terminal: { ...previous?.terminal, ...payload.rest.terminal } } : {}),
                ...(payload.rest?.status ? { status: { ...previous?.status, ...payload.rest.status } } : {}),
              }
            : { ...previous, ...payload.rest, workspace_view: payload.rest?.workspace_view, desk_view: payload.rest?.desk_view };
      const whole = share(previous, incoming);
      const rest = payload.rest_patch ? patchedRest(whole, get().revision, payload.rest_patch) : whole;
      // Before any row is drawn: product names are read from it.
      setAgentCopies(rest.status?.agent_definitions?.copies);
      setAddedLogos(rest.status?.agent_definitions?.logos);
      const diagnostics: string[] = [];
      const agents =
        rest.navigator?.agents === previous?.navigator?.agents
          ? get().agents
          : (rest.navigator?.agents ?? []).map((agent) => {
              // A value this shell cannot read draws as a state Hide cannot
              // vouch for: no mark, dimmed, `상태 모름` (status-marks B16).
              if (agent.group && !KNOWN_GROUPS.has(agent.group)) {
                diagnostics.push(`unknown enum group=${agent.group}`);
                return { ...agent, group: "unknown", mark: "unknown" as const, status_code: "unknown" as const };
              }
              if (!KNOWN_MARKS.has(agent.mark)) {
                diagnostics.push(`unknown enum mark=${String(agent.mark)}`);
                return { ...agent, mark: "unknown" as const, status_code: "unknown" as const };
              }
              return agent;
            });
      const lastError = rest.status?.last_error;
      if (lastError && lastError.occurred_at !== previous?.status?.last_error?.occurred_at) {
        diagnostics.push(`${lastError.kind}: ${lastError.message}`);
      }
      // Listings are one device's folders; switching devices starts empty.
      const deviceChanged = frontDeviceId(rest) !== frontDeviceId(previous ?? null);
      set({
        rest,
        agents,
        ...(deviceChanged ? { listings: {}, directoryUnavailable: null } : {}),
        ...withDiagnostics(get().diagnostics, get().diagnosticsDropped, diagnostics),
        viewGeneration: frame.type === "snapshot" ? get().viewGeneration + 1 : get().viewGeneration,
        ...cursors,
        focusedPaneId: focusedPaneOf(rest),
        operatorFocusApplied: appliedAfter(rest, get()),
        engineState: rest.status?.engine?.state ?? get().engineState,
      });
    } else {
      set(cursors);
    }
    return [];
  },
}));

/* Generated from contracts/snapshot-types.schema.json. */

/**
 * Whether the request is still running (`contracts/snapshot-wire-enums.json`:
 * `profile_answer_state`).
 */
export type AgentProfileAnswerState = "pending" | "done" | "refused";
/**
 * A layer Hide will empty.
 */
export type CacheLayer = "build_cache" | "dependencies";
/**
 * What became of a chosen worktree or cell.
 */
export type CleanupOutcome = "removed" | "skipped" | "failed";
/**
 * Why a folder of a cell stayed.
 */
export type CleanupCellSkip =
  ("in_use" | "changed" | "tracked_files" | "nested_repository" | "symlink" | "not_found" | "unverified") | "io";
/**
 * What a checkout is in use by.
 */
export type InUseCode = ("agent_working" | "process" | "port") | "agent_waiting" | "descendant_busy" | "unverified";
/**
 * Why a worktree may not be removed, or was not: what a review found, and
 * from `Changed` on what a confirmation did.
 */
export type CleanupResultCode =
  | (
      | "main"
      | "locked"
      | "unavailable"
      | "missing"
      | "alias"
      | "current"
      | "contains_worktree"
      | "in_use"
      | "pane_open"
      | "main_unavailable"
      | "detached"
      | "dirty"
      | "not_merged"
      | "merge_unverified"
      | "nested_repository"
      | "unverified"
      | "changed"
      | "not_found"
    )
  | "close_refused"
  | "remove_refused";
/**
 * Where a review and its confirmation stand.
 */
export type DiskCleanupPhase = "loading" | "review" | "removing" | "complete" | "failed";
/**
 * Which map a place belongs to: one device's map of every project, or one
 * project's own map (D-07). The filter and the hidden and folded projects
 * are one choice for every map. A place kept for a tool's own map, which an
 * outside connection no longer has (PRD external-connections B35), names a
 * `tool` this scope does not read, so loading skips it as unreadable.
 */
export type GraphScope =
  | {
      kind: "all";
      device_id: string;
    }
  | {
      kind: "project";
      device_id: string;
      workspace_id: string;
    };
/**
 * How an agent reaches a server: by starting a program on this machine, or
 * at an address.
 */
export type McpReach =
  | {
      kind: "local";
      command: string;
      args?: string[];
      /**
       * The variables the program is started with, by name; their values
       * are [`Keys`].
       */
      env?: string[];
    }
  | {
      kind: "remote";
      transport: McpRemote;
      url: string;
      /**
       * The headers every request carries, by name; their values are
       * [`Keys`].
       */
      headers?: string[];
    };
/**
 * The protocol a remote server speaks.
 */
export type McpRemote = "http" | "sse";
/**
 * Which sessions the map lights.
 */
export type OverviewGraphFocus = "all" | "turn" | "working" | "results";
/**
 * A value the operator typed or pasted, on its way from the screen or
 * another machine to a store: a key's value, or a paste that may hold one.
 * It prints as `••••`, and a change kept after its pass holds it emptied
 * ([`StoreChange::redacted`]); an empty one is a value not given, so a
 * redacted change applied again changes no key.
 */
export type Sealed = string;
/**
 * The content a take-over card showed, with no key values (B6, B9, B20).
 */
export type StoreAdoptConfirmation =
  | {
      kind: "skill";
      digest: string;
    }
  | {
      kind: "mcp";
      server: McpServer;
    };
/**
 * The operator's change to a machine's store, one cell or button of the
 * screen or one `hide skill` command. The wire and the device protocol
 * carry it as it is.
 */
export type StoreChange =
  | {
      op: "inspect";
      source: StoreSourceSpec;
    }
  | {
      op: "install";
      preview: string;
      names: string[];
    }
  | {
      op: "set";
      item: string;
      column?: string;
      on: boolean;
    }
  | {
      op: "delete";
      item: string;
    }
  | {
      op: "restore";
      entry: string;
    }
  | {
      op: "forget";
      entry: string;
    }
  | {
      op: "adopt";
      kind: StoreItemKind;
      name: string;
      from?: string;
      /**
       * Every screen take-over binds Apply to its own card's content.
       */
      confirmed?: StoreAdoptConfirmation;
    }
  | {
      op: "check_updates";
    }
  | {
      op: "preview_update";
      item: string;
    }
  | {
      op: "update";
      item: string;
      commit: string;
    }
  | {
      op: "receive";
      item: StoreCarriedItem;
    }
  | {
      op: "read_mcp";
      text: Sealed;
    }
  | {
      op: "add_mcp";
      server: McpServer;
      keys?: {
        [k: string]: Sealed;
      };
      from?: McpPastedPick;
    }
  | {
      op: "cancel_mcp";
      preview: string;
    }
  | {
      op: "set_mcp";
      item: string;
      server: McpServer;
      keys?: {
        [k: string]: Sealed;
      };
    };
/**
 * What the operator gave as a source (B3, B5).
 */
export type StoreSourceSpec =
  | {
      kind: "git";
      url: string;
    }
  | {
      kind: "folder";
      path: string;
    };
/**
 * What an item is.
 */
export type StoreItemKind = "skill" | "mcp";
/**
 * Where an item came from.
 */
export type StoreSource =
  | {
      kind: "git";
      url: string;
      path: string;
      reference?: string;
      commit: string;
      tag?: string;
    }
  | {
      kind: "folder";
      path: string;
    }
  | {
      kind: "copy";
      from: string;
    }
  | {
      kind: "pasted";
    };
/**
 * What a kind carries of an item between machines, written and read by its
 * [`Applier::export`] and [`Applier::import`]. No key value and no git
 * credential is ever in it: the receiving machine types its own keys and
 * reaches a repository with its own git.
 */
export type StoreCarried =
  | {
      kind: "skill";
      files: StoreCarriedFile[];
    }
  | {
      kind: "repository";
    }
  | {
      kind: "mcp";
      body: McpBody;
    };
/**
 * Why a change was refused. Most changes refuse before anything is done;
 * a take-over refused partway (an agent's copy it could not set aside)
 * keeps what it had done, which the pass's report shows.
 */
export type StoreRefusalCause =
  | "not_found"
  | "no_skills"
  | "no_access"
  | "unreachable"
  | "no_git"
  | "too_large"
  | "name_taken"
  | "differs"
  | "too_many"
  | "unsupported"
  | "failed";
/**
 * One install or update waiting on the operator's confirm, as the screen
 * draws it: the source's preview or the update's diff are in the
 * machine's store report under the ids named here.
 */
export type StoreAsk = {
  /**
   * The confirm's id, which `store_ask_answer` names and the asking
   * agent's person's turn carries.
   */
  id: string;
  device_id: string;
  /**
   * The asking agent's pane.
   */
  pane_id: string;
  since_unix_ms: number;
} & StoreAsk1;
export type StoreAsk1 =
  | {
      what: "install";
      preview: string;
      names: string[];
    }
  | {
      what: "update";
      item: string;
      diff: string;
    }
  | {
      what: "add_mcp";
      server: McpServer;
    }
  | {
      what: "set_mcp";
      item: string;
      server: McpServer;
    };
/**
 * One agent's cell of an item's row (B1).
 */
export type StoreCellState = "on" | "off" | "waiting" | "hand_written" | "failed" | "unsupported" | "agent_off";
/**
 * Why a cell failed, for the screen to word in one short line; the
 * kit's sentence is the cell's `reason` and the log's.
 */
export type StoreCellFailure = "unreadable" | "unwritable" | "keys" | "pending";
/**
 * The short version a row shows beside the name (B36).
 */
export type StoreVersion =
  | {
      kind: "tag";
      value: string;
    }
  | {
      kind: "commit";
      value: string;
    }
  | {
      kind: "folder";
    }
  | {
      kind: "copy";
    }
  | {
      kind: "remote";
    }
  | {
      kind: "npm_latest";
    }
  | {
      kind: "pinned";
      value: string;
    }
  | {
      kind: "unpinned";
    };
/**
 * Why a whole pass did not run (`StoreReport::refused`).
 */
export type StorePassRefusal = "keys_secret_gone" | "unreadable";
/**
 * Why an entry went to the undo list.
 */
export type StoreTrashCause =
  | {
      kind: "deleted";
    }
  | {
      kind: "replaced";
      place: string;
      path: string;
    };

export interface SnapshotTypes {
  AgentProfileAnswerState?: AgentProfileAnswerState;
  CacheLayer?: CacheLayer;
  CleanupCellResult?: CleanupCellResult;
  CleanupCellSkip?: CleanupCellSkip;
  CleanupInUse?: CleanupInUse;
  CleanupOutcome?: CleanupOutcome;
  CleanupProgress?: CleanupProgress;
  CleanupResultCode?: CleanupResultCode;
  CleanupRow?: CleanupRow;
  DiskCell?: DiskCell;
  DiskCleanup?: DiskCleanup;
  DiskCleanupPhase?: DiskCleanupPhase;
  DiskLayers?: DiskLayers;
  GraphPlaceOfGraphProjectKey?: GraphPlaceOfGraphProjectKey;
  GraphPlaceOfGraphSessionKey?: GraphPlaceOfGraphSessionKey;
  GraphProjectKey?: GraphProjectKey;
  GraphScope?: GraphScope;
  GraphSession?: GraphSession;
  GraphSessionKey?: GraphSessionKey;
  GraphTeamFold?: GraphTeamFold;
  InUseCode?: InUseCode;
  McpBody?: McpBody;
  McpPastedPick?: McpPastedPick;
  McpPastedServer?: McpPastedServer;
  McpPreview?: McpPreview;
  McpReach?: McpReach;
  McpRemote?: McpRemote;
  McpServer?: McpServer;
  OverviewGraphChoices?: OverviewGraphChoices;
  OverviewGraphFocus?: OverviewGraphFocus;
  OverviewGraphLetter?: OverviewGraphLetter;
  OverviewGraphMetadata?: OverviewGraphMetadata;
  OverviewGraphParty?: OverviewGraphParty;
  ProjectDisk?: ProjectDisk;
  ProjectDiskLayers?: ProjectDiskLayers;
  Sealed?: Sealed;
  StoreAdoptConfirmation?: StoreAdoptConfirmation;
  StoreAnswer?: StoreAnswer;
  StoreAsk?: StoreAsk;
  StoreCarried?: StoreCarried;
  StoreCarriedFile?: StoreCarriedFile;
  StoreCarriedItem?: StoreCarriedItem;
  StoreCell?: StoreCell;
  StoreCellFailure?: StoreCellFailure;
  StoreCellState?: StoreCellState;
  StoreChange?: StoreChange;
  StoreChangeOutcome?: StoreChangeOutcome;
  StoreColumn?: StoreColumn;
  StoreFile?: StoreFile;
  StoreFoundCopy?: StoreFoundCopy;
  StoreFoundSkill?: StoreFoundSkill;
  StoreItem?: StoreItem;
  StoreItemKind?: StoreItemKind;
  StoreLatest?: StoreLatest;
  StorePassRefusal?: StorePassRefusal;
  StorePreview?: StorePreview;
  StoreRefusal?: StoreRefusal;
  StoreRefusalCause?: StoreRefusalCause;
  StoreReport?: StoreReport;
  StoreSource?: StoreSource;
  StoreSourceSpec?: StoreSourceSpec;
  StoreTrash?: StoreTrash;
  StoreTrashCause?: StoreTrashCause;
  StoreUnmanaged?: StoreUnmanaged;
  StoreUpdateDiff?: StoreUpdateDiff;
  StoreVersion?: StoreVersion;
  WorktreeDisk?: WorktreeDisk;
}
/**
 * What became of one chosen build-cache or dependency cell.
 */
export interface CleanupCellResult {
  path: string;
  layer: CacheLayer;
  outcome: CleanupOutcome;
  bytes: number;
  folders: number;
  reason_code: CleanupCellSkip | null;
}
/**
 * Why a checkout cannot be emptied while it is being worked in.
 */
export interface CleanupInUse {
  code: InUseCode;
  name: string | null;
  port: number | null;
}
export interface CleanupProgress {
  done: number;
  total: number;
}
export interface CleanupRow {
  path: string;
  branch: string | null;
  head: string | null;
  is_main: boolean;
  exclusion_code: CleanupResultCode | null;
  exclusion_count: number | null;
  in_use: CleanupInUse | null;
  /**
   * How many live panes of the checkout close with it, which are the
   * panes of finished agents and shells that nothing here is using.
   */
  pane_count: number;
  /**
   * What became of the row, once a confirmation has settled it.
   */
  result: CleanupOutcome | null;
  /**
   * Why a `skipped` or `failed` row was not removed.
   */
  result_code: CleanupResultCode | null;
  /**
   * The allocated bytes of the worktree this run removed.
   */
  bytes: number | null;
}
/**
 * One cell of the table: what a checkout holds in one layer.
 */
export interface DiskCell {
  bytes: number;
  folders: number;
  /**
   * The biggest folder of the cell, relative to the checkout.
   */
  largest_name: string | null;
}
export interface DiskCleanup {
  id: number;
  workspace_id: string;
  repository_root: string;
  phase: DiskCleanupPhase;
  /**
   * The local head of the default branch the review judged merges
   * against; a confirmation refuses when it moved.
   */
  main_head: string | null;
  rows: CleanupRow[];
  message: string | null;
  /**
   * Why "in use" could not be read (no engine connection, a pane or port
   * read failed). While it stands nothing may be chosen.
   */
  usage_error: string | null;
  /**
   * The in-use reads are in, so build caches and dependencies may be chosen
   * while worktree eligibility is still being checked.
   */
  usage_ready: boolean;
  progress: CleanupProgress | null;
  cell_results: CleanupCellResult[];
  /**
   * The project volume's free bytes when the review read them, before the
   * removal started, and after the removed folders were deleted.
   */
  free_bytes: number | null;
  free_before: number | null;
  free_after: number | null;
}
/**
 * A checkout's allocated bytes by layer.
 */
export interface DiskLayers {
  build_cache: DiskCell;
  dependencies: DiskCell;
  /**
   * Ignored folders no rule vouches for. Measured, never removed.
   */
  other: DiskCell;
  /**
   * Everything the ignore rules do not name.
   */
  source_bytes: number;
}
/**
 * Where something was dropped, in map units at an interface scale of one
 * (D-08).
 */
export interface GraphPlaceOfGraphProjectKey {
  scope: GraphScope;
  key: GraphProjectKey;
  x: number;
  y: number;
}
export interface GraphProjectKey {
  device_id: string;
  workspace_id: string;
}
/**
 * Where something was dropped, in map units at an interface scale of one
 * (D-08).
 */
export interface GraphPlaceOfGraphSessionKey {
  scope: GraphScope;
  key: GraphSessionKey;
  x: number;
  y: number;
}
/**
 * A session as the map names it: its machine, its engine pane, and the
 * digest of its native session (or the native id where no digest is known),
 * so a pane that later hosts another session is not taken for this one.
 */
export interface GraphSessionKey {
  device_id: string;
  pane_id: string;
  session: string | null;
}
export interface GraphSession {
  device_id: string;
  pane_id: string;
  session_digest: string;
  /**
   * The explicit choice Hide launched, never a claim about a later native model switch.
   */
  launch_model: string | null;
  /**
   * The effort of that same launch choice, under the same proof.
   */
  launch_effort: string | null;
}
export interface GraphTeamFold {
  session: GraphSessionKey;
  folded: boolean;
}
/**
 * An MCP server as the store keeps it: its name, how it is reached and the
 * names of its keys, never a value.
 */
export interface McpBody {
  server: McpServer;
}
/**
 * One MCP server as Hide keeps it: its name in the agents' files and how it
 * is reached.
 */
export interface McpServer {
  name: string;
  reach: McpReach;
}
/**
 * The server of a paste whose values an add takes.
 */
export interface McpPastedPick {
  preview: string;
  /**
   * Its place in [`McpPreview::servers`].
   */
  index: number;
}
/**
 * One server of a paste the add screen offers (B8, B9).
 */
export interface McpPastedServer {
  server: McpServer;
  /**
   * The variables and headers the paste gave a value; the values stay in
   * the store.
   */
  given?: string[];
  /**
   * An item of that name is already in the store.
   */
  taken?: boolean;
  /**
   * The agents it would reach now (B9).
   */
  agents?: string[];
}
/**
 * What a paste read as (B8): no server for a paste Hide cannot read, whose
 * fields the operator fills.
 */
export interface McpPreview {
  id: string;
  servers: McpPastedServer[];
  at_unix_ms: number;
}
export interface OverviewGraphChoices {
  focus: OverviewGraphFocus & string;
  include_resting: boolean;
  hidden_projects: GraphProjectKey[];
  folded_projects: GraphProjectKey[];
  /**
   * Only the teams the operator folded or opened; one nobody chose for
   * opens folded when every descendant sleeps.
   */
  team_folds: GraphTeamFold[];
  project_places: GraphPlaceOfGraphProjectKey[];
  session_places: GraphPlaceOfGraphSessionKey[];
}
export interface OverviewGraphLetter {
  id: string;
  sender: OverviewGraphParty;
  recipient: OverviewGraphParty;
  kind: string;
  at_unix_ms: number;
}
export interface OverviewGraphParty {
  device_id: string;
  pane_id: string;
  session: string;
}
export interface OverviewGraphMetadata {
  available: boolean;
  limit: number;
  retained_count: number;
  truncated: boolean;
  retention_ms: number;
  letters: OverviewGraphLetter[];
  sessions: GraphSession[];
}
/**
 * A Git project's allocated disk: every worktree and the shared Git
 * directory, counted once, as the catalog sums them (`disk_total_bytes`).
 * `total_bytes` is known only once every part is measured; `measuring`
 * says the Projects tab's sweep is measuring it now and `queued` that it
 * will (PRD overview-device-tasks B53), both drawn over the last size.
 */
export interface ProjectDisk {
  total_bytes: number | null;
  unavailable_reason: string | null;
  measuring: boolean;
  queued?: boolean;
  /**
   * Free space of the project's volume when it was measured; known
   * whether or not every checkout could be measured.
   */
  free_bytes?: number;
  /**
   * The size of that volume.
   */
  volume_total_bytes?: number;
  /**
   * What the checkouts that could be measured add up to. `total_bytes`
   * stays absent while any checkout is unavailable; this is the subtotal
   * the entrance may show beside it.
   */
  confirmed_bytes?: number;
  /**
   * The layers of the checkouts that could be measured, summed; absent
   * only while none was measured.
   */
  layers?: ProjectDiskLayers;
}
/**
 * A project's allocated bytes by layer: the sum over its checkouts, and the
 * shared Git directory on its own.
 */
export interface ProjectDiskLayers {
  build_cache: number;
  dependencies: number;
  source: number;
  other: number;
  shared_git: number;
}
/**
 * What one store request came to (`status.store_answers`), as
 * `status.agent_profile_answer` does for profiles: the request id it
 * carried and the machine, then each of its changes' outcomes in order once
 * the machine's store ran them. `refused` with no outcomes is a request that
 * never reached the store; `refused` retains its cause and log sentence. A request from the screen
 * and one from `hide skill` / `hide mcp` each find their own by id.
 */
export interface StoreAnswer {
  request_id: string;
  device_id: string;
  state: AgentProfileAnswerState;
  outcomes: StoreChangeOutcome[];
  /**
   * A refusal before any per-change outcome, such as a copy export limit.
   */
  refused?: StoreRefusal;
}
/**
 * How one change of a pass ended.
 */
export interface StoreChangeOutcome {
  change: StoreChange;
  refused?: StoreRefusal;
  /**
   * What the change made for its asker to show, found by the request and
   * never by time: an inspect's preview, a paste's MCP preview, an update
   * preview's diff. Another request's reads never stand in for it.
   */
  made?: string;
}
/**
 * An item as one machine's store hands it to another's (B28): what the
 * receiving store keeps of it, and its kind's content.
 */
export interface StoreCarriedItem {
  kind: StoreItemKind;
  name: string;
  /**
   * Where it came from; a folder the receiving machine cannot follow
   * arrives as a copy.
   */
  source: StoreSource;
  on: boolean;
  off_for?: string[];
  latest?: StoreLatest;
  content: StoreCarried;
}
/**
 * The newest version a check found for a git item (D-33), kept until the
 * next check or the update.
 */
export interface StoreLatest {
  commit: string;
  tag?: string;
}
/**
 * One file of a carried skill.
 */
export interface StoreCarriedFile {
  /**
   * Relative to the skill's folder, `/` between names.
   */
  path: string;
  executable?: boolean;
  /**
   * The file's bytes, base64.
   */
  data: string;
}
export interface StoreRefusal {
  cause: StoreRefusalCause;
  /**
   * One sentence for the log and the CLI.
   */
  reason: string;
}
export interface StoreCell {
  /**
   * The [`Column::id`].
   */
  column: string;
  state: StoreCellState;
  /**
   * Why, for a failed, waiting, hand-written or unsupported cell.
   */
  reason?: string;
  /**
   * What kind of failure a failed cell's is.
   */
  failure?: StoreCellFailure;
  /**
   * When the column's copy last changed (B17).
   */
  changed_at_unix_ms?: number;
  /**
   * The key of the place the state speaks of, which a change names:
   * the one holding the operator's own copy of a hand-written cell
   * (what [`StoreChange::Adopt`] takes over), the one that failed or
   * waits, otherwise the first the column governs. `None` for a column
   * with no place on this machine.
   */
  place?: string;
  /**
   * The real path of `place`, the agent's file or folder, for the
   * screen to name.
   */
  path?: string;
  /**
   * A hand-written MCP cell's server as the agent's own file at `place`
   * holds it, key-less: what taking it over brings in (B20).
   */
  server?: McpServer;
}
/**
 * One cell column of a kind's rows (B1). A skill's switch is per skill
 * folder, since every agent that reads a folder sees what is in it: Claude
 * (`~/.claude/skills` and each Claude profile's own), the shared folder and
 * agy's. An MCP's is per agent, since each agent has its own settings file.
 */
export interface StoreColumn {
  /**
   * The skill folder's code (`SkillDir::code`) or the agent's id.
   */
  id: string;
  /**
   * The agents the cell's switch reaches.
   */
  agents: string[];
  /**
   * Agents that read this column's folder as well as their own, so an
   * item on here reaches them too.
   */
  also?: string[];
}
/**
 * One file of a skill, as the confirm screen lists it (B6).
 */
export interface StoreFile {
  /**
   * Relative to the skill's folder, `/` between names on every system.
   */
  path: string;
  size: number;
  /**
   * The system would run it, or it starts with `#!` (▲).
   */
  executable: boolean;
}
/**
 * One copy of an entry Hide did not write.
 */
export interface StoreFoundCopy {
  /**
   * The place's key, which [`StoreChange::Adopt`] names.
   */
  place: string;
  agents: string[];
  /**
   * The profiles whose account holds it, empty for the default account.
   */
  profiles?: string[];
  path: string;
  /**
   * The folder a link there leads to (D-20).
   */
  link?: string;
  /**
   * Empty when the copy could not be read.
   */
  digest: string;
  /**
   * Why this copy cannot be taken over (too large, unreadable); the
   * folder's other entries are listed as ever (B19).
   */
  refused?: string;
  /**
   * An MCP copy's server as this place holds it, key-less: what taking
   * it over brings in (B20). None for a skill or an unreadable copy.
   */
  server?: McpServer;
}
/**
 * One skill a source holds, as the confirm screen shows it (B3, B6).
 */
export interface StoreFoundSkill {
  name: string;
  /**
   * Its folder in the repository or the chosen folder, `/` between
   * names, empty for the root.
   */
  path: string;
  description?: string;
  digest: string;
  /**
   * An item of that name is already in the store.
   */
  taken?: boolean;
}
/**
 * One item's row.
 */
export interface StoreItem {
  id: string;
  kind: StoreItemKind;
  name: string;
  /**
   * The GitHub account a git source belongs to, whose kept picture is
   * in [`StoreReport::avatars`].
   */
  owner?: string;
  source: StoreSource;
  version: StoreVersion;
  update?: StoreVersion;
  on: boolean;
  /**
   * The columns switched off while the item is on ([`StoreItem::off_for`]),
   * so the screen sends a column's own switch, or tries a failed cell
   * again, with what the operator last set there (B16, B26).
   */
  off_for?: string[];
  folder_missing?: boolean;
  /**
   * A skill's description, as its `SKILL.md` gives it, for the unfolded
   * row.
   */
  description?: string;
  /**
   * The skill's files, for Show files.
   */
  files?: StoreFile[];
  /**
   * The MCP server as the edit screen shows it: how it is reached and
   * the names of its keys, never a value (B12, D-34).
   */
  server?: McpServer;
  /**
   * The names of the MCP server's keys that hold no value here, as a copy
   * from another machine leaves them until they are typed (B28).
   */
  empty_keys?: string[];
  /**
   * What the agents' copies are compared with: a skill's files, or an MCP
   * server's spec (never a key value). Another machine compares its own
   * item with it, so a copy offers only what differs.
   */
  digest: string;
  cells: StoreCell[];
}
/**
 * What a source answered (B3-B6).
 */
export interface StorePreview {
  id: string;
  source: StoreSourceSpec;
  /**
   * The repository's address as git reads it, `None` for a folder.
   */
  url?: string;
  commit?: string;
  tag?: string;
  reference?: string;
  skills: StoreFoundSkill[];
  /**
   * The agents an installed skill would reach now (B6).
   */
  agents: string[];
  at_unix_ms: number;
}
/**
 * A machine's store after a pass or a read.
 */
export interface StoreReport {
  /**
   * Each kind's columns, in the order its cells are.
   */
  columns: {
    mcp?: StoreColumn[];
    skill?: StoreColumn[];
  };
  items: StoreItem[];
  unmanaged: StoreUnmanaged[];
  trash: StoreTrash[];
  previews: StorePreview[];
  diffs: StoreUpdateDiff[];
  /**
   * What MCP pastes read as, for the add screen (B8, B9).
   */
  mcp_previews?: McpPreview[];
  checked_at_unix_ms?: number;
  /**
   * The store follows a folder, so a light pass every few seconds keeps
   * the agents up with it (D-33).
   */
  follows?: boolean;
  /**
   * Each change of the pass, in order.
   */
  outcomes?: StoreChangeOutcome[];
  /**
   * The store could not be read or locked, so nothing was judged or
   * changed; the sentence says why.
   */
  refused?: string;
  /**
   * What kind of refusal `refused` is, for the screen to word: the log
   * keeps the sentence.
   */
  refusal?: StorePassRefusal;
  /**
   * The machine's home folder, for the screen to spell the paths under
   * it with `~`.
   */
  home?: string;
  /**
   * The kept pictures of the items' GitHub owners ([`ItemReport::owner`]),
   * as data addresses.
   */
  avatars?: {
    [k: string]: string;
  };
}
/**
 * An entry agents hold that Hide does not manage ('에이전트에만 있음', B19).
 */
export interface StoreUnmanaged {
  kind: StoreItemKind;
  name: string;
  copies: StoreFoundCopy[];
  /**
   * Every copy was read and has the same content; otherwise adoption
   * asks which (B21).
   */
  same: boolean;
}
export interface StoreTrash {
  id: string;
  kind: StoreItemKind;
  name: string;
  at_unix_ms: number;
  cause: StoreTrashCause;
}
/**
 * What an update of a git item would change (B23).
 */
export interface StoreUpdateDiff {
  id: string;
  item: string;
  from: StoreVersion;
  to: StoreVersion;
  commit: string;
  /**
   * The subjects of the commits between the two versions that touched the
   * skill, newest first, at most 20.
   */
  summary: string[];
  at_unix_ms: number;
}
/**
 * How much disk one checkout occupies, and which of its top-level folders is
 * the biggest share of it.
 */
export interface WorktreeDisk {
  measured_at_unix_ms: number | null;
  /**
   * The checkout this measurement describes. A card whose selection has
   * moved on compares this against its own path and shows `measuring`
   * rather than the previous checkout's size.
   */
  path: string | null;
  total_bytes: number | null;
  largest_child_name: string | null;
  largest_child_bytes: number | null;
  unavailable_reason: string | null;
  /**
   * What a checkout holds by layer, for a measured checkout row. Absent
   * for the shared Git directory and for a measurement that failed.
   */
  layers?: DiskLayers;
  /**
   * Free space of the volume the measured path sits on, in bytes.
   */
  volume_free_bytes?: number;
  /**
   * The size of that volume.
   */
  volume_total_bytes?: number;
}

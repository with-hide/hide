/* Generated from contracts/snapshot-types.schema.json. */

/**
 * Whether the request is still running.
 */
export type AgentProfileAnswerState = "pending" | "done" | "refused";
export type ProfileField = ("kind" | "name" | "account" | "program" | "env") | "profile";
/**
 * Why a node refused a profile change.
 */
export type ProfileReason =
  | (
      | "profiles_full"
      | "name_empty"
      | "name_long"
      | "name_control"
      | "program_long"
      | "profile_missing"
      | "profile_removing"
      | "account_empty"
      | "account_relative"
      | "account_name"
      | "env_too_many"
      | "env_name"
      | "env_repeated"
      | "env_value"
    )
  | "kind_unknown"
  | "name_builtin"
  | "name_taken"
  | "profile_builtin"
  | "profile_other_kind"
  | "node_variable"
  | "account_home_missing"
  | "account_unsupported"
  | "account_needs_folder"
  | "account_needs_name"
  | "account_is_default"
  | "account_unprepared"
  | "env_reserved"
  | "other";
/**
 * Where a profile's pieces are.
 */
export type AgentProfileInstall = "default" | "own" | "refused" | "removing" | "remove_failed";
/**
 * What a node found of a profile account's sign-in.
 */
export type AgentProfileLogin = "signed_in" | "signed_out" | "unknown";
/**
 * What one part is on the machine now.
 */
export type KitComponentState = "installed" | "outdated" | "not_installed" | "removed" | "failed" | "absent" | "off";
/**
 * What the operator meets in a part's state, one per thing they can do.
 */
export type PartCause =
  | "taken_out"
  | "older_version"
  | "edited"
  | "helper_gone"
  | "route_changed"
  | "other_build"
  | "not_hides"
  | "no_helper"
  | "unreadable"
  | "other_program"
  | "foreign"
  | "agent_absent"
  | "not_created_yet"
  | "program_missing"
  | "unsupported"
  | "update_agent"
  | "ai_folder"
  | "still_in_place"
  | "not_changed"
  | "codex_untrusted"
  | "record_unsaved"
  | "retirement_pending"
  | "other_install"
  | "other";
/**
 * Whether the machine's profiles could be read.
 */
export type AgentProfilesState = "listed" | "unsupported" | "unreadable";
/**
 * The one state every PR mark draws (docs/status-model.md, Pull request
 * visual states), worst first: a checkout's pull request and an agent row's
 * own pull requests take it from [`PrState::of`] and nothing else decides it.
 */
export type PrState = ("merged" | "closed") | "failed" | "pending" | "mergeable" | "draft";
/**
 * Where bringing an archived member back stands.
 */
export type ArchivedResume = "archived" | "queued" | "starting" | "failed" | "unknown" | "resumed";
/**
 * Where an archived root stands, as its row draws it.
 */
export type ArchivedPhase = "archiving" | "close_failed" | "unknown" | "archived" | "deleting";
/**
 * The reason line a failed item shows: the five GitHub categories, a queue
 * past its bound, an answer Hide could not confirm, a repository the item
 * may no longer go to, Hide's own record that could not be read just now
 * (worth trying again), and a refusal (final).
 */
export type BacklogFailure =
  | (
      | "not_installed"
      | "outdated"
      | "not_logged_in"
      | "no_github_remote"
      | "network_or_rate_limit"
      | "queue_full"
      | "unconfirmed"
      | "refused"
    )
  | "repository_changed"
  | "unavailable";
export type BacklogPhase = "waiting" | "creating" | "created" | "failed";
/**
 * Where one read of a page's stands.
 */
export type ReadPhase = "reading" | "ready" | "failed";
/**
 * Where a request that only changes something stands.
 */
export type WritePhase = "working" | "done" | "failed";
/**
 * Why a diff is short or absent, as a code the page words
 * (docs/LOCALIZATION.md, Translation boundary).
 */
export type DiffNotice =
  | {
      code: "truncated";
      limit_kb: number;
    }
  | {
      code: "no_base";
    }
  | {
      code: "no_branch_changes";
    }
  | {
      code: "no_uncommitted_changes";
    }
  | {
      code: "unreadable";
    }
  | {
      code: "outside";
      root: string;
    };
/**
 * A layer Hide will empty.
 */
export type CacheLayer = "build_cache" | "dependencies";
export type DocumentKind = "text" | "markdown" | "image" | "pdf" | "binary";
/**
 * Where a save stands. An unknown save blocks the next one.
 */
export type EditorSaveState = "saving" | "waiting" | "unknown" | "checking" | "refused" | "not_applied";
/**
 * The four working-tree states this round presents. Git's porcelain codes
 * carry more distinctions than the view uses; [`ChangedFileStatus::from_porcelain`]
 * is the single place they collapse.
 */
export type ChangedFileStatus = "modified" | "added" | "deleted" | "untracked" | "renamed" | "conflict";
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
 * The outcome of the operator's request to turn Codex's shared server off on
 * one machine. A failure carries a code, never the command's own words.
 */
export type CodexDaemonOff =
  | {
      state: "pending";
    }
  | {
      state: "done";
    }
  | {
      state: "failed";
      reason: CodexDaemonOffFailure;
    };
export type CodexDaemonOffFailure = "codex_missing" | "codex_refused" | "timed_out" | "unreachable" | "stop_failed";
/**
 * A published value the core derives from other fields of its row before
 * every snapshot (`Runtime::stamp_row_addresses`). Equality ignores it,
 * because the fields it is derived from are compared already: a freshly
 * projected row, not yet stamped, is the same row as the stamped one it
 * replaces, so no comparison reads a stamp as a change.
 */
export type Derived = string;
/**
 * One of Hide's cards, which opens as a tab on a tray (PRD sidebar-task-lens
 * D-50, lane-desk-pair-view D-13): a card display carries it
 * (`view_layout::Display::card`).
 */
export type DetailItem =
  | {
      kind: "pull_request";
      workspace_id: string;
      number: number;
    }
  | {
      kind: "record";
      session: WorkSession;
    }
  | {
      kind: "session";
      device_id: string;
      terminal_id: string;
      session?: WorkSession;
    }
  | {
      kind: "mission";
      mission: string;
    }
  | {
      kind: "plan";
      session: WorkSession;
    }
  | {
      kind: "worktrees";
      workspace_id: string;
    }
  | {
      kind: "cost";
      workspace_id: string;
    }
  | {
      kind: "remains";
      workspace_id: string;
      checkout_id: string;
    }
  | {
      kind: "branch";
      workspace_id: string;
      row: string;
      path: string | null;
    }
  | {
      kind: "automation_run";
      automation: string;
      run: number;
    };
/**
 * Where a review and its confirmation stand.
 */
export type DiskCleanupPhase = "loading" | "review" | "removing" | "complete" | "failed";
export type DisplayKind = ("file" | "diff") | "browser" | "external" | "card";
export type DocumentAuthority = "outdated" | "card_newer" | "ask";
export type EditorTabKind = "file" | "diff" | "session";
/**
 * Which viewer an external file opens in, decided by the desktop host when
 * it granted the file.
 */
export type ExternalKind = "text" | "image" | "pdf" | "video" | "html";
/**
 * The questions a project's pull request read asks beside the list itself
 * (issue #1189). The list alone decides whether the read succeeds; one of
 * these failing leaves the judgments derived from it unknown.
 */
export type ExtraQuery = "account" | "review_requests" | "merge_queue" | "reviews";
/**
 * The wizard's steps in order; `Done` once the last was finished or skipped.
 */
export type FirstRunStep = ("devices" | "notifications" | "project" | "done") | "agents";
/**
 * The two ways the last step offers (operator decision 2026-12-09, Hide Bot
 * thread 60): working in agents' terminals, or handing work to a bot in a
 * thread. Neither turns the other off.
 */
export type FirstRunWay = "terminal" | "bot";
/**
 * What a flow's result line shows, newest knowledge first (PRD
 * session-record-fact-status D-01, D-02, D-04).
 */
export type FlowResult =
  | (TurnOutcome & {
      kind: "turn";
    })
  | {
      kind: "closing";
      line: string;
      at_unix_ms: number;
    }
  | {
      kind: "moved_on";
      line: string;
      at_unix_ms: number;
    }
  | (PrSettlement & {
      kind: "settled";
    });
/**
 * How the turn stands by the agent's last word (D-08). Only a question, a
 * block, an unfinished turn and a wait on something other than a pull
 * request move a row's verb; the rest come from the engine and GitHub.
 */
export type LabelEnd = "working" | "question" | "blocked" | "done" | "waiting" | "unfinished" | "limited";
export type SettledState = "merged" | "closed";
/**
 * Why a GitHub read failed, as a code the screen words (the reason stays
 * `gh`'s own stderr, which is data).
 */
export type GithubFailureCategory =
  ("not_installed" | "not_logged_in" | "no_github_remote" | "network_or_rate_limit") | "outdated";
/**
 * Where a request that answers with something stands.
 */
export type RequestPhase = "working" | "ready" | "failed";
/**
 * What a search found.
 */
export type SearchKind = "pr" | "issue";
/**
 * One optional operation of the contract, named as the accessor that
 * offers it.
 */
export type HostOperation =
  | "merge"
  | "update_branch"
  | "edit_body"
  | "merge_proof"
  | "base_policy"
  | "commit_checks"
  | "failed_log"
  | "by_number"
  | "handover"
  | "issues"
  | "search"
  | "watch";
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
 * Why the kit does not run on a machine at all, as a code the web words; what went wrong
 * in the operator's terms goes to the `kit.unavailable` diagnostic.
 */
export type KitUnavailable =
  "standalone" | "no_consent" | "consent_outdated" | "unsupported_platform" | "installer_unavailable" | "unreadable";
/**
 * One part of the kit.
 */
export type KitComponentId = "cli" | "claude_code_hook" | "codex_hook" | "coordination_retirement";
/**
 * Why an agent has no switch on this machine.
 */
export type KitAgentAvailability = "available" | "not_installed" | "unsupported_system";
export type KitFeatureId = "skill" | "guidance" | "letters" | "bell" | "memory" | "sleep" | "fork" | "start" | "titles";
/**
 * Why a kit read did not come back with a report. A code, never the call's
 * own words (the words go to the diagnostic log).
 */
export type KitCheckFailure = "read_failed";
export type KitRefusalCause = "unsafe" | "record" | "busy" | "projects" | "other";
/**
 * The environment variable that moves the state folder away from
 * [`default_state_dir`], named so the operator can be told which one to
 * change or unset.
 */
export type KitStateVariable = "HIDE_STATE_DIR" | "XDG_STATE_HOME";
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
 * One agent's cell of an item's row (B1).
 */
export type StoreCellState = "on" | "off" | "waiting" | "hand_written" | "failed" | "unsupported" | "agent_off";
/**
 * Why a cell failed, for the screen to word in one short line; the
 * kit's sentence is the cell's `reason` and the log's.
 */
export type StoreCellFailure = "unreadable" | "unwritable" | "keys" | "pending";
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
 * A value the operator typed or pasted, on its way from the screen or
 * another machine to a store: a key's value, or a paste that may hold one.
 * It prints as `••••`, and a change kept after its pass holds it emptied
 * ([`StoreChange::redacted`]); an empty one is a value not given, so a
 * redacted change applied again changes no key.
 */
export type Sealed = string;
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
 * Why a whole pass did not run (`StoreReport::refused`).
 */
export type StorePassRefusal = "keys_secret_gone" | "unreadable";
/**
 * Whether a session's own file is still where the record saw it.
 */
export type LinkFileState = ("present" | "missing") | "unknown";
export type LinkIssueSource = "closes" | "hide";
/**
 * Which record a panel reads: a pull request by number, or an issue by its
 * task key.
 */
export type LinkTarget =
  | {
      kind: "pr";
      number: number;
    }
  | {
      kind: "issue";
      key: string;
    };
/**
 * Why a session is on a pull request's panel.
 */
export type LinkSessionRole = "created" | "worked" | "reviewed";
export type MissedKind = ("problem" | "follow_up") | "leftover" | "ask";
export type MissedStatus = ("open" | "resolved" | "dismissed") | "issue" | "backlog" | "folded";
/**
 * Why Hide declined to connect a first-run machine, one per thing the
 * operator does next.
 */
export type MachineProfileRefusal = "no_consent" | "invalid_target" | "discovery_pending" | "device_limit";
/**
 * Where the read of the machines Add device lists stands.
 */
export type MachineProfilesState = "idle" | "loading" | "ready" | "failed";
/**
 * One operator action on a Project's Memory (`memory_action`).
 */
export type MemoryAction =
  | ("enable" | "disable" | "delete" | "forget" | "undo" | "card_right" | "doc_right")
  | "promote"
  | "dismiss"
  | "revive"
  | "recheck"
  | "undo_change";
/**
 * What a Project's Memory analysis shows the operator (B23, D-27). A
 * failure the operator cannot act on is logged and never shown.
 */
export type MemoryAnalysisState = ("idle" | "analyzing" | "checking" | "check_budget_exhausted") | "ai_not_ready";
/**
 * One row of a card's change history (B21, B34).
 */
export type MemoryChange = {
  /**
   * What `memory_action` `undo_change` names.
   */
  id: number;
  at_unix_ms: number;
  /**
   * Already taken back.
   */
  undone: boolean;
  /**
   * Why it cannot be taken back; absent when it can, or was.
   */
  undo_blocked: MemoryUndoBlocked | null;
} & MemoryChange1;
/**
 * Why a change cannot be taken back (`memory_undo_blocked`).
 */
export type MemoryUndoBlocked = "later_change" | "merged_card_changed" | "merged_card_gone" | "recheck_finished";
export type MemoryChange1 =
  | {
      kind: "stale";
    }
  | {
      kind: "archive";
    }
  | {
      kind: "revive";
    }
  | {
      kind: "alias";
      aliases: string[];
    }
  | {
      kind: "merge";
      cards: number[];
    }
  | {
      kind: "recheck";
      by_agent: boolean;
      letters: number | null;
      unreadable: number | null;
    };
/**
 * What a card is; the same words the extraction and `hide memory show`
 * use.
 */
export type MemoryCardKind = "rule" | "decision" | "lesson" | "fact" | "preference";
export type MemoryPromotionState =
  ("running" | "pr_open") | "merged" | "failed" | "unconfirmed" | "building" | "unbuilt" | "ready";
/**
 * One thing the Memory tab asks the operator (B28-B32).
 */
export type MemoryQuestion =
  | {
      kind: "docs_disagree";
      number: number;
      title: string;
      document: MemoryDocument;
    }
  | {
      kind: "promote";
      number: number;
      title: string;
      /**
       * Distinct sessions that carried the operator's own words.
       */
      human_session_count: number;
      pulled_session_count: number;
    }
  | {
      kind: "failed";
      number: number;
      title: string;
      start_failure: MemoryStartFailure | null;
    }
  | {
      kind: "unbuilt";
      number: number;
      title: string;
      reason: string | null;
    };
export type MemoryStartFailureCode =
  "card_not_processed" | "shell_starting" | "agent_not_started" | "agent_hook_not_ready" | "other";
/**
 * Why a Project's Memory cannot be read.
 */
export type MemoryUnavailableSnapshot =
  | {
      reason: "unregistered";
    }
  | {
      reason: "unreadable";
    };
/**
 * A pull request's place in its base branch's merge queue, as far as GitHub
 * has said.
 */
export type MergeQueuePlace =
  | {
      state: "unknown";
    }
  | {
      state: "not_queued";
    }
  | {
      state: "at";
      position: number;
    }
  | {
      state: "unsupported";
    };
/**
 * How a pull request stands against its base, GitHub's `mergeStateStatus`
 * (PRD work-tab-pr-lens D-20). A value this build does not know reads as
 * `Unknown`, which keeps the pull request where it was.
 */
export type MergeState = ("unknown" | "clean" | "has_hooks" | "dirty" | "behind" | "blocked" | "draft") | "unstable";
/**
 * Which sessions the map lights.
 */
export type OverviewGraphFocus = "all" | "turn" | "working" | "results";
/**
 * Where ⌘F's search went for an agent with its own find.
 */
export type PaneFindRoute = "agent" | "bar";
/**
 * Where a handed step's current attempt stands, as its child's letters and
 * its end say (D-07, D-22): working, its success report came, it sent a
 * `block`, or its pane closed for good without a report.
 */
export type PlanDelegationState = "working" | "reported" | "blocked" | "closed";
/**
 * What a finished step left, as its done recorded it after the check (PRD
 * hide-plan-delegate D-13, D-19): a pull request by repository and number,
 * or a file by its path below the session's checkout.
 */
export type PlanEvidence =
  | {
      kind: "pr";
      repo: string;
      number: number;
    }
  | {
      kind: "file";
      path: string;
    };
/**
 * What a step leaves behind, drawn as the tail of its card (D-02).
 */
export type PlanOutput = "pr" | "file" | "none";
/**
 * Whether the operator's review is still awaited (D-04): a plan put up
 * with `--ask` is proposed until the agent records the operator's answer
 * with `hide task approve`.
 */
export type PlanReview = "approved" | "proposed";
/**
 * Where one step stands (D-03). A dropped step counts as finished for the
 * steps below it (D-26) and is left out of the count (D-25).
 */
export type PlanStepStatus = "planned" | "working" | "done" | "dropped";
/**
 * How a change request is merged. A repository with a merge queue takes
 * none: the host adds the change request to the queue.
 */
export type PrMergeMethod = "merge" | "squash" | "rebase";
/**
 * A part of a pull request's card that is read on its own.
 */
export type PrCardPart = "body" | "files" | "threads";
export type PrWriteAction = "merge" | "update_branch";
/**
 * Why a write from a card failed, which the card words with what to do.
 */
export type PrWriteFailure =
  | ("head_moved" | "denied" | "conflict" | "not_mergeable" | "failed")
  | "unreachable"
  | "unsupported"
  | "auto_merge"
  | "budget_spent";
/**
 * A step of `pr_link_issue`.
 */
export type PrLinkStep = "create" | "link" | "body";
/**
 * Where one reviewer of an open pull request stands (PRD pr-review-status
 * B2, B6): their latest submitted review, or `Requested` while a review is
 * still asked of them, which wins over an earlier review (D-13).
 */
export type PrReviewerState = ("changes_requested" | "approved" | "requested") | "commented" | "dismissed";
/**
 * One add's receipt: the folder it named on its machine and where it stands.
 */
export type ProjectAddReceipt = {
  request_id: string;
  device_id: string;
  path: string;
} & ProjectAddReceipt1;
export type ProjectAddReceipt1 =
  | {
      state: "pending";
    }
  | {
      state: "added";
    }
  | {
      state: "refused";
      kind: string;
      message: string;
    };
/**
 * CI rollup. Unknown and absent checks must never look like a pass.
 */
export type PullRequestChecks = "unknown" | "none" | "pending" | "failed" | "passing";
/**
 * What a branch's pull request is, reduced to the five values the row badge
 * and the card show. The mapping from `gh`'s `state`/`reviewDecision`/
 * `isDraft` triple lives in [`crate::github`]; nothing downstream re-derives
 * it, so the badge cannot drift between the row and the card.
 */
export type PullRequestBadge = ("merged" | "closed") | "review" | "open";
export type ReviewDecision = "review_required" | "changes_requested" | "approved";
export type ReviewRequestKind = "user" | "team";
/**
 * Whether a review was asked of the signed-in account.
 */
export type ReviewAsk = "unknown" | "none" | "direct" | "team";
/**
 * A screen whose one-line introduction shows on the first visit only
 * (`ui_state.screen_intros_seen`, PRD first-run-onboarding B43).
 */
export type ScreenIntro = "factory";
export type WorkAuthor = "operator" | "parent";
export type SessionSearchStatus = "current" | "working" | "done" | "needs_you" | "archived" | "retained";
/**
 * What of a session a search matched.
 */
export type SessionSearchKind = "request" | "title" | "flow";
/**
 * `row` puts the first child left of the second, `column` above it.
 */
export type SplitAxis = "row" | "column";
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
 * How the 태스크 list groups (PRD sidebar-task-lens D-11): by state across
 * every project, or one group per project.
 */
export type TaskView = "status" | "project";
/**
 * `waiting` while its Workspace's root cannot be read yet (a device helper
 * or catalog not ready, or this machine's root not opened), `opening` while
 * its file is read, `open` with its document, `unavailable` when the read
 * failed (Close and Retry).
 */
export type ViewDisplayState = "open" | "opening" | "waiting" | "unavailable";
/**
 * Where on its target a comment points.
 */
export type ViewCommentAnchor =
  | {
      kind: "lines";
      start: number;
      end: number;
      lines: string[];
      /**
       * A diff's side: `old` for a removed line, else the new file.
       */
      side?: string;
    }
  | {
      kind: "element";
      selector: string;
      text: string;
      rect: ViewRect;
      source?: string;
    }
  | {
      kind: "area";
      rect: ViewRect;
    }
  | {
      kind: "region";
      page?: number;
      rect: ViewRect;
    };
export type ViewFeedbackSendState = "sending" | "sent" | "waiting" | "reopening" | "failed";
/**
 * Why a Send did not go, each a sentence the screen says (B27, B20).
 */
export type ViewFeedbackSendReason =
  "attachments_full" | "letter_unsaved" | "letters_full" | "shot_copy" | "reopen_failed" | "closed";
export type ViewNode =
  | {
      area: ViewAreaSnapshot;
    }
  | {
      split: ViewSplitSnapshot;
    };

export interface SnapshotTypes {
  AgentProfileAnswer?: AgentProfileAnswer;
  AgentProfileAnswerState?: AgentProfileAnswerState;
  AgentProfileInstall?: AgentProfileInstall;
  AgentProfileLogin?: AgentProfileLogin;
  AgentProfileWire?: AgentProfileWire;
  AgentProfilesState?: AgentProfilesState;
  AgentUpdate?: AgentUpdate;
  ArchiveDetailSnapshot?: ArchiveDetailSnapshot;
  ArchiveEventSnapshot?: ArchiveEventSnapshot;
  ArchivedMember?: ArchivedMember;
  ArchivedPhase?: ArchivedPhase;
  ArchivedPullSnapshot?: ArchivedPullSnapshot;
  ArchivedResume?: ArchivedResume;
  ArchivedSession?: ArchivedSession;
  BacklogFailure?: BacklogFailure;
  BacklogItem?: BacklogItem;
  BacklogMissedKey?: BacklogMissedKey;
  BacklogOrigin?: BacklogOrigin;
  BacklogPhase?: BacklogPhase;
  BacklogUndo?: BacklogUndo;
  BranchDiff?: BranchDiff;
  CacheLayer?: CacheLayer;
  ChangeRequestRef?: ChangeRequestRef;
  ChangedDocumentWire?: ChangedDocumentWire;
  ChangedFileDiffSnapshot?: ChangedFileDiffSnapshot;
  ChangedFileSnapshot?: ChangedFileSnapshot;
  ChangedFileStatus?: ChangedFileStatus;
  ChangesSnapshot?: ChangesSnapshot;
  CleanupCellResult?: CleanupCellResult;
  CleanupCellSkip?: CleanupCellSkip;
  CleanupInUse?: CleanupInUse;
  CleanupOutcome?: CleanupOutcome;
  CleanupProgress?: CleanupProgress;
  CleanupResultCode?: CleanupResultCode;
  CleanupRow?: CleanupRow;
  CodedFailure?: CodedFailure;
  CodexDaemonOff?: CodexDaemonOff;
  CodexDaemonOffFailure?: CodexDaemonOffFailure;
  Derived?: Derived;
  DetailItem?: DetailItem;
  DiffNotice?: DiffNotice;
  DiffSnapshot?: DiffSnapshot;
  DiskCell?: DiskCell;
  DiskCleanup?: DiskCleanup;
  DiskCleanupPhase?: DiskCleanupPhase;
  DiskLayers?: DiskLayers;
  DisplayKind?: DisplayKind;
  DocumentAuthority?: DocumentAuthority;
  DocumentKind?: DocumentKind;
  DocumentsSection?: DocumentsSection;
  EditorConflictSnapshot?: EditorConflictSnapshot;
  EditorDocumentSnapshot?: EditorDocumentSnapshot;
  EditorOpeningSnapshot?: EditorOpeningSnapshot;
  EditorSaveSnapshot?: EditorSaveSnapshot;
  EditorSaveState?: EditorSaveState;
  EditorSnapshot?: EditorSnapshot;
  EditorTabKind?: EditorTabKind;
  EditorTabSnapshot?: EditorTabSnapshot;
  ExplorerOperation?: ExplorerOperation;
  ExternalFile?: ExternalFile;
  ExternalKind?: ExternalKind;
  ExtraQuery?: ExtraQuery;
  FirstRun?: FirstRun;
  FirstRunChoices?: FirstRunChoices;
  FirstRunProjectForm?: FirstRunProjectForm;
  FirstRunStep?: FirstRunStep;
  FirstRunWay?: FirstRunWay;
  FlowResult?: FlowResult;
  GithubFailureCategory?: GithubFailureCategory;
  GithubSearch?: GithubSearch;
  GithubSearchResult?: GithubSearchResult;
  GithubStatus?: GithubStatus;
  GraphPlaceOfGraphProjectKey?: GraphPlaceOfGraphProjectKey;
  GraphPlaceOfGraphSessionKey?: GraphPlaceOfGraphSessionKey;
  GraphProjectKey?: GraphProjectKey;
  GraphScope?: GraphScope;
  GraphSession?: GraphSession;
  GraphSessionKey?: GraphSessionKey;
  GraphTeamFold?: GraphTeamFold;
  HostAccess?: HostAccess;
  HostDeclaration?: HostDeclaration;
  HostOperation?: HostOperation;
  InUse?: InUse;
  InUseCode?: InUseCode;
  Issue?: Issue;
  IssueComment?: IssueComment;
  IssueDetail?: IssueDetail;
  IssueLabel?: IssueLabel;
  IssueLink?: IssueLink;
  IssueReference?: IssueReference;
  IssueSettings?: IssueSettings;
  IssueUpdateSnapshot?: IssueUpdateSnapshot;
  IssueWork?: IssueWork;
  Kit?: Kit;
  KitAgent?: KitAgent;
  KitAgentAvailability?: KitAgentAvailability;
  KitCheckFailure?: KitCheckFailure;
  KitComponent?: KitComponent;
  KitComponentId?: KitComponentId;
  KitComponentState?: KitComponentState;
  KitFeatureId?: KitFeatureId;
  KitFeatureSnapshot?: KitFeatureSnapshot;
  KitPiece?: KitPiece;
  KitProblem?: KitProblem;
  KitRefusal?: KitRefusal;
  KitRefusalCause?: KitRefusalCause;
  KitStateVariable?: KitStateVariable;
  KitUnavailable?: KitUnavailable;
  KitWhy?: KitWhy;
  LabelEnd?: LabelEnd;
  LinkFileState?: LinkFileState;
  LinkIssueSource?: LinkIssueSource;
  LinkPanel?: LinkPanel;
  LinkSessionRole?: LinkSessionRole;
  LinkSummaries?: LinkSummaries;
  LinkTarget?: LinkTarget;
  LinkedIssue?: LinkedIssue;
  LinkedParent?: LinkedParent;
  LinkedPr?: LinkedPr;
  LinkedSession?: LinkedSession;
  LookAt?: LookAt;
  MachineAgentProfiles?: MachineAgentProfiles;
  MachineProfile?: MachineProfile;
  MachineProfileRefusal?: MachineProfileRefusal;
  MachineProfiles?: MachineProfiles;
  MachineProfilesState?: MachineProfilesState;
  McpBody?: McpBody;
  McpPastedPick?: McpPastedPick;
  McpPastedServer?: McpPastedServer;
  McpPreview?: McpPreview;
  McpReach?: McpReach;
  McpRemote?: McpRemote;
  McpServer?: McpServer;
  MemoryAction?: MemoryAction;
  MemoryAnalysisState?: MemoryAnalysisState;
  MemoryArchivedSnapshot?: MemoryArchivedSnapshot;
  MemoryCard?: MemoryCard;
  MemoryCardKind?: MemoryCardKind;
  MemoryChange?: MemoryChange;
  MemoryDocument?: MemoryDocument;
  MemoryDocumentComparison?: MemoryDocumentComparison;
  MemoryPreviousSnapshot?: MemoryPreviousSnapshot;
  MemoryPromotionAgentSnapshot?: MemoryPromotionAgentSnapshot;
  MemoryPromotionSnapshot?: MemoryPromotionSnapshot;
  MemoryPromotionState?: MemoryPromotionState;
  MemoryQuestion?: MemoryQuestion;
  MemoryRow?: MemoryRow;
  MemorySearchSnapshot?: MemorySearchSnapshot;
  MemorySection?: MemorySection;
  MemorySourceSnapshot?: MemorySourceSnapshot;
  MemoryStartFailure?: MemoryStartFailure;
  MemoryStartFailureCode?: MemoryStartFailureCode;
  MemoryUnavailableSnapshot?: MemoryUnavailableSnapshot;
  MemoryUndoBlocked?: MemoryUndoBlocked;
  MergeQueuePlace?: MergeQueuePlace;
  MergeState?: MergeState;
  MissedKind?: MissedKind;
  MissedSource?: MissedSource;
  MissedStatus?: MissedStatus;
  MissedWork?: MissedWork;
  OpenedView?: OpenedView;
  OutputCreator?: OutputCreator;
  OverviewGraphChoices?: OverviewGraphChoices;
  OverviewGraphFocus?: OverviewGraphFocus;
  OverviewGraphLetter?: OverviewGraphLetter;
  OverviewGraphMetadata?: OverviewGraphMetadata;
  OverviewGraphParty?: OverviewGraphParty;
  PaneFind?: PaneFind;
  PaneFindOpened?: PaneFindOpened;
  PaneFindRoute?: PaneFindRoute;
  PartCause?: PartCause;
  PlanDelegation?: PlanDelegation;
  PlanDelegationState?: PlanDelegationState;
  PlanEvidence?: PlanEvidence;
  PlanOutput?: PlanOutput;
  PlanProgress?: PlanProgress;
  PlanReview?: PlanReview;
  PlanStep?: PlanStep;
  PlanStepStatus?: PlanStepStatus;
  PlanView?: PlanView;
  PlansSnapshot?: PlansSnapshot;
  PrCard?: PrCard;
  PrCardFile?: PrCardFile;
  PrCardMerge?: PrCardMerge;
  PrCardPart?: PrCardPart;
  PrCardThread?: PrCardThread;
  PrChangeRequest?: PrChangeRequest;
  PrCheckCounts?: PrCheckCounts;
  PrFailedCheck?: PrFailedCheck;
  PrFeedback?: PrFeedback;
  PrGroup?: PrGroup;
  PrLink?: PrLink;
  PrLinkStep?: PrLinkStep;
  PrMergeMethod?: PrMergeMethod;
  PrReviewer?: PrReviewer;
  PrReviewerState?: PrReviewerState;
  PrSettlement?: PrSettlement;
  PrState?: PrState;
  PrWork?: PrWork;
  PrWrite?: PrWrite;
  PrWriteAction?: PrWriteAction;
  PrWriteFailure?: PrWriteFailure;
  ProfileField?: ProfileField;
  ProfileReason?: ProfileReason;
  ProjectAddReceipt?: ProjectAddReceipt;
  ProjectDisk?: ProjectDisk;
  ProjectDiskLayers?: ProjectDiskLayers;
  ProjectIssues?: ProjectIssues;
  ProjectLinkSummary?: ProjectLinkSummary;
  ProjectMemory?: ProjectMemory;
  ProjectTasks?: ProjectTasks;
  PullRequest?: PullRequest;
  PullRequestBadge?: PullRequestBadge;
  PullRequestChecks?: PullRequestChecks;
  PullRequestWork?: PullRequestWork;
  ReadPhase?: ReadPhase;
  RecordStatus?: RecordStatus;
  RecordView?: RecordView;
  RemainsSnapshot?: RemainsSnapshot;
  RepoPr?: RepoPr;
  RepositoryClone?: RepositoryClone;
  RepositoryOnScreen?: RepositoryOnScreen;
  RepositoryRef?: RepositoryRef;
  RequestPhase?: RequestPhase;
  ReviewAsk?: ReviewAsk;
  ReviewDecision?: ReviewDecision;
  ReviewRequest?: ReviewRequest;
  ReviewRequestKind?: ReviewRequestKind;
  ScreenIntro?: ScreenIntro;
  Sealed?: Sealed;
  SearchKind?: SearchKind;
  SessionPrChip?: SessionPrChip;
  SessionPull?: SessionPull;
  SessionPulls?: SessionPulls;
  SessionRecord?: SessionRecord;
  SessionRecordSection?: SessionRecordSection;
  SessionSearchCursor?: SessionSearchCursor;
  SessionSearchHit?: SessionSearchHit;
  SessionSearchKind?: SessionSearchKind;
  SessionSearchMatch?: SessionSearchMatch;
  SessionSearchOptions?: SessionSearchOptions;
  SessionSearchStatus?: SessionSearchStatus;
  SessionWorkSearch?: SessionWorkSearch;
  SessionWorkSummary?: SessionWorkSummary;
  SettledState?: SettledState;
  SplitAxis?: SplitAxis;
  StoreAdoptConfirmation?: StoreAdoptConfirmation;
  StoreAnswer?: StoreAnswer;
  StoreAsk?: StoreAsk;
  StoreCarried?: StoreCarried;
  StoreCarriedFile?: StoreCarriedFile;
  StoreCarriedItem?: StoreCarriedItem;
  StoreCell?: StoreCell;
  StoreCellFailure?: StoreCellFailure;
  StoreCellRef?: StoreCellRef;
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
  SubIssueSnapshot?: SubIssueSnapshot;
  SubIssuesSnapshot?: SubIssuesSnapshot;
  Task?: Task;
  TaskOperation?: TaskOperation;
  TaskRef?: TaskRef;
  TaskSource?: TaskSource;
  TaskSubIssue?: TaskSubIssue;
  TaskSubIssues?: TaskSubIssues;
  TaskView?: TaskView;
  ThreadSource?: ThreadSource;
  TurnOutcome?: TurnOutcome;
  ViewAreaSnapshot?: ViewAreaSnapshot;
  ViewComment?: ViewComment;
  ViewCommentAnchor?: ViewCommentAnchor;
  ViewDisplaySnapshot?: ViewDisplaySnapshot;
  ViewDisplayState?: ViewDisplayState;
  ViewFeedback?: ViewFeedback;
  ViewFeedbackGroup?: ViewFeedbackGroup;
  ViewFeedbackSend?: ViewFeedbackSend;
  ViewFeedbackSendReason?: ViewFeedbackSendReason;
  ViewFeedbackSendState?: ViewFeedbackSendState;
  ViewLayoutSnapshot?: ViewLayoutSnapshot;
  ViewLimitsSnapshot?: ViewLimitsSnapshot;
  ViewNode?: ViewNode;
  ViewOpener?: ViewOpener;
  ViewOrigin?: ViewOrigin;
  ViewRect?: ViewRect;
  ViewSplitSnapshot?: ViewSplitSnapshot;
  WorkAuthor?: WorkAuthor;
  WorkFlow?: WorkFlow;
  WorkOutput?: WorkOutput;
  WorkRequest?: WorkRequest;
  WorkSession?: WorkSession;
  WorktreeDisk?: WorktreeDisk;
  WorktreeNameSnapshot?: WorktreeNameSnapshot;
  WritePhase?: WritePhase;
}
/**
 * What the screen's last profile request came to
 * (`status.agent_profile_answer`): the request id it carried and the
 * machine, then its outcome.
 */
export interface AgentProfileAnswer {
  request_id: string;
  device_id: string;
  state: AgentProfileAnswerState;
  /**
   * The refusal's code, one of this module's or a machine's.
   */
  code?: string;
  /**
   * The field a node's refusal is about.
   */
  field?: ProfileField;
  env_key?: string;
  /**
   * The node's words for a field it refused, for a node that sends no
   * `reason`; the screen words every other code itself.
   */
  text?: string;
  /**
   * Why the node refused, which the screen words in its language.
   */
  reason?: ProfileReason;
  limit?: number;
  in_use?: InUse[];
  /**
   * The names of the projects that start with the profile.
   */
  projects?: string[];
  /**
   * How many of Settings › Mission's candidates name the profile, which
   * a delete leaves naming a profile that is gone (PRD
   * agent-profiles-phase2 B22, D-16); only a profile of the core's own
   * machine, whose profiles the candidates name.
   */
  candidates?: number;
  /**
   * Hide AI's Runs on or fallback list names the profile, which a delete
   * leaves as a missing profile Hide AI passes over (PRD
   * agent-profiles-phase2 B21, B22).
   */
  hide_ai?: boolean;
  /**
   * The profile's variables with their values, for a `values` request.
   */
  values?: [string, string][];
  /**
   * The profile an `add` made.
   */
  added?: string;
}
/**
 * One agent that runs with a profile, as a refused removal lists it (B27).
 */
export interface InUse {
  pane_id: string;
  title: string;
  place: string;
  asleep: boolean;
  /**
   * An agent starting with the profile, before it has a pane to show
   * (`launch::holds`): `pane_id` and `place` are empty.
   */
  starting?: boolean;
}
export interface AgentProfileWire {
  id: string;
  /**
   * The agent's id.
   */
  kind: string;
  name: string;
  /**
   * The folder or omp name it runs in; `None` for the agent's default
   * account.
   */
  account: string | null;
  program: string | null;
  /**
   * The names of the variables it adds; their values stay on the node.
   */
  env_keys: string[];
  version: number;
  /**
   * Where its pieces are; `None` until the kit judged this version.
   */
  install: AgentProfileInstall | null;
  /**
   * The account's own folder, for a profile whose account is its own.
   */
  folder: string | null;
  hook: KitPiece | null;
  skill: KitPiece | null;
  /**
   * Whether its account is signed in, as its node found it (B10); `None`
   * where nothing is shown: a program of its own, the agent's default
   * account, no way to look.
   */
  login: AgentProfileLogin | null;
  /**
   * The last start of it ran in another of the machine's accounts, as its
   * hook reported (D-35, B25): its program sets a folder of its own.
   */
  wrapper_folder?: boolean;
  /**
   * A new start may take it now: it is not being removed (D-30). The one
   * judgment every start, the account a hook reported and the screen's
   * preselection read (`ProfilesSnapshot::startable`); laid by the list
   * and the kit's judgment of it ([`ProfilesSnapshot::judged`]).
   */
  startable: boolean;
}
export interface KitPiece {
  state: KitComponentState;
  /**
   * As [`KitComponentSnapshot::why`].
   */
  why: KitWhy | null;
  location: string | null;
  /**
   * Whether Reinstall repairs this piece ([`reinstall_repairs`]).
   */
  repairs: boolean;
}
/**
 * The cause and its value, as a report carries them.
 */
export interface KitWhy {
  cause: PartCause;
  value?: string;
}
/**
 * The update an agent's found copy needs before Hide puts its pieces in.
 */
export interface AgentUpdate {
  /**
   * The version the program answered.
   */
  installed: string;
  /**
   * The agent's minimum (`AgentAdapter::minimum`).
   */
  minimum: string;
  /**
   * The program that was asked, the copy the operator's shell runs.
   */
  path: string;
  /**
   * The vendor's command for how that copy was installed; absent when
   * Hide cannot tell, and never guessed.
   */
  command?: string;
}
export interface ArchiveDetailSnapshot {
  id: string;
  kind: string;
  title: string;
  provider: string | null;
  unavailable_reason: string | null;
  events: ArchiveEventSnapshot[];
}
export interface ArchiveEventSnapshot {
  source_offset: number | null;
  role: string;
  kind: string;
  at_unix_ms: number;
  text: string;
  /**
   * The cards a prompt hook gave the agent in full at this prompt, by
   * number (PRD project-memory-v2 B13).
   */
  memory_received: number[];
  /**
   * The cards Memory learned from this event and still keeps, by number.
   */
  memory_learned: number[];
}
export interface ArchivedMember {
  session: WorkSession;
  agent_kind: string;
  title: string;
  depth: number;
  parent_session_id: string | null;
  last_line: string | null;
  pulls: ArchivedPullSnapshot[];
  resume: ArchivedResume;
  reason: string | null;
}
export interface WorkSession {
  device_id: string;
  agent: string;
  session_id: string;
}
export interface ArchivedPullSnapshot {
  url: string;
  /**
   * `url` as its host's unit names it, which the screen compares and
   * opens it by.
   */
  reference: ChangeRequestRef | null;
  number: number;
  title: string;
  state: PrState;
}
/**
 * A change request as its host names it, made by the host's unit when it
 * read the change request: common code and the screen compare and open it
 * by these, and never read its address again to find them.
 */
export interface ChangeRequestRef {
  repository: RepositoryRef;
  number: number;
  /**
   * The name every reference to this change request shares, folded the
   * way its host folds names ([`CodeHost::repository_key`]): two
   * references name the same change request exactly when their keys are
   * equal.
   *
   * This and the fields below are what the unit makes from the repository
   * and number; one saved before the unit made one of them reads it empty,
   * and restore has the unit make them again.
   */
  key: string;
  /**
   * How the host writes its number (`#12`).
   */
  label: string;
  /**
   * Its own page.
   */
  url: string;
  /**
   * Its checks page.
   */
  checks_url: string;
  /**
   * Its changed files page.
   */
  files_url: string;
}
/**
 * A repository on a code host, as Hide names it in memory: the key of the
 * host that serves it, the server it is on (its host name, lowercase, with a
 * port when the address names one), and its path on that server (`owner/name`
 * on GitHub). Only its host's unit makes one, so the three always agree.
 */
export interface RepositoryRef {
  host: string;
  authority: string;
  path: string;
}
/**
 * One archived root as the 태스크 list and the record draw it.
 */
export interface ArchivedSession {
  id: string;
  device_id: string;
  project_root: string;
  project_label: string;
  checkout_path: string;
  phase: ArchivedPhase;
  /**
   * Whether this row stands in `보관됨`; otherwise the root is live and
   * the archived members show in its record (B24).
   */
  listed: boolean;
  archived_at_unix_ms: number;
  reason: string | null;
  /**
   * The root carries the operator's ★ (PRD revisit-group B15).
   */
  starred: boolean;
  members: ArchivedMember[];
}
/**
 * One backlog item made from the backlog's input, the quick add or a
 * missed line, named by the shell's intent key.
 */
export interface BacklogItem {
  intent: string;
  workspace_id: string;
  title: string;
  phase: BacklogPhase;
  /**
   * The item's task key once it exists.
   */
  task_key: string | null;
  /**
   * Why it was not made, on `failed`.
   */
  failure: BacklogFailure | null;
  /**
   * Whether `backlog_retry` can make it again: a failed item whose job
   * is kept and whose failure a retry does not repeat.
   */
  retry: boolean;
  /**
   * The missed line it is made from.
   */
  missed?: MissedSource;
  at_unix_ms: number;
}
export interface MissedSource {
  session: WorkSession;
  id: string;
}
/**
 * A Local backlog flag belongs to a device; a GitHub flag is shared by repository/number.
 */
export interface BacklogMissedKey {
  task_key: string;
  device_id: string | null;
}
export interface BacklogOrigin {
  workspace_id: string;
  device_id: string;
  task_key: string;
  phase: ReadPhase;
  /**
   * Absent once read when no missed line made the item.
   */
  session: WorkSession | null;
  session_title: string | null;
  /**
   * The missed line's own words and the goal flow its turn belonged to.
   */
  missed_text: string | null;
  flow_name: string | null;
  /**
   * The turn's request and answer, for the Start prompt only; read on
   * this device and never sent to GitHub (D-21).
   */
  request: string | null;
  answer: string | null;
  /**
   * The Hide Bot thread the missed line came from, with its item, which
   * the item's source chip names in place of a session (PRD
   * bot-thread-analysis B11); absent for a session's line.
   */
  thread?: ThreadSource;
}
/**
 * The Hide Bot thread a record line came from (PRD bot-thread-analysis
 * D-09, D-10, D-14): what its chip draws (the bot's face, `지킬 #75`) and
 * where a press goes. `contracts/hided-ws.schema.json`, `threadSource`.
 */
export interface ThreadSource {
  /**
   * The bot's id, whose face the chip draws.
   */
  bot: string;
  /**
   * The bot's name as the thread's record last read it, so a bot renamed
   * or deleted since still names its threads.
   */
  bot_name: string;
  number: number;
  /**
   * The thread item the line names: the message the turn answered, whose
   * reply follows it. Absent on a work summary, whose missed lines name
   * theirs as `turn_offset`.
   */
  item?: number;
  /**
   * The thread was deleted or let go: the chip is dimmed and opens
   * nothing (D-14, B17).
   */
  gone?: boolean;
}
export interface BacklogUndo {
  workspace_id: string;
  device_id: string;
  task_key: string;
  phase: WritePhase;
  failure: BacklogFailure | null;
}
/**
 * One file's committed diff on a Hide AI branch against its base, read on
 * the machine that holds the Project and never from the checkout in front.
 */
export interface BranchDiff {
  workspace_id: string;
  /**
   * The 제안 row (`s12`, `m72`) whose branch it is.
   */
  row: string;
  path: string;
  /**
   * The text has not answered yet.
   */
  reading: boolean;
  /**
   * The read failed; the reason is in the log.
   */
  failed: boolean;
  text: string | null;
  /**
   * Why the text is short or absent, as the diff documents word it.
   */
  notice: DiffNotice | null;
}
export interface ChangedDocumentWire {
  tab_id: string;
  document: EditorDocumentSnapshot;
}
export interface EditorDocumentSnapshot {
  path: string;
  language: string | null;
  document_kind: DocumentKind;
  contents_utf8: string | null;
  /**
   * The content revision (`sha256:<hex>`) the draft is based on: read at
   * open, moved by each save, and what the next save is checked against.
   * Present exactly for an editable document.
   */
  revision: string | null;
  dirty: boolean;
  /**
   * Why an otherwise editable document takes no edits: its size or its
   * permissions. The kind, not this field, says a PDF or image is read-only.
   */
  readonly_reason: string | null;
  conflict: EditorConflictSnapshot | null;
  /**
   * A save that has not come to a known result yet.
   */
  save: EditorSaveSnapshot | null;
}
export interface EditorConflictSnapshot {
  /**
   * The revision the draft was based on.
   */
  opened_revision: string;
  /**
   * What the file holds now; absent when it was removed or could not be
   * read.
   */
  disk_revision: string | null;
}
/**
 * A save in progress, or one whose answer was lost (PRD S5.5 B14).
 */
export interface EditorSaveSnapshot {
  state: EditorSaveState;
  message: string | null;
}
export interface ChangedFileDiffSnapshot {
  path: string;
  text: string;
  /**
   * Set when the diff was cut short, naming the limit that cut it, or
   * could not be taken; the page words it. A silently truncated diff
   * would read as a complete one.
   */
  notice: DiffNotice | null;
}
export interface ChangedFileSnapshot {
  /**
   * Absolute, so activating a row needs no second join against the root.
   */
  path: string;
  /**
   * Relative to the checkout root, which is what the row shows.
   */
  relative_path: string;
  /**
   * The source side of a rename, relative to the checkout root. Absent for
   * every other status. The destination remains `relative_path`, so
   * opening a row always addresses the file that exists now.
   */
  previous_relative_path: string | null;
  status: ChangedFileStatus;
  /**
   * Lines added and removed in this file. Absent for a file git cannot
   * count - an untracked file has no index side and a binary file has no
   * lines - so the row shows no numbers rather than a misleading zero.
   */
  added_lines: number | null;
  removed_lines: number | null;
}
/**
 * One checkout's Git working-tree state, plus the diff of the file the user
 * selected in the changes view. Produced by [`crate::changes`] outside the
 * runtime mutex and ingested whole.
 */
export interface ChangesSnapshot {
  /**
   * The checkout these entries describe. A view that renders entries under
   * a different root than it asked about would be lying about whose
   * changes it is showing, so the root travels with them.
   */
  root_path: string | null;
  /**
   * The working tree's own changes: what `git status` reports.
   */
  entries: ChangedFileSnapshot[];
  /**
   * What commits on this branch changed since [`Self::base_branch`].
   * Separate from `entries` because they answer different questions - what
   * is not saved yet, and what this branch is - and the view shows them as
   * two groups for that reason.
   */
  committed: ChangedFileSnapshot[];
  /**
   * What the committed group is measured against. Absent for a plain
   * folder and for a repository whose base could not be resolved, in which
   * case the committed group is not shown at all.
   */
  base_branch: string | null;
  selected_path: string | null;
  /**
   * Which group the selection is in. A path can appear in both groups and
   * its two diffs are different, so the group is part of the selection.
   */
  selected_committed: boolean;
  diff: ChangedFileDiffSnapshot | null;
  /**
   * The diff of every visible View display that shows one (PRD S7 A5):
   * one per distinct file and group among the front Workspace's
   * area-active displays. Empty, and absent from the wire, in a shell
   * without View areas.
   */
  diffs?: DiffSnapshot[];
  /**
   * Why there is nothing to list. Present whenever the reader could not
   * produce entries, so an empty list is never mistaken for "no changes".
   */
  unavailable_reason: string | null;
  /**
   * The reason above is only that Git finds no repository for this
   * folder: nothing for the operator to repair, so the Explorer draws no
   * mark for it and the reason goes to the diagnostic log (issue 570).
   */
  not_a_repository?: boolean;
  /**
   * Why the latest read of this checkout failed while the entries above,
   * from the last read that succeeded, are still shown: they may be out of
   * date, and the next read replaces them (S5.5 B22).
   */
  stale_reason: string | null;
}
/**
 * A diff a View display shows: the file, the group it is taken in, and the
 * text, bounded like every diff.
 */
export interface DiffSnapshot {
  path: string;
  committed: boolean;
  text: string;
  /**
   * Set when the diff was cut short, or when the file is no longer in
   * its group or outside the folder History reads, naming why.
   */
  notice: DiffNotice | null;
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
 * Why an operation failed, as a code the web words (`local_issue.*`,
 * `pr_link.*`, `explorer.*`, `host.*`, `link.*`) with the one limit its
 * sentence names; the core's own words go to that operation's diagnostic.
 */
export interface CodedFailure {
  code: string;
  limit?: number;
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
export interface DocumentsSection {
  visible: string[];
  changed: ChangedDocumentWire[];
}
export interface EditorOpeningSnapshot {
  workspace_id: string;
  checkout_id: string;
  path: string;
}
export interface EditorSnapshot {
  /**
   * Every open document; with View areas (PRD S7) a tab's `preview` says
   * whether every display of it is a preview.
   */
  tabs: EditorTabSnapshot[];
  /**
   * With View areas, the document of the front Workspace's active area's
   * active display, and null while that display cannot show it.
   */
  active_tab_id: string | null;
  /**
   * The active tab's document for a client without View areas. Always null with View
   * areas, whose documents ride the delta's `documents` section so a
   * keystroke re-sends one document rather than the editor.
   */
  document: EditorDocumentSnapshot | null;
  archive_detail: ArchiveDetailSnapshot | null;
  /**
   * Files being read on a device before their tabs can show; one per
   * file, in the order they were asked for.
   */
  opening: EditorOpeningSnapshot[];
}
export interface EditorTabSnapshot {
  id: string;
  /**
   * The machine the tab's checkout is on, read from `checkout_id` by the
   * one address owner before every snapshot (`stamp_row_addresses`).
   */
  device_id: Derived;
  workspace_id: string;
  checkout_id: string;
  path: string;
  label: string;
  kind: EditorTabKind;
  /**
   * Which Changes group a diff tab represents. Present only for diff tabs.
   */
  diff_committed: boolean | null;
  /**
   * Whether a Markdown file tab draws its formatting in place (Live) or
   * shows the source editor. Per tab; a reopened tab starts Live.
   */
  markdown_live: boolean;
  /**
   * Whether a file or diff tab wraps long lines. Per tab; a new or
   * reopened tab starts wrapped.
   */
  wrap: boolean;
  dirty: boolean;
  /**
   * The checkout's one replaceable preview tab (VS Code's model): opened by
   * a single click, replaced in place by the next single click, and
   * promoted to an ordinary tab by a double-click, the first edit, Keep
   * Open, or a drag. A dirty tab is never replaced. Only a shell with
   * separate View areas remembers its tabs across a restart.
   */
  preview: boolean;
  /**
   * Why a View tab restored after a restart has no document: its file is
   * gone or its device cannot read it. Such a tab only offers Close (B20).
   * Absent from the wire when there is none, so a restored tab keeps
   * exactly its keys.
   */
  unavailable_reason?: string;
}
/**
 * The explorer's most recent filesystem change and how far it got.
 *
 * One slot, like `TaskOperationSnapshot`: the shell reads the finished
 * phase to reload the parents of `path` and `destination`, and the failed
 * phase to draw `message` under the row the change started from. A new
 * request replaces a settled slot; a request while one is working is
 * refused, so a double-click cannot run the same rename twice.
 */
export interface ExplorerOperation {
  id: number;
  kind: string;
  phase: string;
  /**
   * The path the change started from: the item being renamed or moved,
   * or the path a new item takes.
   */
  path: string;
  /**
   * The item's path once the change has landed; equal to `path` for a
   * creation.
   */
  destination: string;
  /**
   * Why it failed, or why a created file did not open, as a code the
   * tree words (`explorer.*`, `host.*`, `link.*`).
   */
  failure: CodedFailure | null;
}
/**
 * An outside file as the core knows it: the desktop host's grant and what
 * the tab shows. The path stays in the desktop host, and in hided's memory
 * for a file an agent opened.
 */
export interface ExternalFile {
  grant: string;
  name: string;
  kind: ExternalKind;
  /**
   * An agent's own `hide file open` or `hide browser open` put it here,
   * by the core's opener rule (an agent whose sessions it reads,
   * `stamp_control_opener`), not only a link pressed in a terminal or a
   * plain shell's open. Only such a file of this machine a
   * phone and another machine's screen of it show (`browser_route_source`,
   * `outside_grants`); a later click
   * on the same file keeps it.
   */
  agent_opened?: boolean;
}
/**
 * Where the first-run wizard stands (`ui_state.first_run`): the step it
 * opens on next, saved so a quit, a reload or a failed apply reopens it there
 * (B6). It exists only on a Mac whose kit record waited for the first-run
 * agent choice, so an existing install never sees the wizard (D-08).
 */
export interface FirstRun {
  version: number;
  step: FirstRunStep;
}
/**
 * Choices are independent of navigation: Back, reload and Help never redo
 * an effect or restore the initial installed-agent defaults.
 */
export interface FirstRunChoices {
  agents: string[] | null;
  /**
   * The checked device rows; none until the operator checks or unchecks
   * one, so the step can start with this PC's default WSL distribution
   * checked (PRD wsl-device B1) and keep it unchecked once they say so.
   */
  devices: string[] | null;
  project_device: string | null;
  project_form: FirstRunProjectForm;
  notifications_answered: boolean;
  /**
   * The way of working the last step's picker chose, which only decides
   * where the wizard takes the operator first; none until a card is
   * pressed, and again after Back to the picker.
   */
  way: FirstRunWay | null;
}
export interface FirstRunProjectForm {
  view: string;
  url: string;
  parent: string;
  name: string;
}
/**
 * How a turn ended and its one line.
 */
export interface TurnOutcome {
  end: LabelEnd;
  line: string;
  at_unix_ms: number;
}
/**
 * Every pull request a flow made, merged or closed, from the stored PR
 * facts and never from a label (PRD session-record-fact-status D-01).
 */
export interface PrSettlement {
  state: SettledState;
  /**
   * The merged ones when any merged, else the closed ones.
   */
  numbers: number[];
  /**
   * When the last of them settled.
   */
  at_unix_ms: number;
}
/**
 * The latest GitHub search (`github_search`), matched by the web's own
 * request id. `query` is the trimmed text the search ran, or was refused
 * with. `results` is empty until `ready`; `message` says why a search
 * `failed`, or that a `ready` one did not cover every repository.
 */
export interface GithubSearch {
  request_id: string;
  query: string;
  phase: RequestPhase;
  results: GithubSearchResult[];
  message: string | null;
}
/**
 * One pull request or issue a search found: at most 20 of each, pull
 * requests first, in the order the repositories are searched.
 */
export interface GithubSearchResult {
  kind: SearchKind;
  /**
   * `owner/name`.
   */
  repository: string;
  number: number;
  title: string;
  /**
   * `open`, `closed` or `merged`.
   */
  state: string;
  url: string;
  /**
   * A pull request's one state ([`PrState::of`]), read with no checks or
   * review because a search does not ask for them; absent for an issue.
   */
  pr_state: PrState | null;
}
/**
 * How a repository's `gh` lookup is doing, independent of what it found.
 *
 * "No pull request on this branch" and "the lookup failed" are different
 * answers and the card must not show one as the other, so availability,
 * staleness, and the reason travel beside the results rather than being
 * inferred from an empty list.
 */
export interface GithubStatus {
  failure_category: GithubFailureCategory | null;
  /**
   * `gh` is installed and logged in.
   */
  available: boolean;
  /**
   * No lookup has completed yet for this repository.
   */
  loading: boolean;
  /**
   * The last lookup failed, so the values shown are the previous ones.
   */
  stale: boolean;
  last_success_at_unix_ms: number | null;
  /**
   * The extra questions of the last read that failed while the pull request
   * list was read: the list is current and the judgments derived from these
   * are unknown (issue #1189).
   */
  unread_queries: ExtraQuery[];
  /**
   * The host whose read this is: its key, the operations it offers and
   * how it is reached ([`crate::code_host::HostDeclaration`]). Absent
   * before any host has answered for the project, for a project no
   * registered host reads (`no_github_remote`), and in a payload or a
   * saved file from before hosts were declared, which was GitHub's.
   */
  host: HostDeclaration | null;
  /**
   * The repository the read named, for the screen: the name its host
   * stores it by and its own page, both made by the host's unit. Absent
   * while no read named it or its server is not known. Only a copy of
   * [`GithubProjectSnapshot::repository`], made again by
   * [`GithubProjectSnapshot::show_repository`] wherever that is set; the
   * store does not save it.
   */
  repository?: RepositoryOnScreen;
}
/**
 * What a host tells the screen and the phone about itself, beside a
 * project's read and a change request's card: its key, the optional
 * operations it offers, and what to do when it cannot be read. Made from
 * the unit alone ([`declaration`]), so a button the screen draws and an
 * event the core takes ask the same question.
 */
export interface HostDeclaration {
  /**
   * The unit's key ([`CodeHost::key`]): `github`, `gitlab`.
   */
  key: string;
  /**
   * The host as the screen names it ([`CodeHost::name`]): `GitHub`,
   * `GitLab`.
   */
  name: string;
  /**
   * The optional operations the host offers; one not named is refused by
   * the core.
   */
  operations: HostOperation[];
  access: HostAccess;
}
/**
 * How a host is reached, for what the screen says when it cannot be: the
 * program it runs, the oldest release of it Hide reads with, and the
 * command that signs it in. Words around them are the screen's.
 */
export interface HostAccess {
  program: string;
  minimum_version: string;
  sign_in: string;
}
/**
 * A repository as the screen names and opens it ([`GithubStatusSnapshot::repository`]).
 */
export interface RepositoryOnScreen {
  /**
   * The name its host stores it by (`OWNER/NAME`, `gitlab.com/GROUP/PROJECT`).
   */
  name: string;
  /**
   * Its own page.
   */
  url: string;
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
export interface Issue {
  reference: IssueReference;
  title: string;
  url: string;
  state: string;
  project_status: string | null;
  created_at_unix_ms: number | null;
  updated_at_unix_ms: number | null;
  closed_at_unix_ms: number | null;
  /**
   * The open issues GitHub records as blocking this one (its "blocked by"
   * dependencies), in GitHub's order; a closed blocker no longer blocks.
   */
  blocked_by: IssueReference[];
  /**
   * GitHub's sub-issues of this issue; empty `total` for an issue with none.
   */
  sub_issues: SubIssuesSnapshot;
  /**
   * The issue's labels in GitHub's order, read with the list (or the
   * linked-issue query) itself. Kept in the saved answer, so a restart
   * shows them before the first read; an older saved answer has none.
   */
  labels?: IssueLabel[];
  author: string | null;
  assignees: string[];
}
export interface IssueReference {
  repository: string;
  number: number;
}
/**
 * An issue's sub-issues as GitHub counts them (`Issue.subIssuesSummary`) and
 * lists them (`Issue.subIssues`). `total` and `completed` are GitHub's own
 * counts; `listed` is capped at GitHub's limit of 100 sub-issues per issue,
 * so it is never shorter than `total`.
 */
export interface SubIssuesSnapshot {
  total: number;
  completed: number;
  listed: SubIssueSnapshot[];
}
export interface SubIssueSnapshot {
  reference: IssueReference;
  title: string;
  open: boolean;
}
export interface IssueLabel {
  name: string;
  /**
   * The source's colour as six hex digits, absent when it gave none.
   */
  color: string | null;
}
export interface IssueComment {
  author: string | null;
  created_at_unix_ms: number | null;
  /**
   * At most `COMMENT_BODY_LIMIT` characters, ending in `…` when cut.
   */
  body: string;
}
/**
 * One issue as its panel and the Start dialog read it (PRD
 * overview-lenses-issues D-40): the body and, for a GitHub issue, its labels,
 * author, assignees and latest comments. The fields past `message` are
 * empty until `ready`.
 */
export interface IssueDetail {
  workspace_id: string;
  device_id: string;
  task_key: string;
  phase: ReadPhase;
  body: string | null;
  /**
   * Why the read failed, as a code the page words: a `local_issue.*`
   * code, or `issue_detail.read_failed` with `gh`'s words in the
   * `issue_detail.failed` diagnostic.
   */
  failure: string | null;
  labels: IssueLabel[];
  author: string | null;
  created_at_unix_ms: number | null;
  assignees: string[];
  comment_count: number | null;
  comments: IssueComment[];
  comments_cursor: string | null;
  comments_has_more: boolean;
  comments_limited: boolean;
  comments_loading: boolean;
}
export interface IssueLink {
  issue: Issue;
  /**
   * Where the link came from, as a code: `manual`, `pane_token`,
   * `branch_setting`, `pr_body` or `branch_name`.
   */
  source: string;
}
/**
 * How starting work from an issue behaves, chosen in Settings › Issues.
 */
export interface IssueSettings {
  /**
   * Ask the background AI for the new worktree's name; the deterministic
   * name from the issue's number and title stands until it answers.
   */
  ai_worktree_name: boolean;
  /**
   * End the first prompt by asking for a pull request that closes the
   * issue, so the PR and the issue link themselves (`Closes #N`).
   */
  closes_instruction: boolean;
}
/**
 * The answer to a Local issue's title and body edit (`local_issue_update`),
 * matched by the web's own request id.
 */
export interface IssueUpdateSnapshot {
  request_id: string;
  task_key: string;
  phase: RequestPhase;
  failure: CodedFailure | null;
}
/**
 * The Overview's issue work in flight. Each is one slot a newer request
 * replaces, like `task_operation`: the web matches a slot to its own request
 * by id and ignores one it did not ask for.
 */
export interface IssueWork {
  detail: IssueDetail | null;
  name: WorktreeNameSnapshot | null;
  update: IssueUpdateSnapshot | null;
  /**
   * The latest `github_search`; absent from the wire until the first one.
   */
  search?: GithubSearch;
  /**
   * Backlog items on their way, the ones that failed, and the newest made
   * (PRD overview-device-tasks B29, B30, B40, B41, B44, B45).
   */
  backlog?: BacklogItem[];
  /**
   * The latest `되돌리기` (B32).
   */
  undo?: BacklogUndo;
  /**
   * Where each item a backlog panel or a Start dialog shows came from, one
   * per workspace/device/item, kept while any window shows it (B31, B33).
   */
  origins?: BacklogOrigin[];
  /**
   * Every backlog item key a missed line made, newest first, for the
   * backlog row's flag (B27).
   */
  missed_keys?: BacklogMissedKey[];
  /**
   * Every GitHub issue key Hide made for the backlog (the quick add, the
   * backlog's input or `백로그로`), newest first: only these and memos
   * show `되돌리기` (D-21, B31).
   */
  made_keys?: string[];
}
/**
 * The background AI's name for a worktree started from an issue.
 */
export interface WorktreeNameSnapshot {
  /**
   * The web's own id for the request it made.
   */
  request_id: string;
  phase: RequestPhase;
  name: string | null;
  message: string | null;
}
/**
 * One machine's install kit as Settings shows it (PRD device-parity B7, B8).
 */
export interface Kit {
  /**
   * Why the kit does not run on this machine at all: a daemon outside the
   * app, a device with no consent or an unsupported platform. The parts
   * are then empty and no Reinstall is offered.
   */
  unavailable: KitUnavailable | null;
  /**
   * An install is running for this machine; Reinstall shows its progress.
   */
  busy: boolean;
  /**
   * Every part, in the kit's own order; empty until the machine was first
   * checked.
   */
  components: KitComponent[];
  /**
   * Every agent Hide has an adapter for, with its switch and the state of
   * its skill and hook on this machine (issue #517); empty until the
   * machine was first checked, and from a helper that predates agents.
   */
  agents: KitAgent[];
  /**
   * Whether Reinstall repairs anything here (`problems` is not empty),
   * which is the only time the row offers it.
   */
  offers_reinstall: boolean;
  /**
   * What Reinstall repairs on this machine, judged once as the report is
   * taken ([`reinstall_repairs`]): the line the machine's row draws, and
   * what a start refused for a missing hook sends the operator to.
   */
  problems: KitProblem[];
  /**
   * Another registered device that reaches the same account on the same
   * machine, by its label; removing this device then leaves the kit there
   * for it.
   */
  shares_account_with: string | null;
  /**
   * What the machine's Codex answered about its shared daemon, for the
   * `--no-daemon` start flag (`codex_launch`): `true` when it has the
   * setting, `false` when it is confirmed older and has none, `None`
   * when there is no answer (no Codex, or the read failed).
   */
  codex_daemon: boolean | null;
  /**
   * Whether that Codex starts the shared daemon on its own now (`None`
   * with no answer or an older Codex). With it on, a Codex pane that
   * reports nothing is read as running on the shared server (B27).
   */
  codex_daemon_on: boolean | null;
  /**
   * How the last turn-off of the shared server ended, until the next one
   * starts; the pane popover reads it (B30).
   */
  codex_daemon_off: CodexDaemonOff | null;
  /**
   * A read asked with Check again is under way on this machine: set when
   * the request is queued and cleared by whatever answer lands first (B10).
   */
  checking: boolean;
  /**
   * Why this machine's last read failed, until a read lands; the report
   * the machine last gave stays as it was (B10).
   */
  check_failed: KitCheckFailure | null;
  /**
   * The machine's last pass or read stopped before changing anything:
   * what stopped it, for one line with Try again. The parts and agents
   * are then empty, and the kit's own words are in the log.
   */
  refused: KitRefusal | null;
  /**
   * The machine's agent profiles as its node lists them (PRD
   * agent-profiles D-04); `None` until they were first read.
   */
  profiles: MachineAgentProfiles | null;
  /**
   * The machine's store of skills and MCP items as its kit last reported
   * it (PRD skill-mcp-manager): each kind's columns with the agents each
   * one covers, which the screen joins with `agents` to show only the
   * agents installed and switched on there; each item with its source,
   * version, update and one cell per column; what only an agent has; the
   * undo list; and the previews and update diffs waiting for a choice.
   * Each change's outcome is in `status.store_answers`, not here. `None`
   * until the machine was read.
   */
  store: StoreReport | null;
  /**
   * The cells whose change waits for a new session (B17): an agent
   * session of the cell's column that was running when the change landed
   * still is.
   */
  store_new_session: StoreCellRef[];
}
export interface KitComponent {
  id: KitComponentId;
  label: string;
  state: KitComponentState;
  /**
   * Why the part is in its state, as a cause the app words; the kit's own
   * sentence goes to the `kit` / `part.reason` diagnostic.
   */
  why: KitWhy | null;
  location: string | null;
  /**
   * Whether Reinstall repairs this part ([`reinstall_repairs`]).
   */
  repairs: boolean;
}
/**
 * One agent on one machine: its switch, and what Hide put there for it.
 */
export interface KitAgent {
  id: string;
  label: string;
  availability: KitAgentAvailability;
  enabled: boolean;
  /**
   * The machine's record holds the operator's own choice for this agent.
   * An agent that is on only by default has none, so a shell keeps an
   * agent under Installed once its program is gone only when this is true
   * (PRD settings-cleanup B9, D-07).
   */
  chosen: boolean;
  skill: KitPiece;
  /**
   * `None` for an agent that gets the skill only.
   */
  hook: KitPiece | null;
  /**
   * Hide does only some of what it does for Claude Code with this agent:
   * the row wears the Partial chip whether or not the agent is on (PRD
   * settings-cleanup B18).
   */
  partial: boolean;
  /**
   * Every feature of the Partial popover, in the table's order, with
   * whether this build does it for the agent (`hide_kit::agents::Feature`).
   */
  features: KitFeatureSnapshot[];
  /**
   * How many of the agent's sessions run on this machine now, for the
   * row's "N sessions" (B16); a sleeping agent is not running and is not
   * counted. `None` for an agent whose sessions Hide does not read (B19)
   * and for a machine whose sessions are not read yet.
   */
  sessions: number | null;
  /**
   * The found copy of the agent's CLI is older than its minimum, and what
   * updates it (`hide_kit::AgentReport::update`); its command is only ever
   * one this build's declaration names for the agent.
   */
  update: AgentUpdate | null;
  /**
   * The official page the adapter's answers come from.
   */
  doc_url: string;
}
export interface KitFeatureSnapshot {
  id: KitFeatureId;
  supported: boolean;
}
/**
 * One thing Reinstall repairs on a machine, as its row names it
 * ([`KitSnapshot::problems`]).
 */
export interface KitProblem {
  label: string;
  state: KitComponentState;
  /**
   * As [`KitComponentSnapshot::why`].
   */
  why: KitWhy | null;
}
/**
 * Why a machine's kit pass stopped, as the screen words it (`hide_kit::KitRefusal`
 * without its detail, which stays in the log).
 */
export interface KitRefusal {
  cause: KitRefusalCause;
  /**
   * The folder or file at fault, as that machine spells it.
   */
  path: string | null;
  /**
   * The variable that chose Hide's state folder at fault, by name.
   */
  variable: KitStateVariable | null;
  /**
   * The command that stops this machine's background service, so the
   * next launch reads `variable` again.
   */
  stop: string | null;
}
/**
 * A machine's agent profiles: what its node lists, never a variable's
 * value, each with its pieces as the kit last judged them.
 */
export interface MachineAgentProfiles {
  state: AgentProfilesState;
  /**
   * The list's version, which a change names (`ProfileApply`).
   */
  version: number;
  profiles: AgentProfileWire[];
  /**
   * Each agent's default profile where it is not the built-in one, by
   * agent id.
   */
  defaults: {
    [k: string]: string;
  };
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
 * One MCP server as Hide keeps it: its name in the agents' files and how it
 * is reached.
 */
export interface McpServer {
  name: string;
  reach: McpReach;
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
export interface StoreTrash {
  id: string;
  kind: StoreItemKind;
  name: string;
  at_unix_ms: number;
  cause: StoreTrashCause;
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
 * What a paste read as (B8): no server for a paste Hide cannot read, whose
 * fields the operator fills.
 */
export interface McpPreview {
  id: string;
  servers: McpPastedServer[];
  at_unix_ms: number;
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
/**
 * An MCP server as the store keeps it: its name, how it is reached and the
 * names of its keys, never a value.
 */
export interface McpBody {
  server: McpServer;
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
export interface StoreRefusal {
  cause: StoreRefusalCause;
  /**
   * One sentence for the log and the CLI.
   */
  reason: string;
}
/**
 * One cell of the store's table: an item and a column of its kind.
 */
export interface StoreCellRef {
  item: string;
  column: string;
}
/**
 * The `link_panel` section: the record for the one pull request or issue a
 * panel shows, on its own delta revision (D-45). Failures are codes the
 * shell words (B44).
 */
export interface LinkPanel {
  workspace_id: string;
  target: LinkTarget;
  loading: boolean;
  failure: string | null;
  /**
   * The pull request a `pr` target names, when the record has it.
   */
  pr: LinkedPr | null;
  /**
   * The pull requests an `issue` target is linked to, newest first.
   */
  prs: number[];
  /**
   * At most [`PANEL_SESSION_LIMIT`] lines, newest first.
   */
  sessions: LinkedSession[];
  /**
   * Every line the record holds for the target.
   */
  total: number;
}
/**
 * A pull request as the record holds it.
 */
export interface LinkedPr {
  number: number;
  branch: string;
  title: string;
  url: string;
  /**
   * `url` as its host's unit names it, which the screen compares and
   * opens it by.
   */
  reference: ChangeRequestRef | null;
  created_at_unix_ms: number | null;
  closed_at_unix_ms: number | null;
  merged_at_unix_ms: number | null;
  /**
   * The one PR state ([`crate::model::PrState::of`]) the record can say:
   * merged, closed, or open with no checks or review read.
   */
  state: PrState;
  issues: LinkedIssue[];
  /**
   * The worktrees recorded for its branch, newest first; whether each is
   * still there is the navigator's to say (B5).
   */
  worktrees: string[];
}
/**
 * A pull request's issue link as the record holds it.
 */
export interface LinkedIssue {
  key: string;
  source: LinkIssueSource;
}
/**
 * One session line of a panel: a session, or several joined by continuation
 * (`ids`, oldest first, the last the one to resume).
 */
export interface LinkedSession {
  agent: string;
  id: string;
  ids: string[];
  device_id: string;
  role: LinkSessionRole;
  /**
   * The pull request the line belongs to (the issue panel names it).
   */
  pr: number;
  request: string | null;
  started_at_unix_ms: number | null;
  ended_at_unix_ms: number | null;
  path: string | null;
  cwd: string | null;
  file: LinkFileState;
  parent: LinkedParent | null;
}
export interface LinkedParent {
  name: string;
  agent: string;
  session_id: string;
  /**
   * The parent's own record is still kept (B19).
   */
  available: boolean;
}
/**
 * The `link_summaries` section: each project's counts and chips by
 * workspace id, and whether files are still being read (B24).
 */
export interface LinkSummaries {
  projects: {
    [k: string]: ProjectLinkSummary;
  };
  filling: boolean;
}
/**
 * The small per-project values ⌘K and the Sessions tab read (D-45).
 */
export interface ProjectLinkSummary {
  creators?: OutputCreator[];
  work?: SessionWorkSummary[];
  /**
   * Pull request number → its recorded session lines.
   */
  prs?: {
    /**
     * This interface was referenced by `undefined`'s JSON-Schema definition
     * via the `patternProperty` "^\d+$".
     */
    [k: string]: number;
  };
  /**
   * Issue task key → its recorded session lines.
   */
  issues?: {
    [k: string]: number;
  };
  /**
   * Session id → the pull requests it made or worked on.
   */
  sessions?: {
    [k: string]: SessionPrChip[];
  };
}
export interface OutputCreator {
  source: WorkSession;
  kind: string;
  repository: string;
  number: number;
}
export interface SessionWorkSummary {
  session: WorkSession;
  title: string;
  fallback_title: string;
  native_title: string | null;
  /**
   * The name a person gave the session, in Hide or in the agent, as
   * `session_names::shown` chooses it.
   */
  manual_title: string | null;
  cwd: string | null;
  ended_at_unix_ms: number | null;
  open_missed: number;
  subtree_open_missed: number;
  missed: MissedWork[];
  /**
   * The Hide Bot thread this conversation is ([`THREAD_AGENT`]), which
   * its lines' chip names in place of a session's; absent for a session.
   */
  thread?: ThreadSource;
}
export interface MissedWork {
  id: string;
  kind: MissedKind;
  text: string;
  status: MissedStatus;
  at_unix_ms: number;
  turn_offset: number;
  issue_repository: string | null;
  issue_number: number | null;
  /**
   * The backlog item `백로그로` made, as a task key
   * (`github:owner/repo#7`, `local:/path#3`).
   */
  backlog_key: string | null;
  creating: boolean;
  /**
   * Why Hide AI or the agent folded the question, one line; only on a
   * folded one.
   */
  reason?: string;
  /**
   * For a question: the sentence of the agent's answer that asks it, as
   * Hide AI quoted it and the core found it in that answer, refreshed when
   * a later answer asks it again. The thread's question line shows it and
   * lights it in the message. None on a line recorded before it was kept.
   */
  quote?: string;
}
export interface SessionPrChip {
  number: number;
  created: boolean;
}
/**
 * What an operator's row says about the Views it opened that they have not
 * seen: the newest, named and pressed, and how many there are (D-14).
 */
export interface LookAt {
  /**
   * The group the row would be in with nothing to look at, which tells
   * the notifications whether the row asks something of its own or only
   * has this to look at (status-model.md, A View to look at).
   */
  group: string;
  count: number;
  view_id: string;
  label: string;
  workspace_id: string | null;
  checkout_id: string | null;
}
/**
 * One machine the first-run Devices step offers: a Host of the account's
 * ssh config (Add device's list), one row per `user@host:port`, or this
 * PC's default WSL distribution.
 */
export interface MachineProfile {
  id: string;
  label: string;
  /**
   * The Host alias, or the distribution of a WSL row.
   */
  target: string;
  /**
   * The ssh config Host the row is.
   */
  ssh_host: string | null;
  /**
   * `user@host:port` as `ssh -G` resolved the Host, read without
   * connecting.
   */
  address: string | null;
  /**
   * Set on the one row that is not a Host: this PC's default WSL
   * distribution (PRD wsl-device B1), which connects as a WSL device.
   */
  wsl_distro?: string;
  added_as: string | null;
  problem: string | null;
  device_id: string | null;
  connect_state: string;
  /**
   * Why Hide itself declined to connect the profile, as a code the web
   * words.
   * A connection that was tried and failed has none: its row reads the
   * device's connection state.
   */
  connect_refusal: MachineProfileRefusal | null;
}
export interface MachineProfiles {
  state: MachineProfilesState;
  error: string | null;
  profiles: MachineProfile[];
  truncated: boolean;
}
/**
 * One archived card of the Memory tab's archive list.
 */
export interface MemoryArchivedSnapshot {
  number: number;
  title: string;
  archived_at_unix_ms: number;
}
/**
 * One card in full, as a row expanded in place shows it (B19, B21).
 */
export interface MemoryCard {
  number: number;
  body: string;
  document_comparison?: MemoryDocumentComparison;
  /**
   * Repository-relative files the card rests on (B27).
   */
  cited_paths: string[];
  /**
   * The most recent first.
   */
  sources: MemorySourceSnapshot[];
  /**
   * The text the current one replaced, which the card's Undo restores.
   */
  previous: MemoryPreviousSnapshot | null;
  /**
   * What Hide changed on the card by itself or on a recheck, newest
   * first, each with its 되돌리기 (B34).
   */
  changes: MemoryChange[];
}
export interface MemoryDocumentComparison {
  authority: DocumentAuthority;
  document: string;
  document_text: string;
  document_at_unix_ms: number | null;
  operator_text: string;
  operator_at_unix_ms: number | null;
  source_session: string | null;
  /**
   * The one sentence of the document the operator's words contradict,
   * copied from the excerpt the comparison was given; absent until a
   * comparison answer carried it (older rows never have it).
   */
  document_sentence: string | null;
  /**
   * The sentence that replaces `document_sentence`; set and cleared with it.
   */
  replacement: string | null;
}
/**
 * Where a card came from: one event of one session.
 */
export interface MemorySourceSnapshot {
  /**
   * The runtime's name as the screens write it (`Claude Code`).
   */
  provider_label: string;
  /**
   * When the words were said; absent for a source older than the time.
   */
  at_unix_ms: number | null;
  /**
   * The operator's own words.
   */
  human: boolean;
}
export interface MemoryPreviousSnapshot {
  body: string;
  /**
   * When the current text replaced it.
   */
  changed_at_unix_ms: number;
}
export interface MemoryDocument {
  authority: DocumentAuthority;
  document: string;
  document_at_unix_ms: number | null;
  operator_at_unix_ms: number | null;
  /**
   * The operator's words that made the comparison, cut to their first
   * non-empty line; none when the conversation cannot be read.
   */
  operator_line: string | null;
  /**
   * The document's current sentence the correction replaces; none until a
   * comparison answer carried the pair.
   */
  document_sentence: string | null;
  /**
   * The sentence that replaces `document_sentence`.
   */
  replacement: string | null;
}
export interface MemoryPromotionAgentSnapshot {
  name: string;
  /**
   * The pane the agent runs in now, which the name jumps to; absent once
   * it left its pane.
   */
  pane_id: string | null;
}
export interface MemoryPromotionSnapshot {
  state: MemoryPromotionState;
  /**
   * The durable attempt's start, never the time the shell first saw it.
   */
  started_at_unix_ms: number;
  /**
   * The agent putting the card in the repository, while it runs.
   */
  agent: MemoryPromotionAgentSnapshot | null;
  pr_number: number | null;
  /**
   * The durable original target, absent when legacy provenance is unknown.
   */
  pr_url: string | null;
  /**
   * The same pull request as its host's unit names it, which the screen
   * compares and opens it by; absent with `pr_url`.
   */
  pr_reference: ChangeRequestRef | null;
  /**
   * The repository-relative file the card went into, once the agent said.
   */
  target_path: string | null;
  /**
   * Why GitHub could not say whether an `unconfirmed` attempt's pull
   * request came, when it gave a reason.
   */
  github_failure: GithubFailureCategory | null;
}
/**
 * Why a failed promotion's agent never started, as its spawn answered.
 */
export interface MemoryStartFailure {
  code: MemoryStartFailureCode;
  /**
   * The last line the new pane's shell showed for `shell_starting`, at
   * most [`MemoryStartFailure::DETAIL_CHARS`] characters, or the reason
   * a worker could not process a card; the other
   * answers' words are the diagnostic log's (`promotion.start_failed`).
   */
  detail: string | null;
}
/**
 * One card of a Project's Memory list (B21).
 */
export interface MemoryRow {
  /**
   * `m<number>` names it to agents (`hide memory show`) and to every
   * Memory event.
   */
  number: number;
  title: string;
  kind: MemoryCardKind;
  /**
   * Bounded text for each card in an active promotion's disclosure.
   */
  body_preview?: string;
  /**
   * Sources that are the operator's own words.
   */
  human_source_count: number;
  /**
   * Distinct sessions given the card in full (D-18).
   */
  provided_session_count: number;
  /**
   * Reads with `hide memory show`.
   */
  pull_count: number;
  updated_at_unix_ms: number;
  /**
   * The card waits to be checked against the repository again and is not
   * given to agents meanwhile (`확인 중`).
   */
  verifying: boolean;
  /**
   * Neither given nor said for 30 days (`낡음`, B22); still given.
   */
  stale: boolean;
  /**
   * The card's way into the repository's own files while it is on one;
   * absent for a card that is not, was dismissed or whose pull request
   * closed unmerged (B30-B32).
   */
  promotion: MemoryPromotionSnapshot | null;
  document_comparison?: MemoryDocument;
}
/**
 * The cards a `memory_search` matched, best first.
 */
export interface MemorySearchSnapshot {
  query: string;
  numbers: number[];
}
/**
 * Project Memory on the wire: the Project a shell opened Memory for in its
 * lane's Memory tool.
 */
export interface MemorySection {
  project: ProjectMemory | null;
}
/**
 * One Project's Memory as a shell opened it with `memory_open` (PRD
 * project-memory-v2 B20-B24): the switch, the cards, what analysis needs
 * from the operator, and the card just forgotten with its Undo.
 */
export interface ProjectMemory {
  /**
   * The catalog Project the shell named.
   */
  workspace_id: string;
  /**
   * Why this Project has no Memory here.
   */
  unavailable: MemoryUnavailableSnapshot | null;
  /**
   * The first read of the Project's Memory has not answered yet.
   */
  loading: boolean;
  enabled: boolean;
  consent_required: boolean;
  /**
   * Cards currently eligible for injection, excluding merged promotions.
   */
  usable_cards: number;
  /**
   * At the store's cap with no card it may forget: new cards are refused.
   */
  capacity_reached: boolean;
  /**
   * Older cards forgotten automatically to make room, still forgotten,
   * since the Memory tab last said so (`memory_evictions_seen`).
   */
  evicted_cards: number;
  /**
   * When the newest of those was forgotten, which the tab names back
   * once it has said so.
   */
  evicted_through_unix_ms: number | null;
  /**
   * Live cards, the most recently changed first.
   */
  rows: MemoryRow[];
  /**
   * What the operator is asked about (B28): cards suggested for a
   * repository file, then promotions that ended without a pull request.
   */
  questions: MemoryQuestion[];
  analysis: MemoryAnalysisState;
  /**
   * Only the card admitted by the running check, never the whole backlog.
   */
  checking_card: number | null;
  /**
   * The UTC-day budget's next reset, drawn in the viewer's timezone.
   */
  check_resume_at_unix_ms: number | null;
  /**
   * The card the last forget took away, which Undo brings back (B24).
   */
  forgotten: number | null;
  /**
   * The operator's Memory action still running for this Project; another
   * waits for it.
   */
  pending_action: MemoryAction | null;
  preparing_hooks: boolean;
  action_failure: MemoryAction | null;
  /**
   * The one card shown in full (`memory_expand`).
   */
  expanded: MemoryCard | null;
  /**
   * The matcher's answer to the shell's `memory_search`.
   */
  search: MemorySearchSnapshot | null;
  /**
   * Cards out of the hooks after 60 quiet days, newest archive first,
   * each with its 되살리기 (PRD memory-self-improve B22).
   */
  archived: MemoryArchivedSnapshot[];
}
export interface OpenedView {
  pane_id: string;
  view_id: string;
  kind: DisplayKind;
  label: string;
  path: string;
  url?: string;
  comments: number;
  /**
   * The operator has not looked at it since the agent opened it (PRD
   * unseen-agent-views B10).
   */
  unseen?: boolean;
  /**
   * When it was last opened, in unix milliseconds: the stamp the list is
   * ordered by, so the time and the order cannot disagree. Absent for a
   * View stored before opens were stamped.
   */
  opened_unix_ms?: number;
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
 * What a pane search found, over the pane's whole scrollback.
 *
 * The count is the reason this crosses the wire at all: the terminal view the
 * shell draws holds only the visible rows, so a counter it computed itself
 * would report what is on screen and call it the total.
 */
export interface PaneFind {
  /**
   * Which pane the result belongs to, so a result that lands after the
   * operator has moved on is ignored rather than shown over another pane.
   */
  pane_id: string | null;
  term: string;
  /**
   * 1-based position of the current match, or 0 when there is none.
   */
  index: number;
  total: number;
  /**
   * The engine capped the history it returned, so `total` counts what was
   * searched rather than everything the pane has ever printed.
   */
  truncated: boolean;
  unavailable_reason: string | null;
  /**
   * Where the last `pane_find_open` sent the search, named by the request
   * that asked, so the shell acts on its own answer once and never on a
   * late one.
   */
  opened?: PaneFindOpened;
}
/**
 * The answer to one `pane_find_open`.
 */
export interface PaneFindOpened {
  request_id: string;
  route: PaneFindRoute;
}
/**
 * A step's child as the screen draws it (B20): where its attempt stands,
 * who it is, and its pane and session while Hide knows them, so the
 * screen reads the child's own plan by its session (D-12, D-33).
 */
export interface PlanDelegation {
  state: PlanDelegationState;
  attempt: number;
  /**
   * None while the child is still being started.
   */
  agent_id: string | null;
  name: string;
  agent: string;
  pane_id: string | null;
  session: WorkSession | null;
}
/**
 * What a plan says at a glance (D-08, D-25): the current step, the step
 * after it, and `done` of `total`, where a dropped step counts in neither.
 */
export interface PlanProgress {
  current: string | null;
  next: string | null;
  done: number;
  total: number;
  finished: boolean;
}
export interface PlanStep {
  key: string;
  title: string;
  depends_on: string[];
  status: PlanStepStatus;
  line: string | null;
  output: PlanOutput | null;
  changed: boolean;
  change: string | null;
  /**
   * A step it waits on is neither done nor dropped (B7's dashed card).
   */
  waiting: boolean;
  /**
   * 맡길 예정 (B3).
   */
  delegate: boolean;
  evidence: PlanEvidence | null;
  /**
   * The child the step is handed to, or was when it finished; none for
   * a step the main does itself or took back (B20).
   */
  delegation: PlanDelegation | null;
}
export interface PlanView {
  /**
   * The pane as the agent rows name it; empty in a session's record.
   */
  pane_id: string;
  session: WorkSession;
  steps: PlanStep[];
  review: PlanReview;
  ask: string | null;
  progress: PlanProgress;
  created_at_unix_ms: number;
  updated_at_unix_ms: number;
}
/**
 * The plans the shell draws, one per pane whose session has one (B7).
 */
export interface PlansSnapshot {
  items: PlanView[];
}
/**
 * What a pull request's card reads beyond the list: its body, changed files,
 * unresolved review threads and what a merge may be, per head commit. A part
 * that could not be read is named in `failed` and drawn as
 * `읽지 못함 · 다시 시도` (B52); the others stand.
 */
export interface PrCard {
  workspace_id: string;
  number: number;
  /**
   * The host of the pull request's project, with the operations it
   * offers: the card draws an action only when its host declares it, and
   * the core refuses the event of one it does not. Absent until a read of
   * the card has placed the project.
   */
  host: HostDeclaration | null;
  /**
   * A read is in flight; the parts below are the last read's.
   */
  reading: boolean;
  /**
   * The head commit the parts were read at, which a merge is conditioned on.
   */
  head: string | null;
  body: string | null;
  files: PrCardFile[] | null;
  /**
   * How many files the pull request changes in all; more than `files`
   * holds when GitHub's page was full.
   */
  files_total: number;
  threads: PrCardThread[] | null;
  merge: PrCardMerge | null;
  /**
   * The parts the last read could not get.
   */
  failed: PrCardPart[];
  /**
   * When the head commit's checks last completed, for the card's
   * timeline (PRD pr-card-and-session-record-redesign D-15); absent while
   * unread, none completed or the read lacked it.
   */
  checks_completed_at_unix_ms?: number;
  /**
   * When the standing review (the latest approval or change request) was
   * submitted; absent without one.
   */
  review_at_unix_ms?: number;
  /**
   * The Merge or branch update asked for from this card, and how it went.
   */
  write: PrWrite | null;
}
export interface PrCardFile {
  path: string;
  additions: number;
  deletions: number;
  /**
   * Marked `linguist-generated` in the project's `.gitattributes`, or a
   * well-known lock file (D-27).
   */
  generated: boolean;
}
export interface PrCardThread {
  reviewer: string | null;
  path: string;
  line: number | null;
  text: string;
}
/**
 * What the repository lets a merge be (D-21).
 */
export interface PrCardMerge {
  /**
   * The methods the repository allows, in the order Merge offers them.
   */
  methods: PrMergeMethod[];
  /**
   * The base branch has a merge queue: the button adds to it.
   */
  queue: boolean;
  /**
   * The signed-in account may write to the repository.
   */
  can_merge: boolean;
  /**
   * The host merges by the method its own settings name and applies none
   * Hide sends, so the confirm line names no method. Left out when false,
   * so GitHub's card and an older core's read the same.
   */
  host_sets_method?: boolean;
}
/**
 * One GitHub write asked for from a card (D-22, B31-B34).
 */
export interface PrWrite {
  action: PrWriteAction;
  /**
   * The head commit the operator was shown.
   */
  head: string;
  method: PrMergeMethod | null;
  phase: WritePhase;
  /**
   * Why it failed; the host's own text goes to the diagnostic log.
   */
  reason: PrWriteFailure | null;
}
/**
 * A review that asked for changes, as its author wrote it.
 */
export interface PrChangeRequest {
  author: string | null;
  body: string;
}
/**
 * Disjoint counts from one GitHub status-check rollup, never inferred from its summary.
 */
export interface PrCheckCounts {
  total: number;
  passed: number;
  failed: number;
  running: number;
  waiting: number;
  skipped: number;
  unknown: number;
}
/**
 * One failed check of a pull request, by the name GitHub shows and the page
 * that says why. A check GitHub gives no name has none, and the page words
 * it.
 */
export interface PrFailedCheck {
  name: string | null;
  url: string | null;
}
/**
 * What a pull request says for the work handed on from it: its body, for
 * a new issue made from it (B12), and its failed checks and change
 * requests, for the first prompt of an agent it is handed to (D-46).
 */
export interface PrFeedback {
  request_id: string;
  device_id: string;
  root: string;
  pr_number: number;
  phase: ReadPhase;
  /**
   * The body once read.
   */
  body: string | null;
  failed_checks: PrFailedCheck[];
  change_requests: PrChangeRequest[];
  /**
   * Why the read failed, as a code the page words:
   * `project_settings_repository_changed`, or `pr_feedback.read_failed`
   * with the sentence in the `pr_feedback.failed` diagnostic.
   */
  failure: string | null;
}
/**
 * The session record's `PR` section (D-14, B18): the list of its session,
 * the one its row draws with the same cap, its own first, then one group
 * per direct child holding that child's whole subtree's, each pull request
 * once.
 */
export interface PrGroup {
  /**
   * `None` for this session's own.
   */
  child: WorkSession | null;
  name: string;
  pulls: SessionPull[];
}
/**
 * One pull request of a session's list as every surface draws it; read
 * back from the wire in a Hide Bot thread's row (`DeskThreadMade`).
 */
export interface SessionPull {
  url: string;
  number: number;
  title: string;
  state: PrState;
  /**
   * The session the list is of holds or made it itself, not only a
   * descendant: the 프로젝트 tree's child rows draw these alone.
   */
  own: boolean;
  /**
   * Who holds or made it, by name, the session itself among them.
   */
  holders: string[];
  /**
   * GitHub could not be read again, or its list no longer holds it:
   * `state` is the one last read, at `last_read_at_unix_ms`.
   */
  stale: boolean;
  /**
   * When a stale state was read; none while the read is fresh.
   */
  last_read_at_unix_ms: number | null;
  /**
   * The pull request as its host's unit names it, which the screen
   * compares and opens it by; `None` for an address no registered host
   * reads.
   */
  reference: ChangeRequestRef | null;
}
/**
 * `pr_link_issue`'s progress: the issue made (a new one), the link Hide
 * keeps, then `Closes #N` in the pull request's body. A failed body write
 * keeps what came before it (D-31, D-53); `issue_key` names the issue the
 * pull request is linked to, the new one included, so a retry sends it.
 */
export interface PrLink {
  request_id: string;
  workspace_id: string;
  pr_number: number;
  /**
   * The step working now, or the one that failed.
   */
  step: PrLinkStep;
  phase: RequestPhase;
  issue_key: string | null;
  /**
   * The id the source shows for `issue_key` (`#12`, `L-3`).
   */
  issue_id: string | null;
  /**
   * The issue was made by this request.
   */
  created: boolean;
  failure: CodedFailure | null;
}
/**
 * One person or team a pull request's review involves.
 */
export interface PrReviewer {
  /**
   * A login, or a team's slug when `team`.
   */
  login: string;
  team: boolean;
  state: PrReviewerState;
  /**
   * When the review was submitted, or for `Requested` when it was asked;
   * absent when GitHub's answer did not carry it.
   */
  at_unix_ms: number | null;
}
/**
 * The Overview's pull-request work in flight (PRD overview-lenses-prs):
 * a pull request linked to an issue, and the checks and reviews read for
 * an agent's first prompt. Each is one slot a newer request replaces; the
 * web matches a slot to its own request by `request_id`.
 */
export interface PrWork {
  link: PrLink | null;
  feedback: PrFeedback | null;
  /**
   * The decision cards open now, one per pull request, newest last, at
   * most [`PR_CARD_LIMIT`] (PRD work-tab-pr-lens D-06).
   */
  cards?: PrCard[];
  /**
   * The diffs of Hide AI branch files shown now (PRD
   * hide-ai-branch-first-apply B4): the one the 보기 slot's branch card
   * shows and the one the open 제안 row unfolds, at most two; empty while
   * neither shows a file.
   */
  branch_diffs?: BranchDiff[];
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
export interface ProjectIssues {
  repository: string | null;
  issues: Issue[];
  overflow: boolean;
}
export interface ProjectTasks {
  /**
   * Absent only for a device's project, whose issues this Mac does not read.
   */
  source: TaskSource | null;
  /**
   * Each source's independent freshness and failure; `source` is retained
   * for older shells and saved project preferences.
   */
  sources: TaskSource[];
  tasks: Task[];
  /**
   * The source listed more than Hide keeps (`ISSUE_LIMIT`).
   */
  overflow: boolean;
}
/**
 * Where a project's tasks come from and how the last read went.
 */
export interface TaskSource {
  kind: string;
  /**
   * What the operator calls the source (`GitHub`, `Local`).
   */
  label: string;
  /**
   * Which list of that source this is (`acme/app`), once it has answered.
   */
  name: string | null;
  /**
   * No read has answered yet.
   */
  reading: boolean;
  /**
   * The last read failed and `tasks` are the answer before it. The detail
   * is in the diagnostic log; this is the one sentence a tooltip shows.
   */
  failure: string | null;
  last_read_at_unix_ms: number | null;
  /**
   * The operator chose this source in Settings rather than the default.
   */
  chosen: boolean;
  /**
   * A GitHub source's repository is public; `None` when GitHub has not
   * said, which the shell shows as `공개일 수 있음` (D-35). Absent for Local.
   */
  public?: boolean;
}
/**
 * One task. `key` names it across every source and project, so a checkout,
 * a card and a dependency edge can refer to it without knowing the source's
 * own identity scheme.
 */
export interface Task {
  key: string;
  /**
   * The source kind (`github`, `local`). A plain string, so a shell that
   * does not know a later source draws it as an unknown one instead of
   * failing.
   */
  source: string;
  /**
   * The id the source shows for it (`#170`, `acme/other#12` for an issue of
   * another repository, `L-3` for a local issue).
   */
  id: string | null;
  url: string | null;
  title: string;
  open: boolean;
  /**
   * When the source last changed it, for the backlog's order and age.
   */
  updated_at_unix_ms: number | null;
  /**
   * Creation time from the source, absent when that source did not provide it.
   */
  created_at_unix_ms: number | null;
  /**
   * Actual closure, not the last edit time; absent when the source cannot prove it.
   */
  closed_at_unix_ms: number | null;
  /**
   * The open tasks this one waits on, which may belong to another project
   * (PRD task-agents-views D-09, D-10); the source records them.
   */
  blocked_by: TaskRef[];
  /**
   * The task's sub-issues with GitHub's own progress count; `None` for a
   * task that has none, as every Local issue does.
   */
  sub_issues: TaskSubIssues | null;
  /**
   * The source's labels in its order, read with the list itself so every
   * card shows them; empty for a source without labels, as Local is, and
   * then absent from the wire.
   */
  labels?: IssueLabel[];
  author: string | null;
  assignees: string[];
}
/**
 * Another task, named by its key and by the id this task's source shows for it.
 */
export interface TaskRef {
  key: string;
  id: string | null;
}
/**
 * GitHub's `completed` of `total` sub-issues and the sub-issues themselves.
 */
export interface TaskSubIssues {
  total: number;
  completed: number;
  items: TaskSubIssue[];
}
/**
 * One sub-issue, by the key a pull request's closing reference names it with.
 */
export interface TaskSubIssue {
  key: string;
  id: string | null;
  title: string;
  open: boolean;
}
/**
 * What a pull request is on the wire. The head commit, the repository and
 * the closed time stay off it: only the core compares them.
 */
export interface PullRequest {
  closing_issues: IssueReference[];
  title: string;
  checks: PullRequestChecks;
  number: number;
  head_branch: string;
  base_branch: string;
  url: string;
  badge: PullRequestBadge;
  /**
   * Present only for a `review` badge, and only to pick its colour.
   */
  review: ReviewDecision | null;
  is_draft: boolean;
  merged_at_unix_ms: number | null;
  /**
   * The card's `PR 열림` milestone (PRD
   * pr-card-and-session-record-redesign B5).
   */
  created_at_unix_ms: number | null;
  updated_at_unix_ms: number | null;
  state: PrState;
  work: PullRequestWork;
  reference: ChangeRequestRef | null;
}
/**
 * The GitHub values the PRs tool's list and the card read beyond the
 * badge, checks and review: see [`PullRequestSnapshot::work`].
 */
export interface PullRequestWork {
  author: string | null;
  author_is_bot: boolean;
  /**
   * The signed-in account wrote it; `None` while the account is unknown.
   */
  mine: boolean | null;
  merge_state: MergeState;
  review_requests: ReviewRequest[];
  asked_of_me: ReviewAsk;
  /**
   * The checks of an open pull request that failed, by name, and how many
   * are still running: the second line's `✗ <name>` and `CI · N`.
   */
  failed_checks: PrFailedCheck[];
  pending_checks: number;
  /**
   * The open head's complete GitHub rollup; absent when it was not read.
   */
  check_counts?: PrCheckCounts;
  /**
   * Its place in the base branch's merge queue.
   */
  queue: MergeQueuePlace;
  /**
   * When the latest review request on it was made, which `리뷰 · N시간째`
   * counts from.
   */
  review_requested_at_unix_ms: number | null;
  /**
   * Each reviewer and where they stand, approvals and change requests
   * first; `None` while the facts query has not answered for an open pull
   * request, which the screen draws as nothing rather than as nobody
   * (PRD pr-review-status B15). Settled pull requests have none.
   */
  reviewers: PrReviewer[] | null;
  /**
   * Reviewers past [`PR_REVIEWER_LIMIT`] or past GitHub's page, counted
   * only (`+N`).
   */
  reviewers_more: number;
  /**
   * The approvals the base branch requires, from its rulesets or its
   * classic protection, whichever asks more (D-07). `None` when review is
   * not required or the count could not be read: no `n/m` is drawn then
   * (D-05).
   */
  required_approvals: number | null;
}
/**
 * One person or team a review was asked of.
 */
export interface ReviewRequest {
  kind: ReviewRequestKind;
  name: string;
}
/**
 * The record's top state (D-10): the last turn that was not stopped by a
 * usage limit, and the limit's line when the newest turn was.
 */
export interface RecordStatus {
  end: LabelEnd;
  line: string;
  at_unix_ms: number;
  limited: string | null;
  /**
   * The current flow's pull requests, when all of them settled after
   * that turn (PRD session-record-fact-status D-01, B2): shown in place
   * of its line.
   */
  settled: PrSettlement | null;
}
/**
 * A View a session record's session, or one of its descendants, opened:
 * one tile of the record's 결과물 gallery (PRD session-docs-and-assistant
 * D-40). It names the View by the checkout that holds it, and carries only
 * what Hide already holds about it: an open document's first lines, never
 * a read or a capture made for the tile.
 */
export interface RecordView {
  device_id: string;
  /**
   * The checkout whose View list holds it.
   */
  checkout_path: string;
  display_id: string;
  kind: DisplayKind;
  /**
   * Its name as its tab says it.
   */
  label: string;
  path: string;
  url?: string;
  /**
   * The kind of the file its editor tab holds; absent while none does.
   */
  document_kind?: DocumentKind;
  /**
   * The first lines of the text document its editor tab holds, each cut
   * to a bounded length; empty for anything else.
   */
  lines?: string[];
  /**
   * The session of the record's tree that opened it.
   */
  session: WorkSession;
}
/**
 * `남은 것`'s read with the checkout it was read for: a nested worktree's
 * folder lies inside its primary checkout's, so the view matches the
 * checkout, never a folder prefix.
 */
export interface RemainsSnapshot {
  workspace_id: string;
  checkout_id: string;
  /**
   * The checkout these entries describe. A view that renders entries under
   * a different root than it asked about would be lying about whose
   * changes it is showing, so the root travels with them.
   */
  root_path: string | null;
  /**
   * The working tree's own changes: what `git status` reports.
   */
  entries: ChangedFileSnapshot[];
  /**
   * What commits on this branch changed since [`Self::base_branch`].
   * Separate from `entries` because they answer different questions - what
   * is not saved yet, and what this branch is - and the view shows them as
   * two groups for that reason.
   */
  committed: ChangedFileSnapshot[];
  /**
   * What the committed group is measured against. Absent for a plain
   * folder and for a repository whose base could not be resolved, in which
   * case the committed group is not shown at all.
   */
  base_branch: string | null;
  selected_path: string | null;
  /**
   * Which group the selection is in. A path can appear in both groups and
   * its two diffs are different, so the group is part of the selection.
   */
  selected_committed: boolean;
  diff: ChangedFileDiffSnapshot | null;
  /**
   * The diff of every visible View display that shows one (PRD S7 A5):
   * one per distinct file and group among the front Workspace's
   * area-active displays. Empty, and absent from the wire, in a shell
   * without View areas.
   */
  diffs?: DiffSnapshot[];
  /**
   * Why there is nothing to list. Present whenever the reader could not
   * produce entries, so an empty list is never mistaken for "no changes".
   */
  unavailable_reason: string | null;
  /**
   * The reason above is only that Git finds no repository for this
   * folder: nothing for the operator to repair, so the Explorer draws no
   * mark for it and the reason goes to the diagnostic log (issue 570).
   */
  not_a_repository?: boolean;
  /**
   * Why the latest read of this checkout failed while the entries above,
   * from the last read that succeeded, are still shown: they may be out of
   * date, and the next read replaces them (S5.5 B22).
   */
  stale_reason: string | null;
}
/**
 * A pull request with the repository it is in (D-7): two repositories of
 * one mission may each have a `#12`.
 */
export interface RepoPr {
  repo: string;
  number: number;
}
/**
 * The one repository clone Add a project started, and how far it got.
 *
 * One slot, like `TaskOperationSnapshot`: a second clone while one runs is
 * refused, and the same URL and folder sent again joins the one running.
 * The URL is not here, because it can carry credentials; `host` is what the
 * shell shows. `phase` is `cloning`, `cancelling`, then `finished` (the
 * folder is registered through `create_workspace`), `failed` with the
 * `failure` code the shell words, or `cancelled`.
 */
export interface RepositoryClone {
  id: number;
  /**
   * The machine the clone runs on and its project is registered on.
   */
  device_id: string;
  host: string;
  /**
   * The new folder's full path, `parent` and the name the URL gives.
   */
  path: string;
  phase: string;
  /**
   * Git's own stage, `Receiving objects` and the like, once it names one.
   */
  stage: string | null;
  percent: number | null;
  /**
   * `CloneFailure::code` of a failed clone (`authentication`, `not_found`,
   * `git`, ...); its sentence is the diagnostic log's.
   */
  failure: string | null;
  /**
   * Git's own last `fatal:` line, credentials removed, when `failure` is
   * `git`: the shell quotes it as what Git said.
   */
  git_line: string | null;
}
/**
 * A session's list, worst first, then the highest number.
 */
export interface SessionPulls {
  pulls: SessionPull[];
  /**
   * Pull requests past [`PULL_LIMIT`], counted and not listed.
   */
  omitted?: number;
}
export interface SessionRecord {
  session: WorkSession;
  title: string;
  fallback_title: string;
  native_title: string | null;
  /**
   * The name a person gave the session, in Hide or in the agent, as
   * `session_names::shown` chooses it.
   */
  manual_title: string | null;
  state: string | null;
  cwd: string | null;
  project: string | null;
  repository: string | null;
  path: string | null;
  started_at_unix_ms: number | null;
  ended_at_unix_ms: number | null;
  /**
   * The last substantive turn and a limit's badge (D-10, B10).
   */
  status: RecordStatus | null;
  /**
   * Questions and decisions waiting on the operator (D-12).
   */
  asks: MissedWork[];
  /**
   * The current flow's questions Hide AI folded, oldest first, each with
   * its reason (`MissedStatus::Folded`).
   */
  folded_asks: MissedWork[];
  /**
   * Oldest first; the last is the current flow (D-03).
   */
  flows: WorkFlow[];
  /**
   * Requests the cap dropped from this session (B30).
   */
  omitted_requests: number;
  /**
   * This session's and every descendant's outputs, newest first.
   */
  outputs: WorkOutput[];
  /**
   * The `PR` section: this session's pull requests first, then one group
   * per direct child holding its whole subtree's (B18). The runtime lays
   * them from the session's one list (`agent_state::work::family`), the
   * list its rows draw; the ledger never reads or writes them.
   */
  pr_groups: PrGroup[];
  /**
   * Pull requests of that list past its cap, the count its row's list
   * leaves out too.
   */
  pr_omitted?: number;
  /**
   * The session's own plan as its map draws it, kept after the session
   * ends (PRD hide-plan B9, B21).
   */
  plan?: PlanView;
  children: SessionRecord[];
}
/**
 * One goal flow (D-03, D-05): the requests sent while it was open, placed
 * by time, and for a past flow the result of its turns (D-11).
 */
export interface WorkFlow {
  id: string;
  name: string;
  at_unix_ms: number;
  /**
   * Oldest first, letters included.
   */
  requests: WorkRequest[];
  /**
   * The lines that are requests: letters do not count.
   */
  request_count: number;
  result: FlowResult | null;
}
/**
 * One message a session was sent, as its record keeps it. A letter (a
 * Hide envelope, or the doorbell's `🦉` line) names its sender and is no
 * request of the operator's (D-18, D-19).
 */
export interface WorkRequest {
  offset: number;
  at_unix_ms: number;
  /**
   * The words as the record shows them: an attachment's path is counted
   * in `images` instead, and a `/goal` command's name in `goal_command`.
   */
  text: string;
  author: WorkAuthor;
  images: number;
  /**
   * The label's one-line summary; absent until an analysis gave one.
   */
  summary: string | null;
  /**
   * For a reply to the agent's question, which question it answers.
   */
  answers: string | null;
  letter_from: string | null;
  /**
   * The same words sent again within [`REPEAT_WINDOW_MS`], this one
   * included; 1 for one message.
   */
  count: number;
  /**
   * The offsets of the later copies merged into this line, so a History
   * hit or a missed line on one of them finds it.
   */
  repeats?: number[];
  goal_command: boolean;
}
export interface WorkOutput {
  kind: string;
  repository: string;
  number: number;
  title: string;
  url: string;
  state: string;
  stale: boolean;
  last_read_at_unix_ms: number | null;
  created_at_unix_ms: number;
  source: WorkSession;
  source_name: string;
}
export interface SessionRecordSection {
  session: WorkSession | null;
  loading: boolean;
  failure: string | null;
  record: SessionRecord | null;
  /**
   * The Views the record's session and its descendants opened, the one
   * looked at last first, at most `RECORD_VIEWS` (PRD
   * session-docs-and-assistant D-40). The runtime keeps them with the
   * View lists; the ledger never reads them.
   */
  views?: RecordView[];
  /**
   * The Views past that cap, counted so the gallery's `+N` stays exact.
   */
  views_omitted: number;
}
/**
 * A total order even when devices/providers reuse a native session id.
 */
export interface SessionSearchCursor {
  at_unix_ms: number;
  device_id: string;
  agent: string;
  session_id: string;
}
export interface SessionSearchHit {
  session: WorkSession;
  title: string;
  matched: string;
  at_unix_ms: number;
  cwd: string | null;
  project_root: string | null;
  /**
   * Current core/archival evidence, never the last recorded native state.
   */
  status: SessionSearchStatus;
  matches: SessionSearchMatch[];
  match_count: number;
  request_count: number;
}
export interface SessionSearchMatch {
  kind: SessionSearchKind;
  text: string;
  at_unix_ms: number;
  request_offset: number | null;
}
export interface SessionSearchOptions {
  request_id: string | null;
  device_id: string | null;
  project_root: string | null;
  agent: string | null;
  since_unix_ms: number | null;
  until_unix_ms: number | null;
  status: SessionSearchStatus | null;
  include_titles: boolean;
  include_flows: boolean;
  cursor: SessionSearchCursor | null;
}
export interface SessionWorkSearch {
  query: string;
  options: SessionSearchOptions;
  loading: boolean;
  failure: string | null;
  results: SessionSearchHit[];
  next_cursor: SessionSearchCursor | null;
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
 * One user-initiated task whose blocking work runs outside the runtime mutex.
 *
 * The shell observes this receipt to keep a sheet locked, focus a created
 * pane, or show the exact failed step. A single slot also makes a repeated
 * submission idempotent while an operation is in flight.
 */
export interface TaskOperation {
  id: number;
  /**
   * The device the task runs on; `None` is this machine. Its paths and
   * pane are that device's.
   */
  device_id: string | null;
  kind: string;
  phase: string;
  repository_root: string | null;
  branch: string | null;
  base_branch: string | null;
  path: string | null;
  pane_id: string | null;
  agent_kind: string | null;
  /**
   * Why the task failed, as a code the web words (`task_operation.*`,
   * `agent_start.*`, `checkout_purpose.*`, a start reason); the core's
   * own sentence goes to the `task_operation.failed` diagnostic.
   */
  failure: string | null;
  /**
   * How starting `agent_kind` in the created pane went, kept apart from
   * the creation itself: `starting`, `started`, `failed`, or `unknown`
   * when the engine did not answer and the pane has to be looked at. `None`
   * when the task started no agent.
   */
  agent_phase: string | null;
  /**
   * Why the agent did not start, when `agent_phase` is `failed` or
   * `unknown`: a code the start surfaces word (`agent_start.*`, or a
   * session check's own code), never a sentence.
   */
  agent_reason: string | null;
  /**
   * The last line of the pane's screen for an `agent_start.shell_starting`
   * failure, quoted as the terminal showed it.
   */
  agent_line: string | null;
  /**
   * The id the start surface sent with the request, so it follows its own
   * task and never another window's or phone's.
   */
  request_id?: string;
}
export interface ViewAreaSnapshot {
  id: string;
  active: string | null;
  displays: ViewDisplaySnapshot[];
}
/**
 * One display: which document it shows and whether it can show it now.
 */
export interface ViewDisplaySnapshot {
  id: string;
  /**
   * The editor tab (document buffer) it shows: set while `open`, and for
   * an `unavailable` display whose unavailable tab exists.
   */
  tab_id: string | null;
  path: string;
  label: string;
  kind: DisplayKind;
  committed: boolean | null;
  preview: boolean;
  state: ViewDisplayState;
  /**
   * Why a `waiting` or `unavailable` display shows no document.
   */
  reason: string | null;
  /**
   * A browser display's address and its page's title (issue 155); absent
   * for a file or a diff, and the title until the page reports one.
   */
  url?: string;
  title?: string;
  /**
   * A browser display's load stamp: a larger one than the host last
   * loaded asks it to load `url` again. Zero for a file or a diff.
   */
  load?: number;
  /**
   * The agent that last opened it (PRD view-opener-feedback D-03);
   * absent for a View the operator opened.
   */
  opener?: ViewOpener;
  /**
   * The operator's comments on it that are not sent, and of those the
   * ones whose letter expired (B14, B29).
   */
  comments?: number;
  not_delivered?: number;
  /**
   * An agent opened it and the operator has not looked at it since (PRD
   * unseen-agent-views B10): its tab wears the 볼 것 mark.
   */
  unseen?: boolean;
  /**
   * An outside file's grant, name and viewer (PRD outside-path-in-hide);
   * absent for every other kind. The window whose desktop host holds the
   * grant draws the file; every other window draws only its name.
   */
  external?: ExternalFile;
  /**
   * A card tab's card (PRD lane-desk-pair-view D-13); absent for every
   * other kind. The screen draws the card from the snapshot's sections,
   * as it does wherever the card shows.
   */
  card?: DetailItem;
  /**
   * The pane of the agent this desk tab belongs to (PRD lane-desk-pair-view
   * B24, D-41): an agent's View its opener's pane now, a card its owner's
   * (the record's or plan's session, a mission's Conductor, the agent that
   * made a pull request); absent for what the operator opened. Pair view
   * takes this pane to the left and folds another agent's tabs by it.
   */
  owner_pane?: string;
  /**
   * A file that is an image the operator pasted into a terminal
   * (`attachments::is_clipboard_wire_path`): its tab and path line name
   * it so, never by its request's file name.
   */
  pasted?: boolean;
  /**
   * A file's path below the home folder of the machine it is on, as
   * `~/<names>`, which the path line shows for a file outside the
   * checkout; absent outside that home and for every other kind.
   */
  home_relative?: string;
  /**
   * The checkout a file of Desk's desk is of (PRD desk-own-desk D-10);
   * absent on a Workspace's View and on a page or a card.
   */
  origin?: ViewOrigin;
}
/**
 * A View's opener as the screen shows it: its name and logo, and the pane
 * it is in now, found by its terminal and session, never by a pane id
 * (D-23, B40).
 */
export interface ViewOpener {
  name: string;
  provider: string;
  device_id: string;
  /**
   * The pane the agent is in now; absent while it is closed (B6).
   */
  pane_id: string | null;
  /**
   * Whether `Reopen and send` can start its session again (D-10).
   */
  resumable: boolean;
}
/**
 * The checkout a View of Desk's desk reads its file from: its machine and
 * its folder, the two that key a Workspace.
 */
export interface ViewOrigin {
  device_id: string;
  path: string;
}
export interface ViewComment {
  id: string;
  /**
   * The displays of the layout it shows on.
   */
  display_ids: string[];
  kind: DisplayKind;
  path: string;
  url?: string;
  committed?: boolean;
  anchor: ViewCommentAnchor;
  note: string;
  shot: boolean;
  changed: boolean;
  not_delivered: boolean;
  revision?: string;
  /**
   * The group it is sent with, `""` for a View no agent opened.
   */
  group: string;
  /**
   * Its place in its group's letter, from 1 (B11).
   */
  number: number;
}
/**
 * A rectangle: CSS pixels in a page's document for a browser comment, or
 * fractions of a page box (0 to 1) for an image or PDF region, so a zoom
 * keeps it on the same content (B13).
 */
export interface ViewRect {
  x: number;
  y: number;
  width: number;
  height: number;
}
/**
 * The operator's comments on the front Workspace's Views and where their
 * Send stands (PRD view-opener-feedback). Absent while there is nothing.
 */
export interface ViewFeedback {
  /**
   * The open comments on the Views the layout shows, with their text.
   */
  comments: ViewComment[];
  /**
   * Every recipient with open comments in this checkout, those on closed
   * Views included (B30).
   */
  groups: ViewFeedbackGroup[];
  /**
   * The Views the layout shows that a live agent opened, one row per
   * thing shown (B8).
   */
  opened: OpenedView[];
  /**
   * The last Send of this checkout, while the screen says it.
   */
  send?: ViewFeedbackSend;
  /**
   * The comment the last delete removed, which Undo brings back (B43).
   */
  deleted?: string;
}
export interface ViewFeedbackGroup {
  /**
   * The recipient's key, `""` for comments on Views no agent opened,
   * whose Send asks for a recipient (B18).
   */
  key: string;
  recipient?: ViewOpener;
  comments: number;
  views: number;
  not_delivered: number;
  /**
   * The displays of the layout that hold some of its comments.
   */
  display_ids: string[];
}
/**
 * Where a Send stands (B21, B27, B28, B20).
 */
export interface ViewFeedbackSend {
  request_id: string;
  state: ViewFeedbackSendState;
  count: number;
  /**
   * The recipient's name.
   */
  to: string;
  /**
   * The recipient's pane, for Go to pane.
   */
  pane_id?: string;
  /**
   * The device a Send waits for, or whose cap or copy failed, by name.
   */
  device?: string;
  reason?: ViewFeedbackSendReason;
  at_unix_ms: number;
}
/**
 * The front Workspace's View areas (PRD S7): the tree the shell draws, the
 * area in use, and the caps a split or an open is refused at.
 */
export interface ViewLayoutSnapshot {
  root: ViewNode;
  active_area: string;
  limits: ViewLimitsSnapshot;
  display_count: number;
}
export interface ViewSplitSnapshot {
  id: string;
  axis: SplitAxis;
  ratio: number;
  first: ViewNode;
  second: ViewNode;
}
export interface ViewLimitsSnapshot {
  areas: number;
  depth: number;
  displays: number;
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

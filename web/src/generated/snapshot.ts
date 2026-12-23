/* Generated from contracts/snapshot-types.schema.json. */

/**
 * An account's identity: the value set into the agent's account variable,
 * as set, or none for the default. Two profiles with one key are one account.
 */
export type AccountKey =
  | "default"
  | {
      folder: string;
    }
  | {
      name: string;
    };
/**
 * How far an added agent's test is.
 */
export type AddedAgentTest = "passed" | "failed" | "pending" | "untested";
/**
 * Why Hide did not test an added agent.
 */
export type AddedAgentUntested = "bot_off" | "program_missing" | "switched_off" | "no_acp";
/**
 * Why the pane menu's Sleep agent or Fork cannot run now, as a code the web
 * words; the English `detail` is for the log and a refused request's diagnostic.
 */
export type AgentActionRefusal =
  | ("asleep" | "working" | "waiting_for_you")
  | "unsupported"
  | "core_machine_only"
  | "unknown_activity"
  | "no_conversation";
/**
 * What a tone says; a shell maps each to its own color.
 */
export type StatusToneKind = "warning" | "working" | "success" | "news" | "subtle";
/**
 * The mark a row draws: whose move is next (docs/status-model.md, One
 * meaning across surfaces). It is one decision for the row's own mark and
 * for every count of marks, so a badge that stands for folded rows says what
 * opening them would show. The shell draws the shape and its colour; no
 * surface draws a mark of its own.
 */
export type RowMark = "turn" | "going" | "waiting" | "done" | "unread" | "quiet" | "unknown" | "asleep" | "look";
/**
 * The status of one agent as a code, never as a sentence: the screen chooses
 * the word in the operator's language, and `english` is the word for output
 * that is not a screen (the project context an agent reads).
 */
export type AgentStatusCode =
  | ("question" | "approval" | "working" | "done" | "idle" | "unknown" | "sleeping" | "waking" | "sleep_failed")
  | "error"
  | "starting"
  | "waiting"
  | "unfinished"
  | "stopped"
  | "attached";
/**
 * The four groups the sidebar reads top to bottom.
 */
export type AgentGroup = "needs_you" | "done" | "working" | "seen";
/**
 * What a reserved group is kept for.
 */
export type GroupRole = "desk";
export type AgentStartState = "pending" | "failed" | "ready";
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
 * What a row of a relation is to the pull request's checkout.
 */
export type RelationTag = "here" | "parent";
/**
 * A whole folder, or one checkout of a project.
 */
export type PlaceKind = "folder" | "checkout";
/**
 * Where a task stands, in the order the 태스크 list draws it (B4, B9):
 * Needs You, 막힘, 일하는 중 (working, then waiting), 끝남, 다시 볼 것 (PRD
 * revisit-group D-01), then the folded 쉬는 중 and 정리할 것.
 */
export type TaskState = ("needs_you" | "blocked" | "working" | "waiting" | "done") | "revisit" | "resting" | "cleanup";
/**
 * The group of the 태스크 list a task stands in, in the order the list
 * draws them (status-marks D-22, B32): 내 차례 (a question, an approval or a
 * block), 읽을 것, 다시 볼 것 (PRD revisit-group D-01), 작업 중 (a working task,
 * then one that waits on proven work), then the folds 쉬는 중 and 정리할 것.
 * The one rule every list of tasks is cut by: the desktop's 태스크 list reads
 * it off each card (`web/src/taskList.ts`) and the phone's list off the same
 * cards (`phone::project`), so the two never place a task apart.
 */
export type TaskGroup = "needs_you" | "done" | "revisit" | "working" | "resting" | "cleanup";
export type CloseDecision =
  | {
      action: "status_unknown";
      label: string;
    }
  | {
      action: "confirm";
    }
  | {
      action: "close";
    };
/**
 * Whether closing a pane stops work.
 */
export type CloseStopState = "active" | "unknown" | "quiet";
/**
 * How a row stands in the tree a close would take with it.
 */
export type SubtreeState = "working" | "unknown" | "waiting" | "unread" | "quiet";
/**
 * The group of the PR list a pull request stands in, as the list reads.
 */
export type PrGroupId = "needs_you" | "working" | "blocked" | "waiting" | "drafts" | "bots" | "merged";
/**
 * Why a row is drawn as a folded line inside its group, never counted.
 */
export type PrFold = "team" | "old";
/**
 * Why a pull request stands where it does.
 */
export type PrReasonKind =
  | "merge"
  | "update"
  | "assign_reviewer"
  | "assign_reviewer_optional"
  | "review"
  | "team_review"
  | "reply"
  | "check"
  | "working"
  | "conflict"
  | "failed"
  | "changes"
  | "ci"
  | "waiting_review"
  | "draft"
  | "queued"
  | "merged"
  | "checking"
  | "unjudged";
/**
 * How a Git checkout stands, by the first that holds.
 */
export type CheckoutMark = "changed" | "unpushed" | "removable" | "clean";
export type PeerUpdate =
  | "there"
  | "here"
  | "here_asked"
  | "there_asked"
  | "updating"
  | "update_not_reached"
  | "update_rolled_back"
  | "update_busy"
  | "update_failed"
  | "update_none_newer"
  | "update_check_failed"
  | "update_download_failed"
  | "update_not_installed"
  | "update_install_failed"
  | "update_unconfirmed";
/**
 * What a row asks of the operator now, in the order the view draws its
 * groups (D-06).
 */
export type RequestVerb =
  ("working" | "idle") | "answer" | "blocked" | "fix" | "review" | "stopped" | "result" | "waiting";
/**
 * What a tree's first line asks of the operator.
 */
export type AgentTreeTurn = "question" | "review";
/**
 * Where a sleeping agent stands.
 */
export type AgentSleepState = ("sleeping" | "waking") | "failed";
/**
 * Why an agent was put to sleep, kept only where its row says it.
 */
export type SleepCause = "memory_pressure";
/**
 * What a wait waits on (D-02).
 */
export type MissionWaitTarget =
  | {
      pr: number;
    }
  | {
      branch: string;
    }
  | {
      ci: number;
    }
  | {
      mission: string;
    }
  | {
      node: {
        mission: string;
        node: string;
      };
    }
  | {
      memory: MemoryAsk;
    }
  | {
      run: RunAsk;
    };
export type MemoryAsk = true | string;
/**
 * The value of a machine's reading a memory wait could not read.
 */
export type MemoryUnread = "level" | "available";
/**
 * A wait's last run, which the screens show where its target is named:
 * when it ended and how. Memory only (`runtime/wait_runs.rs`).
 */
export type RunSeen = {
  at_unix_ms: number;
} & RunSeen1;
export type RunSeen1 =
  | {
      ended: "exited";
      code: number | null;
    }
  | {
      ended: "timed_out";
    }
  | {
      ended: "not_run";
    };
/**
 * Why a quiet row is waiting rather than finished or stopped.
 */
export type AgentWait = "children" | "background" | "reply" | "checks" | "subagents";
/**
 * Where an answer came from (B31).
 */
export type AnswerSource = "banner" | "conversation";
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
 * The two steps only a person can take (D-03); any other word is refused,
 * so a judgement call still goes to the parent as a letter.
 */
export type HumanKind = "auth" | "permission" | "install";
/**
 * A question the core asks on an agent's row for it, sent as what it is
 * rather than as words, so each shell, the bell and the phone say it in
 * their own language (hide-plan B14).
 */
export type AskSubject =
  | {
      cause: "plan_review";
      steps: number;
    }
  | {
      cause: "mission_decision";
      line: string;
      views?: number;
    }
  | {
      cause: "mission_attention";
      node: string;
      reason: MissionAttentionReason;
      unmet?: number;
    }
  | {
      cause: "input_unconfirmed";
      input: InputKind;
      spent: boolean;
      held: boolean;
    }
  | {
      cause: "human_turn";
      id: string;
      kind: HumanKind;
      place: string;
      device?: string;
    }
  | {
      cause: "open_ask";
      id: string;
      line: string;
      quote?: string;
    }
  | {
      cause: "child_unanswered";
      child: string;
      answer_here?: boolean;
    }
  | {
      cause: "screen";
      asks: ScreenAsks;
    };
/**
 * Why a node waits on someone to look (PRD mission-node-simple D-04): the
 * one `!` its card carries, and the line its hover and the operator's
 * item say.
 */
export type MissionAttentionReason =
  | "merged_unproven"
  | "worker_ended"
  | "pr_closed"
  | "unplanned_pr"
  | "conductor_failed"
  | "wake_refused"
  | "close_refused"
  | "human_gate"
  | "not_started"
  | "warning_stood"
  | "wait_stood"
  | "ci_failed"
  | "mission_cancelled"
  | "node_dropped"
  | "wait_expired";
/**
 * What was typed, for the notice and the row: a spawn's brief or a letter.
 */
export type InputKind = "brief" | "letter";
/**
 * What the screen a rule matches asks of a person, when it is a stop only
 * a person ends: a key of Hide's own, not of the copied grammar, read by
 * Hide alone, and a value it does not know is refused. A start that has
 * not registered names the folder trust question and the sign-in screen,
 * and a row stopped on any of them says which, in the operator's language.
 */
export type ScreenAsks = "folder_trust" | "sign_in" | "another_account" | "refused_send" | "usage_limit";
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
 * A Hide Bot conversation a find reads in place of the open session's
 * (`session_thread_find` with `bot`): one thread's replies, `{"thread": n}`,
 * or one bot's room of posts, `{"room": "<bot>"}`.
 */
export type BotConversation =
  | {
      thread: number;
    }
  | {
      room: string;
    };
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
 * What deleting the branch with the folder loses.
 */
export type BranchLoss =
  | {
      code: "commits";
      count: number;
      base: string | null;
    }
  | {
      code: "not_merged";
    }
  | {
      code: "unknown";
    };
/**
 * A layer Hide will empty.
 */
export type CacheLayer = "build_cache" | "dependencies";
export type Cause =
  ("parent_blocked" | "draft" | "child_blocked" | "observer_unconfirmed") | "input_unconfirmed" | "human_turn";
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
 * Why a GitHub read failed, as a code the screen words (the reason stays
 * `gh`'s own stderr, which is data).
 */
export type GithubFailureCategory =
  ("not_installed" | "not_logged_in" | "no_github_remote" | "network_or_rate_limit") | "outdated";
/**
 * The questions a project's pull request read asks beside the list itself
 * (issue #1189). The list alone decides whether the read succeeds; one of
 * these failing leaves the judgments derived from it unknown.
 */
export type ExtraQuery = "account" | "review_requests" | "merge_queue" | "reviews";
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
 * The source of the one-line checkout purpose chosen by the core.
 *
 * The shell uses this only for presentation tone. Resolution stays here so
 * every surface reads the same fallback order instead of reconstructing it.
 */
export type CheckoutPurposeOrigin = "token" | "branch_description" | "agent_title" | "pull_request_title";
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
/**
 * How a pull request stands against its base, GitHub's `mergeStateStatus`
 * (PRD work-tab-pr-lens D-20). A value this build does not know reads as
 * `Unknown`, which keeps the pull request where it was.
 */
export type MergeState = ("unknown" | "clean" | "has_hooks" | "dirty" | "behind" | "blocked" | "draft") | "unstable";
export type ReviewRequestKind = "user" | "team";
/**
 * Whether a review was asked of the signed-in account.
 */
export type ReviewAsk = "unknown" | "none" | "direct" | "team";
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
 * Where one reviewer of an open pull request stands (PRD pr-review-status
 * B2, B6): their latest submitted review, or `Requested` while a review is
 * still asked of them, which wins over an earlier review (D-13).
 */
export type PrReviewerState = ("changes_requested" | "approved" | "requested") | "commented" | "dismissed";
/**
 * Why a worktree cannot be deleted at all.
 */
export type DeletionBlock =
  | {
      code: "main";
    }
  | {
      code: "locked";
      name: string;
      reason: string;
    }
  | {
      code: "ignored_scan_unavailable";
    };
/**
 * One warning badge in the deletion confirmation.
 */
export type DeletionWarning =
  | {
      code: "uncommitted";
      files: number;
    }
  | {
      code: "nested";
    }
  | {
      code: "base";
    }
  | {
      code: "status_unknown";
    }
  | {
      code: "unmerged";
      ahead: number;
    }
  | {
      code: "not_pushed";
    }
  | {
      code: "ignored_repositories";
      count: number;
    };
/**
 * Why a session is not connected to Hide.
 */
export type PaneConnectionReason =
  | "codex_shared_server"
  | "started_before_hide"
  | "setup_needed"
  | "update_agent"
  | "session_unreadable"
  | "in_background";
/**
 * What a Reopen of a not connected pane is doing.
 */
export type PaneReopenSnapshot =
  | {
      state: "pending";
    }
  | {
      state: "failed";
      reason: PaneReopenFailure;
    };
export type PaneReopenFailure = "start_refused" | "session_gone" | "codex_unread" | "agent_busy" | "end_refused";
/**
 * The kinds of tab a strip holds.
 */
export type StripTabKind = "engine" | "file" | "diff" | "session";
/**
 * Where a [`ChoiceValue`] came from. A screen shows a picked value as the
 * session's, a replied one beside the default it ran as, and a recorded one
 * as the default alone: the session wrote it down, and no reply has shown
 * it ran yet.
 */
export type ChoiceFrom = "picked" | "replied" | "recorded";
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
 * A profile's stable id: what a start, an agent's record and a project's
 * choice name it by, kept when the profile is renamed.
 */
export type ProfileId = string;
/**
 * How far the mission goes (D-04, D-05): up to ready pull requests or
 * branches, or through the merge into main.
 */
export type MissionScope = "pr" | "merge";
/**
 * How strongly the Conductor has a mission's nodes checked: which nodes
 * get a review or a run-it check, which the Conductor follows by `hide
 * mission help`, and how many review rounds a node gets
 * (`Strength::review_rounds`), which Hide counts. A mission from before it
 * counts as `Normal`.
 */
export type MissionStrength = "fast" | "normal" | "thorough";
/**
 * Which way a mission's map runs: the work a node waits on above it
 * (`down`), or to its left (`across`), for a mission whose many
 * independent nodes would draw one row too wide to read.
 */
export type MissionMapFlow = "down" | "across";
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
 * Why a find stopped short.
 */
export type FindUnavailable = "unavailable" | "record_changed";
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
 * Where a request that answers with something stands.
 */
export type RequestPhase = "working" | "ready" | "failed";
/**
 * What a search found.
 */
export type SearchKind = "pr" | "issue";
/**
 * Why the file cannot be given (B5, B29).
 */
export type GlobalInstructionUnusable = "too_large" | "unreadable";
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
 * Where a 마무리 맡기기 press stands.
 */
export type HandOffState = "sending" | "sent" | "failed";
/**
 * Why a node stands in the safety net (PRD letters-missions-simplify D-23,
 * B15): its raise, or else a standing cell only its Conductor moves (a
 * stopped worker, a failed outside node). The card's row words this typed
 * fact in the operator's language.
 */
export type HeldReason = MissionAttentionReason | MissionHeldCellReason;
/**
 * A standing cell that is not a raise, as the card names it.
 */
export type MissionHeldCellReason = "warning_stopped" | "warning_review_fails";
/**
 * Whether a pane's waiting words go at its agent's rests
 * (`input_queue_state`).
 */
export type InputQueueState = "waiting" | "paused";
/**
 * Why a line did not go, drawn under it while the line is paused (B23,
 * B24).
 */
export type InputQueueFailure = "uncertain" | "device_unreachable" | "file_missing" | "refused";
/**
 * Why `되돌리기` could not bring a cleared line back: the waiting line would
 * hold too much.
 */
export type QueueRefusal = "queue_full" | "queue_files_full";
/**
 * Where keys sent against a creation request stand: kept until the engine
 * answers, following the pane the engine named, or dropped.
 */
export type InputRequestState = "pending" | "ready" | "discarded";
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
export type LandingProof =
  | {
      by: "merged";
    }
  | {
      by: "in_main";
      commit: string;
    }
  | {
      by: "outside";
    };
export type LayoutDirection = "right" | "down";
export type LayoutNode =
  | {
      pane_id: string;
      type: "pane";
    }
  | {
      direction: LayoutDirection;
      ratio: number;
      first: LayoutNode;
      second: LayoutNode;
      type: "split";
    };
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
 * Who linked a View to the decision, as its row names it.
 */
export type LinkedViewBy = "conductor" | "worker";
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
 * Where a mission stands. A cancelled mission is an end that nothing
 * reopens (D-51); a done one reopens on a further instruction or a change
 * to one of its pull requests (D-12, D-39).
 */
export type MissionStatus = ("planning" | "running" | "done" | "cancelled") | "merge_wait";
/**
 * The kinds of node, each finished by its own rule (D-15; PRD node-presets
 * D-01): a code node (`change`) leaves a branch; a general node leaves a
 * line, and its `preset` says what kind of work it is; a waiting node
 * waits on something outside its own work that Hide judges (PRD core-wait
 * D-02, D-18): a pull request, its CI, a branch, another mission or that
 * mission's node (`waits::WaitTarget`). A plan and a book from before name
 * it `external` and are read as `wait`.
 *
 * A book or a plan written before general nodes names `research` or
 * `verify` here: a book is read as a general node with that preset
 * (`convert_old_kinds`), a plan as `PlanKind` names it.
 */
export type MissionNodeKind = "change" | "general" | "wait";
/**
 * What a general node's work is (PRD node-presets D-02), the defaults it
 * starts with read from its row of `PRESETS`.
 */
export type MissionNodePreset = "research" | "verify" | "deploy";
/**
 * One entry of a node's `depends_on`, written as the plan wrote it: another
 * node, `<node>`, met once that node is done, or one finish line of it,
 * `<node>:<line>`, met once that line is met, or the node is done
 * (`Mission::dependency_met`). A node key has no `:`, so each text reads one
 * way, and a plan of plain keys reads and writes as it did.
 */
export type MissionDependency = string;
/**
 * A node's state, one of three the map shows (PRD mission-node-simple
 * D-01, D-16): waiting to start, in progress (writing code, CI, review and
 * the merge wait alike), done; and left out by a replan. What waits on
 * someone is the node's `attention`, never a state of its own.
 */
export type MissionNodeStatus = ("planned" | "working" | "done") | "dropped";
/**
 * Why a node cannot start, derived from its dependencies (D-46, B51).
 */
export type MissionBlocked = "upstream_dropped";
/**
 * How a change node reaches main (D-16).
 */
export type MissionDelivery = "pr" | "direct";
export type Runtime = "running" | "asleep" | "closed" | "background" | "ended";
/**
 * Where a node's work is on its way to main; none for a node that never
 * goes there (research, a verify node, a change with no pull request or
 * branch to follow), one not done, and a pull request closed unmerged.
 */
export type MissionLanding =
  | {
      state: "landed";
      proof: LandingProof;
    }
  | {
      state: "left";
      action: MissionLandingAction;
    }
  | {
      state: "unread";
      action: MissionLandingAction;
    };
export type MissionLandingAction = "merge" | "join";
export type MissionCriterionKind = ("review" | "verify") | "own" | "check" | "ci" | "defect" | "human";
export type MissionCriterionState = "open" | "pass" | "fail" | "skipped";
/**
 * Who recorded a line (D-23).
 */
export type MissionRecordedRole = ("worker" | "checker" | "conductor" | "hide") | "operator";
/**
 * How several checkers decide one line (D-07).
 */
export type MissionCheckRule = "all" | "majority";
/**
 * Where the operator's answer to a human gate came from (PRD
 * mission-human-gate D-21): the decision card, the phone, or the
 * Conductor's pane, where it relays the operator's words.
 */
export type MissionGateVia = "card" | "phone" | "pane";
/**
 * When a node's gate asks the operator (PRD node-presets D-06): once the
 * Conductor shows its screens or the node's own lines are met, before its
 * CI and checkers (`end`, the gate of PRD mission-human-gate, as the
 * operator decided 2026-11-14), or before its work starts, once every node
 * it depends on is done (`start`).
 */
export type MissionGateWhen = "start" | "end";
/**
 * How a wait failed.
 */
export type MissionWaitOutcome = "closed_unmerged" | "ci_failed" | "mission_cancelled" | "node_dropped" | "expired";
/**
 * A verify node's result (PRD mission-plan-visibility B33).
 */
export type MissionVerdict = "pass" | "fail";
/**
 * Where one step stands (D-03). A dropped step counts as finished for the
 * steps below it (D-26) and is left out of the count (D-25).
 */
export type PlanStepStatus = "planned" | "working" | "done" | "dropped";
/**
 * What a step leaves behind, drawn as the tail of its card (D-02).
 */
export type PlanOutput = "pr" | "file" | "none";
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
 * Where a handed step's current attempt stands, as its child's letters and
 * its end say (D-07, D-22): working, its success report came, it sent a
 * `block`, or its pane closed for good without a report.
 */
export type PlanDelegationState = "working" | "reported" | "blocked" | "closed";
/**
 * Whether the operator's review is still awaited (D-04): a plan put up
 * with `--ask` is proposed until the agent records the operator's answer
 * with `hide task approve`.
 */
export type PlanReview = "approved" | "proposed";
/**
 * Who a node waits on (D-02, D-05).
 */
export type MissionAttentionTo = "conductor" | "operator";
/**
 * What the operator chose for a node that waits on them (B15, B16).
 */
export type MissionOperatorAction = "done" | "drop" | "attach" | "leave" | "resume" | "hand_back";
/**
 * What Hide itself did to a node last (D-07, D-15): the card's small Hide
 * mark and the panel's line.
 */
export type MissionHideAction = "done" | "attached" | "woke";
/**
 * Why Hide woke a sleeping worker (D-13).
 */
export type MissionFixReason = "ci_failed" | "conflict" | "changes_requested";
/**
 * What a node's warning is about (with-hide/hide-private#552): a sign that
 * its worker is stuck, for its Conductor to judge whether to hand the node
 * to a fresh worker. A warning goes to the Conductor alone, never to the
 * operator, and is no attention: it waits on no one's choice.
 */
export type MissionWarningKind = "review_fails" | "stopped";
/**
 * Why a node's worker stopped, as its agent's hook reported the turn's
 * end: the provider refused it for the account's usage limit, or failed or
 * refused it otherwise (an API error). `line` is the agent's own first line
 * for it, a limit's reset time included when the agent gave one. A stop
 * with no cause has none of these.
 */
export type MissionStopCause =
  | {
      kind: "limit";
      line: string;
    }
  | {
      kind: "error";
      line: string;
    };
/**
 * Who or what a mission node waits on now, decided once by the
 * mission's view (`runtime::missions`) so `hide mission show`'s list, its
 * node and the map's card read the same answer.
 */
export type MissionWaitingOn =
  | {
      kind: "attention";
      to: MissionAttentionTo;
      reason: MissionAttentionReason;
    }
  | {
      kind: "decision";
    }
  | {
      kind: "blocked";
    }
  | {
      kind: "nodes";
      keys: MissionDependency[];
    }
  | {
      kind: "start";
    }
  | {
      kind: "worker";
    }
  | {
      kind: "review";
    }
  | {
      kind: "verify";
    }
  | {
      kind: "ci";
    }
  | {
      kind: "merge";
    }
  | {
      kind: "below";
      node: string;
    }
  | {
      kind: "target";
      target: MissionWaitTarget;
    }
  | {
      kind: "conductor";
    };
/**
 * Whether a node in progress is worked now (with-hide/hide-private#680):
 * its worker works, its worker rests and the node waits on someone
 * (`waiting_on`, said beside it), Hide put its worker to sleep (PRD
 * letters-missions-simplify B23: a sleep, not a wait), its worker stopped with no one to wait
 * on (`mission_health::stopped_worker`), since when and why, or no worker
 * stands for it (`mission_health::worker_gone`), since when a warning
 * judgment first saw it, absent before one did.
 */
export type MissionNodeWork =
  | {
      state: "working";
    }
  | {
      state: "waiting";
      on: MissionWaitingOn;
    }
  | {
      state: "asleep";
    }
  | {
      state: "stopped";
      cause: MissionStopCause | null;
      since_unix_ms: number;
    }
  | {
      state: "no_worker";
      since_unix_ms?: number;
    };
/**
 * Where a node's gate stands, derived from its line and the open decision
 * (D-09), never stored apart.
 */
export type MissionGateState = "ahead" | "open" | "passed";
export type MissionMergeBy = "operator" | "conductor";
export type MissionMergeStep = "ahead" | "due" | "merged";
/**
 * Where the operator's answer is (B26, B28): accepted and not yet tried,
 * waiting for the Conductor's turn, or typed without the engine confirming it
 * arrived, kept until the operator sends it again. A typed answer takes
 * its decision away, so it has no state of its own.
 */
export type MissionAnswerState = "sending" | "waiting" | "unconfirmed";
/**
 * Why a waiting answer is not typed yet, in the words the operator can act
 * on: the Conductor works, the operator's own typing is in its input, the
 * quiet period after either, or a menu of its own waits; every other wait ends on its own and has no word.
 * `Forced` is the press of `지금 보내기`, until the doorbell types it or
 * finds text in the input and gives the earlier reason back.
 */
export type MissionAnswerHold = ("working" | "typing" | "approval" | "other" | "forced") | "recent";
/**
 * Why the operator's last answer from the banner did not reach the
 * Conductor (B28, B39).
 */
export type MissionAnswerFailure =
  "conductor_gone" | "device_disconnected" | "answers_pending" | "send_failed" | "session_unreadable";
/**
 * What the operator does to let held letters through, for the holds only
 * the operator ends, in the order one is named when a recipient's letters
 * wait for more than one (PRD letters-missions-simplify D-05, B14). A pane
 * Hide cannot reach, another conversation in it, or bells the agent did
 * not take are Hide's to settle (the agent's end hands its letters on, a
 * wake or a later turn takes them), never the operator's.
 */
export type MissionLettersHeldFor = "approval" | "draft" | "unreadable";
/**
 * The kind of one ask, which says what the operator does about it.
 */
export type MissionAskKind =
  "decision" | "takeover" | "safety_net" | "letters" | "attention" | "worker_blocked" | "human_turn" | "merge";
export type MissionEventKind =
  | ("pr_opened" | "pr_merged" | "reported" | "cancelled")
  | "planned"
  | "replanned"
  | "node"
  | "retried"
  | "landed"
  | "asked"
  | "answered"
  | "answer_undelivered"
  | "answer_unconfirmed"
  | "skipped"
  | "reopened"
  | "strength"
  | "hide"
  | "hide_closed"
  | "raised"
  | "raised_to_operator"
  | "resolved";
/**
 * Which sessions the map lights.
 */
export type OverviewGraphFocus = "all" | "turn" | "working" | "results";
/**
 * What the second row asks.
 */
export type PaneBandKind = "approval" | "answer" | "blocked" | "stopped" | "raised";
/**
 * What the operator does about one raised descendant, in the order a root
 * shows them: an approval first, then an answer, a confirmation, a draft.
 */
export type RaiseVerb = "approval" | "answer" | "confirm" | "draft";
/**
 * Where ⌘F's search went for an agent with its own find.
 */
export type PaneFindRoute = "agent" | "bar";
/**
 * Why a width-changing operation is refused by the pane floor.
 */
export type PaneFloorRefusal = "too_narrow" | "unmeasured";
export type PaneNoticeTone = "error" | "warning" | "muted";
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
 * Why a Project's suggestions cannot be read; the reason is in the
 * diagnostic log.
 */
export type SuggestionsUnavailable = "unregistered" | "unreadable";
/**
 * The tab's one line (D-44).
 */
export type SuggestionsStatus =
  "first_run_pending" | "investigating" | "none_today" | "not_investigated" | "idle" | "off";
/**
 * Whether the Hide AI agent can investigate (B19).
 */
export type SuggestionsAi = "ready" | "not_ready";
/**
 * The GitHub connection the CI and review signals and the pull request
 * watch rest on (D-41).
 */
export type SuggestionsGithub = "connected" | "missing";
/**
 * How many suggestions the operator wants (D-09, D-10).
 */
export type SuggestionQuantity = "few" | "normal" | "many";
/**
 * How a raised suggestion is applied (D-28): the operator confirms each,
 * or Hide opens its pull request or issue by itself. Hide never merges.
 */
export type SuggestionApplyMode = "confirm" | "auto_pr";
/**
 * Where a record came from (D-04, D-19, D-23, D-30, D-45). Each is read
 * from one of the two places ⚙ switches (B5, D-52).
 */
export type SuggestionSignal =
  | "failed_tool"
  | "agent_wait"
  | "correction"
  | "label_missed"
  | "improvement"
  | "check_failed"
  | "change_request"
  | "repeated_request"
  | "memory_ignored";
export type SuggestionSignalUnavailable = "no_github" | "memory_off" | "analysis_off";
/**
 * Where a row comes from: a notebook line, or a Memory card's way into
 * the repository's documents, which this tab took over (D-02).
 */
export type SuggestionSource = "notebook" | "memory";
/**
 * Which of the tab's three groups a row is in (D-07).
 */
export type SuggestionGroup = "choose" | "applying" | "applied";
/**
 * A row's mark (D-37).
 */
export type SuggestionState = "new" | "my_turn" | "hide_ai_working" | "watching" | "effective" | "applied";
/**
 * What a line's fix is delivered as (D-15, D-50): a pull request when the
 * place to fix is a file in the repository, an issue when the cause is
 * outside it or a CI problem's place is not known yet.
 */
export type SuggestionOutcome = ("pr" | "issue") | "local";
export type SuggestionHold = "github_needed" | "auto_pr_unreviewed";
export type SuggestionEvidenceKind = "session" | "pr";
/**
 * What slowed an agent at an improvement point (D-55).
 */
export type SuggestionImprovementKind = "no_doc" | "searched_again" | "wrong_guess" | "tool_friction";
/**
 * How a memory reached the session that ignored it (B15).
 */
export type SuggestionGiven = "index" | "body";
export type SuggestionAttemptPhase =
  | "merged"
  | "starting"
  | "working"
  | "ready"
  | "merging"
  | "syncing"
  | "pr_open"
  | "ci_failed"
  | "failed"
  | "issue_open";
/**
 * What GitHub said of a ready branch's base: it takes a direct push, it
 * takes pull requests only, or it has not said (unread, not answered to
 * this account, or no GitHub).
 */
export type SuggestionBranchPush = "allowed" | "pr_only" | "unknown";
/**
 * What an attempt's agent is asked to do on its branch (PRD
 * hide-ai-branch-first-apply D-01, D-06, B12).
 */
export type SuggestionAttemptPurpose = "branch" | "pr" | "rebase";
/**
 * Why a press on a global instruction line wrote nothing (B5, B8-B10,
 * B29), as the row says it.
 */
export type SuggestionLocalFailure =
  "no_room" | "too_large" | "unreadable" | "changed" | "edited" | "write_failed" | "evidence_unconfirmed" | "bad_line";
/**
 * One place of the recent place order (`UiStateSnapshot::recent_places`):
 * somewhere the operator works and comes back to, which committing its
 * Ctrl+Tab row brings to the front. A list screen (the Overview, the mission
 * or automation table) is where the operator picks a place, not one.
 */
export type RecentPlace =
  | {
      kind: "pane";
      pane_id: string;
    }
  | {
      kind: "mission";
      mission_id: string;
    }
  | {
      kind: "automation";
      automation_id: string;
    }
  | {
      kind: "desk";
      bot: string;
      thread?: number;
    };
/**
 * What became of the local branch after its worktree was removed.
 */
export type RemovalBranch = "deleted" | "kept" | "remains";
/**
 * How a worktree removal ended, or why it stopped
 * (docs/LOCALIZATION.md, Translation boundary).
 */
export type RemovalNotice =
  | {
      code: "removed";
      branch: RemovalBranch;
    }
  | {
      code: "stopped";
      stop: RemovalStop;
      panes_closed: boolean;
    }
  | {
      code: "still_running";
      programs: RunningProgram[];
    }
  | {
      code: "pane_appeared";
    }
  | {
      code: "changed_while_closing";
    }
  | {
      code: "close_failed";
    }
  | {
      code: "host_failed";
      panes_closed: boolean;
      reason: string | null;
    }
  | {
      code: "result_unknown";
    }
  | {
      code: "worker_unavailable";
    };
/**
 * Why the host stopped a confirmed worktree removal, as a code the delete
 * dialog words (docs/LOCALIZATION.md, Translation boundary).
 */
export type RemovalStop =
  | {
      code: "registration_unreadable";
    }
  | {
      code: "not_registered";
    }
  | {
      code: "main";
    }
  | {
      code: "locked";
      name: string;
      reason: string;
    }
  | {
      code: "identity_changed";
    }
  | {
      code: "holds_base";
    }
  | {
      code: "nested";
    }
  | {
      code: "state_unreadable";
    }
  | {
      code: "changed";
      files: number;
    }
  | {
      code: "ignored_repositories";
      names: string[];
    }
  | {
      code: "ignored_list_changed";
    }
  | {
      code: "not_moved_back";
      path: string;
    }
  | {
      code: "git_refused";
    }
  | {
      code: "still_there";
    };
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
 * Why a thread's record could not be read, the one line the screen words
 * beside `터미널로` (B27; `session_thread_failure`).
 */
export type SessionThreadFailure = "no_record" | "refused";
/**
 * What a `hide` command made.
 */
export type ThreadPart =
  | {
      kind: "plan";
    }
  | {
      kind: "spawn";
      name: string | null;
      intent: string | null;
      agent_id: string | null;
    }
  | {
      kind: "letter";
      to: string | null;
      body: string | null;
      letter_kind: string | null;
      reply_to: string | null;
    }
  | {
      kind: "view";
      view: ThreadViewKind;
      target: string;
      view_id: string | null;
    }
  | {
      kind: "mission";
      mission: string | null;
    };
export type ThreadViewKind = "browser" | "file" | "diff";
/**
 * What became of the words the thread's input box sent
 * (`session_thread_input_state`).
 */
export type ThreadInputState = "sending" | "sent" | "queued" | "refused";
/**
 * Where the read of the page before the oldest one stands
 * (`session_thread_older`).
 */
export type SessionThreadOlder = "idle" | "loading" | "failed";
/**
 * Whether the pane still runs the session the thread was opened for
 * (`session_thread_pane`). Input goes only to the same session.
 */
export type SessionThreadPane = "same" | "changed" | "gone";
/**
 * Where the thread's read stands.
 */
export type SessionThreadState = "ready" | "closed" | "loading" | "failed";
/**
 * Which list the sidebar shows under its head (PRD sidebar-task-lens
 * D-10): the projects tree or every task of the rail's device.
 */
export type SidebarLens = "projects" | "tasks";
/**
 * One movable top-level section of the sidebar (mission-170):
 * - `Shortcuts`: `바로가기` (Overview, Missions, Automations)
 * - `Bots`: `봇` (Hide Bot tiles)
 * - `List`: `목록` (Projects | Tasks switch and its list; cannot be hidden)
 */
export type SidebarSection = "shortcuts" | "bots" | "list";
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
 * Whether the pane's agent has a conversation reader and a usable session reference.
 */
export type ThreadCapability = "none" | "pending" | "ready";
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
/**
 * Why a WSL distribution cannot be connected.
 */
export type WslProblem = "setup_unfinished" | "wsl1";

export interface SnapshotTypes {
  AccountKey?: AccountKey;
  AddedAgent?: AddedAgent;
  AddedAgentTest?: AddedAgentTest;
  AddedAgentUntested?: AddedAgentUntested;
  AddedTalkSnapshot?: AddedTalkSnapshot;
  AgentActionRefusal?: AgentActionRefusal;
  AgentChip?: AgentChip;
  AgentGroup?: AgentGroup;
  AgentGroupSnapshot?: AgentGroupSnapshot;
  AgentGroupThreadSnapshot?: AgentGroupThreadSnapshot;
  AgentGroupsSnapshot?: AgentGroupsSnapshot;
  AgentProfileAnswer?: AgentProfileAnswer;
  AgentProfileAnswerState?: AgentProfileAnswerState;
  AgentProfileInstall?: AgentProfileInstall;
  AgentProfileLogin?: AgentProfileLogin;
  AgentProfileWire?: AgentProfileWire;
  AgentProfilesState?: AgentProfilesState;
  AgentRef?: AgentRef;
  AgentRelation?: AgentRelation;
  AgentRelationRow?: AgentRelationRow;
  AgentScope?: AgentScope;
  AgentSleep?: AgentSleep;
  AgentSleepAction?: AgentSleepAction;
  AgentSleepState?: AgentSleepState;
  AgentStartReceiptSnapshot?: AgentStartReceiptSnapshot;
  AgentStartState?: AgentStartState;
  AgentStatusCode?: AgentStatusCode;
  AgentTreeRow?: AgentTreeRow;
  AgentTreeScope?: AgentTreeScope;
  AgentTreeTurn?: AgentTreeTurn;
  AgentUpdate?: AgentUpdate;
  AgentWait?: AgentWait;
  AiFallback?: AiFallback;
  AiProfileModels?: AiProfileModels;
  AiProvider?: AiProvider;
  AiRefusal?: AiRefusal;
  AiWeekly?: AiWeekly;
  AnswerSource?: AnswerSource;
  ArchiveDetailSnapshot?: ArchiveDetailSnapshot;
  ArchiveEventSnapshot?: ArchiveEventSnapshot;
  ArchivedMember?: ArchivedMember;
  ArchivedPhase?: ArchivedPhase;
  ArchivedPullSnapshot?: ArchivedPullSnapshot;
  ArchivedResume?: ArchivedResume;
  ArchivedSession?: ArchivedSession;
  AskHuman?: AskHuman;
  AskSubject?: AskSubject;
  AsyncOperation?: AsyncOperation;
  BackgroundAi?: BackgroundAi;
  BacklogFailure?: BacklogFailure;
  BacklogItem?: BacklogItem;
  BacklogMissedKey?: BacklogMissedKey;
  BacklogOrigin?: BacklogOrigin;
  BacklogPhase?: BacklogPhase;
  BacklogUndo?: BacklogUndo;
  BotConversation?: BotConversation;
  BotThreadRef?: BotThreadRef;
  BranchDiff?: BranchDiff;
  BranchLoss?: BranchLoss;
  CacheLayer?: CacheLayer;
  Cause?: Cause;
  ChangeRequestRef?: ChangeRequestRef;
  ChangedDocumentWire?: ChangedDocumentWire;
  ChangedFileDiffSnapshot?: ChangedFileDiffSnapshot;
  ChangedFileSnapshot?: ChangedFileSnapshot;
  ChangedFileStatus?: ChangedFileStatus;
  ChangesSnapshot?: ChangesSnapshot;
  Checkout?: Checkout;
  CheckoutAgentSummary?: CheckoutAgentSummary;
  CheckoutMark?: CheckoutMark;
  CheckoutPurposeOrigin?: CheckoutPurposeOrigin;
  ChoiceFrom?: ChoiceFrom;
  CleanupCellResult?: CleanupCellResult;
  CleanupCellSkip?: CleanupCellSkip;
  CleanupInUse?: CleanupInUse;
  CleanupOutcome?: CleanupOutcome;
  CleanupProgress?: CleanupProgress;
  CleanupResultCode?: CleanupResultCode;
  CleanupRow?: CleanupRow;
  CloseDecision?: CloseDecision;
  CloseScope?: CloseScope;
  CloseStopRow?: CloseStopRow;
  CloseStopState?: CloseStopState;
  CloseStopWork?: CloseStopWork;
  CloseSubtree?: CloseSubtree;
  CloseSubtreeCounts?: CloseSubtreeCounts;
  CloseSubtreeRow?: CloseSubtreeRow;
  CodedFailure?: CodedFailure;
  CodexDaemonOff?: CodexDaemonOff;
  CodexDaemonOffFailure?: CodexDaemonOffFailure;
  ConductorCandidate?: ConductorCandidate;
  ConductorSettings?: ConductorSettings;
  DeletionBlock?: DeletionBlock;
  DeletionDiscard?: DeletionDiscard;
  DeletionGate?: DeletionGate;
  DeletionWarning?: DeletionWarning;
  DescendantCounts?: DescendantCounts;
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
  FindUnavailable?: FindUnavailable;
  FirstRun?: FirstRun;
  FirstRunChoices?: FirstRunChoices;
  FirstRunProjectForm?: FirstRunProjectForm;
  FirstRunStep?: FirstRunStep;
  FirstRunWay?: FirstRunWay;
  FlowResult?: FlowResult;
  FoldedLineage?: FoldedLineage;
  FoldedLineageRow?: FoldedLineageRow;
  ForkSource?: ForkSource;
  GithubFailureCategory?: GithubFailureCategory;
  GithubSearch?: GithubSearch;
  GithubSearchResult?: GithubSearchResult;
  GithubStatus?: GithubStatus;
  GlobalInstructionUnusable?: GlobalInstructionUnusable;
  GraphPlaceOfGraphProjectKey?: GraphPlaceOfGraphProjectKey;
  GraphPlaceOfGraphSessionKey?: GraphPlaceOfGraphSessionKey;
  GraphProjectKey?: GraphProjectKey;
  GraphScope?: GraphScope;
  GraphSession?: GraphSession;
  GraphSessionKey?: GraphSessionKey;
  GraphTeamFold?: GraphTeamFold;
  GroupRole?: GroupRole;
  HandOffState?: HandOffState;
  HeldReason?: HeldReason;
  HostAccess?: HostAccess;
  HostDeclaration?: HostDeclaration;
  HostOperation?: HostOperation;
  HumanKind?: HumanKind;
  InUse?: InUse;
  InUseCode?: InUseCode;
  InactiveCheckoutGroupSnapshot?: InactiveCheckoutGroupSnapshot;
  InactiveProjectGroup?: InactiveProjectGroup;
  IncomingTaskScope?: IncomingTaskScope;
  InputKind?: InputKind;
  InputQueue?: InputQueue;
  InputQueueCleared?: InputQueueCleared;
  InputQueueFailure?: InputQueueFailure;
  InputQueueLine?: InputQueueLine;
  InputQueueState?: InputQueueState;
  InputRequest?: InputRequest;
  InputRequestState?: InputRequestState;
  Issue?: Issue;
  IssueComment?: IssueComment;
  IssueDetail?: IssueDetail;
  IssueLabel?: IssueLabel;
  IssueLink?: IssueLink;
  IssueReference?: IssueReference;
  IssueSettings?: IssueSettings;
  IssueUpdateSnapshot?: IssueUpdateSnapshot;
  IssueWork?: IssueWork;
  KeptView?: KeptView;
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
  LandingProof?: LandingProof;
  LaunchProfile?: LaunchProfile;
  LayoutDirection?: LayoutDirection;
  LayoutNode?: LayoutNode;
  LineageStep?: LineageStep;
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
  LinkedView?: LinkedView;
  LinkedViewBy?: LinkedViewBy;
  LookAt?: LookAt;
  MachineAgentProfiles?: MachineAgentProfiles;
  MachineProfile?: MachineProfile;
  MachineProfileRefusal?: MachineProfileRefusal;
  MachineProfiles?: MachineProfiles;
  MachineProfilesState?: MachineProfilesState;
  MarkCounts?: MarkCounts;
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
  MemoryAsk?: MemoryAsk;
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
  MemoryUnread?: MemoryUnread;
  MergeQueuePlace?: MergeQueuePlace;
  MergeState?: MergeState;
  MissedKind?: MissedKind;
  MissedSource?: MissedSource;
  MissedStatus?: MissedStatus;
  MissedWork?: MissedWork;
  Mission?: Mission;
  MissionAnswer?: MissionAnswer;
  MissionAnswerFailure?: MissionAnswerFailure;
  MissionAnswerHold?: MissionAnswerHold;
  MissionAnswerState?: MissionAnswerState;
  MissionAskKind?: MissionAskKind;
  MissionAttention?: MissionAttention;
  MissionAttentionReason?: MissionAttentionReason;
  MissionAttentionTo?: MissionAttentionTo;
  MissionBlocked?: MissionBlocked;
  MissionBriefSnapshot?: MissionBriefSnapshot;
  MissionCheckRule?: MissionCheckRule;
  MissionChecker?: MissionChecker;
  MissionChecks?: MissionChecks;
  MissionConductor?: MissionConductor;
  MissionCriterion?: MissionCriterion;
  MissionCriterionKind?: MissionCriterionKind;
  MissionCriterionState?: MissionCriterionState;
  MissionDelivery?: MissionDelivery;
  MissionDependency?: MissionDependency;
  MissionEvent?: MissionEvent;
  MissionEventKind?: MissionEventKind;
  MissionEventsSnapshot?: MissionEventsSnapshot;
  MissionFixReason?: MissionFixReason;
  MissionGate?: MissionGate;
  MissionGateState?: MissionGateState;
  MissionGateVia?: MissionGateVia;
  MissionGateWhen?: MissionGateWhen;
  MissionHeldCellReason?: MissionHeldCellReason;
  MissionHeldLetters?: MissionHeldLetters;
  MissionHeldNode?: MissionHeldNode;
  MissionHideAction?: MissionHideAction;
  MissionHideMark?: MissionHideMark;
  MissionIssue?: MissionIssue;
  MissionLanding?: MissionLanding;
  MissionLandingAction?: MissionLandingAction;
  MissionLettersHeldFor?: MissionLettersHeldFor;
  MissionMapFlow?: MissionMapFlow;
  MissionMergeBy?: MissionMergeBy;
  MissionMergeStep?: MissionMergeStep;
  MissionNetParent?: MissionNetParent;
  MissionNode?: MissionNode;
  MissionNodeKind?: MissionNodeKind;
  MissionNodeLaunch?: MissionNodeLaunch;
  MissionNodeMerge?: MissionNodeMerge;
  MissionNodePr?: MissionNodePr;
  MissionNodePreset?: MissionNodePreset;
  MissionNodeRepo?: MissionNodeRepo;
  MissionNodeStack?: MissionNodeStack;
  MissionNodeStatus?: MissionNodeStatus;
  MissionNodeWait?: MissionNodeWait;
  MissionNodeWarning?: MissionNodeWarning;
  MissionNodeWork?: MissionNodeWork;
  MissionOperatorAction?: MissionOperatorAction;
  MissionOutside?: MissionOutside;
  MissionQuestion?: MissionQuestion;
  MissionRecordedRole?: MissionRecordedRole;
  MissionRepo?: MissionRepo;
  MissionReviewRounds?: MissionReviewRounds;
  MissionSafetyNet?: MissionSafetyNet;
  MissionScope?: MissionScope;
  MissionSkip?: MissionSkip;
  MissionStatus?: MissionStatus;
  MissionStopCause?: MissionStopCause;
  MissionStrength?: MissionStrength;
  MissionTurnAsk?: MissionTurnAsk;
  MissionVerdict?: MissionVerdict;
  MissionWaitOutcome?: MissionWaitOutcome;
  MissionWaitProgress?: MissionWaitProgress;
  MissionWaitTarget?: MissionWaitTarget;
  MissionWaitingOn?: MissionWaitingOn;
  MissionWarningKind?: MissionWarningKind;
  MissionWorker?: MissionWorker;
  MissionsSnapshot?: MissionsSnapshot;
  NodeProfile?: NodeProfile;
  OpenedView?: OpenedView;
  Opener?: Opener;
  OutputCreator?: OutputCreator;
  OverviewGraphChoices?: OverviewGraphChoices;
  OverviewGraphFocus?: OverviewGraphFocus;
  OverviewGraphLetter?: OverviewGraphLetter;
  OverviewGraphMetadata?: OverviewGraphMetadata;
  OverviewGraphParty?: OverviewGraphParty;
  OwnGroups?: OwnGroups;
  PageStill?: PageStill;
  PaneBand?: PaneBand;
  PaneBandAction?: PaneBandAction;
  PaneBandKind?: PaneBandKind;
  PaneChildren?: PaneChildren;
  PaneConnection?: PaneConnection;
  PaneConnectionReason?: PaneConnectionReason;
  PaneFind?: PaneFind;
  PaneFindOpened?: PaneFindOpened;
  PaneFindRoute?: PaneFindRoute;
  PaneFloor?: PaneFloor;
  PaneFloorRefusal?: PaneFloorRefusal;
  PaneFocusRequest?: PaneFocusRequest;
  PaneFork?: PaneFork;
  PaneHeader?: PaneHeader;
  PaneLayout?: PaneLayout;
  PaneNotice?: PaneNotice;
  PaneNoticeTone?: PaneNoticeTone;
  PaneReopenFailure?: PaneReopenFailure;
  PaneReopenSnapshot?: PaneReopenSnapshot;
  PaneRow?: PaneRow;
  PaneTurnRequest?: PaneTurnRequest;
  PartCause?: PartCause;
  PeerUpdate?: PeerUpdate;
  PeerUpdateLine?: PeerUpdateLine;
  PlaceKind?: PlaceKind;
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
  PrBoard?: PrBoard;
  PrBoardGroup?: PrBoardGroup;
  PrBoardIssue?: PrBoardIssue;
  PrBoardRow?: PrBoardRow;
  PrCard?: PrCard;
  PrCardFile?: PrCardFile;
  PrCardMerge?: PrCardMerge;
  PrCardPart?: PrCardPart;
  PrCardThread?: PrCardThread;
  PrChangeRequest?: PrChangeRequest;
  PrCheckCounts?: PrCheckCounts;
  PrFailedCheck?: PrFailedCheck;
  PrFeedback?: PrFeedback;
  PrFold?: PrFold;
  PrGroup?: PrGroup;
  PrGroupId?: PrGroupId;
  PrLink?: PrLink;
  PrLinkStep?: PrLinkStep;
  PrMergeMethod?: PrMergeMethod;
  PrReason?: PrReason;
  PrReasonKind?: PrReasonKind;
  PrReviewer?: PrReviewer;
  PrReviewerState?: PrReviewerState;
  PrSettlement?: PrSettlement;
  PrState?: PrState;
  PrWork?: PrWork;
  PrWrite?: PrWrite;
  PrWriteAction?: PrWriteAction;
  PrWriteFailure?: PrWriteFailure;
  ProfileField?: ProfileField;
  ProfileId?: ProfileId;
  ProfileReason?: ProfileReason;
  ProjectAddReceipt?: ProjectAddReceipt;
  ProjectAgentPresence?: ProjectAgentPresence;
  ProjectAsleepSnapshot?: ProjectAsleepSnapshot;
  ProjectDisk?: ProjectDisk;
  ProjectDiskLayers?: ProjectDiskLayers;
  ProjectGitCounts?: ProjectGitCounts;
  ProjectGitDot?: ProjectGitDot;
  ProjectIssues?: ProjectIssues;
  ProjectLinkSummary?: ProjectLinkSummary;
  ProjectMemory?: ProjectMemory;
  ProjectPrCounts?: ProjectPrCounts;
  ProjectStatus?: ProjectStatus;
  ProjectStray?: ProjectStray;
  ProjectSuggestions?: ProjectSuggestions;
  ProjectTasks?: ProjectTasks;
  ProjectTasksScope?: ProjectTasksScope;
  PullRequest?: PullRequest;
  PullRequestBadge?: PullRequestBadge;
  PullRequestChecks?: PullRequestChecks;
  PullRequestWork?: PullRequestWork;
  Purpose?: Purpose;
  QueueRefusal?: QueueRefusal;
  RaiseVerb?: RaiseVerb;
  RaisedAsk?: RaisedAsk;
  ReadPhase?: ReadPhase;
  RecentCheckout?: RecentCheckout;
  RecentClosed?: RecentClosed;
  RecentClosedNotice?: RecentClosedNotice;
  RecentClosedPending?: RecentClosedPending;
  RecentPlace?: RecentPlace;
  RecordStatus?: RecordStatus;
  RecordView?: RecordView;
  Recorded?: Recorded;
  RelationTag?: RelationTag;
  RemainsSnapshot?: RemainsSnapshot;
  RemovalBranch?: RemovalBranch;
  RemovalNotice?: RemovalNotice;
  RemovalStop?: RemovalStop;
  RepoPr?: RepoPr;
  RepositoryClone?: RepositoryClone;
  RepositoryOnScreen?: RepositoryOnScreen;
  RepositoryRef?: RepositoryRef;
  RequestPhase?: RequestPhase;
  RequestVerb?: RequestVerb;
  ReviewAsk?: ReviewAsk;
  ReviewDecision?: ReviewDecision;
  ReviewRequest?: ReviewRequest;
  ReviewRequestKind?: ReviewRequestKind;
  RowMark?: RowMark;
  RunAsk?: RunAsk;
  RunSeen?: RunSeen;
  RunningProgram?: RunningProgram;
  Runtime?: Runtime;
  ScopeBuckets?: ScopeBuckets;
  ScopeGroupCounts?: ScopeGroupCounts;
  ScopeGroupRows?: ScopeGroupRows;
  ScopeListed?: ScopeListed;
  ScopeMember?: ScopeMember;
  ScopePlace?: ScopePlace;
  ScopeRaised?: ScopeRaised;
  ScopeRequestGroup?: ScopeRequestGroup;
  ScopeRequestRow?: ScopeRequestRow;
  ScopeRequests?: ScopeRequests;
  ScopeSection?: ScopeSection;
  ScopeSectionRow?: ScopeSectionRow;
  ScopeTurns?: ScopeTurns;
  ScreenAsks?: ScreenAsks;
  ScreenIntro?: ScreenIntro;
  Sealed?: Sealed;
  SearchKind?: SearchKind;
  ServerEndpointSnapshot?: ServerEndpointSnapshot;
  SessionCheckoutFolds?: SessionCheckoutFolds;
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
  SessionThreadFailure?: SessionThreadFailure;
  SessionThreadFindSection?: SessionThreadFindSection;
  SessionThreadHistorySection?: SessionThreadHistorySection;
  SessionThreadInput?: SessionThreadInput;
  SessionThreadOlder?: SessionThreadOlder;
  SessionThreadPane?: SessionThreadPane;
  SessionThreadSection?: SessionThreadSection;
  SessionThreadState?: SessionThreadState;
  SessionWorkSearch?: SessionWorkSearch;
  SessionWorkSummary?: SessionWorkSummary;
  SettledState?: SettledState;
  SidebarLens?: SidebarLens;
  SidebarProject?: SidebarProject;
  SidebarSection?: SidebarSection;
  SidebarSections?: SidebarSections;
  SidebarTabName?: SidebarTabName;
  Skip?: Skip;
  SleepCause?: SleepCause;
  SleepWait?: SleepWait;
  SplitAxis?: SplitAxis;
  StatusTone?: StatusTone;
  StatusToneKind?: StatusToneKind;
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
  StrayHandOff?: StrayHandOff;
  StripTab?: StripTab;
  StripTabKind?: StripTabKind;
  SubIssueSnapshot?: SubIssueSnapshot;
  SubIssuesSnapshot?: SubIssuesSnapshot;
  SubagentCounts?: SubagentCounts;
  SubtreeState?: SubtreeState;
  SuggestionApplyMode?: SuggestionApplyMode;
  SuggestionAttemptPhase?: SuggestionAttemptPhase;
  SuggestionAttemptPurpose?: SuggestionAttemptPurpose;
  SuggestionAttemptSnapshot?: SuggestionAttemptSnapshot;
  SuggestionBasis?: SuggestionBasis;
  SuggestionBranch?: SuggestionBranch;
  SuggestionBranchFileSnapshot?: SuggestionBranchFileSnapshot;
  SuggestionBranchPush?: SuggestionBranchPush;
  SuggestionCountsSnapshot?: SuggestionCountsSnapshot;
  SuggestionDismissedSnapshot?: SuggestionDismissedSnapshot;
  SuggestionEscalationSnapshot?: SuggestionEscalationSnapshot;
  SuggestionEvidence?: SuggestionEvidence;
  SuggestionEvidenceKind?: SuggestionEvidenceKind;
  SuggestionGiven?: SuggestionGiven;
  SuggestionGlobalSnapshot?: SuggestionGlobalSnapshot;
  SuggestionGroup?: SuggestionGroup;
  SuggestionHold?: SuggestionHold;
  SuggestionImprovementKind?: SuggestionImprovementKind;
  SuggestionLocal?: SuggestionLocal;
  SuggestionLocalFailure?: SuggestionLocalFailure;
  SuggestionMemory?: SuggestionMemory;
  SuggestionOutcome?: SuggestionOutcome;
  SuggestionPlan?: SuggestionPlan;
  SuggestionQuantity?: SuggestionQuantity;
  SuggestionRow?: SuggestionRow;
  SuggestionSettings?: SuggestionSettings;
  SuggestionSignal?: SuggestionSignal;
  SuggestionSignalSetting?: SuggestionSignalSetting;
  SuggestionSignalUnavailable?: SuggestionSignalUnavailable;
  SuggestionSource?: SuggestionSource;
  SuggestionState?: SuggestionState;
  SuggestionWatchSnapshot?: SuggestionWatchSnapshot;
  SuggestionsAi?: SuggestionsAi;
  SuggestionsGithub?: SuggestionsGithub;
  SuggestionsSection?: SuggestionsSection;
  SuggestionsStatus?: SuggestionsStatus;
  SuggestionsUnavailable?: SuggestionsUnavailable;
  Tab?: Tab;
  TabAgent?: TabAgent;
  TabState?: TabState;
  Tally?: Tally;
  Task?: Task;
  TaskCardScope?: TaskCardScope;
  TaskGroup?: TaskGroup;
  TaskOperation?: TaskOperation;
  TaskOutDevice?: TaskOutDevice;
  TaskOutProject?: TaskOutProject;
  TaskRef?: TaskRef;
  TaskSource?: TaskSource;
  TaskState?: TaskState;
  TaskSubIssue?: TaskSubIssue;
  TaskSubIssues?: TaskSubIssues;
  TaskView?: TaskView;
  TemporaryProject?: TemporaryProject;
  TerminalPane?: TerminalPane;
  ThreadCapability?: ThreadCapability;
  ThreadChoice?: ThreadChoice;
  ThreadChoiceValue?: ThreadChoiceValue;
  ThreadFindHit?: ThreadFindHit;
  ThreadInputState?: ThreadInputState;
  ThreadLeftover?: ThreadLeftover;
  ThreadPage?: ThreadPage;
  ThreadPart?: ThreadPart;
  ThreadSession?: ThreadSession;
  ThreadSource?: ThreadSource;
  ThreadUpdate?: ThreadUpdate;
  ThreadViewKind?: ThreadViewKind;
  ToolWork?: ToolWork;
  TurnOutcome?: TurnOutcome;
  Unpushed?: Unpushed;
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
  ViewLink?: ViewLink;
  ViewNode?: ViewNode;
  ViewOpener?: ViewOpener;
  ViewOrigin?: ViewOrigin;
  ViewRect?: ViewRect;
  ViewReopen?: ViewReopen;
  ViewSplitSnapshot?: ViewSplitSnapshot;
  WorkAuthor?: WorkAuthor;
  WorkFlow?: WorkFlow;
  WorkOutput?: WorkOutput;
  WorkRequest?: WorkRequest;
  WorkSession?: WorkSession;
  Workspace?: Workspace;
  WorkspaceRegistration?: WorkspaceRegistration;
  WorkspaceRemovalGateSnapshot?: WorkspaceRemovalGateSnapshot;
  WorktreeAgentLine?: WorktreeAgentLine;
  WorktreeDisk?: WorktreeDisk;
  WorktreeNameSnapshot?: WorktreeNameSnapshot;
  WorktreeRemoval?: WorktreeRemoval;
  WorktreeRow?: WorktreeRow;
  WritePhase?: WritePhase;
  WslDistribution?: WslDistribution;
  WslProblem?: WslProblem;
}
/**
 * One agent a definition file adds, as Settings › Agents lists it.
 */
export interface AddedAgent {
  id: string;
  /**
   * Its definition's `name`.
   */
  name: string;
  /**
   * The operator's file's name in the agent folder; none for a file that
   * ships with Hide.
   */
  file: string | null;
  /**
   * That file's whole path on the core's machine, which 파일 열기 opens.
   */
  path: string | null;
  /**
   * How Hide Bot talks to it, for a file that names `[acp]`; none for
   * one that does not, which Hide Bot cannot talk to.
   */
  talk: AddedTalkSnapshot | null;
  /**
   * Hide Bot lists and starts it: on unless the operator switched it
   * off here, which the core's machine's kit record keeps
   * (`hide_kit::KitReport::added_off`); always on for one with no
   * `talk`, which has no switch.
   */
  on: boolean;
}
/**
 * How an added agent's test went: the same answer `hide agent catalog`
 * gives in its row's `acp`.
 */
export interface AddedTalkSnapshot {
  test: AddedAgentTest;
  /**
   * Why a `failed` test did not pass, in the agent's or the session's
   * own words; for an `untested` one, the program `program_missing`
   * names.
   */
  reason: string | null;
  /**
   * Why an `untested` one was not run, for the screen to word.
   */
  cause: AddedAgentUntested | null;
}
/**
 * One agent in a line of them: a pane header chip, a breadcrumb step's
 * sibling, or an Overview worktree row's agent.
 */
export interface AgentChip {
  tone: StatusTone;
  pane_id: string;
  /**
   * The short name the chip shows beside its mark.
   */
  label: string;
  /**
   * The checkout the child physically runs in. A pane header compares it
   * with its own checkout and shows the branch instead of the task title
   * only when they differ.
   */
  checkout_label: string | null;
  /**
   * The row's second line: the sentence the group chose, or nothing.
   */
  detail: string | null;
  /**
   * Whether the status word is drawn beside that sentence.
   */
  status_word_visible: boolean;
  agent_kind: string;
  demand: string;
  activity: string;
  emphasized: boolean;
  mark: RowMark;
  status_code: AgentStatusCode;
  /**
   * Whether this child is still delegated work. It lifts only when the
   * child's parent is gone and the child is a root again.
   */
  delegated: boolean;
}
/**
 * Semantic tone; a shell chooses its existing color token and opacity.
 */
export interface StatusTone {
  kind: StatusToneKind;
  read: boolean;
}
export interface AgentGroupSnapshot {
  id: string | null;
  name: string | null;
  tabs: string[];
  /**
   * A reserved group's role (`desk`), which the screens draw with that
   * surface's own mark; absent on the operator's own groups.
   */
  role?: GroupRole;
  /**
   * The bot a `desk` group is kept for, by id; the screens draw the bot's
   * face and read its name from Desk's bot list.
   */
  bot?: string;
  /**
   * A bot group's thread tabs, each drawn with its thread's number and
   * title; absent while it has none.
   */
  threads?: AgentGroupThreadSnapshot[];
}
/**
 * One thread's tab in its bot's group.
 */
export interface AgentGroupThreadSnapshot {
  thread: number;
  tab_id: string;
  /**
   * The thread's title, which names the tab wherever it is drawn; none
   * while Hide Bot's threads are unread, or for a thread it no longer has.
   */
  title?: string;
}
export interface AgentGroupsSnapshot {
  selected: string | null;
  groups: AgentGroupSnapshot[];
  drafts: string[];
  start_receipts: AgentStartReceiptSnapshot[];
}
/**
 * A start's identity and outcome. Prompts and ownership markers stay private.
 */
export interface AgentStartReceiptSnapshot {
  request_id: string;
  group_id: string | null;
  area_id: string;
  draft_tab_id: string | null;
  live_tab_id: string | null;
  pane_id: string | null;
  add_pane: boolean;
  state: AgentStartState;
  agent_kind: string | null;
  agent_phase: string | null;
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
 * A physical source occurrence. Pane identity alone cannot distinguish
 * duplicate reported rows that intentionally remain on physical lists.
 */
export interface AgentRef {
  pane_id: string;
  occurrence: number;
}
export interface AgentRelation {
  issues: string[];
  project_id: string;
  checkout_id: string;
  rows: AgentRelationRow[];
}
export interface AgentRelationRow {
  pane_id: string;
  occurrence: number;
  depth: number;
  tag: RelationTag | null;
  caption_parent: string | null;
}
/**
 * A scope carries both physical totals and Overview membership. The latter
 * uses the first checkout owner and deduplicates inside each project, as the
 * former web scope did; the checkout badge still uses its last-owner tally.
 */
export interface AgentScope {
  overview_needs_you: number;
  has_working: boolean;
  relations: {
    [k: string]: AgentRelation[];
  };
  listed: ScopeListed[];
  places: {
    [k: string]: ScopePlace;
  };
  places_live: boolean;
  tasks?: ProjectTasksScope;
  closes: {
    [k: string]: CloseScope;
  };
  prs: PrBoard;
  /**
   * A project's 현황 (PRD lane-two-columns B27-B38); absent elsewhere.
   */
  status?: ProjectStatus;
  /**
   * A Git checkout's mark, the one its project's dots use (B30); absent
   * on a project's or device's scope and while the worktree is unread.
   */
  git_mark?: CheckoutMark;
  raised: ScopeRaised[];
  /**
   * The missions that are their own Needs You item on a device's scope:
   * a node waits on the operator and no Conductor or worker row carries
   * it (PRD mission-node-simple D-19, B14), oldest first. Each is counted
   * in `overview_needs_you` and `groups.needs_you`, so the Overview, the
   * device rail and the sidebar's Needs You read one number.
   */
  mission_asks?: string[];
  /**
   * The automations that stopped for a person to fix, each its own
   * Needs You line on its machine's scope (PRD automations D-12, B23),
   * oldest first, counted as a mission's own ask is.
   */
  automation_asks?: string[];
  /**
   * The once automations whose run ended and waits for the operator to
   * open it (mission-104 O-4, `AutomationSnapshot::look_run`), each its
   * own line to read on its machine's scope, the one that ended first
   * first, counted in `groups.done` beside the finished agents: a result
   * to read is not the operator's turn (operator decision 2026-12-03).
   * No phone is pushed for them.
   */
  automation_looks?: string[];
  /**
   * The Hide Bot threads that ask the operator, by number, each its own
   * Needs You line on the scope of the machine that runs Hide Bot (PRD
   * hide-bot-threads D-29, B53, B54), in `desk_threads.asks`' order and
   * counted as an automation's ask is; no phone reads it.
   */
  desk_asks?: number[];
  /**
   * The Hide Bot threads that hold a finished reply no window has read,
   * by number, each its own line to read on the scope of the machine that
   * runs Hide Bot, in `desk_threads.reads`' order and counted in
   * `groups.done` beside the finished agents, as a session's finished
   * turn is (mission-132 bot-reads); never in Needs You nor pushed.
   */
  desk_reads?: number[];
  /**
   * Kept empty for older readers.
   *
   * @maxItems 0
   */
  connection_requests: unknown[];
  /**
   * The updates this machine asked of a paired machine that did not
   * happen, each its own Needs You line on the scope of the core's
   * machine. It never rings and no
   * phone reads it, since only this computer's Help can ask again
   * (with-hide/hide#3786).
   */
  peer_updates?: PeerUpdateLine[];
  /**
   * The group each of the lists above stands in, which its lines are
   * counted in and drawn in.
   */
  own_groups: OwnGroups;
  /**
   * How many lines 내 차례 lists: on a device's scope its `needs_you`
   * `raised` rows and the own lines `own_groups` puts there; on the
   * navigator's scope every device's together, the one number the app
   * icon shows (operator decision 2026-12-03).
   */
  needs_you_lines: number;
  owners: {
    [k: string]: string;
  };
  badge_total: number;
  rows: AgentRef[];
  total: number;
  overview_total: number;
  roots: AgentRef[];
  groups: ScopeGroupCounts;
  group_rows: ScopeGroupRows[];
  descendants: {
    [k: string]: number;
  };
  children: {
    [k: string]: string[];
  };
  marks: MarkCounts;
  sections: ScopeSection[];
  members: ScopeMember[];
  buckets: ScopeBuckets;
  turns: ScopeTurns;
  requests: ScopeRequests;
  folded: {
    [k: string]: FoldedLineage;
  };
  tree: AgentTreeScope;
  sidebar_tree: AgentTreeScope;
  global_tree: AgentTreeScope;
}
export interface ScopeListed {
  pane_id: string;
  device_id: string;
  device_label: string | null;
  remote: boolean;
  index: number;
}
export interface ScopePlace {
  project_id: string;
  checkout_id: string;
  kind: PlaceKind;
}
export interface ProjectTasksScope {
  cards: TaskCardScope[];
  incoming?: IncomingTaskScope[];
  /**
   * Cards whose root asks for the operator, blocked ones included and
   * resolved ones not.
   */
  needs_you: number;
  /**
   * The latest activity of the project's tasks, empty with none.
   */
  recency: string;
}
export interface TaskCardScope {
  /**
   * The root agent's pane.
   */
  root: string;
  state: TaskState;
  /**
   * The group it stands in (`TaskState::group`).
   */
  group: TaskGroup;
  /**
   * In `Resting` for an ask the operator read and has not answered: the
   * list stands it first under 쉬는 중 with a hollow `!`, as every list
   * leaves a read ask out of 내 차례 (operator decision 2026-11-23,
   * replacing needs-you-cleanup D-04 and D-10).
   */
  read?: boolean;
  /**
   * The time the task stands by in its group (`since`), which every list
   * of tasks orders it by (`Standing`); absent where its recency orders.
   */
  since_unix_ms?: number;
  /**
   * `작업 → PR → 검토 → 머지` filled up to here (1 to 4); absent for a
   * task that is only a conversation, with no worktree and no PR (B9).
   */
  stage?: number;
  /**
   * Every pane of the task on every device, the root first, then its
   * descendants breadth first.
   */
  members: string[];
  /**
   * This project's checkouts the task works in, the root's first.
   */
  checkouts: string[];
  out_devices?: TaskOutDevice[];
  out_projects?: TaskOutProject[];
  /**
   * The latest activity of any member.
   */
  recency: string;
}
/**
 * A device another one delegated part of the task to (`→ mini`).
 */
export interface TaskOutDevice {
  device_id: string;
  /**
   * The registered name; `None` names the core's own machine.
   */
  label: string | null;
  project_id: string;
  pane_ids: string[];
}
/**
 * Another project of the same device the task delegated to (`→ sasu`).
 */
export interface TaskOutProject {
  project_id: string;
  label: string;
}
/**
 * Work a root on another device delegated into this project, drawn dashed
 * on this device's Overview and never counted in it (B14, D-18).
 */
export interface IncomingTaskScope {
  root: string;
  root_device_id: string;
  root_device_label: string | null;
  root_project_id: string;
  /**
   * The panes of the task in this project, shallowest first.
   */
  pane_ids: string[];
}
export interface CloseScope {
  decision: CloseDecision;
  stop_work: CloseStopWork;
  subtree: CloseSubtree | null;
  subtree_all: CloseSubtree | null;
}
export interface CloseStopWork {
  rows: CloseStopRow[];
  unknown: number | null;
}
export interface CloseStopRow {
  pane_id: string;
  agent: boolean;
  label: string;
  state: CloseStopState;
}
export interface CloseSubtree {
  ids: string[];
  rows: CloseSubtreeRow[];
  counts: CloseSubtreeCounts;
  unknown: boolean;
  target_unknown: boolean;
}
export interface CloseSubtreeRow {
  pane_id: string;
  depth: number;
  target: boolean;
  state: SubtreeState;
}
export interface CloseSubtreeCounts {
  working: number;
  waiting: number;
  unread: number;
  unknown: number;
}
export interface PrBoard {
  rows: PrBoardRow[];
  groups: PrBoardGroup[];
  /**
   * Needs You rows that are not folded: the PRs tool's rail number
   * (D-17, D-26; sidebar-task-lens B29).
   */
  needs_you: number;
}
export interface PrBoardRow {
  number: number;
  group: PrGroupId;
  /**
   * `team` (a review asked of a team) or `old` (D-11, D-15): drawn as a
   * folded line inside the group and not counted.
   */
  fold: PrFold | null;
  reason: PrReason;
  /**
   * The pull request's live agents, most urgent first (B21).
   */
  agents: AgentRef[];
  /**
   * Whether Hide recorded at least one agent session making or working on
   * this pull request (`!pr.work.sessions.is_empty()`), even after its
   * agent finished or went idle.
   */
  by_agent: boolean;
  /**
   * The pane of the agent a `reply` or `check` reason is about.
   */
  agent_pane: string | null;
  /**
   * The checkout holding the pull request's branch, which a merged row's
   * `정리` acts on.
   */
  checkout_id: string | null;
  /**
   * Every checkout the pull request is the work of (D-19).
   */
  checkout_ids: string[];
  issue: PrBoardIssue | null;
}
/**
 * The second line's start (D-16), as a kind the web words and the values it
 * words it with. Times are instants, never durations, so time passing
 * republishes nothing.
 */
export interface PrReason {
  kind: PrReasonKind;
  name?: string;
  text?: string;
  count?: number;
  since_unix_ms?: number;
  base?: string;
}
export interface PrBoardIssue {
  key: string;
  label: string;
  url: string | null;
  task_key: string | null;
}
export interface PrBoardGroup {
  group: PrGroupId;
  numbers: number[];
}
export interface ProjectStatus {
  prs: ProjectPrCounts;
  git: ProjectGitCounts;
  /**
   * 흘린 것 (PRD project-panel-results D-05, B6-B8): the worktrees where
   * work ended unfinished, at most `STRAY_LIMIT`, the latest left first.
   */
  strays: ProjectStray[];
  /**
   * Every such worktree, the ones past `STRAY_LIMIT` included: the
   * rail's number.
   */
  strays_total: number;
}
/**
 * The open pull requests the PRs list holds, by where each stands (B29).
 * A draft counts in `open` and in no bar.
 */
export interface ProjectPrCounts {
  open: number;
  mergeable: number;
  failed: number;
  /**
   * Checks passed, a review still to come.
   */
  review: number;
  /**
   * Checks still running or not reported.
   */
  checking: number;
}
/**
 * The project's Git checkouts (B30).
 */
export interface ProjectGitCounts {
  worktrees: number;
  /**
   * Commits the primary checkout's upstream has that it does not; absent
   * while unread or with no upstream.
   */
  behind?: number;
  changed: number;
  unpushed: number;
  removable: number;
  /**
   * One mark per worktree, changed first, then unpushed, removable and
   * clean, at most `DOT_LIMIT`: the tile's dots. Every checkout carries
   * its own in its scope's `git_mark`, uncapped.
   */
  dots: ProjectGitDot[];
}
export interface ProjectGitDot {
  checkout_id: string;
  /**
   * `changed`, `unpushed`, `removable` or `clean`.
   */
  state: CheckoutMark;
}
/**
 * One worktree where nobody works or waits on the operator and something
 * is left: changes not committed, commits not pushed, or a pull request
 * whose CI failed (PRD project-panel-results D-05). A pull request a
 * reviewer only asked changes of is not one.
 */
export interface ProjectStray {
  checkout_id: string;
  branch: string | null;
  /**
   * The task that last worked here: its live row's name, else the
   * record's title for the session that last ran here (B6).
   */
  name?: string;
  /**
   * The live pane of the session that last worked here, which a press
   * brings forward and a hand-off writes to (B9, B11).
   */
  pane_id?: string;
  changed_files: number;
  unpushed: number;
  failed_pr?: number;
  /**
   * When work last happened here: the last row's change, the record's
   * end or the last commit (B6).
   */
  since_unix_ms?: number;
}
export interface ScopeRaised {
  group: AgentGroup;
  shown: AgentRef[];
  more: AgentRef[];
}
/**
 * An update this machine asked of a paired machine's app that did not
 * happen (with-hide/hide#3786): its own Needs You line on the scope of the
 * core's machine, the one way an update of another machine reaches 내 차례.
 * It stands until that machine updates or is asked again.
 */
export interface PeerUpdateLine {
  /**
   * The paired machine, by its device id.
   */
  device_id: string;
  name: string;
  /**
   * How it ended (`PeerUpdate::app_failed`).
   */
  update: PeerUpdate;
  /**
   * When this core first read it so.
   */
  since_unix_ms: number;
}
/**
 * The group each kind of a scope's own lines, the items with no agent row
 * to carry them, stands in: the one place it is decided (operator decision
 * 2026-12-03). The scope counts each list in the group named here and
 * publishes the table (`Scope::own_groups`, the phone's automations frame
 * for an automation's lines), so the desktop and the phone place each line
 * where its count stands.
 */
export interface OwnGroups {
  /**
   * A mission's own item: a node waits on the operator.
   */
  mission_asks: AgentGroup;
  /**
   * An automation stopped for a person to fix.
   */
  automation_asks: AgentGroup;
  /**
   * A once automation's ended run, a result to read.
   */
  automation_looks: AgentGroup;
  /**
   * A Hide Bot thread that asks.
   */
  desk_asks: AgentGroup;
  /**
   * A Hide Bot thread's finished reply not read yet, a result to read as
   * a session's finished turn is (mission-132 bot-reads).
   */
  desk_reads: AgentGroup;
  /**
   * Legacy group label for earlier windows.
   */
  connection_requests: AgentGroup;
  /**
   * An update this machine asked of a paired machine that did not happen.
   */
  peer_updates: AgentGroup;
}
export interface ScopeGroupCounts {
  needs_you: number;
  done: number;
  working: number;
  seen: number;
}
export interface ScopeGroupRows {
  group: string;
  rows: AgentRef[];
}
/**
 * How many rows draw each status mark (docs/status-model.md, The status
 * badge): the operator's turn, in progress, to read as finished, and to read
 * otherwise. A quiet row draws no mark and is counted in none.
 */
export interface MarkCounts {
  turn: number;
  going: number;
  done: number;
  unread: number;
}
export interface ScopeSection {
  group: string;
  rows: ScopeSectionRow[];
  count: number;
}
export interface ScopeSectionRow {
  pane_id: string;
  occurrence: number;
  depth: number;
  descendants: number;
}
export interface ScopeMember {
  pane_id: string;
  project_id: string;
  checkout_id: string;
}
export interface ScopeBuckets {
  turn: number;
  working: number;
  delegating: number;
  resting: number;
}
export interface ScopeTurns {
  question: number;
  approval: number;
  error: number;
  done: number;
}
export interface ScopeRequests {
  rows: ScopeRequestRow[];
  groups: ScopeRequestGroup[];
  counts: {
    [k: string]: number;
  };
  todo: number;
  answer: number;
}
export interface ScopeRequestRow {
  /**
   * Index into this scope's members; a pane can belong to two projects.
   */
  member: number;
  children: string[];
}
export interface ScopeRequestGroup {
  verb: RequestVerb;
  /**
   * Index into this scope's request rows, already in display order.
   */
  rows: number[];
}
export interface FoldedLineage {
  tiers: FoldedLineageRow[][];
  overflow: number;
  badge_descendants: number;
  badge_counts: DescendantCounts;
  badge_children: string[];
}
export interface FoldedLineageRow {
  key: string;
  candidates: string[];
  branch: string | null;
  pull_request: number | null;
  /**
   * The device the line's agents run on, by id, when it is not the
   * parent's; the shell names it in its language.
   */
  device_id: string | null;
}
/**
 * How many live descendants of a row are in each state the badge draws.
 *
 * Every count is a real count over rows the projection holds; a descendant
 * whose activity the engine reports as unknown is in none of them, because a
 * badge that cannot say what a child is doing has nothing to claim, and the
 * exclusion goes to the diagnostic log instead (PRD B7).
 */
export interface DescendantCounts {
  error: number;
  approval: number;
  question: number;
  working: number;
  done: number;
}
export interface AgentTreeScope {
  rows: AgentTreeRow[];
  visible_rows: AgentTreeRow[];
  shown: string[];
  more: number;
  needs_you: boolean;
  turn_kind: AgentTreeTurn | null;
}
export interface AgentTreeRow {
  pane_id: string;
  occurrence: number;
  depth: number;
}
/**
 * What a sleeping agent's row and pane say about it.
 */
export interface AgentSleep {
  state: AgentSleepState;
  /**
   * Why the last wake failed, in the operator's words; only on `failed`.
   */
  reason: string | null;
  /**
   * When the agent last changed state before it slept, for "Resuming the
   * conversation from <elapsed>".
   */
  since_unix_ms: number;
  /**
   * The agent's last progress sentence, kept from before it slept.
   */
  progress: string | null;
  /**
   * Why Hide put it to sleep, when its hover says so; absent otherwise.
   */
  cause?: SleepCause;
  /**
   * The open wait it sleeps on, the line under its row (PRD core-wait
   * D-15, B18); absent for an agent asleep with no wait.
   */
  wait?: SleepWait;
}
/**
 * The line under a sleeping agent's row: what it waits on and until when
 * (D-15, B18). A pull request or CI target carries its code host's
 * reference, so the row writes `#12` or `!12` as the host does.
 */
export interface SleepWait {
  target: MissionWaitTarget;
  until_unix_ms: number;
  reference?: ChangeRequestRef;
  /**
   * The value a memory target's machine cannot give now (its pressure
   * level, available memory or swap): it still waits, and the row says
   * which; the reason is in the diagnostic log.
   */
  unread?: MemoryUnread;
  /**
   * A run target's last run, while it has one.
   */
  last_run?: RunSeen;
  /**
   * A run target's command on one short line ([`RunAsk::short`]), the
   * one cut every list shows (operator decision d1).
   */
  run_short?: string;
}
/**
 * What a run wait runs: the command exactly as written, how long after a
 * run ends the next starts, and how long one run may take before it is
 * ended with everything it started.
 */
export interface RunAsk {
  command: string;
  every_secs: number;
  timeout_secs: number;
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
 * Whether the pane menu's Sleep agent can run now, and why not (PRD B15).
 */
export interface AgentSleepAction {
  available: boolean;
  reason: AgentActionRefusal | null;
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
export interface AiFallback {
  provider: string;
  /**
   * The profile of the agent it runs as; `None` is its built-in default.
   */
  profile: string | null;
  /**
   * `profile` is one its machine no longer lists (B21).
   */
  profile_missing: boolean;
  /**
   * The connected device it runs on; `None` is the core's own machine.
   */
  device: string | null;
  /**
   * The model it is asked for; empty is the CLI's default.
   */
  model: string;
}
/**
 * One profile's model list, beside its agent's built-in default's.
 */
export interface AiProfileModels {
  /**
   * The profile's id.
   */
  profile: string;
  /**
   * The profile's version this list was read for: a list of another
   * version than the profile's now is no list of it.
   */
  version: number;
  /**
   * The models the agent listed in the profile's environment. Empty when
   * they could not be read, which `models_unavailable_reason` says; the
   * screens then offer the agent's default list (B9).
   */
  models: string[];
  model_labels?: {
    [k: string]: string;
  };
  model_runs?: {
    [k: string]: string;
  };
  models_fixed: boolean;
  models_unavailable_reason: string | null;
  /**
   * The profile's sign-in as its agent's row says it
   * (`BackgroundAiProviderSnapshot::state`), read with the profile's own
   * account; `profile_missing` is a profile its machine no longer lists.
   */
  state: string;
  /**
   * The provider layer's own reason code, when the state carries one.
   */
  message: string | null;
  /**
   * Whether Runs on and Add agent offer the item (D-15).
   */
  selectable: boolean;
  /**
   * The weekly usage of the profile's own account; absent for a profile
   * with no figure of its own, which the usage limit never holds back.
   */
  weekly: AiWeekly | null;
  /**
   * The weekly figure is at or past the usage limit.
   */
  past_limit: boolean;
}
/**
 * One agent's weekly usage: the share spent and when the window resets.
 */
export interface AiWeekly {
  used_percent: number;
  /**
   * Unix milliseconds, when the agent said.
   */
  resets_at_ms: number | null;
}
export interface AiProvider {
  /**
   * The provider layer's own id, such as `codex`.
   */
  id: string;
  /**
   * The connected device this row's agent runs on; `None` is the core's
   * own machine (PRD wsl-device B11).
   */
  device_id: string | null;
  label: string;
  /**
   * The id the Agents tab and the logos key the same agent by: the kit's
   * adapter id (`claude-code`, `codex`, `grok`, `pi`, `omp`,
   * `antigravity`).
   */
  agent: string;
  /**
   * The availability class the provider layer reported: `ready`,
   * `needs_login`, `not_installed`, `unavailable`, `unsupported`, or
   * `unread` before it has been asked.
   */
  state: string;
  /**
   * The short words beside the provider's name. The core writes them; no
   * view builds a sentence out of `state`.
   */
  headline: string;
  /**
   * The provider layer's own reason code, when its state carries one
   * (`antigravity_read_only_missing`, `model_not_offered:<model>`).
   */
  message: string | null;
  /**
   * Whether the agent's program was found; false only for
   * `not_installed`.
   */
  installed: boolean;
  /**
   * Whether the agent's sign-in is checked without a request. Every
   * current provider checks it; older peers may report false.
   */
  login_checked: boolean;
  /**
   * Whether Runs on and Add agent offer it: installed, signed in, a
   * backend, and a call that cannot change files (D-15). Parked in a usage
   * limit is still selectable.
   */
  selectable: boolean;
  /**
   * When a usage limit ends, as unix milliseconds, when the agent said.
   */
  retry_at_ms: number | null;
  /**
   * The model this agent is asked for; empty is the CLI's own default. For
   * an agent in the fallback list it is that entry's model.
   */
  model: string;
  /**
   * The models this agent offers. Empty when they are not known, which
   * `models_unavailable_reason` then says.
   */
  models: string[];
  /**
   * The name the agent shows for a listed model where it is not the
   * model itself (Claude Code's `displayName`, PRD agent-profiles-phase2
   * B8): a start passes the model and a menu shows this name.
   */
  model_labels?: {
    [k: string]: string;
  };
  /**
   * The model a session started with a listed model records where it is
   * not the model itself (Claude Code's `resolvedModel`: `opus` runs as
   * `claude-opus-5-5`), so a session's bar finds the entry its records
   * name (with-hide/hide#3823).
   */
  model_runs?: {
    [k: string]: string;
  };
  /**
   * The list came from documented aliases rather than an account query,
   * as an older peer may report, so the shell labels it (B36).
   */
  models_fixed: boolean;
  /**
   * Whether "CLI default" can be chosen: the agent is asked with no
   * `--model` (B36). True for the agents measured against nothing yet.
   */
  cli_default: boolean;
  models_unavailable_reason: string | null;
  /**
   * The agent's weekly usage as the toolbar's usage read last answered it;
   * absent when it gave no figure, and then the agent is never held back
   * by the usage limit (PRD hide-ai-usage-limit D-07).
   */
  weekly: AiWeekly | null;
  /**
   * The weekly figure is at or past the usage limit: this agent cannot
   * answer a request Hide AI starts on its own (D-02).
   */
  past_limit: boolean;
  /**
   * The model lists of the row's machine's profiles of this agent, each
   * read with the profile's own account, variables and wrapper (PRD
   * agent-profiles-phase2 D-09), in the machine's list order; absent with
   * none, and while no screen reads model lists.
   */
  profile_models?: AiProfileModels[];
}
/**
 * "Using Codex · Claude Code is out of usage until 3:10 PM" (B41), or the
 * Runs on row's reason when nothing answers (B42). Codes only.
 */
export interface AiRefusal {
  /**
   * The agent that cannot answer: Runs on.
   */
  provider: string;
  /**
   * The profile Runs on runs as; `None` is the agent's built-in default.
   */
  profile: string | null;
  /**
   * The router's availability class for it: `usage_limited`,
   * `past_limit` (at or past the operator's usage limit), `needs_login`,
   * `not_installed`, `unavailable`, `unsupported` or `profile_missing`
   * (a profile its machine no longer lists, PRD agent-profiles-phase2
   * B21).
   */
  reason: string;
  /**
   * When a usage limit ends, as unix milliseconds, when the agent said.
   */
  retry_at_ms: number | null;
  /**
   * The listed agent answering instead; absent when none can (B42).
   */
  using: string | null;
  /**
   * The profile `using` runs as; `None` is its built-in default.
   */
  using_profile: string | null;
  /**
   * For `past_limit`: the agent's weekly share and the limit it is past,
   * so the screen says `past your 90% limit` from the core's own numbers.
   */
  used_percent: number | null;
  limit: number | null;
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
 * A worker's person's turn as the row says it: what kind of step, where.
 */
export interface AskHuman {
  kind: HumanKind;
  place: string;
}
/**
 * A core-owned asynchronous mutation. The shell renders this record in the
 * existing request-scoped affordance for the subject and never infers a
 * server confirmation from the transport response alone.
 */
export interface AsyncOperation {
  related_scope_ids?: string[];
  id: string;
  kind: string;
  target_id: string;
  scope_id: string;
  phase: string;
  stage: string;
  started_at_unix_ms: number;
  deadline_at_unix_ms: number | null;
  message: string | null;
  retryable: boolean;
}
/**
 * Which agent and model Hide AI uses, and what each agent can do about it
 * right now (Settings › Hide AI).
 *
 * The choice is the operator's, stored by `hide-ai` in its own file; the
 * availability and the model lists come from asking the providers, on the
 * coordinator's reader, never under the runtime mutex. Every reason is a
 * short machine code: the shell writes the words, and nothing here carries
 * an account, a path or a conversation (B68).
 */
export interface BackgroundAi {
  /**
   * Use Hide AI (D-14). Off, no model is asked anything and the other
   * settings are kept.
   */
  enabled: boolean;
  /**
   * The agent Hide AI runs on first (Runs on), or `None` when nobody
   * chose one and none can be chosen yet (B47): Hide features then work
   * without a model, and the first agent that is switched on and signed in
   * is chosen by itself (D-18, D-27).
   */
  provider: string | null;
  /**
   * The profile of `provider`'s agent Runs on runs as; `None` is its
   * built-in default (PRD agent-profiles-phase2 D-07).
   */
  profile: string | null;
  /**
   * `profile` is one its machine no longer lists, or the machine keeps no
   * profiles (B6, B21): the screen dims it and Hide AI passes over it.
   */
  profile_missing: boolean;
  /**
   * The connected device `provider` runs on; `None` is the core's own
   * machine (PRD wsl-device B11).
   */
  device: string | null;
  /**
   * The model Runs on is asked for; empty is the CLI's own default.
   */
  model: string;
  /**
   * Whether `provider` is a stored choice.
   */
  chosen: boolean;
  /**
   * The `에이전트 요약` switch: agent labels are asked for and shown.
   */
  agent_summary: boolean;
  /**
   * One row per agent Hide AI knows, in the fixed order. An agent that is
   * not on this Mac is still a row, because "not here" and "not signed in"
   * are different answers. The rows of the agents on each connected device
   * follow, keyed by `device_id`, and an agent placed on a device that is
   * not connected has a row that says it cannot answer.
   */
  providers: AiProvider[];
  /**
   * The agents tried, in this order, when `provider` cannot answer; empty
   * until the operator adds one (D-16).
   */
  fallback: AiFallback[];
  /**
   * Why Runs on is not answering, and which listed agent answers instead;
   * absent while the chosen agent answers (B41, B42).
   */
  refusal: AiRefusal | null;
  /**
   * Why the saved choice could not be read or written. The defaults are in
   * use while this is set; it is never left empty to stand for success.
   */
  unavailable_reason: string | null;
  /**
   * The Usage limit: the share of an agent's week Hide AI may use before a
   * background request moves to the next agent of the order. `None` is
   * No limit (PRD hide-ai-usage-limit D-01).
   */
  usage_limit: number | null;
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
 * A Hide Bot thread a press opens: its number and its bot, whose face and
 * name the thing pressed wears, such as a mission's thread Conductor
 * (`ConductorView::thread`, PRD bot-thread-conductor D-15).
 */
export interface BotThreadRef {
  /**
   * The thread's bot (`ThreadLine::bot`); absent for the default bot's,
   * as a thread row leaves it out (`DeskThreadRow::bot`).
   */
  bot?: string;
  /**
   * The thread's number.
   */
  thread: number;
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
export interface Checkout {
  agent_groups: AgentGroupsSnapshot | null;
  agent_scope: AgentScope;
  issue: IssueLink | null;
  /**
   * The key of the task in its project's `tasks` this checkout works on.
   */
  task_key: string | null;
  /**
   * The other tasks of its project's `tasks` this checkout's pull request
   * closes, so each of them shows the same pull request (D-07).
   */
  closes_task_keys: string[];
  github: GithubStatus;
  agent_summary: CheckoutAgentSummary;
  id: string;
  workspace_id: string;
  label: string;
  path: string;
  branch: string | null;
  /**
   * One line chosen in this order: engine workspace token, branch
   * description, representative agent title, pull-request title.
   */
  purpose: Purpose | null;
  is_worktree: boolean;
  /**
   * The core-owned home choice, independent of the Git main worktree.
   */
  is_primary: boolean;
  exists: boolean;
  temporary: boolean;
  /**
   * Whether the engine has a pane here. A worktree earns a row from git rather
   * than from a pane, so the row needs this to draw the ones with no
   * terminal dimmed and offer to start one.
   */
  has_panes: boolean;
  dirty: boolean;
  changed_file_count: number;
  base_branch: string | null;
  ahead: number;
  behind: number;
  added_lines: number;
  removed_lines: number;
  unpushed: Unpushed | null;
  /**
   * This branch's pull request, absent when it has none or when `gh` could
   * not say. `GithubStatusSnapshot` on the card is what tells those apart.
   */
  pull_request: PullRequest | null;
  /**
   * The complete worktree row backing the card and both removal menus.
   * All three surfaces therefore consume one core-owned policy result.
   */
  worktree: WorktreeRow | null;
  /**
   * The work done here is in the base: Git finds HEAD in it, and the link
   * record ties the sessions that worked here to a merged pull request and
   * to none still open. Git alone cannot say this, because a checkout with
   * no commits of its own is in its base too. A merged pull request on
   * this checkout's own HEAD is the other proof, which `pull_request`
   * carries.
   */
  landed: boolean;
  tabs: Tab[];
  /**
   * The tab the engine reports as active in this checkout, or `None` when the
   * workspace's active tab lives in a sibling checkout. A checkout never
   * substitutes its first tab for a missing one; an active id the engine names
   * but the navigator cannot place is reported as a diagnostic instead.
   */
  active_tab_id: string | null;
  /**
   * The one ordered tab strip for this checkout: engine tabs and file tabs
   * in the order the operator sees them, which the shell draws as it is
   * given rather than joining two lists of its own.
   */
  strip: StripTab[];
  /**
   * The label the next engine tab created here should carry. Decided by the
   * core from the engine's raw labels, next to the function that formats them,
   * so the shell never has to read a number back out of a label it was
   * given to draw.
   */
  next_tab_label: string;
}
export interface IssueLink {
  issue: Issue;
  /**
   * Where the link came from, as a code: `manual`, `pane_token`,
   * `branch_setting`, `pr_body` or `branch_name`.
   */
  source: string;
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
 * Agent counts and representative after Hide applies its pane-level read records.
 */
export interface CheckoutAgentSummary {
  representative_pane_id: string | null;
  needs_you: number;
  done: number;
  working: number;
  seen: number;
  /**
   * A subset of Seen, not an additional group.
   */
  unknown: number;
  /**
   * How many agents here draw each mark on their own row, so a row that
   * stands for them can say what opening it would show.
   */
  marks: MarkCounts;
}
export interface Purpose {
  text: string;
  origin: CheckoutPurposeOrigin;
}
/**
 * How far a branch is from the remote it tracks. Absent entirely when the
 * branch has no upstream, because "nothing to push" and "nowhere to push to"
 * are different facts and the card shows only the first.
 */
export interface Unpushed {
  remote: string;
  count: number;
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
 * One failed check of a pull request, by the name GitHub shows and the page
 * that says why. A check GitHub gives no name has none, and the page words
 * it.
 */
export interface PrFailedCheck {
  name: string | null;
  url: string | null;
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
 * One worktree of one repository, as `git worktree list` reports it plus the
 * counts the row badge and the card show.
 */
export interface WorktreeRow {
  lock_reason: string | null;
  ignored_repositories: string[];
  ignored_scan_unavailable: string | null;
  head_sha: string | null;
  last_commit_subject: string | null;
  last_commit_unix_seconds: number | null;
  nested: boolean;
  /**
   * Whether the work is merged (`worktrees::merged`).
   */
  merged: boolean | null;
  upstream_state: string;
  /**
   * Commits the upstream has that this branch does not, as of the last
   * fetch. Absent when the branch has no upstream, the upstream is gone,
   * or the count could not be read; `upstream_state` says which, so the
   * Overview draws no cell, `?`, or a number rather than a silent zero.
   */
  behind_upstream: number | null;
  /**
   * When a linked worktree was added: the creation time of its
   * `.git/worktrees/<name>` entry. The main worktree has none, and it
   * leads the Overview's list regardless.
   */
  created_at_unix_ms: number | null;
  unavailable_reason: string | null;
  last_fetch_at_unix_ms: number | null;
  measured_at_unix_ms: number | null;
  pane_count: number;
  /**
   * Who is working in this worktree and on what (PRD B34, B35, D-32,
   * D-55). Overview's own value is width, so this is one line rather than
   * a new area.
   */
  agent_line: WorktreeAgentLine;
  disk: WorktreeDisk;
  pull_request: PullRequest | null;
  github: GithubStatus;
  deletion_gate: DeletionGate;
  open_error: string | null;
  path: string;
  branch: string | null;
  /**
   * Git lists the worktree but its path is not on disk.
   */
  missing: boolean;
  is_main: boolean;
  dirty: boolean;
  changed_file_count: number;
  /**
   * What the ahead/behind and line counts are measured against: the pull
   * request's base when there is one, the repository default branch
   * otherwise, and absent when neither could be resolved.
   */
  base_branch: string | null;
  ahead: number;
  behind: number;
  /**
   * Lines added and removed by commits on this branch since the base.
   * Working-tree changes are deliberately excluded; the Changes view's
   * uncommitted group is where those are counted.
   */
  added_lines: number;
  removed_lines: number;
  unpushed: Unpushed | null;
}
/**
 * The Overview worktree row's agent line.
 *
 * An empty `agents` with no reason is a worktree nobody is working in. An
 * empty one carrying a reason is a worktree Hide cannot see into, which is a
 * different answer and is drawn as one (PRD B35, D-60, `design/principles.md`
 * rule 9).
 */
export interface WorktreeAgentLine {
  /**
   * The agents attached to this worktree's panes, in the sidebar's own
   * order so the two screens name them the same way.
   */
  agents: AgentChip[];
  /**
   * The same mark and sentence the pane header shows, when one of those
   * agents is uninstrumented. The reason is the first in the resolution
   * order among them, so the line agrees with the pane it came from.
   */
  uninstrumented_reason: string | null;
  uninstrumented_label: string | null;
  uninstrumented_code: string | null;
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
/**
 * One policy shared by all worktree deletion surfaces. Every field is a
 * fact or a code the page words (docs/LOCALIZATION.md, Translation
 * boundary); the core sends no sentence here.
 */
export interface DeletionGate {
  /**
   * Why deletion cannot start: main, locked or unmeasured ignored folders.
   */
  blocked: DeletionBlock | null;
  /**
   * What the operator should know before deleting, in the order shown.
   */
  warnings: DeletionWarning[];
  /**
   * The panes the deletion closes first, which the button counts.
   */
  pane_count: number;
  /**
   * The branch may go with the folder: it is named, is not the base, and
   * the worktree is on disk.
   */
  can_delete_branch: boolean;
  /**
   * What deleting the branch loses: commits the base does not have, or an
   * answer Git could not give. Present means `git branch -D`.
   */
  branch_loss: BranchLoss | null;
  /**
   * What the folder would lose (uncommitted files, a worktree inside it,
   * a status Git could not read, ignored repositories). Present means
   * deletion waits for the operator to accept it and then runs
   * `git worktree remove --force`.
   */
  discard: DeletionDiscard | null;
}
/**
 * What the folder's removal would lose, which the operator accepts.
 */
export interface DeletionDiscard {
  /**
   * Present when the folder has uncommitted changes; 0 when Git gave no count.
   */
  changed_files: number | null;
  nested: boolean;
  /**
   * Git could not read the status, so there may be uncommitted changes.
   */
  status_unknown: boolean;
  ignored_repositories: string[];
}
export interface Tab {
  sidebar: SidebarTabName;
  agent: TabAgent | null;
  id: string | null;
  workspace_id: string | null;
  checkout_id: string | null;
  label: string | null;
  empty: boolean;
  /**
   * Every agent in this tab is somebody else's delegated child, so the tab
   * exists only to hold work the operator did not ask to look at. The tab
   * strip leaves it out; the sidebar and the breadcrumb still reach it
   * (PRD B1, B4, D-40).
   */
  delegated: boolean;
  /**
   * Every pane in this tab is an automation run's: the run is reached
   * from the automation screen and Needs You, so neither the tab strip nor
   * the project's tree lists it (`Runtime::mark_automation_run_tabs`).
   */
  automation?: boolean;
  panes: PaneRow[];
}
/**
 * What a tab's sidebar line names itself by.
 */
export interface SidebarTabName {
  focused_pane_id: string;
  manual_name: string | null;
  number: number;
  named_by_operator: boolean;
  program: string | null;
}
export interface TabAgent {
  state: TabState;
  agent_kind: string;
  mark: RowMark;
  demand: string;
  activity: string;
  emphasized: boolean;
  wait?: AgentWait;
  status_code: AgentStatusCode;
  /**
   * The row's profile name, which the tab's logo wears as its badge
   * (`SidebarAgentSnapshot::profile`).
   */
  profile?: string;
}
export interface TabState {
  mark_tone: StatusTone;
}
export interface PaneRow {
  /**
   * The machine the pane is on and the id that machine gives it, as on
   * an agent row ([`SidebarAgentSnapshot::device_id`]).
   */
  device_id: string;
  /**
   * A published value the core derives from other fields of its row before
   * every snapshot (`Runtime::stamp_row_addresses`). Equality ignores it,
   * because the fields it is derived from are compared already: a freshly
   * projected row, not yet stamped, is the same row as the stamped one it
   * replaces, so no comparison reads a stamp as a change.
   */
  device_pane_id: string;
  /**
   * Stable terminal incarnation shared by close approval and pane relocation.
   */
  terminal_id?: string;
  /**
   * The engine could not restore this terminal. Never inferred from its cwd or agent.
   */
  failed_terminal_id?: string;
  /**
   * With `failed_terminal_id`: the shell ended with a conversation still to
   * resume, which the pane keeps and Retry resumes. Absent for a terminal
   * that failed any other way.
   */
  conversation_kept?: boolean;
  id: string;
  /**
   * The three names a pane can be shown by, in the order the header prefers
   * them. The core ships the ingredients rather than a chosen title so the
   * local and remote projections cannot disagree about the ladder, and so
   * the one that runs it stays testable in the shell.
   */
  engine_label: string | null;
  terminal_title: string | null;
  cwd: string;
  /**
   * The status code of the agent in this pane, from the same derivation the
   * sidebar row uses.
   */
  status_code: AgentStatusCode;
  /**
   * Whether closing this pane needs the operator to confirm first. Derived
   * with the agent row's own value so the header and the core cannot
   * disagree about it.
   */
  requires_close_confirmation: boolean;
  /**
   * Whether the core needs a fresh activity status before allowing a close.
   */
  requires_close_status_check: boolean;
  /**
   * The agent's title, from the same ladder the sidebar row shows, so the
   * header and the row cannot call one pane two things (PRD D-09).
   */
  identity_label: string | null;
  activity_at_unix_ms: number | null;
  fork: PaneFork;
  /**
   * The ports listened on from at or below this pane's working directory.
   */
  ports: number[];
  /**
   * Address-preserving listener endpoints from the same port sample.
   */
  servers: ServerEndpointSnapshot[];
  /**
   * What this pane's agent delegated, or why that is unknown. `None` on a
   * pane the engine detected no agent in: a shell, an editor or a log gets
   * neither chips nor an uninstrumented mark, because there is no agent
   * there to have children (PRD B22, D-30).
   */
  children: PaneChildren | null;
  /**
   * The breadcrumb: this pane's ancestors root first, then this pane. It
   * is empty for a lineage root, which is what leaves its header plain.
   */
  lineage_path: LineageStep[];
  /**
   * The sleeping agent this pane holds, when it holds one; the pane body
   * draws it in place of the terminal (PRD B12, B14, B15).
   */
  sleep?: AgentSleep;
  /**
   * Whether this pane's agent can be put to sleep from its menu, present
   * only on a local pane holding an awake agent (PRD B15).
   */
  sleep_action?: AgentSleepAction;
}
/**
 * What the pane header needs to know about forking this pane.
 *
 * Both facts come from the engine: whether the pane runs an agent whose own fork
 * command can take its recorded session, and whether this pane is itself the
 * result of such a fork.
 *
 * `reason` is set only on a pane whose agent can be forked in principle but
 * not yet, so the menu item that is drawn disabled can say why; an agent that
 * cannot be forked at all, and a pane with no agent, carry neither.
 */
export interface PaneFork {
  available: boolean;
  reason: AgentActionRefusal | null;
  /**
   * Present when this pane is a fork, as its row's `forked_from`.
   */
  forked_from?: ForkSource;
}
/**
 * The agent a fork was forked from. Both fields are present only while the
 * source's pane still hosts the session the fork was made from; a source
 * that closed or moved on to another conversation leaves both absent, and
 * the mark then names no pane and opens nothing.
 */
export interface ForkSource {
  pane_id?: string;
  label?: string;
}
/**
 * A reachable address for one observed TCP listener, before HTTP navigation.
 */
export interface ServerEndpointSnapshot {
  host: string;
  port: number;
}
/**
 * What a pane header says about the work its agent delegated.
 *
 * The three shapes it can take are deliberately different screens: chips
 * mean known children, an empty chip list on an instrumented pane means a
 * confirmed "this agent is working alone", and `instrumented: false` means
 * Hide cannot see and says why (PRD B21, B23, B32).
 */
export interface PaneChildren {
  instrumented: boolean;
  /**
   * The first matching reason from the fixed order, present exactly when
   * `instrumented` is false. It is never empty and never a guess.
   */
  uninstrumented_reason: string | null;
  /**
   * The accessible name for the uninstrumented mark, so the symbol never
   * carries the meaning by itself (PRD B37).
   */
  uninstrumented_label: string | null;
  /**
   * The reason's stable name. The Settings diagnosis reads it to list the
   * panes whose session predates the install, so that judgement is made
   * once here rather than by matching a sentence on two screens (PRD B27,
   * D-61).
   */
  uninstrumented_code: string | null;
  /**
   * One chip per pane child, in the lineage's own child order. Only panes:
   * an in-process subagent has no pane, so it cannot be a chip the
   * operator clicks into (PRD D-63).
   */
  chips: AgentChip[];
  /**
   * Whether Hide hears this pane's session, for the pane header's "Not
   * connected" chip (PRD settings-cleanup B26 to B31). `None` on an agent
   * whose session Hide cannot reopen to connect it (Grok, Pi, omp,
   * Cursor: B19) and on one whose hook is switched off or whose machine
   * the core has not read yet. Derived from the same observation as
   * `instrumented` above, never a second detector.
   */
  connection: PaneConnection | null;
  /**
   * The parent badge, chosen from the pane children by the same priority
   * the Workspace summary uses. In-process subagents take no part in it.
   */
  representative: AgentChip | null;
  /**
   * In-process subagents, summarised and never added to the chip count.
   */
  subagents: SubagentCounts;
}
export interface PaneConnection {
  connected: boolean;
  /**
   * Whether the popover offers Reopen: false for a session that Reopen
   * cannot fix (`setup_needed`) and for a pane on another device.
   */
  can_reopen: boolean;
  /**
   * Present exactly when `connected` is false.
   */
  reason: PaneConnectionReason | null;
  /**
   * Absent while no Reopen was asked or the last one ended well.
   */
  reopen: PaneReopenSnapshot | null;
  /**
   * What updates the agent, present exactly when `reason` is
   * `update_agent`: the machine's kit row's `update`.
   */
  update?: AgentUpdate;
}
/**
 * The in-process subagents a pane's session reports.
 *
 * Each count is optional because each is separately knowable. An adapter
 * that cannot observe one leaves it `None`, and `None` draws as unknown
 * rather than as zero (PRD B24, B32, D-53).
 */
export interface SubagentCounts {
  working: number | null;
  done: number | null;
  blocked: number | null;
}
/**
 * One step of a pane header's lineage breadcrumb.
 */
export interface LineageStep {
  pane_id: string;
  label: string;
  /**
   * That layer's other agents, in the parent's own child order, so the
   * step's dropdown can offer them without a second traversal. It includes
   * the step itself, so the current position is visible in the list.
   */
  siblings: AgentChip[];
}
/**
 * One entry in a checkout's tab strip.
 *
 * It carries identity, kind, and the label to draw. The panes, the dirty
 * mark, and the active mark stay on the snapshots the entry points at: those
 * change on a keystroke, and the strip rides the revisioned navigator
 * section, which must not be resent for every edited character.
 */
export interface StripTab {
  /**
   * Strip-wide identity, unique across kinds.
   */
  id: string;
  kind: StripTabKind;
  /**
   * The engine tab id or editor tab id this entry stands for.
   */
  source_id: string;
  label: string;
  /**
   * Whether this editor entry is the checkout's replaceable preview tab,
   * which the strip titles in italic. An engine entry is never one. It rides
   * the strip rather than only the editor tab because promotion and
   * replacement change the slot itself, and both happen once per tab, not
   * per keystroke.
   */
  preview: boolean;
  /**
   * The one agent this tab holds, when it holds exactly one, drawn as the
   * tab's identity where a tab is named: the Recent Panels switcher shows
   * its name and mark instead of the engine label, which for an unnamed tab
   * is only a number (PRD D-16). A shell-only tab and a tab with several
   * agents carry `None` and keep their label.
   */
  agent_identity: AgentChip | null;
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
 * One row of the operator's agent list (D-31, D-34): an agent item (the agent and one of
 * its profiles on the mission's machine, PRD agent-profiles-phase2 D-08),
 * its model or the CLI's default, a fixed effort or none for the Conductor
 * to choose, and what it is for.
 */
export interface ConductorCandidate {
  agent: string;
  /**
   * The profile, by its id on the core's machine, where Settings ›
   * Mission chose it, and on any other machine its profile of the same
   * agent and name (`Runtime::candidate_profile`); `None` for the
   * agent's built-in default, which is left out of what is kept, so a
   * value of built-in defaults only is the bytes a build before profiles
   * wrote and reads (B14). A build before it refuses a value that names
   * one (`deny_unknown_fields`): `docs/INSTALL.md`, What each system
   * supports, says so.
   */
  profile?: ProfileId;
  model: string | null;
  effort: string | null;
  purpose: string;
}
/**
 * Settings › Mission (D-31): the values a new plan starts from. A plan
 * changed in conversation keeps its own values (B3, B48); the agent list,
 * the cleanup of merged worktrees and the way every mission's map is drawn
 * apply to every mission at once.
 */
export interface ConductorSettings {
  concurrency: number;
  default_scope: MissionScope & string;
  candidates: ConductorCandidate[];
  /**
   * How strongly a new mission's nodes are checked.
   */
  default_strength: MissionStrength & string;
  /**
   * Remove a done node's worktree once its pull request merged, when the
   * tree is clean and nothing runs in it (`runtime/mission_cleanup.rs`).
   * Read live by every mission; a value kept before it reads as on.
   */
  clean_merged: boolean;
  /**
   * Which way every mission's map runs, chosen on the map itself. Left
   * out while it is the default, so a build from before it still reads
   * the rest of Settings › Mission until the operator turns a map.
   */
  map_flow?: MissionMapFlow;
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
  device_id: string;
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
export interface InactiveCheckoutGroupSnapshot {
  expanded: boolean;
  /**
   * IDs in the same recent-activity order as `WorkspaceSnapshot.checkouts`.
   */
  checkout_ids: string[];
}
export interface InactiveProjectGroup {
  device_id: string;
  expanded: boolean;
  /**
   * IDs in the same recent-activity order as `NavigatorSnapshot.workspaces`.
   */
  project_ids: string[];
}
/**
 * A pane's waiting words, as every screen draws them above its input
 * (PRD desk-queue D-05).
 */
export interface InputQueue {
  state: InputQueueState;
  /**
   * Oldest first, the order they go in.
   */
  lines: InputQueueLine[];
  /**
   * How many the line holds (`input_queue::LINES_MAX`).
   */
  max: number;
  /**
   * The line holds `max`: a send now is refused.
   */
  full: boolean;
  /**
   * The line typed last opened no turn the doorbell could see, so the
   * next waits for `▶ 이어 보내기` or the agent's next move.
   */
  stalled?: boolean;
  /**
   * What `모두 지우기` took, while `되돌리기` can bring it back.
   */
  cleared?: InputQueueCleared;
}
export interface InputQueueLine {
  id: number;
  text: string;
  /**
   * The names of the files it attaches.
   */
  files: string[];
  /**
   * On its way to the pane: it has no ✕.
   */
  sending: boolean;
  /**
   * Why it did not go (`input_queue_failure`).
   */
  failure?: InputQueueFailure;
}
export interface InputQueueCleared {
  count: number;
  /**
   * When `되돌리기` stops being offered.
   */
  until_unix_ms: number;
  /**
   * Why the last `되돌리기` could not bring them back now.
   */
  refused?: QueueRefusal;
}
export interface InputRequest {
  request_id: string;
  state: InputRequestState;
  /**
   * The pane a pending request's keys wait for, once it exists and holds
   * the keyboard: a fork's pane until its agent has started. The shell
   * keeps sending against the request while that pane has the keyboard.
   */
  held_for?: string;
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
 * What a View was when something linked it, so a row keeps it after the
 * View closes and opens it again from here: a decision's link on a mission
 * (`missions::ViewLink::kept`) and a result of an automation's run
 * (`automations::RunResult`) are the same record, its kind, name and
 * address. The address limit is the owner's: what it is willing to keep.
 */
export interface KeptView {
  kind: DisplayKind;
  label: string;
  /**
   * A file's or a diff's path, or a page's address.
   */
  address: string;
  /**
   * The Changes group a diff compares against.
   */
  committed?: boolean;
  /**
   * The agent that had it open when it was linked, which the View opened
   * again is stamped with, so it is listed in that agent's 볼 것 as
   * before; none for the operator's own.
   */
  opener?: Opener;
}
/**
 * The agent that last opened a View (D-03), by what survives an engine
 * restart: the machine, the engine terminal and the native session.
 */
export interface Opener {
  /**
   * The machine whose engine runs the agent.
   */
  device_id: string;
  /**
   * The engine terminal the agent ran in when it opened the View.
   */
  terminal_id: string;
  /**
   * The digest of the agent's native session (`lineage_session`), which
   * finds the agent again in another pane (D-10, B19).
   */
  session?: string;
  /**
   * The native session id `Reopen and send` resumes (D-10, B20), when
   * the engine recorded one.
   */
  resume?: string;
  /**
   * The session's file, for an agent whose resume Hide proves by the file
   * it reads (`hide_session::Agent::requires_native_proof`).
   */
  resume_path?: string;
  /**
   * The agent's provider kind (`claude`, `codex`, ...).
   */
  provider: string;
  /**
   * The agent's name when it opened the View, which a closed opener is
   * still called by.
   */
  name: string;
  /**
   * The profile the agent ran with, which `Reopen and send` resumes it
   * with (PRD agent-profiles D-27); none for the built-in default, as for
   * every opener recorded before profiles.
   */
  profile?: LaunchProfile;
  /**
   * The Hide Bot thread whose seat opened it (PRD Hide Bot 2 D-43): a
   * View has one opener at a time, and Hide Bot's own is the one place
   * that knows the thread, so its room's chip strip and 개요 read it
   * here; none for every other agent.
   */
  thread?: number;
  /**
   * The terminal the daemon proved the opening command by, when a
   * background session ran it: which session it was is the command's own
   * word, so that word alone never lets another command drive the page it
   * opened ([`Self::driven_by`]).
   */
  proved_terminal?: string;
}
/**
 * The profile an agent's record keeps of its start (D-27): its id, its name
 * then, which a refusal names once the profile is gone, and the account it
 * ran in. A record with none ran with the built-in default profile, as did
 * every agent recorded before profiles.
 */
export interface LaunchProfile {
  id: ProfileId;
  name: string;
  account: AccountKey;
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
 * A View linked to a mission's open decision, open or closed, as the
 * decision's card lists it.
 */
export interface LinkedView {
  device_id: string;
  /**
   * The checkout whose View list holds it.
   */
  checkout_path: string;
  display_id: string;
  /**
   * The name a press asks for its View by (`ViewLink::token`), which
   * tells two checkouts apart without either path.
   */
  view: string;
  kind: DisplayKind;
  /**
   * Its name as its tab says it.
   */
  label: string;
  /**
   * The operator has not looked at it since it was opened.
   */
  unseen?: boolean;
  /**
   * It was closed since the decision linked it: the row stays, and
   * pressing it opens it again from what the link kept (D-20). The
   * display id is then the link's, which no View has.
   */
  closed?: boolean;
  by: LinkedViewBy;
  /**
   * The pane the agent that opened it is in now, whose 볼 것 the phone
   * opens it from, a closed one once it opened again; absent while that
   * agent is closed.
   */
  pane_id?: string;
  /**
   * Every kept press that asked it to open again, oldest first, so two
   * phones pressing it at once each find their own outcome.
   */
  reopens?: ViewReopen[];
  /**
   * The name of the kept picture of a node's page as it last drew
   * (`PageStill::name`, mission-136), which hided reads by a `file_bytes`
   * read with `still`; none on a decision's row, for a file or diff,
   * and for a page that has no picture.
   */
  still?: string;
}
/**
 * What became of a press that asked a row's View to open again, by its
 * request id: open again when the row is no longer closed, refused when
 * nothing will open, still waiting otherwise.
 */
export interface ViewReopen {
  request_id: string;
  refused?: boolean;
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
export interface Mission {
  id: string;
  /**
   * The title shown: the one a person gave (`hide mission rename`, the
   * map), else the plan's.
   */
  title: string;
  /**
   * The plan's title while a person's stands instead
   * (with-hide/hide#3465), so the Conductor reads both.
   */
  planned_title?: string;
  /**
   * A former connection whose agent conducts the mission (PRD
   * hide-external-control B30, D-15; external-connections D-12): the
   * mission is the operator's from the start, listed, counted and asking
   * as theirs, and its row and map head name the connection as where the
   * work came from, after a disconnect too. Absent for the operator's and
   * Hide AI's missions (B37).
   */
  tool?: ToolWork;
  /**
   * The bot's name in place of a project for its own folder.
   */
  bot_folder_name?: string;
  workspace_id: string;
  project: string;
  checkout_path: string;
  device_id: string;
  status: MissionStatus;
  scope: MissionScope;
  /**
   * The branch the mission's results go to. In the snapshot it is the
   * branch the core judges the mission against
   * (`Runtime::judged_destination`): the one it records, else for a
   * mission that records none the project's default branch, so the map
   * names the branch the judgment uses; absent only while neither can be
   * read. A command's answer, `hide mission show` among them, says what
   * the mission records: absent when it records none.
   */
  destination?: string;
  cap: number;
  /**
   * The mission's repositories, its home first (PRD mission-multi-repo
   * D-1): `project`, `workspace_id` and `destination` stay the home's.
   */
  repos: MissionRepo[];
  /**
   * Made before node criteria: its nodes show their sentence only and
   * nothing is gated (PRD mission-map-git-criteria B23).
   */
  exempt: boolean;
  /**
   * How strongly the Conductor has the nodes checked; none for a mission
   * from before verification strength.
   */
  strength: MissionStrength | null;
  /**
   * What a mission from before verification strength recorded instead,
   * as it was written; absent for every other.
   */
  checkers?: {
    [k: string]: unknown;
  };
  conductor: MissionConductor;
  nodes: MissionNode[];
  merge_order: string[];
  /**
   * The nodes left for the operator to merge or join, in the order to
   * take them (`mission_landing::landing_order`, B18, B25).
   */
  landing_order: string[];
  /**
   * The stacked pull requests still waiting on the one below
   * (`mission_landing::stack_waiting`).
   */
  stack_waiting: number;
  check: string | null;
  github: string | null;
  decision: string | null;
  /**
   * What the Conductor said beside its decision (PRD
   * mission-plan-visibility B25); a decision from before it has key 0
   * and nothing beside its line.
   */
  question: MissionQuestion | null;
  /**
   * The Views linked to that decision that are still open, for the
   * operator to look at before answering (`mission_views`).
   */
  decision_views?: LinkedView[];
  /**
   * The operator's answer from the banner to that decision (B26, B28).
   */
  answer: MissionAnswer | null;
  /**
   * Why the last answer did not reach the Conductor (B28).
   */
  answer_failed: MissionAnswerFailure | null;
  /**
   * The operator asked the Conductor to end the mission and it has not
   * closed it yet (`미션 종료`).
   */
  end_asked: boolean;
  /**
   * The letters to the Conductor the doorbell holds for something only
   * the operator can lift (`delivery::held::letters_held`), while the mission
   * runs: its map's Conductor row and its 내 차례 say how many and what
   * to do, and the line goes when they are delivered
   * (with-hide/hide-private#678).
   */
  conductor_letters: MissionHeldLetters | null;
  delay: string | null;
  /**
   * When the delay ends by itself (`Mission::delay_until_unix_ms`).
   */
  delay_until_unix_ms: number | null;
  report: string | null;
  /**
   * The mission's one card for the raises its Conductor has not settled
   * (`mission_health::safety_net`): none while nothing is held, with no
   * Conductor at once, and with one once the oldest held raise stood 20
   * minutes. The operator's turn for raised nodes is this and nothing
   * per node (hide-private docs/missions.md, the principle of
   * 2026-11-11).
   */
  safety_net: MissionSafetyNet | null;
  /**
   * Everything the mission asks of the operator now, the first asked
   * first (`mission_asks::asks_of`): its one 내 차례 row leads with the
   * first and counts the rest, the device's Needs You counts the mission
   * once while it holds any, and the Conductor's own row carries none of
   * them. Empty while it asks nothing, and sent even then, so a screen
   * tells it from a core before it.
   */
  asks: MissionTurnAsk[];
  /**
   * The lines the Conductor skipped on its own, with no decision of the
   * operator's, oldest first: what the map's `Conductor가 정한 것` and the
   * close report list.
   */
  skipped_alone: MissionSkip[];
  created_at_unix_ms: number;
  started_at_unix_ms: number | null;
  closed_at_unix_ms: number | null;
  /**
   * Workers counted against the cap now: started and not ended, or still
   * being started (D-29).
   */
  running: number;
  /**
   * The device the mission's project is on does not answer, so what the
   * map shows is the last value (B20).
   */
  stale: boolean;
  /**
   * The last GitHub read of the project failed; its marks are dimmed with
   * the time of the read before (B16).
   */
  github_stale: boolean;
  github_read_at_unix_ms: number | null;
}
/**
 * The outside connection that started a row's root or a mission, which
 * names it and keeps none of it: every connection's work is the operator's
 * (PRD external-connections D-12).
 */
export interface ToolWork {
  /**
   * The connection, by id (`AccessConnectionSnapshot::id`): a new
   * connection of the same name is another id (D-40).
   */
  connection: string;
  /**
   * The name the connection had, which the rows write.
   */
  name: string;
}
/**
 * One repository of a mission (`Mission::repositories`) as every screen
 * reads it.
 */
export interface MissionRepo {
  key: string;
  /**
   * Its folder's name as it is written (`Web App`), which a screen
   * shows: the key is Hide's own spelling of it.
   */
  label: string;
  /**
   * Its main worktree, or a plain home folder, on the mission's machine.
   */
  root: string;
  /**
   * A Git repository; false for a home that is a plain folder.
   */
  git: boolean;
  /**
   * The branch its results go to: the one it records, else its default
   * branch as Hide last read it; absent while neither is known.
   */
  destination?: string;
  /**
   * The catalog project of its root, where its pull request cards open;
   * absent for a repository no project row holds (D-3).
   */
  workspace_id?: string;
  /**
   * A node of the mission works in it.
   */
  worked: boolean;
}
export interface MissionConductor {
  pane_id: string;
  name: string;
  agent_kind: string;
  session: WorkSession | null;
  /**
   * The Conductor's pane runs its session now; absent shows `Conductor
   * 없음 · 이어받기` (B43).
   */
  present: boolean;
  /**
   * Its agent takes an answer typed from the map's banner: the doorbell
   * types only into the agents it rings (PRD mission-plan-visibility
   * B26), and the banner sends any other to the conversation.
   */
  takes_answers: boolean;
  /**
   * Where a press on the Conductor goes: the Hide Bot thread that
   * conducts, in its bot's room, whose face, name and `#n` the Conductor
   * wears, when a thread does (PRD bot-thread-conductor D-02, D-15, D-23);
   * a present Conductor without a thread opens its pane (`pane_id`).
   */
  thread?: BotThreadRef;
}
export interface MissionNode {
  key: string;
  /**
   * The title shown, as `MissionView::title`.
   */
  title: string;
  /**
   * The plan's title while a person's stands instead.
   */
  planned_title?: string;
  /**
   * The issues the node works on, the project's own first, as their
   * hosts name and address them (with-hide/hide#3466).
   */
  issues?: MissionIssue[];
  kind: MissionNodeKind;
  /**
   * A general node's preset and the icon key its row of `PRESETS` names,
   * the one table the card, the panel and the phone draw it by (PRD
   * node-presets D-02, D-08); both absent on a code or outside node, the
   * icon present on a general node with no preset.
   */
  preset?: MissionNodePreset;
  icon?: string;
  depends_on: MissionDependency[];
  status: MissionNodeStatus;
  blocked: MissionBlocked | null;
  delivery: MissionDelivery | null;
  worker: MissionWorker | null;
  agent_id: string | null;
  /**
   * The worker's life as `hide agent show` gives it (`coordination::life`):
   * a sleeping worker's card reads asleep, not working. None with no
   * registration.
   */
  agent_runtime: Runtime | null;
  /**
   * What the node's current worker was proven launched with; none until
   * it is proven, and none for a launch proven for an earlier worker.
   */
  launched: MissionNodeLaunch | null;
  /**
   * The worker's pane, which the node's status mark and `터미널로 이동`
   * follow, on `machine`.
   */
  pane_id: string | null;
  machine: string | null;
  /**
   * The current pull request, the last of `prs`, with its state and
   * address.
   */
  pr: number | null;
  /**
   * Every pull request the node holds, the current one last (PRD
   * mission-node-simple D-10): the card draws one PR mark each.
   */
  prs: MissionNodePr[];
  /**
   * The repositories the node works in, its first one first (PRD
   * mission-multi-repo D-1, D-18), each with where its work there goes;
   * the node's own `pr`, `base_pr`, `stack` and `landing` stay a summary
   * of them all, which a phone app from before them reads.
   */
  repos: MissionNodeRepo[];
  base_pr: number | null;
  /**
   * `base_pr` as its host's unit names it (`!12` on gitlab.com); absent
   * with no base, while the project's repository is not read, and from a
   * core before it, which a screen reads as `#n`.
   */
  base_reference?: ChangeRequestRef;
  /**
   * The node it stacks on while that one's work has not reached main
   * (`mission_landing::node_stack`): its branch starts there and its pull
   * request takes that branch as its base. Absent for a node not stacked.
   */
  stack?: MissionNodeStack;
  branch: string | null;
  pr_state: PrState | null;
  pr_url: string | null;
  /**
   * The current pull request as its host's unit names it, which the
   * screen compares, names and opens it by: the read's own, else made
   * from the repository the project's read named; absent while neither
   * is read.
   */
  pr_reference: ChangeRequestRef | null;
  /**
   * The node's four steps (D-42, D-48): work, PR or branch, review, merge
   * or main; none for a node with no pull request or branch (D-53).
   */
  stage: number | null;
  attempts: number;
  line: string | null;
  /**
   * The first line of its worker's last report to the Conductor
   * (`NodeState::reported`): a done node's `결과` shows it as the
   * conclusion while `line` is none.
   */
  reported?: string;
  /**
   * A done node's documents, its `결과` (with-hide/hide#2637): the Views
   * its worker and the agents under it opened in its current attempt,
   * open or closed (`mission_views::node_views`); empty for any other.
   */
  views?: LinkedView[];
  change: string | null;
  review: string | null;
  /**
   * The node's finish lines as they stand now: a check command passed on
   * an older commit shows open (B7, B32).
   */
  criteria: MissionCriterion[];
  /**
   * The steps its Conductor planned for the node, the card's and the
   * panel's start until the worker's own plan (`plan`) exists.
   */
  steps: string[];
  /**
   * The size of the brief its worker was started on; none until the
   * Conductor bound a worker. The text is read on request
   * (`runtime/mission_brief.rs`).
   */
  brief_bytes: number | null;
  /**
   * Lines that pass or were skipped, of `criteria`, which is what the
   * gate counts, and how many were skipped; B28's `기준 n/m ⤳k` shows
   * `criteria_met - criteria_skipped` as `n`.
   */
  criteria_met: number;
  criteria_skipped: number;
  /**
   * A waiting node's pull request or branch, in the shape an outside
   * node had (`{"pr": n}`, `{"branch": name}`), which the branch line and
   * a phone bundle from before read; absent for every other target and
   * node.
   */
  external: MissionWaitTarget | null;
  /**
   * What a waiting node waits on (PRD core-wait D-02, D-15); absent on
   * every other node.
   */
  wait_target?: MissionWaitTarget;
  /**
   * When its wait passes its deadline (D-07, D-15); the card says the
   * time left only under a day.
   */
  wait_until_unix_ms?: number;
  /**
   * The progress of the mission a waiting node waits on, `끝 2/7` (D-16);
   * absent for any other target and while the book does not hold it.
   */
  wait_progress?: MissionWaitProgress;
  /**
   * How its wait failed (D-17), the card's `· CI 실패`; absent while it
   * waits and once it is met.
   */
  wait_outcome?: MissionWaitOutcome;
  /**
   * The checks a failed CI wait named, at most eight, the card's `CI 실패
   * · build 외 1`; absent for any other outcome.
   */
  wait_checks?: string[];
  /**
   * The value a wait on free memory names that its machine cannot give
   * now (`unread` is set with it); absent otherwise.
   */
  wait_unread?: MemoryUnread;
  /**
   * A wait on a command line's last run, while it has one (memory only,
   * so none after a restart until its first run); absent otherwise.
   */
  wait_last_run?: RunSeen;
  /**
   * Where an outside node's work goes, the end of its branch line (PRD
   * mission-destination D-14, D-52); shown only, its done stays the merge or
   * landing it waits on (D-07). Absent for a node that is not outside.
   */
  outside?: MissionOutside;
  /**
   * An outside node Hide could not read: it stays waiting, and the
   * reason is in the diagnostic log (B20 `확인 못 함`).
   */
  unread: boolean;
  /**
   * How often a later node's defect opened it again (B21 `↻n`).
   */
  reopened: number;
  started_at_unix_ms: number | null;
  finished_at_unix_ms: number | null;
  commit: string | null;
  /**
   * Where its work is on its way to main and what is left before it
   * (`mission_landing`): the card's `머지 남음` or `합치기 남음` and its
   * `→ main <sha7>` read it; `commit` is what the Conductor recorded.
   */
  landing: MissionLanding | null;
  verdict: MissionVerdict | null;
  checks: MissionChecks | null;
  /**
   * The worker's own plan (PRD hide-plan D-17, D-18): the value its pane's
   * chip and map draw, for the card's fourth line and the node's detail.
   */
  plan: PlanView | null;
  /**
   * What waits on someone to look, and who (PRD mission-node-simple D-02).
   */
  attention: MissionAttention | null;
  /**
   * What Hide itself did to the node last (D-07, D-15).
   */
  hide: MissionHideMark | null;
  /**
   * Its review's or verification's rounds against the mission's limit
   * (`NodeState::review_line`, `Strength::review_rounds`); none before
   * a checker answered.
   */
  review_rounds: MissionReviewRounds | null;
  /**
   * When it could have started: the mission's start or its last
   * dependency done, whichever came later (`ready_at`); none while it
   * cannot. Its 기다림 runs from here to `started_at_unix_ms`.
   */
  ready_at_unix_ms: number | null;
  /**
   * When it last went to work (`NodeState::worked_at_unix_ms`): its
   * start, or when it went back to work from a finish; its 작업 runs from
   * here. None for a node of a book from before it.
   */
  worked_at_unix_ms: number | null;
  /**
   * When the lines its worker answers first all stood met in this run of
   * its work (`NodeState::own_met_at_unix_ms`): its 작업 runs from
   * `worked_at_unix_ms` to here, its 리뷰·CI from here to
   * `finished_at_unix_ms` or now. None before then, and for a node of a
   * book from before it.
   */
  own_met_at_unix_ms: number | null;
  /**
   * When Hide last read a new head on one of its pull requests.
   */
  pushed_at_unix_ms: number | null;
  /**
   * The warnings it carries, its Conductor's alone: the card's `⚠`.
   */
  warnings: MissionNodeWarning[];
  /**
   * What it waits on that its Conductor set (`Mission::wait_of`): its
   * own hold or the mission's delay, why and until when; the map's and
   * the phone's `기다리는 중 · 이유 · 언제까지`.
   */
  wait: MissionNodeWait | null;
  /**
   * Who or what it waits on now (`waiting_on`), which `hide mission show`
   * prints; none for a node that waits on nothing.
   */
  waiting_on: MissionWaitingOn | null;
  /**
   * Whether a node in progress is being worked now (`node_work`); none
   * for a node not in progress, an outside one, or one whose worker's
   * row Hide cannot see.
   */
  work: MissionNodeWork | null;
  /**
   * The place the operator looks before the node is done, and where it
   * stands (PRD mission-human-gate D-09); absent for a node without one.
   */
  gate?: MissionGate;
  /**
   * Who merges its pull request and where that merge stands (PRD
   * mission-destination D-10, D-35, D-45): the person before the branch
   * line's destination, the `머지할 차례` band under the title and the
   * operator's turn read it (D-53). Absent for a node that is no change
   * delivered by pull request.
   */
  merge?: MissionNodeMerge;
}
/**
 * An issue as the map and the phone draw a node's issue line: its label as
 * its host writes it, the path of its repository when that is not the
 * project's, and its page, which none has while Hide has not read the
 * project's repository.
 */
export interface MissionIssue {
  label: string;
  repository?: string;
  url?: string;
}
/**
 * The agent item the plan assigns to a node or to one of its checkers
 * (D-08, D-34): the agent, its profile, its model and its effort.
 */
export interface MissionWorker {
  agent: string;
  /**
   * The profile, by its id on the mission's machine, as a candidate names
   * one (`Candidate::profile`); `None` for the agent's built-in default,
   * which is left out of what is kept, so a plan of built-in defaults
   * only is the bytes a build before it wrote and reads. A plan names it
   * by the name `--profile` takes, which the core turns into its id
   * (`Runtime::plan_profiles`) before the plan is applied. A build before
   * it refuses a book that names one (`deny_unknown_fields`):
   * `docs/INSTALL.md`, What each system supports, says so.
   */
  profile?: ProfileId;
  model: string | null;
  /**
   * None leaves the effort to the agent's default; `effort_auto` says
   * the Conductor chose it rather than the operator's candidate.
   */
  effort: string | null;
  effort_auto: boolean;
}
/**
 * The agent item, model and effort Hide started a node's worker with,
 * proven for one registration: its pane's launch record named the
 * registration's own conversation.
 */
export interface MissionNodeLaunch {
  /**
   * The worker's registration the launch was proven for.
   */
  agent_id: string;
  /**
   * The agent kind, in the engine's spelling.
   */
  agent: string;
  /**
   * The profile it started with (PRD agent-profiles-phase2 B12); none
   * for the built-in default, as in every launch recorded before it. A
   * build before it reads a launch without it.
   */
  profile?: NodeProfile;
  model?: string;
  effort?: string;
}
/**
 * A profile a node's worker started with: its id on the worker's machine,
 * by which the map names it as it is called now, and its name then, which
 * the map shows once the profile is gone (B23) and `hide mission show`
 * prints. Never its account.
 */
export interface NodeProfile {
  id: ProfileId;
  name: string;
}
/**
 * One of a node's pull requests as its card draws it.
 */
export interface MissionNodePr {
  number: number;
  /**
   * The key of the repository it is in (`MissionView::repos`): two
   * repositories of a mission may each hold a `#12` (D-7).
   */
  repo: string;
  state: PrState | null;
  url: string | null;
  /**
   * As its host's unit names it, as `NodeView::pr_reference` is made;
   * absent while the project's repository is not read.
   */
  reference: ChangeRequestRef | null;
  /**
   * The branch it merges into, as GitHub last answered (PRD
   * mission-destination D-14): the destination, the lower pull
   * request's branch of a stack, or another base. Absent while GitHub
   * has not answered for it.
   */
  base?: string;
}
/**
 * One repository a node works in (`NodeView::repos`).
 */
export interface MissionNodeRepo {
  key: string;
  /**
   * The branch its work there goes to, as `MissionRepoView::destination`.
   */
  destination?: string;
  /**
   * Where its work there stands in that branch (`NodeView::landing`).
   */
  landing?: MissionLanding;
  /**
   * The node it stacks on there (`NodeView::stack`).
   */
  stack?: MissionNodeStack;
}
/**
 * Where a stacked node starts and what its pull request is based on: the
 * node below (`stacked_below`), its branch and its current pull request,
 * which `hide mission show` and the map name.
 */
export interface MissionNodeStack {
  on: string;
  /**
   * The branch the stacked node starts from and its pull request's base;
   * none until the node below names one.
   */
  branch: string | null;
  pr: number | null;
}
export interface MissionCriterion {
  /**
   * `c1`-`c3` for the node's own, `check`, `ci`, `review`, `verify`,
   * `d1`… for defects: stable while the line stays.
   */
  key: string;
  kind: MissionCriterionKind;
  /**
   * The Conductor's words, for an own line or a defect; the lines Hide
   * adds carry none and the screen words them.
   */
  text?: string;
  state: MissionCriterionState & string;
  by?: Recorded;
  evidence?: string;
  /**
   * The result in one short line of the operator's words, which the map
   * shows before the evidence.
   */
  summary?: string;
  /**
   * The commit the check command ran on, or the head the CI was read on.
   */
  commit?: string;
  /**
   * Reruns on `commit` after a failure (D-14).
   */
  reruns?: number;
  /**
   * A failed CI on `commit` runs again (GitHub reads it pending).
   */
  rerunning?: boolean;
  /**
   * The CI on `commit` failed after its rerun and sent the node back to
   * work, which it does once per head (D-15).
   */
  sent_back?: boolean;
  skip?: Skip;
  rule?: MissionCheckRule;
  checkers?: MissionChecker[];
  /**
   * Of the checkers that decide the line, how many passed, while several
   * were asked for. Made from `checkers` by `count_tally` on every change
   * to them and on every restore, so it is never read from the book.
   */
  tally?: Tally;
  /**
   * The node whose work found a defect (D-21).
   */
  found_by?: string;
  /**
   * A review's or verification's rounds: the most any one of its
   * checkers opened (`Checker::rounds`), so a slow checker's late answer
   * on a head another already moved past opens none. The line keeps only
   * each checker's last answer, so this is what remembers the rounds
   * before it; it never goes down, and a replan that keeps the line keeps
   * it too. Counted against the mission's strength
   * (`Strength::review_rounds`) from `budget_from`. A book from before it
   * reads 0.
   */
  rounds?: number;
  /**
   * The `rounds` the node's current worker started from: binding a fresh
   * worker to the node (`apply_patch`, `Criterion::fresh_budget`) gives
   * its checkers a fresh round budget, so the strength's limit counts the
   * rounds since (`budget_rounds`). A book from before it reads 0, every
   * round counting, as it did.
   */
  budget_from?: number;
  /**
   * Where the operator answered from, on a human line they passed and on
   * a defect their answer to its gate wrote; the words are `evidence`.
   */
  via?: MissionGateVia;
  /**
   * On a human line: the key of the mission's decision that asks it now
   * (`Runtime::raise_gates`), so the gate's state is read from the line
   * and the open decision together (PRD mission-human-gate D-09).
   */
  asked?: number;
  /**
   * On a human line: the Views the Conductor showed the operator for it
   * while the node works, before its own lines are met (`hide mission
   * gate <node> --show`, operator decision 2026-11-14), each with when.
   * The gate asks with them; the operator's answer spends them, and so
   * does the node going back to work from a finish
   * (`NodeState::back_to_work`), so the gate waits for the next showing
   * or for the node's own lines. An older build ignores the field.
   */
  shown?: ViewLink[];
  /**
   * On a human line: whether it asks before the node starts or before
   * its CI and checkers (PRD node-presets D-06); a line written before
   * start gates asks at the end. A build before them ignores the field
   * and asks a start gate at the end (docs/missions.md in hide-private,
   * the downgrade limits).
   */
  when?: MissionGateWhen;
  /**
   * On a human line: the node's step, counted from 1, after which the
   * operator looks (`GateInput::after`); none looks before the first step
   * on a start gate and after the last on an end gate. An older build
   * ignores the field and a line written before it names none.
   */
  after?: number;
}
export interface Recorded {
  role: MissionRecordedRole;
  name: string;
  agent_id?: string;
  at_unix_ms: number;
}
/**
 * Why the Conductor went past a line (D-13). `decision` names the
 * operator's answered question it rests on, which the check command and
 * the CI need. `follow_up` names the node of the same mission that carries
 * what a review or verification left open when its round budget was spent
 * (`Criterion::budget_spent`), which a skip of such a line needs; an older
 * build ignores it.
 */
export interface Skip {
  reason: string;
  decision?: number;
  follow_up?: string;
}
/**
 * One agent of a review or verification: what the plan asked for, the
 * registration the Conductor bound to it, and its own answer.
 */
export interface MissionChecker {
  worker: MissionWorker;
  agent_id?: string;
  state: MissionCriterionState & string;
  evidence?: string;
  /**
   * The checker's answer in one short line of the operator's words,
   * which the map shows before the evidence.
   */
  summary?: string;
  at_unix_ms?: number;
  /**
   * The head the answer was given on: the commit the checker named, else
   * the node's pull request head when it answered. A later answer on
   * another head replaces this one in the line's verdict (`Criterion::settle`).
   */
  commit?: string;
  /**
   * The rounds this checker's answers opened: its first answer, then each
   * answer on a head other than its last, or naming no head at all (a
   * node with no pull request, whose checker answers again only on new
   * work). A fresh checker in the slot carries it on (`Criterion::bind`).
   */
  rounds?: number;
  /**
   * The bound checker's pane and its machine, as the ledger names them
   * now (B29): the view fills them, the book never keeps them.
   */
  pane_id?: string;
  machine?: string;
}
/**
 * How many of the checkers that decide a review or verify line passed, as
 * `Criterion::settle` counts them: the one number the map draws.
 */
export interface Tally {
  passed: number;
  total: number;
}
/**
 * A View a decision shows the operator to look at, by the checkout that
 * holds it: a link is a fact recorded when the View was opened or named,
 * never a guess from its name or its time.
 */
export interface ViewLink {
  device_id: string;
  checkout_path: string;
  display_id: string;
  /**
   * The node's attempt the View was opened in (`NodeState::attempts`);
   * a question's own link keeps 0.
   */
  attempt?: number;
  /**
   * When it was opened or named, which orders a question's opened Views
   * newest first.
   */
  at_unix_ms?: number;
  /**
   * On a question: the stopped node's worker, or an agent under it,
   * opened it, where every other link is the Conductor's.
   */
  worker?: boolean;
  /**
   * What the View was when it was linked, so a row keeps it after the
   * View closes and opens it again from here: a question's when the
   * decision linked it (PRD mission-human-gate D-20), a node's when its
   * worker opened it (its `결과`, with-hide/hide#2637). Absent on the
   * Conductor's own link, on a link recorded before it was kept, and for
   * a View no address can open again (an outside file's grant).
   */
  kept?: KeptView;
  /**
   * The kept picture of a node's page as it last drew (mission-136,
   * `runtime/mission_stills.rs`): only on a node's link, never on a
   * question's, and gone when its node's or the total cap drops it.
   */
  still?: PageStill;
}
/**
 * A picture of a page, kept in the page stills folder under `name`
 * (`hide_kit::layout::page_stills_dir`), which says no path.
 */
export interface PageStill {
  name: string;
  /**
   * When it was taken, which orders the oldest out at a cap.
   */
  at_unix_ms: number;
}
/**
 * A mission's progress as a wait on it shows it (D-16): finished nodes of
 * all, a dropped one counted as finished, as `끝 2/7`.
 */
export interface MissionWaitProgress {
  done: number;
  total: number;
}
/**
 * Where an outside node's work goes (`NodeView::outside`).
 */
export interface MissionOutside {
  /**
   * An outside pull request's base as GitHub last answered, or the
   * project's default branch an outside branch is judged against
   * (`Runtime::project_default_branch`); absent while neither is read.
   */
  base?: string;
  /**
   * An outside pull request's state as GitHub last answered; absent for
   * a branch and before GitHub answered.
   */
  state?: PrState;
  /**
   * An outside pull request as its host's unit names it (`!12` on
   * gitlab.com), as `NodeView::pr_reference` is made; absent for a
   * branch, while the project's repository is not read, and from a core
   * before it, which a screen reads as `#n`.
   */
  reference?: ChangeRequestRef;
}
/**
 * How many of a verify node's checks passed.
 */
export interface MissionChecks {
  passed: number;
  total: number;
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
/**
 * The `!` a node's card carries and the line its hover says.
 */
export interface MissionAttention {
  reason: MissionAttentionReason;
  pr: number | null;
  /**
   * The key of the repository `pr` is in, with `pr` (D-7).
   */
  repo?: string;
  /**
   * `pr` as its host's unit names it, as `NodeView::pr_reference` is
   * made, so an unplanned change request no node holds reads `!12` on
   * gitlab.com; absent with none, while the project's repository is not
   * read and from a core before it, which a screen reads as `#n`.
   */
  reference?: ChangeRequestRef;
  /**
   * The operator only for a reason only they settle
   * (`AttentionReason::operator_first`); every other raise is the
   * Conductor's, and the safety net is the mission's.
   */
  to: MissionAttentionTo;
  /**
   * When it was raised, which names it in the operator's answer.
   */
  since_unix_ms: number;
  /**
   * The operator's choices for it, in order (`AttentionReason::choices`).
   */
  choices: MissionOperatorAction[];
  /**
   * For a refused close, how many finished nodes have a line empty now,
   * read from the book the way the close reads it, so the row can say
   * how much is missing; 0 for every other reason.
   */
  unmet_nodes: number;
}
export interface MissionHideMark {
  action: MissionHideAction;
  pr?: number;
  why?: MissionFixReason;
  at_unix_ms: number;
}
/**
 * A node's review or verification rounds as its screens count them: the
 * line, the distinct heads its checkers answered, and the rounds the
 * mission's strength allows.
 */
export interface MissionReviewRounds {
  line: string;
  rounds: number;
  limit: number;
}
/**
 * A warning a node carries now: raised once with one letter to its
 * Conductor, and gone when its fact goes (the review passes, the worker
 * moves, the node finishes or waits, `Mission::wait_of`).
 */
export interface MissionNodeWarning {
  kind: MissionWarningKind;
  /**
   * The fact it stands on, which keys its letter: for failed reviews when
   * the failure that reached the count was recorded, for a stopped worker
   * when its stop was first seen.
   */
  from_unix_ms: number;
  /**
   * When Hide raised it.
   */
  since_unix_ms: number;
  /**
   * When its letter joined the Conductor's queue; none while the queue
   * was full, so each evaluation after asks again until it is told.
   */
  told_unix_ms?: number;
  /**
   * A stopped worker's cause, as it stood when the warning rose, which
   * its letter carries.
   */
  cause?: MissionStopCause;
}
/**
 * A node's wait as every screen draws it (`Mission::wait_of`): why, until
 * when, and whether it is the mission's delay rather than the node's own
 * hold.
 */
export interface MissionNodeWait {
  why: string;
  until_unix_ms: number;
  mission: boolean;
}
/**
 * A node's gate as the map, the phone and `hide mission show` read it.
 */
export interface MissionGate {
  state: MissionGateState;
  /**
   * What the operator looks at, as the plan names it.
   */
  look: string;
  /**
   * Whether it asks before the node starts or once its own lines are
   * met (PRD node-presets D-06).
   */
  when: MissionGateWhen;
  /**
   * The key of the mission's decision that asks it now; none while it
   * waits for the decision to be free, or once it passed.
   */
  ask: number | null;
  /**
   * When it was asked, while it is open and asked: the waiting time.
   */
  since_unix_ms: number | null;
  /**
   * When it has waited long (`오래 기다림`, D-22): the shell compares it
   * with its own clock, so no timer of the core's moves it.
   */
  long_wait_at_unix_ms: number | null;
  /**
   * Where the operator's pass came from, and their words.
   */
  via: MissionGateVia | null;
  said: string | null;
  /**
   * How many cells of the node's steps bar stand before its 👤 pin
   * (`gate_pin`): decided here once, so the desktop's card and the
   * phone's draw it at the same place; none while the bar has no cell.
   */
  pin?: number;
}
/**
 * Who merges a node's pull request and where that merge stands (PRD
 * mission-destination D-10, D-11, D-35, D-45): the person before the
 * card's destination and its `머지할 차례` band (D-53), and what the
 * operator's turn reads. Only for a change delivered by pull request.
 */
export interface MissionNodeMerge {
  by: MissionMergeBy;
  /**
   * Why the plan has the operator merge this node; none when the
   * mission's scope decides who merges it.
   */
  why?: string;
  state: MissionMergeStep;
  /**
   * Still-open held PRs in held order, from the same read as landing,
   * by number: a summary of `pulls` a phone app from before it reads.
   */
  prs: number[];
  /**
   * The same pull requests with their repositories (PRD
   * mission-multi-repo D-7), which every screen reads as the authority.
   */
  pulls: RepoPr[];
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
 * What the Conductor asks the operator beside its question (PRD
 * mission-plan-visibility D-13, B25, B32). `key` names this question, so an
 * answer to one the Conductor has since changed is refused (B26).
 */
export interface MissionQuestion {
  key: number;
  why: string | null;
  options?: string[];
  /**
   * The recommended option, counted from 1 as the command names it.
   */
  recommend: number | null;
  /**
   * The node the decision stopped.
   */
  node: string | null;
  /**
   * The other nodes the decision is about, beside `node`
   * (`hide mission decide --node <key>...`): while it is open they wait
   * on the operator's answer (`Mission::deciding_on`), and its card names
   * them.
   */
  nodes?: string[];
  asked_at_unix_ms: number;
  /**
   * The Views the Conductor linked to this question: the ones `--show`
   * named and the ones it opened since the question before was asked
   * that were still open, oldest first, at most [`VIEW_LINK_LIMIT`]. The map lists them with the node's
   * own (`NodeState::views`) under the question.
   */
  views?: ViewLink[];
  /**
   * The operator asked the Conductor for something to look at before
   * answering (`볼 자료 요청`): asked once per question.
   */
  material_asked?: boolean;
}
export interface MissionAnswer {
  key: number;
  text: string;
  option: number | null;
  /**
   * Where its delivery stands; absent for a Hide Bot thread Conductor's
   * answer, which its next turn takes and which has no delivery to say
   * (PRD bot-thread-conductor D-07).
   */
  state?: MissionAnswerState;
  /**
   * What the answer waits for while it is `waiting`, so the banner says it
   * and offers `지금 보내기` where pressing could help.
   */
  hold?: MissionAnswerHold;
}
/**
 * The letters and notices waiting for one recipient that only the
 * operator can let through: how many letters, how many notices, what the
 * operator does (the first `HeldFor` among them) and when the oldest began
 * to wait.
 */
export interface MissionHeldLetters {
  count: number;
  /**
   * Hide's own notices held with them; absent with none, and from a core
   * before them, which a screen reads as none.
   */
  notices?: number;
  reason: MissionLettersHeldFor;
  since_unix_ms: number;
}
/**
 * The mission's safety net as its card draws it (`MissionView::safety_net`).
 */
export interface MissionSafetyNet {
  /**
   * A Conductor holds the mission: the card leads to its terminal;
   * without one it offers 지휘 다시 열기.
   */
  conductor_present: boolean;
  /**
   * What the card counts its minutes from: the oldest held raise, or the
   * Conductor's arrival when that is later.
   */
  since_unix_ms: number;
  /**
   * The held nodes, oldest raise first.
   */
  nodes: MissionHeldNode[];
  /**
   * Why the Conductor has not got Hide's notice about a held node, when
   * the doorbell holds that notice for something the operator lifts
   * (`Runtime::conductor_notice`): the card then says the Conductor
   * has not heard, not that it has not settled. Absent otherwise.
   */
  notice_held?: MissionLettersHeldFor;
  /**
   * The Conductor's parent Hide told first in this episode, which did not
   * settle it either (mission-144 D5): the card's lower line names it.
   * Absent when no parent was told, and from a core before it.
   */
  parent_told?: MissionNetParent;
  /**
   * The choices on the card as a whole, sent as the `mission_attention`
   * event with no node and `since_unix_ms` set to this card's
   * (`hand_back` while a Conductor holds the mission). Empty from a core
   * before it, which a screen reads as no choice but the terminal.
   */
  choices?: MissionOperatorAction[];
}
/**
 * One node the safety net holds: what its unresolved cell is (its raise's
 * reason, or the standing cell's typed fact) and since when it stands.
 */
export interface MissionHeldNode {
  key: string;
  title: string;
  reason: HeldReason;
  pr: number | null;
  /**
   * `pr` as its host's unit names it, as `NodeView::pr_reference` is
   * made; absent with none, while the project's repository is not read
   * and from a core before it, which a screen reads as `#n`.
   */
  reference?: ChangeRequestRef;
  since_unix_ms: number;
  /**
   * The choices on this node's row (`resume`, `drop`), each sent as the
   * `mission_attention` event with this node and `since_unix_ms` set to
   * this row's. Empty from a core before it.
   */
  choices?: MissionOperatorAction[];
}
/**
 * The parent a card names as told first (`SafetyNetView::parent_told`).
 */
export interface MissionNetParent {
  agent_id: string;
  /**
   * The title the operator's screens give a pane agent when it was told
   * (its row's label), else its registration name; for a thread, `#<n>`,
   * which the screen words by `thread`.
   */
  name: string;
  thread?: number;
  told_at_unix_ms: number;
}
/**
 * One thing a mission asks of the operator now.
 */
export interface MissionTurnAsk {
  kind: MissionAskKind;
  /**
   * The node it is about: a raise's, a worker's.
   */
  node?: string;
  /**
   * A merge's nodes, in the order to take them (`landing_order`).
   */
  nodes?: string[];
  /**
   * Why a worker was raised past its Conductor.
   */
  cause?: Cause;
  /**
   * The line a worker's blocked turn left.
   */
  line?: string;
  /**
   * A worker's person's turn.
   */
  human?: AskHuman;
  /**
   * When it was asked, which orders the list.
   */
  since_unix_ms: number;
}
/**
 * A line the Conductor skipped on its own (no decision of the
 * operator's): the node, the line, why, who and when.
 */
export interface MissionSkip {
  node: string;
  title: string;
  line: string;
  kind: MissionCriterionKind;
  /**
   * The line's own words, for a line the plan wrote (`own`, `defect`);
   * a check, a CI, a review or a verification is named by its kind.
   */
  text?: string;
  reason: string;
  /**
   * The node of the mission that carries what a review or verification
   * left at its round limit (`Skip::follow_up`).
   */
  follow_up?: string;
  by: string;
  at_unix_ms: number;
}
/**
 * The brief the operator asked to read, for one node at a time. `text` is
 * null when the node holds none, so the panel draws nothing rather than an
 * empty box.
 */
export interface MissionBriefSnapshot {
  mission: string | null;
  node: string | null;
  text: string | null;
}
export interface MissionEvent {
  at_unix_ms: number;
  kind: MissionEventKind;
  node?: string;
  status?: MissionNodeStatus;
  line?: string;
  options?: string[];
  count?: number;
  pr?: number;
  /**
   * The repository of `pr` by key, when it is not its node's first
   * (`missions::Attention::repo`, PRD mission-multi-repo D-14).
   */
  repo?: string;
  /**
   * Where an `answered` event's answer came from. Every answer names it,
   * from the first build that kept events, so an `answered` event with
   * none is a withdrawal: no one answered, a Hide Bot thread Conductor
   * took its question back (PRD bot-thread-conductor D-09, B20) and no
   * decision rests on it; the map says 거둠. The mark lives in a field
   * every build has, so an older build that writes the history again
   * keeps it (it shows the event as an answer meanwhile).
   */
  source?: AnswerSource;
  criterion?: string;
  strength?: MissionStrength;
  hide?: MissionHideAction;
  why?: MissionFixReason;
  reason?: MissionAttentionReason;
  action?: MissionOperatorAction;
  /**
   * The key of an act Hide's own evaluation made, from the facts it
   * stands on: the mission, the node and its work round, what was done
   * and the pull request or head it was about (B27). The same facts
   * evaluated again make the same key, and a history holding it takes
   * the event once. None for an event of a command or a person's choice,
   * which happens once.
   */
  id?: string;
}
/**
 * The events of the mission open in the 보기 slot (B18-B21, B31): sent
 * only for that one, so a mission's history never rides every frame. The
 * list is the core's own, shared: publishing it copies a pointer, and it
 * is encoded off the lock with the rest of the frame.
 */
export interface MissionEventsSnapshot {
  mission: string | null;
  events: MissionEvent[];
  /**
   * Events dropped past the limit before the first of these (B21).
   */
  dropped: number;
}
/**
 * The missions the shell draws (D-14), each with what its map needs and
 * nothing the shell would have to work out.
 */
export interface MissionsSnapshot {
  items: Mission[];
  /**
   * The record could not be read at start; the map says so instead of
   * drawing a number (B21).
   */
  failed?: string;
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
 * The operator's turn: the pane's own approval, answer, block or stop, or a
 * raised descendant's ask. It stays until it is answered; reading the pane
 * only marks it read.
 */
export interface PaneBand {
  kind: PaneBandKind;
  reason: string | null;
  since_unix_ms: number | null;
  /**
   * The operator has had the pane focused since the ask arrived.
   */
  read: boolean;
  /**
   * The pane the band opens: the raised descendant, or for a draft the
   * parent holding it.
   */
  action: PaneBandAction | null;
  more: number;
  /**
   * A raised descendant's band (PRD D-43): the lead ask, whose verb, what,
   * who and path the band draws; `more` counts the others.
   */
  raised?: RaisedAsk;
  /**
   * An Answer the core asks for the agent, which the shell words in
   * place of `reason` (`AskSubject`).
   */
  subject?: AskSubject;
}
export interface PaneBandAction {
  pane_id: string;
  label: string;
}
/**
 * One raised descendant as its lineage root shows it (with-hide/hide-private
 * docs/task-identity.md, Delegated escalation): the verb, what to do, who asks, where Open goes and
 * since when. `what` is absent when no label line or letter says it; the
 * shell then words the verb's own fallback.
 */
export interface RaisedAsk {
  verb: RaiseVerb;
  what: string | null;
  /**
   * A question the core asks for the raised descendant (`AskSubject`),
   * which the shell words in place of `what`.
   */
  subject?: AskSubject;
  /**
   * The raised descendant itself, where a tree draws the ask.
   */
  raised_pane_id: string;
  /**
   * The raised descendant's title, even when a draft names its parent as the holder.
   */
  origin_title: string;
  /**
   * The agent the band names: the raised descendant, or for a draft the
   * parent whose input holds it.
   */
  pane_id: string;
  title: string;
  agent_kind: string;
  /**
   * The pane Open goes to: the raised descendant, or the parent holding a draft.
   */
  open_pane_id: string;
  /**
   * The device that pane is on, read from its id by the one address owner
   * (`crate::address`); absent for the core's own node. A device that is
   * not connected publishes no rows to look the pane up in, so the ask
   * names its device itself.
   */
  open_device_id?: string;
  since_unix_ms: number | null;
  /**
   * For an answer: the parent that has not received the letter.
   */
  unreceived_by?: string;
  /**
   * Titles from the root to the agent named, for the name's hover.
   */
  path: string[];
  checkout: string | null;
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
 * The pane floor's answers for the tabs on screen (`docs/UI_BEHAVIOR.md`,
 * The pane floor), judged in the core alone (`runtime::pane_floor`) and
 * only drawn by the web shell: the terminal menu's Split right and the pane
 * menu's Fork agent to the side read `split_right`, and Agent Views' minimum
 * beside a standing desk reads `min_width_px`.
 */
export interface PaneFloor {
  /**
   * Each pane a split right is refused for, by its id, with why.
   */
  split_right: {
    [k: string]: PaneFloorRefusal;
  };
  /**
   * Each tab on screen, by its id, with the least width in CSS pixels its
   * panes need for each to keep the floor: one pane's while it is zoomed.
   */
  min_width_px: {
    [k: string]: number;
  };
}
/**
 * One explicitly correlated pane-focus request and its core-owned outcome.
 */
export interface PaneFocusRequest {
  request_id: string;
  target_pane_id: string;
  phase: string;
  message: string | null;
  retryable: boolean;
}
export interface PaneHeader {
  /**
   * Why the terminal is not live, drawn in the pane's body.
   */
  notice: PaneNotice | null;
  /**
   * What waits on the operator in this pane, drawn on its second row.
   */
  band: PaneBand | null;
  /**
   * This pane agent's own current working sentence; never a descendant's line.
   */
  progress: string | null;
  working: boolean;
  /**
   * The request the second row leads with (PRD pane-last-request B1):
   * present only while the row shows this turn, an ask, a raised ask, the
   * agent working, waiting on children, subagents or background tasks, or
   * a finished turn the operator has not looked at.
   */
  request?: PaneTurnRequest;
  /**
   * The turn finished and the operator has not looked at the pane since
   * (B10); `progress` is then the label's result sentence, if any.
   */
  finished?: boolean;
  /**
   * The agent waits on its children: how many descendants work. The row
   * then says `자식 N개 기다림` after the request, the words its sidebar
   * row says, and never a child's own line.
   */
  waiting_on_children?: number;
  /**
   * The agent rests while subagents run inside its session: how many.
   * The row says `서브에이전트 N개 기다림`, or with children too, `자식 1개 ·
   * 서브에이전트 2개 기다림`.
   */
  waiting_on_subagents?: number;
  /**
   * A turn that waits, or finished and not looked at, left background
   * tasks running: how many, by the turn's work left
   * (`agent_turn::settle`). The row adds `백그라운드 N개 기다림`.
   */
  waiting_on_background?: number;
}
/**
 * The terminal's own state while it is not live: the device is away, the
 * terminal could not be restored, the agent sleeps, the stream ended or has
 * not started.
 */
export interface PaneNotice {
  kind: string;
  tone: PaneNoticeTone;
  reason: string | null;
  since_unix_ms: number | null;
  exit_code: number | null;
}
/**
 * The shown request in one line, the label's summary or its own first line,
 * and its images, which the shell counts.
 */
export interface PaneTurnRequest {
  text: string | null;
  images: number;
}
export interface PaneLayout {
  workspace_id: string;
  tab_id: string;
  focused_pane_id: string;
  zoomed: boolean;
  root: LayoutNode;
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
 * What a project's agents are doing, decided by the core so the shell only
 * draws it (`project_context::agent_presence`).
 */
export interface ProjectAgentPresence {
  /**
   * An awake agent here draws a mark (turn, going, waiting, done or unread);
   * quiet, sleeping or no agents leave it false.
   */
  working: boolean;
  /**
   * Present while the project has a sleeping agent and no awake one.
   */
  asleep?: ProjectAsleepSnapshot;
}
/**
 * A project whose every agent sleeps: it starts folded each time it falls
 * asleep, and stays open once the operator opens it until an agent wakes
 * (the `asleep/<project>` key of `session_open_folds`, D-19).
 */
export interface ProjectAsleepSnapshot {
  /**
   * When the most recent of its agents fell asleep, in Unix milliseconds.
   */
  since_unix_ms: number;
  expanded: boolean;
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
/**
 * One Project's suggestion tab, opened by the same `memory_open` that opens
 * its Memory tab.
 */
export interface ProjectSuggestions {
  /**
   * The catalog Project the shell named.
   */
  workspace_id: string;
  /**
   * The first read has not answered yet.
   */
  loading: boolean;
  unavailable: SuggestionsUnavailable | null;
  /**
   * The tool head's switch for the whole of Hide AI here (B3).
   */
  enabled: boolean;
  /**
   * The one-time `내 구독 사용량을 씀` line was shown (B3).
   */
  intro_seen: boolean;
  status: SuggestionsStatus;
  ai: SuggestionsAi;
  github: SuggestionsGithub;
  settings: SuggestionSettings;
  /**
   * The tab's rows in drawing order: the 고를 것 group, then 반영 중,
   * then the folded 반영됨.
   */
  rows: SuggestionRow[];
  counts: SuggestionCountsSnapshot;
  /**
   * The Hide global instruction every Hide pane session is given (PRD
   * memory-self-improve B5); none until the worker read it.
   */
  global: SuggestionGlobalSnapshot | null;
}
export interface SuggestionSettings {
  suggestions_enabled: boolean;
  quantity: SuggestionQuantity;
  apply_mode: SuggestionApplyMode;
  /**
   * Every signal in a fixed order, with its switch.
   */
  signals: SuggestionSignalSetting[];
  /**
   * Lines the operator skipped with `넘어가기`, which ⚙ restores (D-43).
   */
  dismissed: SuggestionDismissedSnapshot[];
}
export interface SuggestionSignalSetting {
  signal: SuggestionSignal;
  enabled: boolean;
  /**
   * Why the switch is off and cannot be turned on here (B5, D-23).
   */
  unavailable: SuggestionSignalUnavailable | null;
}
export interface SuggestionDismissedSnapshot {
  id: string;
  discomfort: string | null;
  basis: SuggestionBasis | null;
  /**
   * The skip may still bring the line back once when its evidence
   * doubles; false once it came back and was skipped again, which is for
   * good (D-43).
   */
  may_return: boolean;
}
/**
 * The signal and tag a line the deterministic grouping wrote rests on; the
 * shell words a row that has no text from it.
 */
export interface SuggestionBasis {
  signal: SuggestionSignal;
  tag: string;
}
export interface SuggestionRow {
  /**
   * `s12` for a notebook line, `m72` for a Memory card; every
   * `suggestion_action` names the row by it.
   */
  id: string;
  source: SuggestionSource;
  group: SuggestionGroup;
  state: SuggestionState;
  /**
   * 불편, in a person's words.
   */
  discomfort: string | null;
  /**
   * 놓친 것, one sentence.
   */
  cause: string | null;
  /**
   * 고칠 것 in one text: an issue's, and a document fix written before
   * fixes carried a plan.
   */
  fix: string | null;
  /**
   * A document fix as the row shows it before the press: its result
   * title, its file and the words it writes.
   */
  plan: SuggestionPlan | null;
  /**
   * A pull request (`PR 만들기`) or an issue (`이슈 만들기`).
   */
  outcome: SuggestionOutcome;
  basis: SuggestionBasis | null;
  /**
   * Hide applied it by itself (`자동`, D-29).
   */
  auto: boolean;
  /**
   * Why a new suggestion waits instead of being applied.
   */
  hold: SuggestionHold | null;
  /**
   * A new suggestion that rose again after the operator skipped it
   * (`넘어갔지만 다시 생겼어요`, D-43); skipping it now is for good.
   */
  returned_after_skip: boolean;
  /**
   * The problem came back after its fix merged (`문서로는 안 됐어요`).
   */
  escalated: SuggestionEscalationSnapshot | null;
  evidence: SuggestionEvidence[];
  attempt: SuggestionAttemptSnapshot | null;
  watch: SuggestionWatchSnapshot | null;
  /**
   * A global instruction line's own state; none for other rows.
   */
  local: SuggestionLocal | null;
  /**
   * The row's evidence was opened and none of its words could be read,
   * so it cannot be applied (B7).
   */
  evidence_unconfirmed: boolean;
  /**
   * The Memory cards a promotion batch's row carries, which the row
   * names `정정 N개 문서에 반영` (PRD hide-ai-branch-first-apply B20);
   * empty for a notebook line.
   */
  memory_cards: number[];
  /**
   * A Memory card offered for the documents: what it says and how much
   * the operator leaned on it; none for other rows.
   */
  memory: SuggestionMemory | null;
}
/**
 * What a document fix changes, written by the investigation once it has
 * looked: the result in a few words, the file and the draft.
 */
export interface SuggestionPlan {
  /**
   * What changes, as a result (`머지 절차를 문서에 적어 두기`).
   */
  title: string;
  /**
   * The file the fix edits, from the repository root.
   */
  path: string;
  /**
   * The repository has no such file yet, so the fix makes it; checked on
   * the Project's machine when the plan was written.
   */
  new_file: boolean;
  /**
   * The words to add or change, as they would be written.
   */
  draft: string;
}
export interface SuggestionEscalationSnapshot {
  /**
   * The fix level now suggested: 1 a script or a check, 2 a hook.
   */
  level: number;
  previous_pr_url: string | null;
  /**
   * The same pull request as its host's unit names it, which the screen
   * compares and opens it by.
   */
  previous_pr_reference: ChangeRequestRef | null;
}
/**
 * One piece of evidence a row links (B10); a session whose record is gone
 * is drawn dimmed and cannot be opened, and a pull request opens by its
 * `url`.
 */
export interface SuggestionEvidence {
  kind: SuggestionEvidenceKind;
  signal: SuggestionSignal;
  /**
   * An improvement's kind, which the row shows as a chip (B25).
   */
  improvement: SuggestionImprovementKind | null;
  /**
   * The session's agent and native id, for a session.
   */
  agent: string | null;
  session_id: string | null;
  pr_number: number | null;
  url: string | null;
  /**
   * A pull request's `url` as its host's unit names it.
   */
  reference: ChangeRequestRef | null;
  at_unix_ms: number;
  gone: boolean;
  /**
   * How an ignored memory had been given to that session (B15).
   */
  given: SuggestionGiven | null;
  /**
   * The words, masked and cut, once the row's evidence was opened (PRD
   * memory-self-improve B7).
   */
  excerpt: string | null;
  /**
   * They could not be read again (`근거 확인 불가`).
   */
  unreadable: boolean;
  /**
   * The Hide Bot thread a session's evidence is, with the item of the
   * words it rests on, which the row's chip names and opens in place of a
   * session (PRD bot-thread-analysis D-10, B15); absent for a session.
   */
  thread?: ThreadSource;
}
export interface SuggestionAttemptSnapshot {
  phase: SuggestionAttemptPhase;
  started_at_unix_ms: number;
  pr_number: number | null;
  url: string | null;
  /**
   * `url` as its host's unit names it, when it is a pull request's.
   */
  reference: ChangeRequestRef | null;
  /**
   * The pane of the agent while it lives, as the agent lists name it:
   * `에이전트 ↗` opens it, and the row reads the agent's own question
   * from that list's row.
   */
  agent_pane: string | null;
  /**
   * Why a failed attempt failed, or why a ready branch's merge did not
   * happen (`merge_dirty`, `merge_conflict`), as a code the shell words.
   */
  failure: string | null;
  /**
   * The branch the attempt works on and, once ready, what it holds.
   */
  branch: SuggestionBranch | null;
  /**
   * What the agent was asked to do: `branch`, `pr` or `rebase`, which
   * the working line words (`고치는 중`, `PR 만드는 중`, `다시 맞추는 중`).
   */
  purpose: SuggestionAttemptPurpose;
}
/**
 * A ready branch, as the row and its branch card draw it (PRD
 * hide-ai-branch-first-apply D-02, B3, B4).
 */
export interface SuggestionBranch {
  name: string;
  /**
   * The branch it is compared with and merges into.
   */
  base: string | null;
  /**
   * The attempt's worktree on the Project's machine, whose committed
   * changes a file of the card opens; none once it is gone.
   */
  checkout: string | null;
  files: SuggestionBranchFileSnapshot[];
  files_total: number;
  added: number;
  removed: number;
  /**
   * Whether GitHub's base takes a direct push, which offers `{base}에 바로
   * 올리기` in a Project whose GitHub is connected.
   */
  push: SuggestionBranchPush;
  /**
   * How many commits of its own the local base had that GitHub's did
   * not, as the last push found; none when no push found it apart.
   */
  base_unpushed: number | null;
  /**
   * The branch a sync kept the local base's own commits on
   * (`내 커밋은 local-main-1030 브랜치로 옮겼어요`).
   */
  moved_to: string | null;
  /**
   * The files a sync found unsaved where the base is checked out.
   */
  base_unsaved: string[];
}
export interface SuggestionBranchFileSnapshot {
  /**
   * Repository-relative.
   */
  path: string;
  added: number;
  removed: number;
  binary: boolean;
}
export interface SuggestionWatchSnapshot {
  /**
   * Sessions in a checkout holding the merge, so far.
   */
  sessions_seen: number;
  sessions_needed: number;
}
/**
 * A row whose fix is a line of the Hide global instruction (outcome
 * `local`, D-07): the line, the preview its press is checked against, and
 * what the last press did.
 */
export interface SuggestionLocal {
  line: string;
  /**
   * What `apply` sends back as `preview`, so a file changed since is
   * refused with a new one (B8); none when the line cannot be written
   * now (`failure` says why) or is already in the file.
   */
  preview: string | null;
  /**
   * The file already has the line, by an earlier fix or by hand.
   */
  present: boolean;
  applied_at_unix_ms: number | null;
  /**
   * Said again in a session that was given it, so offered again (B11).
   */
  recurred: boolean;
  failure: SuggestionLocalFailure | null;
}
/**
 * A Memory card offered for the documents, as its row opens: the card's
 * text and its evidence. The document it goes into is the agent's choice,
 * shown as a branch before it merges.
 */
export interface SuggestionMemory {
  /**
   * The card's text, cut as the Memory list cuts it.
   */
  body: string | null;
  /**
   * Sessions that carried the operator's own words for it.
   */
  human_sessions: number;
  /**
   * Sessions whose agent read it in full.
   */
  pulled_sessions: number;
}
/**
 * The tab's number and the rail's (D-01).
 */
export interface SuggestionCountsSnapshot {
  /**
   * What the operator has to do in the 제안 tab: new suggestions and
   * rows that are the operator's turn.
   */
  suggestions: number;
  /**
   * The 제안 tab's number plus the Memory tab's own; none while the head
   * switch is off.
   */
  rail: number;
}
/**
 * The Hide global instruction, as the 제안 tab shows it: its file, which
 * `파일 열기` opens, and why sessions are not given it when they are not.
 */
export interface SuggestionGlobalSnapshot {
  path: string;
  unusable: GlobalInstructionUnusable | null;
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
 * One entry of the recent list: the ids that open the checkout and the
 * facts that draw its row while its device has no catalog to read them from.
 *
 * No project id is kept: a device project's id changes when its facts
 * resolve, and a checkout id already names the project it is in on this
 * machine, so the shell finds the project from the checkout in the live
 * catalog. The names are the ones the checkout had when it was last in
 * front; a connected device's row is drawn from its catalog instead. No
 * device name is kept: the row's device is a listed one, which the shell
 * names from its row in its own language. A record from an older build
 * still carries a `device_name`, which is read past.
 */
export interface RecentCheckout {
  device_id: string;
  checkout_id: string;
  project_name: string;
  /**
   * The checkout's branch, else its label.
   */
  branch: string;
}
export interface RecentClosed {
  count: number;
  top_label: string | null;
  restoring: boolean;
  notices: RecentClosedNotice[];
  /**
   * Close reservations whose topology is not confirmed yet. These are
   * deliberately separate from `count`: a pending close must not evict a
   * confirmed undo entry or become reopenable by accident.
   */
  pending: RecentClosedPending[];
  can_reopen: boolean;
  reopen_blocked_reason: string | null;
}
export interface RecentClosedNotice {
  pane_id: string | null;
  message: string;
}
export interface RecentClosedPending {
  key: string;
  target_id: string;
  label: string;
  phase: string;
  checking: boolean;
  message: string | null;
  retryable: boolean;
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
 * A program still running in a worktree its panes were closed for.
 */
export interface RunningProgram {
  name: string;
  pid: number;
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
export interface SessionCheckoutFolds {
  empty: string[];
  /**
   * Worktrees whose unresolved agents are all delegated children. They get
   * no checkout line and sit in no fold: the way to a child is the tree of
   * the root that owns it.
   */
  child_only: string[];
  cleanup: string[];
  empty_open: boolean;
  cleanup_open: boolean;
  open_prs: number;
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
/**
 * A find over the open thread's whole record (`session_thread_find`), or
 * over a Hide Bot conversation's (`bot`): what it found, counted from the
 * newest hit, and which one the screen shows. An empty `term` is no find.
 */
export interface SessionThreadFindSection {
  generation: number;
  term: string;
  /**
   * The hit shown, 1 for the newest; 0 while none is.
   */
  index: number;
  total: number;
  /**
   * The record holds more than was searched: the count is of its newer
   * part (at most 1000 hits from at most 64 pages).
   */
  truncated: boolean;
  searching: boolean;
  /**
   * Why the search stopped short, with the hits it found before.
   */
  unavailable_reason?: FindUnavailable;
  current?: ThreadFindHit;
  /**
   * The bot conversation searched; none for the open session's.
   */
  bot?: BotConversation;
  /**
   * A bot conversation's hit shown: a thread's item id (its first post's
   * too), or a room's thread number.
   */
  item?: number;
}
/**
 * Where a hit stands: the page it is on, named as the screen names a page
 * (`ThreadPageSnapshot::record` and `start`), and its update's place there.
 */
export interface ThreadFindHit {
  record: string;
  start: number;
  update: number;
}
export interface SessionThreadHistorySection {
  generation: number;
  /**
   * The whole pages before the tail, oldest first.
   */
  pages: ThreadPage[];
}
/**
 * One page of the thread: ACP session updates as the reader wrote them
 * (`sessionUpdate` names the variant, fields in camelCase), each `hide`
 * call on it by the tool call id it replaces, and where the sessions the
 * page names run.
 */
export interface ThreadPage {
  /**
   * The record file the page was read from (its incarnation), and where
   * the page begins in it, a byte offset: together the page's name, which
   * reading a page before it, the live page filling and joining the kept
   * ones, or the oldest kept page being let go never changes, and which a
   * record replaced at the same path never shares, so a screen keys a line
   * by them and the line's place in the page.
   */
  record: string;
  start: number;
  updates: ThreadUpdate[];
  parts: {
    [k: string]: ThreadPart;
  };
  /**
   * Each session a letter or a spawn on the page names (its registration
   * id or name, as written) that a live registration answers to, by that
   * name: a chip draws the session's row (B26). A name no live
   * registration answers to is left out, and the chip draws the name.
   */
  sessions: {
    [k: string]: ThreadSession;
  };
}
/**
 * The shape of one ACP session update: `sessionUpdate` names the variant,
 * and its other fields are the protocol's, in camelCase.
 */
export interface ThreadUpdate {
  sessionUpdate: string;
  [k: string]: unknown;
}
/**
 * Where a session a thread names runs: its pane as the agent rows key it,
 * on its machine.
 */
export interface ThreadSession {
  pane_id: string;
  machine: string;
  /**
   * A display name when available without a sidebar row, including a bot's name.
   */
  name?: string;
}
export interface SessionThreadInput {
  request_id: string;
  state: ThreadInputState;
  /**
   * A stable code the screen words, for a refusal.
   */
  reason?: string;
}
export interface SessionThreadSection {
  /**
   * Advances with every open, so a screen tells a new thread from the
   * one it drew and an older page or input answers only this one.
   */
  generation: number;
  state: SessionThreadState;
  /**
   * The pane the thread was opened for, as the core names it (a device's
   * pane as `remote:<device>:pane:<id>`); `None` while closed.
   */
  pane_id: string | null;
  /**
   * The machine whose node reads the record.
   */
  machine: string | null;
  failure: SessionThreadFailure | null;
  pane: SessionThreadPane;
  /**
   * Whether that machine's node can be reached now; a thread whose node
   * is not keeps what it read, dimmed (B23).
   */
  connected: boolean;
  /**
   * Whether the session holds records before the oldest page read.
   */
  has_older: boolean;
  older: SessionThreadOlder;
  /**
   * The kept pages end before the record does: a find moved them to an
   * older hit (`session_thread_find`), or reading older went past the
   * pages kept (`session_thread_older`), so no live page is read and `tail`
   * is empty until reading newer (`session_thread_newer`) reaches the
   * record's end, or the screen reopens at the newest page.
   */
  detached?: boolean;
  /**
   * The read of the page after the newest kept one, while detached.
   */
  newer: SessionThreadOlder;
  /**
   * The page the session is still writing, read again as it writes.
   */
  tail: ThreadPage | null;
  input: SessionThreadInput | null;
  /**
   * The operator's words that wait for the pane's agent to rest (PRD
   * desk-queue); none while it holds none.
   */
  queue: InputQueue | null;
  /**
   * Words the pane's terminal input holds, which the strip above the box
   * shows (`runtime/leftover.rs`); none while it holds none or was not
   * read.
   */
  leftover: ThreadLeftover | null;
  /**
   * The model and effort the session runs with as Hide knows them, each
   * with where it came from (docs/adr/0026-session-threads.md, A
   * session's model and effort).
   */
  choice: ThreadChoice;
}
/**
 * Words left in a pane's terminal input, as the strip above every
 * conversation box shows them (`docs/delivery.md`, Words left in the
 * terminal's input).
 */
export interface ThreadLeftover {
  /**
   * What the terminal's input shows, line by line as the agent drew it.
   */
  text: string;
  /**
   * A send was refused for them: `터미널 입력칸에 남은 말이 있어 안 보냈어요`.
   */
  refused: boolean;
}
/**
 * The model and the effort a session's bar shows: what the operator picked
 * in Hide, else what the session's records name; each absent where neither
 * says, which a screen shows as the agent's default. A pane's session and a
 * Hide Bot thread's both carry it, made by [`ThreadChoice::of`].
 */
export interface ThreadChoice {
  model?: ThreadChoiceValue;
  effort?: ThreadChoiceValue;
}
/**
 * One field of a [`ThreadChoice`].
 */
export interface ThreadChoiceValue {
  value: string;
  from: ChoiceFrom;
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
 * The project the sidebar's 태스크 and PR lists are narrowed to: one
 * registered project on one machine, kept until the operator lifts it.
 */
export interface SidebarProject {
  device_id: string;
  workspace_id: string;
}
/**
 * The sidebar's per-device section layout (`ui_state.sidebar_sections`,
 * mission-170): display order of all three sections, which sections are folded
 * to their head row, and which sections are hidden (restorable from Settings).
 */
export interface SidebarSections {
  order: SidebarSection[];
  folded: SidebarSection[];
  hidden: SidebarSection[];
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
 * One 마무리 맡기기 and where it stands: `sending` while the words go to the
 * session's pane or a new agent starts, `sent` once they went, `failed`
 * with the reason in the diagnostic log (PRD project-panel-results B12,
 * B13).
 */
export interface StrayHandOff {
  request_id: string;
  checkout_id: string;
  state: HandOffState;
}
/**
 * The section: absent until the tool opens a Project, then the opened
 * Project's suggestions, or `None` once the tool closes it.
 */
export interface SuggestionsSection {
  project: ProjectSuggestions | null;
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
/**
 * What keeps a temporary project listed before an agent works in it.
 */
export interface TemporaryProject {
  /**
   * The registration of the agent that added the project, until an agent
   * is first registered working there: until then the project stays
   * while that registration lives, and after it the project leaves once
   * no live (running or asleep) registration works in it.
   */
  opener?: string;
}
export interface TerminalPane {
  pane_id: string;
  closed: boolean;
  exit_code: number | null;
  transport_state: string;
  transport_message: string | null;
  transport_generation: number;
  transport_attempt: number;
  transport_last_attempt_at_unix_ms: number | null;
  transport_exit_category: string | null;
  transport_retry_decision: string;
  /**
   * True while an operator-requested Retry on a failed pane is running.
   */
  retrying?: boolean;
  /**
   * Reason the last operator-requested Retry on a failed pane failed,
   * shown on the pane itself instead of a global error banner.
   */
  retry_error?: string;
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
export interface Workspace {
  agent_scope: AgentScope;
  home_issues: ProjectIssues;
  /**
   * The project's tasks in the source-neutral shape the web reads
   * (`tasks.rs`); `home_issues` stays as older readers read it.
   */
  tasks: ProjectTasks;
  /**
   * The project's pull requests as `gh pr list` answered them, one per
   * branch, for the Overview's PRs tab (PRD overview-lenses-prs), where a
   * pull request with no checkout here (a bot's branch) is a row too. A
   * local Git project's only, and absent from the wire while empty.
   */
  pull_requests?: PullRequest[];
  id: string;
  label: string;
  path: string;
  remote_target_id: string | null;
  expanded: boolean;
  device_id: string;
  repo_name: string;
  is_git: boolean;
  default_branch: string | null;
  /**
   * Local branch refs available as a base for a new worktree. This is not
   * derived from checkout rows because a valid base need not be checked
   * out anywhere.
   */
  branches: string[];
  registered: boolean;
  temporary: boolean;
  /**
   * The engine workspaces whose panes sit in this project, in engine order.
   * Project identity is the repository path, not an engine workspace id, so
   * the engine dropping its workspace when the last pane closes leaves the row
   * and the persisted focus in place. Commands that need any workspace use
   * the first entry; purpose projection and persistence use the last
   * checkout occupant because that is the token whose value wins. An empty
   * list means the engine has none here yet. Commands may reuse an entry only
   * while no other project also contains it.
   */
  session_workspace_ids: string[];
  /**
   * The newest activity anywhere in this project, in Unix milliseconds:
   * the latest of its checkouts' last commit and its agents' last activity,
   * the same signal `project_context::sort_projects` orders the list by.
   * Absent when the project has neither, so the row can leave its time
   * blank instead of claiming the epoch. An additive snapshot field: the
   * shell reads it when present and keeps its previous behavior when not.
   */
  last_activity_unix_ms: number | null;
  /**
   * Whether the operator pinned this project's registration. A pinned
   * project sorts before its device's unpinned ones and is exempt from the
   * device's inactive fold; the shell draws the pinned rows under their own
   * `Pinned` section. It is the registration's flag carried onto the row
   * (D-07), so an unregistered workspace is never pinned.
   */
  pinned: boolean;
  /**
   * The sidebar, phone and project picker omit internal workspaces
   * for automation runs and workers in a bot's own folder. Absent
   * while false.
   */
  unlisted?: boolean;
  checkouts: Checkout[];
  /**
   * Checkout rows grouped after the active rows in this project. The full
   * rows stay in `checkouts`, which remains the authority for focus,
   * search, tab state, and every non-sidebar consumer.
   */
  inactive_checkouts: InactiveCheckoutGroupSnapshot;
  session_folds: SessionCheckoutFolds;
  /**
   * What the project's agents are doing, which the sidebar row draws as
   * its name's weight and its sleeping fold (PRD sidebar-titlebar-refresh
   * D-02, D-03, D-20).
   */
  agent_presence: ProjectAgentPresence;
  /**
   * What `Remove project…` would close, counted by the core so the
   * confirmation names the same panes the close will send to the engine
   * (D-10). Both are zero for a project the engine has no pane in, which is
   * the registration-only removal.
   */
  removal: WorkspaceRemovalGateSnapshot;
  /**
   * A local Git project's allocated disk, for the web Overview's facts
   * line. Absent from the wire until the project has a size, a reason it
   * has none, or a measurement in flight, so an unmeasured project keeps
   * exactly its keys.
   */
  disk?: ProjectDisk;
  /**
   * The disk cleanup review or run of this project, while there is one.
   */
  cleanup?: DiskCleanup;
}
/**
 * The counts the project removal confirmation reads (D-10).
 */
export interface WorkspaceRemovalGateSnapshot {
  pane_count: number;
  /**
   * Panes whose agent is currently working.
   */
  running_agent_count: number;
}
export interface WorkspaceRegistration {
  /**
   * None preserves the root default for registrations written before this choice existed.
   */
  primary_checkout_id: string | null;
  id: string;
  label: string;
  path: string;
  /**
   * The node id for this machine. Stores written before node ids are
   * converted once at launch (`node_migration`), so none is missing.
   */
  device_id: string;
  /**
   * Absent in a store written before projects could be pinned, which
   * loads as unpinned without a warning (D-07). Removing the registration
   * takes the pin with it; nothing else about the pin is stored.
   */
  pinned: boolean;
  /**
   * Set while the project is one an agent added with `hide <path>` and
   * the operator has not taken as theirs: it leaves the list once nothing
   * works in it (`Runtime::settle_temporary_projects`). The operator's
   * pin, add, own `hide <path>`, new tab or agent start there clears it.
   */
  temporary?: TemporaryProject;
}
/**
 * The accepted deletion, measured before any pane closes and executed by
 * the worker only after the engine confirms every pane is gone.
 */
export interface WorktreeRemoval {
  id: number;
  /**
   * The device the worktree is on; `None` is this machine. Its path and
   * panes are that device's.
   */
  device_id: string | null;
  repository_root: string;
  checkout_path: string;
  expected_head_sha: string | null;
  expected_branch: string | null;
  protected_base_branch: string | null;
  branch: string | null;
  delete_branch: boolean;
  /**
   * The branch goes with `git branch -D`: the operator was told it holds
   * commits the base does not.
   */
  force_delete_branch: boolean;
  /**
   * The operator accepted losing the folder's changes, so the recheck
   * lets dirt through and Git removes with `--force`.
   */
  discard_changes: boolean;
  expected_ignored_repositories: string[];
  phase: string;
  /**
   * How it ended, or why it stopped, as the delete dialog words it; the
   * sentences stay in the `worktree_removal` diagnostics.
   */
  notice: RemovalNotice | null;
}
/**
 * One WSL distribution of this PC, as Add device lists it.
 */
export interface WslDistribution {
  name: string;
  /**
   * The name the device gets when it is added (PRD wsl-device D-20).
   */
  device_name: string;
  /**
   * 1 or 2; only a WSL 2 distribution connects.
   */
  wsl_version: number;
  /**
   * The distribution `wsl.exe` runs when none is named.
   */
  default: boolean;
  /**
   * The name of the registered device that already is this distribution.
   */
  added_as: string | null;
  /**
   * Why it cannot be connected.
   */
  problem: WslProblem | null;
}

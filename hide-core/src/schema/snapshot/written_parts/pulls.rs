//! Pull requests, issues and the backlog, and the operations around them.

use super::{Written, assert_described, text, value};
use crate::agent_state::work::family::{PrGroup, SessionPull, SessionPulls};
use crate::code_host::{ChangeRequestRef, HostAccess, HostDeclaration, Operation, RepositoryRef};
use crate::github::SearchKind;
use crate::issues::{
    IssueLinkSnapshot, IssueReference, IssueSnapshot, ProjectIssuesSnapshot, SubIssueSnapshot,
    SubIssuesSnapshot,
};
use crate::links::ledger::{
    BacklogMissedKey, MissedSource, PrSettlement, SessionIdentity, SettledState, ThreadSource,
};
use crate::mission_repos::RepoPr;
use crate::model::{
    BacklogFailure, BacklogItemSnapshot, BacklogOriginSnapshot, BacklogPhase, BacklogUndoSnapshot,
    BranchDiffSnapshot, CodedFailure, ExtraQuery, GithubSearchResult, GithubSearchSnapshot,
    GithubStatusSnapshot, IssueDetailSnapshot, IssueSettingsSnapshot, IssueUpdateSnapshot,
    IssueWorkSnapshot, MergeQueuePlace, MergeState, PrCardFile, PrCardMerge, PrCardPart,
    PrCardSnapshot, PrCardThread, PrChangeRequest, PrCheckCounts, PrFailedCheck,
    PrFeedbackSnapshot, PrLinkSnapshot, PrLinkStep, PrReviewer, PrReviewerState, PrState,
    PrWorkSnapshot, PrWriteAction, PrWriteFailure, PrWriteSnapshot, ProjectAddOutcome,
    ProjectAddReceiptSnapshot, PullRequestBadge, PullRequestChecks, PullRequestSnapshot,
    PullRequestWork, ReadPhase, RepositoryCloneSnapshot, RepositoryOnScreen, RequestPhase,
    ReviewAsk, ReviewDecision, ReviewRequest, ReviewRequestKind, TaskOperationSnapshot, TaskView,
    WorktreeNameSnapshot, WritePhase,
};
use crate::tasks::{
    ProjectTasksSnapshot, TaskBoardSnapshot, TaskComment, TaskLabel, TaskRefSnapshot, TaskSnapshot,
    TaskSourceSnapshot, TaskSubIssueSnapshot, TaskSubIssuesSnapshot, TodoColumn, TodoSnapshot,
};
use hide_node_link::change_request::PrMergeMethod;
use hide_node_link::gh::GithubFailureCategory;
use hide_node_link::git::DiffNotice;

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![
        ("PullRequest", value(pull_request_snapshot())),
        ("GithubStatus", value(github_status_snapshot())),
        ("GithubStatus", value(GithubStatusSnapshot::default())),
        ("PrWork", value(pr_work_snapshot())),
        ("PrWork", value(PrWorkSnapshot::default())),
        ("IssueWork", value(issue_work_snapshot())),
        ("IssueWork", value(IssueWorkSnapshot::default())),
        ("IssueSettings", value(issue_settings_snapshot())),
        ("ProjectIssues", value(project_issues_snapshot())),
        ("ProjectIssues", value(ProjectIssuesSnapshot::default())),
        ("ProjectTasks", value(project_tasks_snapshot())),
        ("ProjectTasks", value(ProjectTasksSnapshot::default())),
        ("TaskBoardSnapshot", value(task_board_snapshot())),
        (
            "IssueLink",
            value(IssueLinkSnapshot {
                issue: issue_snapshot(),
                source: text("source"),
            }),
        ),
        ("TaskView", value(TaskView::Status)),
        ("SessionPulls", value(session_pulls())),
        ("PrGroup", value(pr_group())),
        ("RepoPr", value(repo_pr())),
        ("PrSettlement", value(pr_settlement())),
        ("ProjectAddReceipt", value(project_add_receipt_snapshot())),
        ("TaskOperation", value(task_operation_snapshot())),
        ("RepositoryClone", value(repository_clone_snapshot())),
        ("MergeQueuePlace", value(MergeQueuePlace::Unknown)),
        ("MergeQueuePlace", value(MergeQueuePlace::NotQueued)),
        ("MergeQueuePlace", value(MergeQueuePlace::At(1))),
        ("MergeQueuePlace", value(MergeQueuePlace::Unsupported)),
        ("DiffNotice", value(DiffNotice::Truncated { limit_kb: 1 })),
        ("DiffNotice", value(DiffNotice::NoBase)),
        ("DiffNotice", value(DiffNotice::NoBranchChanges)),
        ("DiffNotice", value(DiffNotice::NoUncommittedChanges)),
        ("DiffNotice", value(DiffNotice::Unreadable)),
        (
            "DiffNotice",
            value(DiffNotice::Outside { root: text("root") }),
        ),
        (
            "ProjectAddReceipt",
            value(added(ProjectAddOutcome::Pending)),
        ),
        ("ProjectAddReceipt", value(added(ProjectAddOutcome::Added))),
        (
            "ProjectAddReceipt",
            value(added(ProjectAddOutcome::Refused {
                kind: text("kind"),
                message: text("message"),
            })),
        ),
    ]
}

pub(super) fn issue_reference() -> IssueReference {
    IssueReference {
        repository: text("repository"),
        number: 1,
    }
}

fn review_request() -> ReviewRequest {
    ReviewRequest {
        kind: ReviewRequestKind::User,
        name: text("name"),
    }
}

fn pr_failed_check() -> PrFailedCheck {
    PrFailedCheck {
        name: Some(text("name")),
        url: Some(text("url")),
    }
}

fn pr_check_counts() -> PrCheckCounts {
    PrCheckCounts {
        total: 1,
        passed: 1,
        failed: 1,
        running: 1,
        waiting: 1,
        skipped: 1,
        unknown: 1,
    }
}

fn pr_reviewer() -> PrReviewer {
    PrReviewer {
        login: text("login"),
        team: true,
        state: PrReviewerState::ChangesRequested,
        at_unix_ms: Some(1),
    }
}

fn pull_request_work() -> PullRequestWork {
    PullRequestWork {
        author: Some(text("author")),
        author_is_bot: true,
        mine: Some(true),
        merge_state: MergeState::Unknown,
        review_requests: vec![review_request()],
        asked_of_me: ReviewAsk::Unknown,
        failed_checks: vec![pr_failed_check()],
        pending_checks: 1,
        check_counts: Some(pr_check_counts()),
        running_checks: Default::default(),
        checks_cancelled: Default::default(),
        checks_running: Default::default(),
        queue: MergeQueuePlace::At(1),
        review_requested_at_unix_ms: Some(1),
        reviewers: Some(vec![pr_reviewer()]),
        reviewers_more: 1,
        required_approvals: Some(1),
        sessions: Default::default(),
        checkouts: Default::default(),
    }
}

fn repository_ref() -> RepositoryRef {
    RepositoryRef {
        host: text("host"),
        authority: text("authority"),
        path: text("path"),
    }
}

pub(super) fn change_request_ref() -> ChangeRequestRef {
    ChangeRequestRef {
        repository: repository_ref(),
        number: 1,
        key: text("key"),
        label: text("label"),
        url: text("url"),
        checks_url: text("checks_url"),
        files_url: text("files_url"),
    }
}

pub(super) fn pull_request_snapshot() -> PullRequestSnapshot {
    PullRequestSnapshot {
        closing_issues: vec![issue_reference()],
        title: text("title"),
        checks: PullRequestChecks::Unknown,
        number: 1,
        head_branch: text("head_branch"),
        base_branch: text("base_branch"),
        url: text("url"),
        badge: PullRequestBadge::Merged,
        review: Some(ReviewDecision::ReviewRequired),
        is_draft: true,
        merged_at_unix_ms: Some(1),
        updated_at_unix_ms: Some(1),
        created_at_unix_ms: Some(1),
        closed_at_unix_ms: Some(1),
        head_oid: Some(text("head_oid")),
        cross_repository: true,
        work: pull_request_work(),
        reference: Some(change_request_ref()),
    }
}

fn host_access() -> HostAccess {
    HostAccess {
        program: text("program"),
        minimum_version: text("minimum_version"),
        sign_in: text("sign_in"),
    }
}

fn host_declaration() -> HostDeclaration {
    HostDeclaration {
        key: text("key"),
        name: text("name"),
        operations: vec![Operation::Merge],
        access: host_access(),
    }
}

fn repository_on_screen() -> RepositoryOnScreen {
    RepositoryOnScreen {
        name: text("name"),
        url: text("url"),
    }
}

pub(super) fn github_status_snapshot() -> GithubStatusSnapshot {
    GithubStatusSnapshot {
        failure_category: Some(GithubFailureCategory::NotInstalled),
        available: true,
        loading: true,
        stale: true,
        last_success_at_unix_ms: Some(1),
        unavailable_reason: Default::default(),
        unread_queries: vec![ExtraQuery::Account],
        host: Some(host_declaration()),
        repository: Some(repository_on_screen()),
    }
}

pub(super) fn coded_failure() -> CodedFailure {
    CodedFailure {
        code: text("code"),
        limit: Some(1),
    }
}

fn pr_link_snapshot() -> PrLinkSnapshot {
    PrLinkSnapshot {
        request_id: text("request_id"),
        workspace_id: text("workspace_id"),
        pr_number: 1,
        step: PrLinkStep::Create,
        phase: RequestPhase::Working,
        issue_key: Some(text("issue_key")),
        issue_id: Some(text("issue_id")),
        created: true,
        failure: Some(coded_failure()),
    }
}

fn pr_change_request() -> PrChangeRequest {
    PrChangeRequest {
        author: Some(text("author")),
        body: text("body"),
    }
}

fn pr_feedback_snapshot() -> PrFeedbackSnapshot {
    PrFeedbackSnapshot {
        request_id: text("request_id"),
        device_id: text("device_id"),
        root: text("root"),
        pr_number: 1,
        phase: ReadPhase::Reading,
        body: Some(text("body")),
        failed_checks: vec![pr_failed_check()],
        change_requests: vec![pr_change_request()],
        failure: Some(text("failure")),
    }
}

fn pr_card_file() -> PrCardFile {
    PrCardFile {
        path: text("path"),
        additions: 1,
        deletions: 1,
        generated: true,
    }
}

fn pr_card_thread() -> PrCardThread {
    PrCardThread {
        reviewer: Some(text("reviewer")),
        path: text("path"),
        line: Some(1),
        text: text("text"),
    }
}

fn pr_card_merge() -> PrCardMerge {
    PrCardMerge {
        methods: vec![PrMergeMethod::Merge],
        queue: true,
        can_merge: true,
        host_sets_method: true,
    }
}

fn pr_write_snapshot() -> PrWriteSnapshot {
    PrWriteSnapshot {
        action: PrWriteAction::Merge,
        head: text("head"),
        method: Some(PrMergeMethod::Merge),
        phase: WritePhase::Working,
        reason: Some(PrWriteFailure::HeadMoved),
    }
}

fn pr_card_snapshot() -> PrCardSnapshot {
    PrCardSnapshot {
        workspace_id: text("workspace_id"),
        number: 1,
        host: Some(host_declaration()),
        reading: true,
        head: Some(text("head")),
        body: Some(text("body")),
        files: Some(vec![pr_card_file()]),
        files_total: 1,
        threads: Some(vec![pr_card_thread()]),
        merge: Some(pr_card_merge()),
        failed: vec![PrCardPart::Body],
        checks_completed_at_unix_ms: Some(1),
        review_at_unix_ms: Some(1),
        write: Some(pr_write_snapshot()),
    }
}

fn branch_diff_snapshot() -> BranchDiffSnapshot {
    BranchDiffSnapshot {
        workspace_id: text("workspace_id"),
        row: text("row"),
        path: text("path"),
        reading: true,
        failed: true,
        text: Some(text("text")),
        notice: Some(DiffNotice::Truncated { limit_kb: 1 }),
        tip: Default::default(),
    }
}

fn pr_work_snapshot() -> PrWorkSnapshot {
    PrWorkSnapshot {
        link: Some(pr_link_snapshot()),
        feedback: Some(pr_feedback_snapshot()),
        cards: vec![pr_card_snapshot()],
        branch_diffs: vec![branch_diff_snapshot()],
    }
}

fn task_label() -> TaskLabel {
    TaskLabel {
        name: text("name"),
        color: Some(text("color")),
    }
}

fn task_comment() -> TaskComment {
    TaskComment {
        author: Some(text("author")),
        created_at_unix_ms: Some(1),
        body: text("body"),
    }
}

fn issue_detail_snapshot() -> IssueDetailSnapshot {
    IssueDetailSnapshot {
        workspace_id: text("workspace_id"),
        device_id: text("device_id"),
        task_key: text("task_key"),
        phase: ReadPhase::Reading,
        body: Some(text("body")),
        work: Some(text("work")),
        criterion: Some(crate::local_issues::Criterion::Said { text: text("text") }),
        criterion_by_agent: true,
        failure: Some(text("failure")),
        labels: vec![task_label()],
        author: Some(text("author")),
        created_at_unix_ms: Some(1),
        assignees: vec![text("assignees")],
        comment_count: Some(1),
        comments: vec![task_comment()],
        comments_cursor: Some(text("comments_cursor")),
        comments_has_more: true,
        comments_limited: true,
        comments_loading: true,
    }
}

fn worktree_name_snapshot() -> WorktreeNameSnapshot {
    WorktreeNameSnapshot {
        request_id: text("request_id"),
        phase: RequestPhase::Working,
        name: Some(text("name")),
        message: Some(text("message")),
    }
}

fn issue_update_snapshot() -> IssueUpdateSnapshot {
    IssueUpdateSnapshot {
        request_id: text("request_id"),
        task_key: text("task_key"),
        phase: RequestPhase::Working,
        failure: Some(coded_failure()),
        moved_to: Some(text("moved_to")),
    }
}

fn todo_start_snapshot() -> crate::model::TodoStartSnapshot {
    crate::model::TodoStartSnapshot {
        request_id: text("request_id"),
        task_key: text("task_key"),
        phase: RequestPhase::Working,
        failure: Some(coded_failure()),
    }
}

fn github_search_result() -> GithubSearchResult {
    GithubSearchResult {
        kind: SearchKind::Pr,
        repository: text("repository"),
        number: 1,
        title: text("title"),
        state: text("state"),
        url: text("url"),
        pr_state: Some(PrState::Failed),
    }
}

fn github_search_snapshot() -> GithubSearchSnapshot {
    GithubSearchSnapshot {
        request_id: text("request_id"),
        query: text("query"),
        phase: RequestPhase::Working,
        results: vec![github_search_result()],
        message: Some(text("message")),
    }
}

pub(super) fn session_identity() -> SessionIdentity {
    SessionIdentity {
        device_id: text("device_id"),
        agent: text("agent"),
        session_id: text("session_id"),
    }
}

fn missed_source() -> MissedSource {
    MissedSource {
        session: session_identity(),
        id: text("id"),
    }
}

fn backlog_item_snapshot() -> BacklogItemSnapshot {
    BacklogItemSnapshot {
        intent: text("intent"),
        workspace_id: text("workspace_id"),
        title: text("title"),
        phase: BacklogPhase::Waiting,
        task_key: Some(text("task_key")),
        failure: Some(BacklogFailure::NotInstalled),
        reason: Some(CodedFailure::new("local_issue.issues_full")),
        retry: true,
        missed: Some(missed_source()),
        at_unix_ms: 1,
    }
}

fn backlog_undo_snapshot() -> BacklogUndoSnapshot {
    BacklogUndoSnapshot {
        workspace_id: text("workspace_id"),
        device_id: text("device_id"),
        task_key: text("task_key"),
        phase: WritePhase::Working,
        failure: Some(BacklogFailure::NotInstalled),
    }
}

pub(super) fn thread_source() -> ThreadSource {
    ThreadSource {
        bot: text("bot"),
        bot_name: text("bot_name"),
        number: 1,
        item: Some(1),
        gone: true,
    }
}

fn backlog_origin_snapshot() -> BacklogOriginSnapshot {
    BacklogOriginSnapshot {
        workspace_id: text("workspace_id"),
        device_id: text("device_id"),
        task_key: text("task_key"),
        phase: ReadPhase::Reading,
        session: Some(session_identity()),
        session_title: Some(text("session_title")),
        missed_text: Some(text("missed_text")),
        flow_name: Some(text("flow_name")),
        request: Some(text("request")),
        answer: Some(text("answer")),
        thread: Some(thread_source()),
    }
}

fn backlog_missed_key() -> BacklogMissedKey {
    BacklogMissedKey {
        task_key: text("task_key"),
        device_id: Some(text("device_id")),
    }
}

fn issue_work_snapshot() -> IssueWorkSnapshot {
    IssueWorkSnapshot {
        detail: Some(issue_detail_snapshot()),
        name: Some(worktree_name_snapshot()),
        update: Some(issue_update_snapshot()),
        start: Some(todo_start_snapshot()),
        search: Some(github_search_snapshot()),
        backlog: vec![backlog_item_snapshot()],
        undo: Some(backlog_undo_snapshot()),
        origins: vec![backlog_origin_snapshot()],
        missed_keys: vec![backlog_missed_key()],
        made_keys: vec![text("made_keys")],
    }
}

pub(super) fn issue_settings_snapshot() -> IssueSettingsSnapshot {
    IssueSettingsSnapshot {
        ai_worktree_name: true,
        closes_instruction: true,
    }
}

fn sub_issue_snapshot() -> SubIssueSnapshot {
    SubIssueSnapshot {
        reference: issue_reference(),
        title: text("title"),
        open: true,
    }
}

fn sub_issues_snapshot() -> SubIssuesSnapshot {
    SubIssuesSnapshot {
        total: 1,
        completed: 1,
        listed: vec![sub_issue_snapshot()],
    }
}

pub(super) fn issue_snapshot() -> IssueSnapshot {
    IssueSnapshot {
        reference: issue_reference(),
        title: text("title"),
        url: text("url"),
        state: text("state"),
        project_status: Some(text("project_status")),
        created_at_unix_ms: Some(1),
        updated_at_unix_ms: Some(1),
        closed_at_unix_ms: Some(1),
        blocked_by: vec![issue_reference()],
        sub_issues: sub_issues_snapshot(),
        labels: vec![task_label()],
        author: Some(text("author")),
        assignees: vec![text("assignees")],
    }
}

pub(super) fn project_issues_snapshot() -> ProjectIssuesSnapshot {
    ProjectIssuesSnapshot {
        repository: Some(text("repository")),
        issues: vec![issue_snapshot()],
        overflow: true,
        dependencies_failure: Default::default(),
    }
}

fn task_source_snapshot() -> TaskSourceSnapshot {
    TaskSourceSnapshot {
        kind: text("kind"),
        label: text("label"),
        name: Some(text("name")),
        reading: true,
        failure: Some(text("failure")),
        last_read_at_unix_ms: Some(1),
        chosen: true,
        public: Some(true),
    }
}

fn task_ref_snapshot() -> TaskRefSnapshot {
    TaskRefSnapshot {
        key: text("key"),
        id: Some(text("id")),
    }
}

fn task_sub_issue_snapshot() -> TaskSubIssueSnapshot {
    TaskSubIssueSnapshot {
        key: text("key"),
        id: Some(text("id")),
        title: text("title"),
        open: true,
    }
}

fn task_sub_issues_snapshot() -> TaskSubIssuesSnapshot {
    TaskSubIssuesSnapshot {
        total: 1,
        completed: 1,
        items: vec![task_sub_issue_snapshot()],
    }
}

fn task_board_snapshot() -> TaskBoardSnapshot {
    TaskBoardSnapshot {
        todos: vec![TodoSnapshot {
            device_id: text("device_id"),
            project_path: text("project_path"),
            key: text("key"),
            title: text("title"),
            column: TodoColumn::EndedToday,
            since_unix_ms: Some(1),
            updated_at_unix_ms: 1,
            pane_id: Some(text("pane_id")),
            why: Some(crate::tasks::TodoWhy::Ended {
                by: crate::local_issues::Ender::Agent {
                    agent: text("agent"),
                },
                text: Some(text("text")),
            }),
            spec_changed: true,
            told: true,
        }],
        unread: true,
    }
}

fn task_snapshot() -> TaskSnapshot {
    TaskSnapshot {
        key: text("key"),
        source: text("source"),
        id: Some(text("id")),
        url: Some(text("url")),
        title: text("title"),
        open: true,
        updated_at_unix_ms: Some(1),
        created_at_unix_ms: Some(1),
        closed_at_unix_ms: Some(1),
        blocked_by: vec![task_ref_snapshot()],
        sub_issues: Some(task_sub_issues_snapshot()),
        labels: vec![task_label()],
        author: Some(text("author")),
        assignees: vec![text("assignees")],
    }
}

pub(super) fn project_tasks_snapshot() -> ProjectTasksSnapshot {
    ProjectTasksSnapshot {
        source: Some(task_source_snapshot()),
        sources: vec![task_source_snapshot()],
        tasks: vec![task_snapshot()],
        overflow: true,
    }
}

pub(super) fn session_pull() -> SessionPull {
    SessionPull {
        url: text("url"),
        number: 1,
        title: text("title"),
        state: PrState::Failed,
        own: true,
        holders: vec![text("holders")],
        stale: true,
        last_read_at_unix_ms: Some(1),
        reference: Some(change_request_ref()),
    }
}

pub(super) fn session_pulls() -> SessionPulls {
    SessionPulls {
        pulls: vec![session_pull()],
        omitted: 1,
        lineage_capped: Default::default(),
    }
}

pub(super) fn pr_group() -> PrGroup {
    PrGroup {
        child: Some(session_identity()),
        name: text("name"),
        pulls: vec![session_pull()],
    }
}

pub(super) fn repo_pr() -> RepoPr {
    RepoPr {
        repo: text("repo"),
        number: 1,
    }
}

pub(super) fn pr_settlement() -> PrSettlement {
    PrSettlement {
        state: SettledState::Merged,
        numbers: vec![1],
        at_unix_ms: 1,
    }
}

fn added(outcome: ProjectAddOutcome) -> ProjectAddReceiptSnapshot {
    ProjectAddReceiptSnapshot {
        outcome,
        ..project_add_receipt_snapshot()
    }
}

fn project_add_receipt_snapshot() -> ProjectAddReceiptSnapshot {
    ProjectAddReceiptSnapshot {
        request_id: text("request_id"),
        device_id: text("device_id"),
        path: text("path"),
        outcome: ProjectAddOutcome::Refused {
            kind: text("kind"),
            message: text("message"),
        },
    }
}

fn task_operation_snapshot() -> TaskOperationSnapshot {
    TaskOperationSnapshot {
        id: 1,
        device_id: Some(text("device_id")),
        kind: text("kind"),
        phase: text("phase"),
        repository_root: Some(text("repository_root")),
        branch: Some(text("branch")),
        base_branch: Some(text("base_branch")),
        path: Some(text("path")),
        pane_id: Some(text("pane_id")),
        agent_kind: Some(text("agent_kind")),
        failure: Some(text("failure")),
        agent_phase: Some(text("agent_phase")),
        agent_reason: Some(text("agent_reason")),
        agent_line: Some(text("agent_line")),
        request_id: Some(text("request_id")),
        stays_behind: Default::default(),
    }
}

fn repository_clone_snapshot() -> RepositoryCloneSnapshot {
    RepositoryCloneSnapshot {
        id: 1,
        device_id: text("device_id"),
        host: text("host"),
        path: text("path"),
        phase: text("phase"),
        stage: Some(text("stage")),
        percent: Some(1),
        failure: Some(text("failure")),
        git_line: Some(text("git_line")),
    }
}

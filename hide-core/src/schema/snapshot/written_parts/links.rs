//! Links, work records and the archive.

use std::collections::BTreeMap;

use super::plans::plan_view;
use super::pulls::{change_request_ref, pr_group, pr_settlement, session_identity, thread_source};
use super::{Written, assert_described, text, value};
use crate::labels::analysis::LabelEnd;
use crate::links::ledger::{
    FlowResult, MissedKind, MissedStatus, MissedWork, OutputCreator, RecordStatus, RecordedRequest,
    SessionRecord, SessionRecordSnapshot, SessionSearchCursor, SessionSearchHit, SessionSearchKind,
    SessionSearchMatch, SessionSearchOptions, SessionSearchSnapshot, SessionSearchStatus,
    SessionWorkSummary, TurnOutcome, WorkAuthor, WorkFlow, WorkOutput,
};
use crate::links::{
    FileState, IssueSource, LinkPanelSnapshot, LinkSummariesSnapshot, LinkTarget, LinkedIssue,
    LinkedParent, LinkedPr, LinkedSession, ProjectLinkSummary, SessionPrChip, SessionRole,
};
use crate::model::{PrState, RecordViewSnapshot};
use crate::session_archive::{
    ArchivedMemberSnapshot, ArchivedPhase, ArchivedPullSnapshot, ArchivedResume,
    ArchivedSessionSnapshot,
};
use crate::view_layout::DisplayKind;
use hide_node_link::document::DocumentKind;

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![
        ("LinkPanel", value(link_panel_snapshot())),
        ("LinkPanel", value(LinkPanelSnapshot::default())),
        ("LinkSummaries", value(link_summaries_snapshot())),
        ("LinkSummaries", value(LinkSummariesSnapshot::default())),
        ("SessionRecordSection", value(session_record_snapshot())),
        (
            "SessionRecordSection",
            value(SessionRecordSnapshot::default()),
        ),
        ("SessionWorkSearch", value(session_search_snapshot())),
        ("SessionWorkSearch", value(SessionSearchSnapshot::default())),
        ("SessionWorkSummary", value(session_work_summary())),
        ("RecordView", value(record_view_snapshot())),
        ("ArchivedSession", value(archived_session_snapshot())),
        ("LinkTarget", value(LinkTarget::Pr { number: 1 })),
        ("LinkTarget", value(LinkTarget::Issue { key: text("key") })),
        ("FlowResult", value(FlowResult::Turn(turn_outcome()))),
        (
            "FlowResult",
            value(FlowResult::Closing {
                line: text("line"),
                at_unix_ms: 1,
            }),
        ),
        (
            "FlowResult",
            value(FlowResult::MovedOn {
                line: text("line"),
                at_unix_ms: 1,
            }),
        ),
        ("FlowResult", value(FlowResult::Settled(pr_settlement()))),
    ]
}

fn linked_issue() -> LinkedIssue {
    LinkedIssue {
        key: text("key"),
        source: IssueSource::Closes,
    }
}

fn linked_pr() -> LinkedPr {
    LinkedPr {
        number: 1,
        branch: text("branch"),
        title: text("title"),
        url: text("url"),
        reference: Some(change_request_ref()),
        created_at_unix_ms: Some(1),
        closed_at_unix_ms: Some(1),
        merged_at_unix_ms: Some(1),
        state: PrState::Failed,
        issues: vec![linked_issue()],
        worktrees: vec![text("worktrees")],
    }
}

fn linked_parent() -> LinkedParent {
    LinkedParent {
        name: text("name"),
        agent: text("agent"),
        session_id: text("session_id"),
        available: true,
    }
}

fn linked_session() -> LinkedSession {
    LinkedSession {
        agent: text("agent"),
        id: text("id"),
        ids: vec![text("ids")],
        device_id: text("device_id"),
        role: SessionRole::Created,
        pr: 1,
        request: Some(text("request")),
        started_at_unix_ms: Some(1),
        ended_at_unix_ms: Some(1),
        path: Some(text("path")),
        cwd: Some(text("cwd")),
        file: FileState::Present,
        parent: Some(linked_parent()),
        on_branch: Default::default(),
    }
}

fn link_panel_snapshot() -> LinkPanelSnapshot {
    LinkPanelSnapshot {
        workspace_id: text("workspace_id"),
        target: LinkTarget::Pr { number: 1 },
        loading: true,
        failure: Some(text("failure")),
        pr: Some(linked_pr()),
        prs: vec![1],
        sessions: vec![linked_session()],
        total: 1,
    }
}

fn output_creator() -> OutputCreator {
    OutputCreator {
        source: session_identity(),
        kind: text("kind"),
        repository: text("repository"),
        number: 1,
        url: Default::default(),
        title: Default::default(),
        state: Default::default(),
        last_read_at_unix_ms: Default::default(),
    }
}

fn missed_work() -> MissedWork {
    MissedWork {
        id: text("id"),
        kind: MissedKind::Leftover,
        text: text("text"),
        status: MissedStatus::Open,
        at_unix_ms: 1,
        turn_offset: 1,
        turn_witness: Default::default(),
        issue_repository: Some(text("issue_repository")),
        issue_number: Some(1),
        backlog_key: Some(text("backlog_key")),
        creating: true,
        reason: Some(text("reason")),
        reopened: Default::default(),
        operator_only: None,
        given: Default::default(),
        quote: Some(text("quote")),
        quoted_at_unix_ms: None,
        first: None,
    }
}

fn session_work_summary() -> SessionWorkSummary {
    SessionWorkSummary {
        session: session_identity(),
        title: text("title"),
        fallback_title: text("fallback_title"),
        native_title: Some(text("native_title")),
        manual_title: Some(text("manual_title")),
        cwd: Some(text("cwd")),
        ended_at_unix_ms: Some(1),
        open_missed: 1,
        subtree_open_missed: 1,
        missed: vec![missed_work()],
        thread: Some(thread_source()),
        asks: Default::default(),
        ask_put_away_at_unix_ms: None,
        last_line: Default::default(),
        committed_at_unix_ms: Default::default(),
        parent: Default::default(),
    }
}

fn session_pr_chip() -> SessionPrChip {
    SessionPrChip {
        number: 1,
        created: true,
    }
}

fn project_link_summary() -> ProjectLinkSummary {
    ProjectLinkSummary {
        record_issues: Default::default(),
        creators: vec![output_creator()],
        work: vec![session_work_summary()],
        prs: BTreeMap::from([(1, 1)]),
        issues: BTreeMap::from([(text("issues"), 1)]),
        sessions: BTreeMap::from([(text("sessions"), vec![session_pr_chip()])]),
        pr_workers: Default::default(),
        pr_checkouts: Default::default(),
        landed: Default::default(),
    }
}

fn link_summaries_snapshot() -> LinkSummariesSnapshot {
    LinkSummariesSnapshot {
        projects: BTreeMap::from([(text("projects"), project_link_summary())]),
        filling: true,
    }
}

fn record_status() -> RecordStatus {
    RecordStatus {
        end: LabelEnd::Working,
        line: text("line"),
        at_unix_ms: 1,
        limited: Some(text("limited")),
        settled: Some(pr_settlement()),
        started_at_unix_ms: Default::default(),
    }
}

fn recorded_request() -> RecordedRequest {
    RecordedRequest {
        offset: 1,
        at_unix_ms: 1,
        text: text("text"),
        author: WorkAuthor::Operator,
        images: 1,
        summary: Some(text("summary")),
        answers: Some(text("answers")),
        letter_from: Some(text("letter_from")),
        count: 1,
        repeats: vec![1],
        goal_command: true,
    }
}

fn turn_outcome() -> TurnOutcome {
    TurnOutcome {
        end: LabelEnd::Working,
        line: text("line"),
        at_unix_ms: 1,
    }
}

fn work_flow() -> WorkFlow {
    WorkFlow {
        id: text("id"),
        name: text("name"),
        at_unix_ms: 1,
        requests: vec![recorded_request()],
        request_count: 1,
        result: Some(FlowResult::Turn(turn_outcome())),
    }
}

fn work_output() -> WorkOutput {
    WorkOutput {
        kind: text("kind"),
        repository: text("repository"),
        number: 1,
        title: text("title"),
        url: text("url"),
        state: text("state"),
        stale: true,
        last_read_at_unix_ms: Some(1),
        created_at_unix_ms: 1,
        source: session_identity(),
        source_name: text("source_name"),
        sighted_at_unix_ms: Default::default(),
        settled_at_unix_ms: Default::default(),
    }
}

/// A session that delegated one of its own.
fn session_record() -> SessionRecord {
    SessionRecord {
        children: vec![one_session()],
        ..one_session()
    }
}

fn one_session() -> SessionRecord {
    SessionRecord {
        session: session_identity(),
        title: text("title"),
        fallback_title: text("fallback_title"),
        native_title: Some(text("native_title")),
        manual_title: Some(text("manual_title")),
        state: Some(text("state")),
        cwd: Some(text("cwd")),
        project: Some(text("project")),
        repository: Some(text("repository")),
        path: Some(text("path")),
        started_at_unix_ms: Some(1),
        ended_at_unix_ms: Some(1),
        status: Some(record_status()),
        asks: vec![missed_work()],
        folded_asks: vec![missed_work()],
        flows: vec![work_flow()],
        omitted_requests: 1,
        outputs: vec![work_output()],
        pr_groups: vec![pr_group()],
        pr_omitted: 1,
        plan: Some(Box::new(plan_view())),
        children: Vec::new(),
        missed: Default::default(),
    }
}

fn record_view_snapshot() -> RecordViewSnapshot {
    RecordViewSnapshot {
        device_id: text("device_id"),
        checkout_path: text("checkout_path"),
        display_id: text("display_id"),
        kind: DisplayKind::File,
        label: text("label"),
        path: text("path"),
        url: Some(text("url")),
        document_kind: Some(DocumentKind::Text),
        lines: vec![text("lines")],
        session: session_identity(),
    }
}

fn session_record_snapshot() -> SessionRecordSnapshot {
    SessionRecordSnapshot {
        session: Some(session_identity()),
        loading: true,
        failure: Some(text("failure")),
        record: Some(session_record()),
        views: vec![record_view_snapshot()],
        views_omitted: 1,
    }
}

fn session_search_cursor() -> SessionSearchCursor {
    SessionSearchCursor {
        at_unix_ms: 1,
        device_id: text("device_id"),
        agent: text("agent"),
        session_id: text("session_id"),
    }
}

fn session_search_options() -> SessionSearchOptions {
    SessionSearchOptions {
        request_id: Some(text("request_id")),
        device_id: Some(text("device_id")),
        project_root: Some(text("project_root")),
        agent: Some(text("agent")),
        since_unix_ms: Some(1),
        until_unix_ms: Some(1),
        status: Some(SessionSearchStatus::Current),
        include_titles: true,
        include_flows: true,
        cursor: Some(session_search_cursor()),
    }
}

fn session_search_match() -> SessionSearchMatch {
    SessionSearchMatch {
        kind: SessionSearchKind::Request,
        text: text("text"),
        at_unix_ms: 1,
        request_offset: Some(1),
    }
}

fn session_search_hit() -> SessionSearchHit {
    SessionSearchHit {
        session: session_identity(),
        title: text("title"),
        matched: text("matched"),
        at_unix_ms: 1,
        cwd: Some(text("cwd")),
        project_root: Some(text("project_root")),
        status: SessionSearchStatus::Current,
        matches: vec![session_search_match()],
        match_count: 1,
        request_count: 1,
    }
}

fn session_search_snapshot() -> SessionSearchSnapshot {
    SessionSearchSnapshot {
        query: text("query"),
        options: session_search_options(),
        loading: true,
        failure: Some(text("failure")),
        results: vec![session_search_hit()],
        next_cursor: Some(session_search_cursor()),
    }
}

fn archived_pull_snapshot() -> ArchivedPullSnapshot {
    ArchivedPullSnapshot {
        url: text("url"),
        reference: Some(change_request_ref()),
        number: 1,
        title: text("title"),
        state: PrState::Failed,
    }
}

fn archived_member_snapshot() -> ArchivedMemberSnapshot {
    ArchivedMemberSnapshot {
        session: session_identity(),
        agent_kind: text("agent_kind"),
        title: text("title"),
        depth: 1,
        parent_session_id: Some(text("parent_session_id")),
        last_line: Some(text("last_line")),
        pulls: vec![archived_pull_snapshot()],
        resume: ArchivedResume::Archived,
        reason: Some(text("reason")),
    }
}

fn archived_session_snapshot() -> ArchivedSessionSnapshot {
    ArchivedSessionSnapshot {
        id: text("id"),
        device_id: text("device_id"),
        project_root: text("project_root"),
        project_label: text("project_label"),
        checkout_path: text("checkout_path"),
        phase: ArchivedPhase::Archiving,
        listed: true,
        archived_at_unix_ms: 1,
        reason: Some(text("reason")),
        starred: true,
        members: vec![archived_member_snapshot()],
    }
}

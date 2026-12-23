//! Views, the editor's documents and changed files.

use super::pulls::{coded_failure, session_identity};
use super::{Written, assert_described, text, value};
use crate::model::{
    ArchiveDetailSnapshot, ArchiveEventSnapshot, ChangedDocumentWire, ChangedFileDiffSnapshot,
    ChangedFileSnapshot, ChangedFileStatus, ChangesSnapshot, Derived, DetailItem, DocumentsWire,
    EditorConflictSnapshot, EditorDocumentSnapshot, EditorOpeningSnapshot, EditorSaveSnapshot,
    EditorSaveState, EditorSnapshot, EditorTabKind, EditorTabSnapshot, ExplorerOperationSnapshot,
    LookSnapshot, OpenedViewSnapshot, PaneFindOpened, PaneFindRoute, PaneFindSnapshot,
    RemainsSnapshot, ViewAreaSnapshot, ViewCommentSnapshot, ViewDiffSnapshot, ViewDisplaySnapshot,
    ViewDisplayState, ViewFeedbackGroupSnapshot, ViewFeedbackSendReason, ViewFeedbackSendSnapshot,
    ViewFeedbackSendState, ViewFeedbackSnapshot, ViewLayoutSnapshot, ViewLimitsSnapshot,
    ViewNodeSnapshot, ViewOpenerSnapshot, ViewSplitSnapshot,
};
use crate::split_tree::SplitAxis;
use crate::view_feedback::{Anchor, Rect};
use crate::view_layout::{DisplayKind, ExternalFile, ExternalKind, ViewOrigin};
use hide_node_link::document::DocumentKind;
use hide_node_link::git::DiffNotice;

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![
        ("ViewLayoutSnapshot", value(view_layout_snapshot())),
        ("ViewFeedback", value(view_feedback_snapshot())),
        ("ViewFeedbackSend", value(view_feedback_send_snapshot())),
        ("OpenedView", value(opened_view_snapshot())),
        ("LookAt", value(look_snapshot())),
        ("PaneFind", value(pane_find_snapshot())),
        ("PaneFind", value(PaneFindSnapshot::default())),
        ("EditorSnapshot", value(editor_snapshot())),
        (
            "DocumentsSection",
            value(DocumentsWire {
                visible: &[text("tab")],
                changed: vec![ChangedDocumentWire {
                    tab_id: "tab",
                    document: &editor_document_snapshot(),
                }],
            }),
        ),
        ("ChangesSnapshot", value(changes_snapshot())),
        ("ChangesSnapshot", value(ChangesSnapshot::default())),
        ("RemainsSnapshot", value(remains_snapshot())),
        ("ExplorerOperation", value(explorer_operation_snapshot())),
        (
            "DetailItem",
            value(DetailItem::PullRequest {
                workspace_id: text("workspace_id"),
                number: 1,
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::Record {
                session: session_identity(),
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::Session {
                device_id: text("device_id"),
                terminal_id: text("terminal_id"),
                session: Some(session_identity()),
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::Mission {
                mission: text("mission"),
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::Plan {
                session: session_identity(),
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::Worktrees {
                workspace_id: text("workspace_id"),
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::Cost {
                workspace_id: text("workspace_id"),
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::Remains {
                workspace_id: text("workspace_id"),
                checkout_id: text("checkout_id"),
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::Branch {
                workspace_id: text("workspace_id"),
                row: text("row"),
                path: Some(text("path")),
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::AutomationRun {
                automation: text("automation"),
                run: 1,
            }),
        ),
        (
            "ViewNode",
            value(ViewNodeSnapshot::Area(view_area_snapshot())),
        ),
        (
            "ViewNode",
            value(ViewNodeSnapshot::Split(view_split_snapshot())),
        ),
        (
            "ViewCommentAnchor",
            value(Anchor::Lines {
                start: 1,
                end: 1,
                lines: vec![text("lines")],
                side: Some(text("side")),
            }),
        ),
        (
            "ViewCommentAnchor",
            value(Anchor::Element {
                selector: text("selector"),
                text: text("text"),
                rect: rect(),
                source: Some(text("source")),
            }),
        ),
        ("ViewCommentAnchor", value(Anchor::Area { rect: rect() })),
        (
            "ViewCommentAnchor",
            value(Anchor::Region {
                page: Some(1),
                rect: rect(),
            }),
        ),
        ("DiffNotice", value(DiffNotice::Truncated { limit_kb: 1 })),
        ("DiffNotice", value(DiffNotice::NoBase)),
        ("DiffNotice", value(DiffNotice::NoBranchChanges)),
        ("DiffNotice", value(DiffNotice::NoUncommittedChanges)),
        ("DiffNotice", value(DiffNotice::Unreadable)),
        (
            "DiffNotice",
            value(DiffNotice::Outside { root: text("root") }),
        ),
    ]
}

fn view_opener_snapshot() -> ViewOpenerSnapshot {
    ViewOpenerSnapshot {
        name: text("name"),
        provider: text("provider"),
        device_id: text("device_id"),
        pane_id: Some(text("pane_id")),
        resumable: true,
    }
}

fn external_file() -> ExternalFile {
    ExternalFile {
        grant: text("grant"),
        name: text("name"),
        kind: ExternalKind::Text,
        agent_opened: true,
    }
}

fn view_origin() -> ViewOrigin {
    ViewOrigin {
        device_id: text("device_id"),
        path: text("path"),
    }
}

fn view_display_snapshot() -> ViewDisplaySnapshot {
    ViewDisplaySnapshot {
        id: text("id"),
        tab_id: Some(text("tab_id")),
        path: text("path"),
        label: text("label"),
        kind: DisplayKind::File,
        committed: Some(true),
        preview: true,
        state: ViewDisplayState::Open,
        reason: Some(text("reason")),
        url: Some(text("url")),
        title: Some(text("title")),
        load: 1,
        opener: Some(view_opener_snapshot()),
        comments: 1,
        not_delivered: 1,
        unseen: true,
        external: Some(external_file()),
        card: Some(DetailItem::PullRequest {
            workspace_id: text("workspace_id"),
            number: 1,
        }),
        owner_pane: Some(text("owner_pane")),
        pasted: true,
        home_relative: Some(text("home_relative")),
        origin: Some(view_origin()),
    }
}

fn view_area_snapshot() -> ViewAreaSnapshot {
    ViewAreaSnapshot {
        id: text("id"),
        active: Some(text("active")),
        displays: vec![view_display_snapshot()],
    }
}

fn view_split_snapshot() -> ViewSplitSnapshot {
    ViewSplitSnapshot {
        id: text("id"),
        axis: SplitAxis::Row,
        ratio: 1.0,
        first: Box::new(ViewNodeSnapshot::Area(view_area_snapshot())),
        second: Box::new(ViewNodeSnapshot::Area(view_area_snapshot())),
    }
}

pub(super) fn view_limits_snapshot() -> ViewLimitsSnapshot {
    ViewLimitsSnapshot {
        areas: 1,
        depth: 1,
        displays: 1,
    }
}

pub(super) fn view_layout_snapshot() -> ViewLayoutSnapshot {
    ViewLayoutSnapshot {
        root: ViewNodeSnapshot::Area(view_area_snapshot()),
        active_area: text("active_area"),
        limits: view_limits_snapshot(),
        display_count: 1,
    }
}

fn rect() -> Rect {
    Rect {
        x: 1.0,
        y: 1.0,
        width: 1.0,
        height: 1.0,
    }
}

fn view_comment_snapshot() -> ViewCommentSnapshot {
    ViewCommentSnapshot {
        id: text("id"),
        display_ids: vec![text("display_ids")],
        kind: DisplayKind::File,
        path: text("path"),
        url: Some(text("url")),
        committed: Some(true),
        anchor: Anchor::Lines {
            start: 1,
            end: 1,
            lines: vec![text("lines")],
            side: Some(text("side")),
        },
        note: text("note"),
        shot: true,
        changed: true,
        not_delivered: true,
        revision: Some(text("revision")),
        group: text("group"),
        number: 1,
    }
}

fn view_feedback_group_snapshot() -> ViewFeedbackGroupSnapshot {
    ViewFeedbackGroupSnapshot {
        key: text("key"),
        recipient: Some(view_opener_snapshot()),
        comments: 1,
        views: 1,
        not_delivered: 1,
        display_ids: vec![text("display_ids")],
    }
}

fn opened_view_snapshot() -> OpenedViewSnapshot {
    OpenedViewSnapshot {
        pane_id: text("pane_id"),
        view_id: text("view_id"),
        kind: DisplayKind::File,
        label: text("label"),
        path: text("path"),
        url: Some(text("url")),
        comments: 1,
        unseen: true,
        opened_unix_ms: Some(1),
    }
}

fn view_feedback_send_snapshot() -> ViewFeedbackSendSnapshot {
    ViewFeedbackSendSnapshot {
        request_id: text("request_id"),
        state: ViewFeedbackSendState::Sending,
        count: 1,
        to: text("to"),
        pane_id: Some(text("pane_id")),
        device: Some(text("device")),
        reason: Some(ViewFeedbackSendReason::AttachmentsFull),
        at_unix_ms: 1,
    }
}

pub(super) fn view_feedback_snapshot() -> ViewFeedbackSnapshot {
    ViewFeedbackSnapshot {
        comments: vec![view_comment_snapshot()],
        groups: vec![view_feedback_group_snapshot()],
        opened: vec![opened_view_snapshot()],
        send: Some(view_feedback_send_snapshot()),
        deleted: Some(text("deleted")),
    }
}

pub(super) fn look_snapshot() -> LookSnapshot {
    LookSnapshot {
        group: text("group"),
        count: 1,
        view_id: text("view_id"),
        label: text("label"),
        workspace_id: Some(text("workspace_id")),
        checkout_id: Some(text("checkout_id")),
    }
}

fn pane_find_opened() -> PaneFindOpened {
    PaneFindOpened {
        request_id: text("request_id"),
        route: PaneFindRoute::Agent,
    }
}

fn pane_find_snapshot() -> PaneFindSnapshot {
    PaneFindSnapshot {
        pane_id: Some(text("pane_id")),
        term: text("term"),
        index: 1,
        total: 1,
        truncated: true,
        unavailable_reason: Some(text("unavailable_reason")),
        opened: Some(pane_find_opened()),
    }
}

fn editor_tab_snapshot() -> EditorTabSnapshot {
    EditorTabSnapshot {
        id: text("id"),
        device_id: Derived(text("device_id")),
        workspace_id: text("workspace_id"),
        checkout_id: text("checkout_id"),
        path: text("path"),
        label: text("label"),
        kind: EditorTabKind::File,
        diff_committed: Some(true),
        markdown_live: true,
        wrap: true,
        dirty: true,
        preview: true,
        unavailable_reason: Some(text("unavailable_reason")),
    }
}

fn editor_conflict_snapshot() -> EditorConflictSnapshot {
    EditorConflictSnapshot {
        opened_revision: text("opened_revision"),
        disk_revision: Some(text("disk_revision")),
    }
}

fn editor_save_snapshot() -> EditorSaveSnapshot {
    EditorSaveSnapshot {
        state: EditorSaveState::Saving,
        message: Some(text("message")),
    }
}

fn editor_document_snapshot() -> EditorDocumentSnapshot {
    EditorDocumentSnapshot {
        path: text("path"),
        language: Some(text("language")),
        document_kind: DocumentKind::Text,
        contents_utf8: Some(text("contents_utf8")),
        revision: Some(text("revision")),
        dirty: true,
        readonly_reason: Some(text("readonly_reason")),
        conflict: Some(editor_conflict_snapshot()),
        save: Some(editor_save_snapshot()),
    }
}

fn archive_event_snapshot() -> ArchiveEventSnapshot {
    ArchiveEventSnapshot {
        source_offset: Some(1),
        role: text("role"),
        kind: text("kind"),
        at_unix_ms: 1,
        text: text("text"),
        memory_received: vec![1],
        memory_learned: vec![1],
    }
}

fn archive_detail_snapshot() -> ArchiveDetailSnapshot {
    ArchiveDetailSnapshot {
        id: text("id"),
        kind: text("kind"),
        title: text("title"),
        provider: Some(text("provider")),
        unavailable_reason: Some(text("unavailable_reason")),
        events: vec![archive_event_snapshot()],
    }
}

fn editor_opening_snapshot() -> EditorOpeningSnapshot {
    EditorOpeningSnapshot {
        workspace_id: text("workspace_id"),
        checkout_id: text("checkout_id"),
        path: text("path"),
    }
}

fn editor_snapshot() -> EditorSnapshot {
    EditorSnapshot {
        tabs: vec![editor_tab_snapshot()],
        active_tab_id: Some(text("active_tab_id")),
        document: Some(editor_document_snapshot()),
        archive_detail: Some(archive_detail_snapshot()),
        opening: vec![editor_opening_snapshot()],
    }
}

fn changed_file_snapshot() -> ChangedFileSnapshot {
    ChangedFileSnapshot {
        path: text("path"),
        relative_path: text("relative_path"),
        previous_relative_path: Some(text("previous_relative_path")),
        status: ChangedFileStatus::Modified,
        added_lines: Some(1),
        removed_lines: Some(1),
    }
}

fn changed_file_diff_snapshot() -> ChangedFileDiffSnapshot {
    ChangedFileDiffSnapshot {
        path: text("path"),
        text: text("text"),
        notice: Some(DiffNotice::Truncated { limit_kb: 1 }),
    }
}

fn view_diff_snapshot() -> ViewDiffSnapshot {
    ViewDiffSnapshot {
        path: text("path"),
        committed: true,
        text: text("text"),
        notice: Some(DiffNotice::Truncated { limit_kb: 1 }),
    }
}

fn changes_snapshot() -> ChangesSnapshot {
    ChangesSnapshot {
        root_path: Some(text("root_path")),
        entries: vec![changed_file_snapshot()],
        committed: vec![changed_file_snapshot()],
        base_branch: Some(text("base_branch")),
        selected_path: Some(text("selected_path")),
        selected_committed: true,
        diff: Some(changed_file_diff_snapshot()),
        diffs: vec![view_diff_snapshot()],
        unavailable_reason: Some(text("unavailable_reason")),
        not_a_repository: true,
        stale_reason: Some(text("stale_reason")),
    }
}

fn remains_snapshot() -> RemainsSnapshot {
    RemainsSnapshot {
        workspace_id: text("workspace_id"),
        checkout_id: text("checkout_id"),
        changes: changes_snapshot(),
    }
}

fn explorer_operation_snapshot() -> ExplorerOperationSnapshot {
    ExplorerOperationSnapshot {
        id: 1,
        kind: text("kind"),
        phase: text("phase"),
        path: text("path"),
        destination: text("destination"),
        failure: Some(coded_failure()),
    }
}

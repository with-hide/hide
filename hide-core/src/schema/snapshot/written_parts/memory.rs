//! A project's Memory.

use std::sync::Arc;

use super::pulls::change_request_ref;
use super::{Written, assert_described, text, value};
use crate::model::{
    MemoryAction, MemoryAnalysisState, MemoryArchivedSnapshot, MemoryCardKind, MemoryCardSnapshot,
    MemoryChange, MemoryChangeSnapshot, MemoryDocumentSnapshot, MemoryHabitSnapshot,
    MemoryPreviousSnapshot, MemoryPromotionAgentSnapshot, MemoryPromotionSnapshot,
    MemoryPromotionState, MemoryQuestionSnapshot, MemoryRowSnapshot, MemorySearchSnapshot,
    MemorySnapshot, MemorySourceSnapshot, MemoryStartFailure, MemoryStartFailureCode,
    MemoryUnavailableSnapshot, MemoryUndoBlocked, ProjectMemorySnapshot,
};
use hide_memory::{DocumentAuthority, DocumentComparison};
use hide_node_link::gh::GithubFailureCategory;

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![
        ("MemorySection", value(memory_snapshot())),
        ("MemorySection", value(MemorySnapshot::default())),
        ("MemoryAction", value(MemoryAction::Enable)),
        (
            "MemoryQuestion",
            value(MemoryQuestionSnapshot::DocsDisagree {
                number: 1,
                title: text("title"),
                document: memory_document_snapshot(),
            }),
        ),
        (
            "MemoryQuestion",
            value(MemoryQuestionSnapshot::Promote {
                number: 1,
                title: text("title"),
                human_session_count: 1,
                pulled_session_count: 1,
            }),
        ),
        (
            "MemoryQuestion",
            value(MemoryQuestionSnapshot::Failed {
                number: 1,
                title: text("title"),
                start_failure: Some(memory_start_failure()),
            }),
        ),
        (
            "MemoryQuestion",
            value(MemoryQuestionSnapshot::Unbuilt {
                number: 1,
                title: text("title"),
                reason: Some(text("reason")),
            }),
        ),
        ("MemoryChange", value(changed(MemoryChange::Stale))),
        ("MemoryChange", value(changed(MemoryChange::Archive))),
        ("MemoryChange", value(changed(MemoryChange::Revive))),
        (
            "MemoryChange",
            value(changed(MemoryChange::Alias {
                aliases: vec![text("aliases")],
            })),
        ),
        (
            "MemoryChange",
            value(changed(MemoryChange::Merge { cards: vec![1] })),
        ),
        (
            "MemoryChange",
            value(changed(MemoryChange::Recheck {
                by_agent: true,
                letters: Some(1),
                unreadable: Some(1),
            })),
        ),
    ]
}

fn memory_promotion_agent_snapshot() -> MemoryPromotionAgentSnapshot {
    MemoryPromotionAgentSnapshot {
        name: text("name"),
        pane_id: Some(text("pane_id")),
        agent_id: Default::default(),
    }
}

fn memory_promotion_snapshot() -> MemoryPromotionSnapshot {
    MemoryPromotionSnapshot {
        state: MemoryPromotionState::Running,
        started_at_unix_ms: 1,
        agent: Some(memory_promotion_agent_snapshot()),
        pr_number: Some(1),
        pr_url: Some(text("pr_url")),
        pr_reference: Some(change_request_ref()),
        target_path: Some(text("target_path")),
        github_failure: Some(GithubFailureCategory::NotInstalled),
        branch: Default::default(),
        failure: Default::default(),
    }
}

fn memory_document_snapshot() -> MemoryDocumentSnapshot {
    MemoryDocumentSnapshot {
        authority: DocumentAuthority::Outdated,
        document: text("document"),
        document_at_unix_ms: Some(1),
        operator_at_unix_ms: Some(1),
        operator_line: Some(text("operator_line")),
        document_sentence: Some(text("document_sentence")),
        replacement: Some(text("replacement")),
    }
}

fn memory_row_snapshot() -> MemoryRowSnapshot {
    MemoryRowSnapshot {
        number: 1,
        title: text("title"),
        kind: MemoryCardKind::Rule,
        body_preview: Some(text("body_preview")),
        human_source_count: 1,
        provided_session_count: 1,
        pull_count: 1,
        updated_at_unix_ms: 1,
        learned_at_unix_ms: 1,
        verifying: true,
        stale: true,
        promotion: Some(memory_promotion_snapshot()),
        document_comparison: Some(memory_document_snapshot()),
        asked_sessions: Some(1),
        habit: Some(MemoryHabitSnapshot {
            sessions: 1,
            given: true,
            repeated: 1,
            quiet: true,
        }),
    }
}

fn memory_start_failure() -> MemoryStartFailure {
    MemoryStartFailure {
        code: MemoryStartFailureCode::ShellStarting,
        detail: Some(text("detail")),
    }
}

fn document_comparison() -> DocumentComparison {
    DocumentComparison {
        authority: DocumentAuthority::Outdated,
        document: text("document"),
        document_text: text("document_text"),
        document_at_unix_ms: Some(1),
        operator_text: text("operator_text"),
        operator_at_unix_ms: Some(1),
        source_session: Some(text("source_session")),
        document_sentence: Some(text("document_sentence")),
        replacement: Some(text("replacement")),
    }
}

fn memory_source_snapshot() -> MemorySourceSnapshot {
    MemorySourceSnapshot {
        provider_label: text("provider_label"),
        at_unix_ms: Some(1),
        human: true,
        note: Some(text("note")),
    }
}

fn memory_previous_snapshot() -> MemoryPreviousSnapshot {
    MemoryPreviousSnapshot {
        body: text("body"),
        changed_at_unix_ms: 1,
    }
}

fn changed(change: MemoryChange) -> MemoryChangeSnapshot {
    MemoryChangeSnapshot {
        change,
        ..memory_change_snapshot()
    }
}

fn memory_change_snapshot() -> MemoryChangeSnapshot {
    MemoryChangeSnapshot {
        id: 1,
        change: MemoryChange::Alias {
            aliases: vec![text("aliases")],
        },
        at_unix_ms: 1,
        undone: true,
        undo_blocked: Some(MemoryUndoBlocked::LaterChange),
    }
}

fn memory_card_snapshot() -> MemoryCardSnapshot {
    MemoryCardSnapshot {
        number: 1,
        body: text("body"),
        document_comparison: Some(document_comparison()),
        cited_paths: vec![text("cited_paths")],
        sources: vec![memory_source_snapshot()],
        previous: Some(memory_previous_snapshot()),
        changes: vec![memory_change_snapshot()],
    }
}

fn memory_search_snapshot() -> MemorySearchSnapshot {
    MemorySearchSnapshot {
        query: text("query"),
        numbers: vec![1],
    }
}

fn memory_archived_snapshot() -> MemoryArchivedSnapshot {
    MemoryArchivedSnapshot {
        number: 1,
        title: text("title"),
        archived_at_unix_ms: 1,
    }
}

fn project_memory_snapshot() -> ProjectMemorySnapshot {
    ProjectMemorySnapshot {
        workspace_id: text("workspace_id"),
        unavailable: Some(MemoryUnavailableSnapshot::Unregistered),
        loading: true,
        enabled: true,
        consent_required: true,
        usable_cards: 1,
        capacity_reached: true,
        evicted_cards: 1,
        evicted_through_unix_ms: Some(1),
        rows: Arc::new(vec![memory_row_snapshot()]),
        questions: vec![MemoryQuestionSnapshot::DocsDisagree {
            number: 1,
            title: text("title"),
            document: memory_document_snapshot(),
        }],
        analysis: MemoryAnalysisState::Idle,
        checking_card: Some(1),
        check_resume_at_unix_ms: Some(1),
        forgotten: Some(1),
        pending_action: Some(MemoryAction::Enable),
        preparing_hooks: true,
        action_failure: Some(MemoryAction::Enable),
        expanded: Some(memory_card_snapshot()),
        search: Some(memory_search_snapshot()),
        archived: vec![memory_archived_snapshot()],
    }
}

fn memory_snapshot() -> MemorySnapshot {
    MemorySnapshot {
        project: Some(project_memory_snapshot()),
    }
}

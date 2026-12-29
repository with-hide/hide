//! Suggestions, background AI and the Conductor's settings.

use std::collections::BTreeMap;

use super::pulls::{change_request_ref, thread_source};
use super::{Written, assert_described, text, value};
use crate::global_instruction::Unusable;
use crate::missions::{Candidate, ConductorSettings, MapFlow, MissionScope, Strength};
use crate::model::{
    AddedAgentSnapshot, AddedTalkSnapshot, BackgroundAiFallbackSnapshot, BackgroundAiModelEfforts,
    BackgroundAiProfileModels, BackgroundAiProviderSnapshot, BackgroundAiRefusalSnapshot,
    BackgroundAiSnapshot, BackgroundAiWeekly, TalkTest, UntestedCause, WslDistributionSnapshot,
    WslProblem,
};
use crate::model::{
    ProjectSuggestionsSnapshot, SignalUnavailable, SuggestionAttemptPhase,
    SuggestionAttemptSnapshot, SuggestionBasisSnapshot, SuggestionBranchFileSnapshot,
    SuggestionBranchPush, SuggestionBranchSnapshot, SuggestionCountsSnapshot,
    SuggestionDismissedSnapshot, SuggestionEscalationSnapshot, SuggestionEvidenceKind,
    SuggestionEvidenceSnapshot, SuggestionGlobalSnapshot, SuggestionGroup, SuggestionHold,
    SuggestionLocalSnapshot, SuggestionMemorySnapshot, SuggestionRowSnapshot,
    SuggestionSettingsSnapshot, SuggestionSignalSnapshot, SuggestionSource, SuggestionState,
    SuggestionWatchSnapshot, SuggestionsAi, SuggestionsGithub, SuggestionsSnapshot,
    SuggestionsStatus, SuggestionsUnavailable,
};
use crate::suggestions::ledger::{Given, ImprovementKind, Signal};
use crate::suggestions::lifecycle::{AttemptPurpose, LocalFailure};
use crate::suggestions::notebook::{FixPlan, Outcome};
use crate::suggestions::policy::Quantity;
use crate::suggestions::settings::ApplyMode;
use hide_agent_adapter::account::ProfileId;

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![
        ("SuggestionsSection", value(suggestions_snapshot())),
        ("SuggestionsSection", value(SuggestionsSnapshot::default())),
        ("BackgroundAi", value(background_ai_snapshot())),
        ("BackgroundAi", value(BackgroundAiSnapshot::default())),
        ("ConductorSettings", value(conductor_settings())),
        ("WslDistribution", value(wsl_distribution_snapshot())),
        ("AddedAgent", value(added_agent_snapshot())),
    ]
}

fn suggestion_signal_snapshot() -> SuggestionSignalSnapshot {
    SuggestionSignalSnapshot {
        signal: Signal::FailedTool,
        enabled: true,
        unavailable: Some(SignalUnavailable::NoGithub),
    }
}

fn suggestion_basis_snapshot() -> SuggestionBasisSnapshot {
    SuggestionBasisSnapshot {
        signal: Signal::FailedTool,
        tag: text("tag"),
    }
}

fn suggestion_dismissed_snapshot() -> SuggestionDismissedSnapshot {
    SuggestionDismissedSnapshot {
        id: text("id"),
        discomfort: Some(text("discomfort")),
        basis: Some(suggestion_basis_snapshot()),
        may_return: true,
    }
}

fn suggestion_settings_snapshot() -> SuggestionSettingsSnapshot {
    SuggestionSettingsSnapshot {
        suggestions_enabled: true,
        quantity: Quantity::Few,
        apply_mode: ApplyMode::Confirm,
        signals: vec![suggestion_signal_snapshot()],
        dismissed: vec![suggestion_dismissed_snapshot()],
    }
}

fn fix_plan() -> FixPlan {
    FixPlan {
        title: text("title"),
        path: text("path"),
        new_file: true,
        draft: text("draft"),
    }
}

fn suggestion_escalation_snapshot() -> SuggestionEscalationSnapshot {
    SuggestionEscalationSnapshot {
        level: 1,
        previous_pr_url: Some(text("previous_pr_url")),
        previous_pr_reference: Some(change_request_ref()),
    }
}

fn suggestion_evidence_snapshot() -> SuggestionEvidenceSnapshot {
    SuggestionEvidenceSnapshot {
        kind: SuggestionEvidenceKind::Session,
        signal: Signal::FailedTool,
        improvement: Some(ImprovementKind::NoDoc),
        agent: Some(text("agent")),
        session_id: Some(text("session_id")),
        pr_number: Some(1),
        url: Some(text("url")),
        reference: Some(change_request_ref()),
        at_unix_ms: 1,
        gone: true,
        offset: Default::default(),
        given: Some(Given::Index),
        excerpt: Some(text("excerpt")),
        unreadable: true,
        thread: Some(thread_source()),
    }
}

fn suggestion_branch_file_snapshot() -> SuggestionBranchFileSnapshot {
    SuggestionBranchFileSnapshot {
        path: text("path"),
        added: 1,
        removed: 1,
        binary: true,
    }
}

fn suggestion_branch_snapshot() -> SuggestionBranchSnapshot {
    SuggestionBranchSnapshot {
        name: text("name"),
        base: Some(text("base")),
        checkout: Some(text("checkout")),
        files: vec![suggestion_branch_file_snapshot()],
        files_total: 1,
        added: 1,
        removed: 1,
        tip: Default::default(),
        push: SuggestionBranchPush::Allowed,
        base_unpushed: Some(1),
        moved_to: Some(text("moved_to")),
        base_unsaved: vec![text("base_unsaved")],
    }
}

fn suggestion_attempt_snapshot() -> SuggestionAttemptSnapshot {
    SuggestionAttemptSnapshot {
        phase: SuggestionAttemptPhase::Starting,
        started_at_unix_ms: 1,
        pr_number: Some(1),
        url: Some(text("url")),
        reference: Some(change_request_ref()),
        agent_id: Default::default(),
        agent_pane: Some(text("agent_pane")),
        failure: Some(text("failure")),
        branch: Some(suggestion_branch_snapshot()),
        purpose: AttemptPurpose::Branch,
    }
}

fn suggestion_watch_snapshot() -> SuggestionWatchSnapshot {
    SuggestionWatchSnapshot {
        sessions_seen: 1,
        sessions_needed: 1,
    }
}

fn suggestion_local_snapshot() -> SuggestionLocalSnapshot {
    SuggestionLocalSnapshot {
        line: text("line"),
        preview: Some(text("preview")),
        present: true,
        applied_at_unix_ms: Some(1),
        recurred: true,
        failure: Some(LocalFailure::NoRoom),
    }
}

fn suggestion_memory_snapshot() -> SuggestionMemorySnapshot {
    SuggestionMemorySnapshot {
        body: Some(text("body")),
        human_sessions: 1,
        pulled_sessions: 1,
    }
}

fn suggestion_row_snapshot() -> SuggestionRowSnapshot {
    SuggestionRowSnapshot {
        id: text("id"),
        source: SuggestionSource::Notebook,
        group: SuggestionGroup::Choose,
        state: SuggestionState::New,
        discomfort: Some(text("discomfort")),
        cause: Some(text("cause")),
        fix: Some(text("fix")),
        plan: Some(fix_plan()),
        outcome: Outcome::Pr,
        basis: Some(suggestion_basis_snapshot()),
        auto: true,
        hold: Some(SuggestionHold::GithubNeeded),
        returned_after_skip: true,
        escalated: Some(suggestion_escalation_snapshot()),
        evidence: vec![suggestion_evidence_snapshot()],
        sessions: 1,
        attempt: Some(suggestion_attempt_snapshot()),
        watch: Some(suggestion_watch_snapshot()),
        local: Some(suggestion_local_snapshot()),
        evidence_unconfirmed: true,
        memory_cards: vec![1],
        memory: Some(suggestion_memory_snapshot()),
    }
}

fn suggestion_counts_snapshot() -> SuggestionCountsSnapshot {
    SuggestionCountsSnapshot {
        suggestions: 1,
        rail: 1,
    }
}

fn suggestion_global_snapshot() -> SuggestionGlobalSnapshot {
    SuggestionGlobalSnapshot {
        path: text("path"),
        unusable: Some(Unusable::TooLarge),
    }
}

fn project_suggestions_snapshot() -> ProjectSuggestionsSnapshot {
    ProjectSuggestionsSnapshot {
        workspace_id: text("workspace_id"),
        loading: true,
        unavailable: Some(SuggestionsUnavailable::Unregistered),
        enabled: true,
        intro_seen: true,
        status: SuggestionsStatus::FirstRunPending,
        ai: SuggestionsAi::Ready,
        github: SuggestionsGithub::Connected,
        settings: suggestion_settings_snapshot(),
        rows: vec![suggestion_row_snapshot()],
        counts: suggestion_counts_snapshot(),
        global: Some(suggestion_global_snapshot()),
    }
}

fn suggestions_snapshot() -> SuggestionsSnapshot {
    SuggestionsSnapshot {
        project: Some(project_suggestions_snapshot()),
    }
}

fn background_ai_weekly() -> BackgroundAiWeekly {
    BackgroundAiWeekly {
        used_percent: 1.0,
        resets_at_ms: Some(1),
    }
}

fn background_ai_model_efforts() -> BTreeMap<String, BackgroundAiModelEfforts> {
    BTreeMap::from([(
        text("model_efforts"),
        BackgroundAiModelEfforts {
            default: Some(text("default")),
            takes: Some(vec![text("takes")]),
        },
    )])
}

fn background_ai_profile_models() -> BackgroundAiProfileModels {
    BackgroundAiProfileModels {
        profile: text("profile"),
        version: 1,
        models: vec![text("models")],
        model_labels: BTreeMap::from([(text("model_labels"), text("model_labels"))]),
        model_runs: BTreeMap::from([(text("model_runs"), text("model_runs"))]),
        cli_default_model: Some(text("cli_default_model")),
        model_efforts: background_ai_model_efforts(),
        models_fixed: true,
        models_unavailable_reason: Some(text("models_unavailable_reason")),
        state: text("state"),
        message: Some(text("message")),
        selectable: true,
        weekly: Some(background_ai_weekly()),
        past_limit: true,
    }
}

fn background_ai_provider_snapshot() -> BackgroundAiProviderSnapshot {
    BackgroundAiProviderSnapshot {
        id: text("id"),
        device_id: Some(text("device_id")),
        label: text("label"),
        agent: text("agent"),
        state: text("state"),
        headline: text("headline"),
        message: Some(text("message")),
        installed: true,
        login_checked: true,
        selectable: true,
        retry_at_ms: Some(1),
        model: text("model"),
        models: vec![text("models")],
        model_labels: BTreeMap::from([(text("model_labels"), text("model_labels"))]),
        model_runs: BTreeMap::from([(text("model_runs"), text("model_runs"))]),
        cli_default_model: Some(text("cli_default_model")),
        model_efforts: background_ai_model_efforts(),
        models_fixed: true,
        cli_default: true,
        models_unavailable_reason: Some(text("models_unavailable_reason")),
        weekly: Some(background_ai_weekly()),
        past_limit: true,
        profile_models: vec![background_ai_profile_models()],
    }
}

fn background_ai_fallback_snapshot() -> BackgroundAiFallbackSnapshot {
    BackgroundAiFallbackSnapshot {
        provider: text("provider"),
        profile: Some(text("profile")),
        profile_missing: true,
        device: Some(text("device")),
        model: text("model"),
    }
}

fn background_ai_refusal_snapshot() -> BackgroundAiRefusalSnapshot {
    BackgroundAiRefusalSnapshot {
        provider: text("provider"),
        profile: Some(text("profile")),
        reason: text("reason"),
        retry_at_ms: Some(1),
        using: Some(text("using")),
        using_profile: Some(text("using_profile")),
        used_percent: Some(1.0),
        limit: Some(1),
    }
}

fn background_ai_snapshot() -> BackgroundAiSnapshot {
    BackgroundAiSnapshot {
        enabled: true,
        provider: Some(text("provider")),
        profile: Some(text("profile")),
        profile_missing: true,
        device: Some(text("device")),
        model: text("model"),
        chosen: true,
        agent_summary: true,
        providers: vec![background_ai_provider_snapshot()],
        fallback: vec![background_ai_fallback_snapshot()],
        refusal: Some(background_ai_refusal_snapshot()),
        unavailable_reason: Some(text("unavailable_reason")),
        usage_limit: Some(1),
        memory: true,
        memory_notice: true,
        model_picked: true,
    }
}

fn candidate() -> Candidate {
    Candidate {
        agent: text("agent"),
        profile: Some(ProfileId(text("value"))),
        model: Some(text("model")),
        effort: Some(text("effort")),
        purpose: text("purpose"),
    }
}

pub(super) fn conductor_settings() -> ConductorSettings {
    ConductorSettings {
        concurrency: 1,
        default_scope: MissionScope::Pr,
        candidates: vec![candidate()],
        default_strength: Strength::Fast,
        clean_merged: true,
        map_flow: MapFlow::Across,
    }
}

pub(super) fn wsl_distribution_snapshot() -> WslDistributionSnapshot {
    WslDistributionSnapshot {
        name: text("name"),
        device_name: text("device_name"),
        wsl_version: 1,
        default: true,
        added_as: Some(text("added_as")),
        problem: Some(WslProblem::SetupUnfinished),
    }
}

fn added_talk_snapshot() -> AddedTalkSnapshot {
    AddedTalkSnapshot {
        test: TalkTest::Untested,
        reason: Some(text("reason")),
        cause: Some(UntestedCause::BotOff),
    }
}

pub(super) fn added_agent_snapshot() -> AddedAgentSnapshot {
    AddedAgentSnapshot {
        id: text("id"),
        name: text("name"),
        file: Some(text("file")),
        path: Some(text("path")),
        talk: Some(added_talk_snapshot()),
        on: true,
    }
}
